//! The game's own drone prop where the FPV drone flies (larpfpv.ini drone_model, on by default), so
//! the world has a drone in it. Created with a direct OBJECT_CREATE_AT although the model never
//! reports loaded (its drawable arrives about a second later), turned each tick
//! by writing the matrix rows and moved with the position setter. In FPV the lens normally sits inside the model.
//! For five-inch frames, move the drawable clear of the lens so glass can still see it.

use zrox::{Game, ScriptHandle, Vec3};
use core::sync::atomic::{AtomicBool, Ordering};

static REFLECTIONS: AtomicBool = AtomicBool::new(false);
pub fn configure(module: &mut zrox::Mod) {
    REFLECTIONS.store(module.setting_bool("fpv_reflections").unwrap_or(false), Ordering::Relaxed);
}
use zrox_rt::engine::{self, rd, wr, Pool};
use zrox_rt::layout::game as g;

/// prop_am_ld_bj_drone_dzy_01a: about 29 x 20 x 6 cm, its origin at the bottom of the body.
pub const HASH: u64 = 0x755e_adb3_8914_2843;
/// Lowers the prop from the drone's position to its bottom: a resting drone's position is 8.8 cm
/// above the ground (fpvhost keeps it SURFACE_MARGIN off surfaces), so the prop then sits on it.
pub const DROP: f32 = 0.085;

pub struct Model {
    obj: usize,
    slot: u32,
    /// The alpha state last set (None: set it at the next place).
    hidden: Option<bool>,
    drawn: bool,
    logged_reflection: bool,
}

/// Right, forward and up (the entity matrix rows) of the rotation quaternion (x, y, z, w). The
/// 2/|q|^2 form gives a true rotation for any non-zero length, so a torn read needs no square root.
pub fn rows(q: [f32; 4]) -> [Vec3; 3] {
    let [x, y, z, w] = q;
    let n = x * x + y * y + z * z + w * w;
    let s = if n > 1e-12 { 2.0 / n } else { 0.0 };
    [
        Vec3::new(1.0 - s * (y * y + z * z), s * (x * y + w * z), s * (x * z - w * y)),
        Vec3::new(s * (x * y - w * z), 1.0 - s * (x * x + z * z), s * (y * z + w * x)),
        Vec3::new(s * (x * z + w * y), s * (y * z - w * x), 1.0 - s * (x * x + y * y)),
    ]
}

impl Model {
    /// Creates the prop at the pose; None (logged) if the game has no such model or refuses.
    pub fn spawn(at: Vec3, rows: [Vec3; 3]) -> Option<Model> {
        // As with the radio prop, the object factory is authoritative. The model
        // store may not have a streaming ID for a prop even if creation works.
        let origin = at - rows[2] * DROP;
        if !origin.is_finite() || !rows.iter().all(|v| v.is_finite()) { return None; }
        let known = engine::lookup_model(HASH).is_some();
        let obj = engine::create_object(HASH, origin, 0.0);
        let Some(slot) = Pool::Objects.slot_of(obj).filter(|_| obj != 0) else {
            zrox::log!("larp-fpv: drone model creation refused, lookup={known}, object={obj:#x}");
            return None;
        };
        // SAFETY: the factory returned a live object in the object pool.
        let actual = unsafe { engine::model_of(obj) };
        if actual != HASH {
            zrox::log!("larp-fpv: drone model mismatch {actual:#x}, lookup={known}");
            unsafe { engine::delete_object(obj) };
            return None;
        }
        zrox::log!("larp-fpv: drone model created, lookup={known}, slot={slot}");
        // Apply the full attitude immediately, including on a resumed flight.
        unsafe { set_rows(obj, rows) };
        Some(Model { obj, slot, hidden: None, drawn: false, logged_reflection: false })
    }

    pub fn status(&self) -> &'static str {
        if !self.alive() { "removed" }
        else if !self.drawn { "waiting for drawable" }
        else { "drawable ready" }
    }

    pub fn alive(&self) -> bool {
        Pool::Objects.slot_of(self.obj) == Some(self.slot)
    }

    /// The prop's address, to tell it apart in line probe hits.
    pub fn address(&self) -> usize {
        self.obj
    }

    pub fn place_flight(&mut self, game: &Game<'_>, at: Vec3, rows: [Vec3; 3], fpv: bool, b: &crate::bridge::Bridge) -> bool {
        if fpv && REFLECTIONS.load(Ordering::Relaxed) {
            if let Some(p) = b.props().filter(|p| !p.ducted && (0.060..=0.0675).contains(&p.radius)) {
                // Project the model's half-extents onto the optical axis in camera space.
                // Keep its front behind the lens without increasing the world near clip.
                let (x, y, z) = (p.axes[2], p.axes[5], p.axes[8]);
                let forward = rows[0] * x + rows[1] * y + rows[2] * z;
                let front = p.center[2] + 0.15*x.abs() + 0.11*y.abs()
                    + 0.035*z.abs() + (0.03 - DROP)*z;
                // The camera moves between game ticks. Allow some reverse travel, then
                // hide instead of dragging the reflected model far from its real pose.
                let v = b.velocity();
                let closing = -(forward.x*v.x + forward.y*v.y + forward.z*v.z);
                // Slide along the frame instead of pushing the model into the ground
                // when the camera is tilted up. At steep tilt, leave it hidden.
                let setback = (front + 0.025 + 0.05 * closing.max(0.0)).max(0.0) / y.max(0.25);
                if forward.is_finite() && front.is_finite() && closing.is_finite()
                    && (0.98..=1.02).contains(&forward.length()) && y >= 0.25 && setback <= 0.18 {
                    if !self.logged_reflection {
                        self.logged_reflection = true;
                        zrox::log!("larp-fpv: FPV reflection prop requested, diameter {:.0} mm, setback {:.0} mm", p.radius*2000.0, setback*1000.0);
                    }
                    return self.place(game, at - rows[1] * setback, rows, false);
                }
            }
        }
        self.place(game, at, rows, fpv)
    }

    /// Moves and turns it to the pose, optionally hidden. False once the game
    /// removed it.
    pub fn place(&mut self, game: &Game<'_>, at: Vec3, rows: [Vec3; 3], hide: bool) -> bool {
        if !self.alive() {
            return false;
        }
        // SAFETY: our live object (slot checked above).
        unsafe {
            set_rows(self.obj, rows);
            set_position(self.obj, at - rows[2] * DROP);
            // The alpha set before the drawable arrives may not reach it: set it again then.
            if !self.drawn && rd::<usize>(self.obj + g::ENTITY_DRAWABLE) != 0 {
                zrox::log!("larp-fpv: drone model drawable ready, hidden={hide}");
                self.drawn = true;
                self.hidden = None;
            }
        }
        self.set_hidden(game, hide);
        true
    }

    /// Hides it (alpha 0) or shows it again; no-op once the game removed it.
    pub fn set_hidden(&mut self, game: &Game<'_>, hide: bool) {
        if self.hidden == Some(hide) || !self.alive() {
            return;
        }
        // SAFETY: our live object (slot checked above).
        let h = ScriptHandle(unsafe { engine::script_handle(self.obj) });
        if let Ok(e) = game.entity_from_handle(h) {
            if (if hide { e.set_alpha(0) } else { e.reset_alpha() }).is_ok() {
                if self.drawn && self.hidden.is_none() {
                    zrox::log!("larp-fpv: drone model alpha applied, hidden={hide}");
                }
                self.hidden = Some(hide);
            }
        }
    }

    pub fn remove(self) {
        if self.alive() {
            // SAFETY: still our live object.
            unsafe { engine::delete_object(self.obj) };
        }
    }
}

/// The entity's own SetPosition virtual (vtable +0x178); Z-ROX's wrapper only calls slots it knows,
/// so a CObject override is called directly (same virtual, same signature).
unsafe fn set_position(obj: usize, at: Vec3) {
    if !engine::set_entity_position(obj, at, false) {
        #[repr(C, align(16))]
        struct F4([f32; 4]);
        let f: extern "C" fn(usize, *const F4, u8, u8, u8) = core::mem::transmute(rd::<usize>(rd::<usize>(obj) + g::VT_SET_POSITION as usize));
        f(obj, &F4([at.x, at.y, at.z, 0.0]), 1, 1, 0);
    }
}

/// SAFETY: obj must be a live object owned by this mod.
unsafe fn set_rows(obj: usize, rows: [Vec3; 3]) {
    for (off, r) in [g::entity::RIGHT, g::entity::FORWARD, g::entity::UP].into_iter().zip(rows) {
        wr::<f32>(obj + off, r.x);
        wr::<f32>(obj + off + 4, r.y);
        wr::<f32>(obj + off + 8, r.z);
    }
}
