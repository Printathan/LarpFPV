//! The game's own drone prop where the FPV drone flies (larpfpv.ini drone_model, on by default), so
//! the world has a drone in it. Created with a direct OBJECT_CREATE_AT although the model never
//! reports loaded (its drawable arrives about a second later), turned each tick
//! by writing the matrix rows and moved with the position setter. In FPV the lens normally sits inside the model.
//! Move supported native frames clear of the lens so glass can still see them.

use crate::airframe::Airframe;
use zrox::{Game, ScriptHandle, Vec3};
use core::sync::atomic::{AtomicBool, Ordering};

const DEFAULT_REFLECTIONS: bool = true;
static REFLECTIONS: AtomicBool = AtomicBool::new(DEFAULT_REFLECTIONS);
static INSPECT: AtomicBool = AtomicBool::new(false);
pub fn configure(module: &mut zrox::Mod) {
    let enabled = module.setting_bool("fpv_reflections").unwrap_or(DEFAULT_REFLECTIONS);
    REFLECTIONS.store(enabled, Ordering::Relaxed);
    let inspect = enabled && module.setting_bool("fpv_reflection_test").unwrap_or(false);
    INSPECT.store(inspect, Ordering::Relaxed);
    if enabled {
        zrox::log!("glass: native five-inch and whoop reflections requested, inspection={inspect}");
    }
}
pub fn inspection_enabled() -> bool {
    INSPECT.load(Ordering::Relaxed)
}
use zrox_rt::engine::{self, rd, wr, Pool};
use zrox_rt::layout::game as g;

/// prop_am_ld_bj_drone_dzy_01a: about 29 x 20 x 6 cm, its origin at the bottom of the body.
pub const HASH: u64 = 0x755e_adb3_8914_2843;

/// Only for our own render props, after checking the slot and model. Pilot
/// gear follows bones and the sleigh has a single simulated collision rig.
pub(crate) fn prepare_prop(game: &Game<'_>, handle: ScriptHandle) -> bool {
    use crate::gear::checked;
    const GRAVITY: (u64, usize) = (0x5ef7_c058_f312_48d7, 0x03c1_3b20);
    const COLLISION: (u64, usize) = (0xf6ba_c473_0990_7df6, 0x03c1_34d0);
    if handle.is_none() || !checked(game, GRAVITY) || !checked(game, COLLISION) {
        return false;
    }
    let mut args = zrox::commands::Args::new();
    args.handle(handle).bool(false);
    // SAFETY: verified 1.0.2.1 SET_ENTITY_HAS_GRAVITY(handle, bool).
    if unsafe { game.call_by_hash(GRAVITY.0, &args, 0) }.is_none() {
        return false;
    }
    args.bool(false).bool(false);
    // SAFETY: verified SET_ENTITY_COLLISION(handle, bool, bool, bool).
    unsafe { game.call_by_hash(COLLISION.0, &args, 0) }.is_some()
}

fn complete_hash(kind: Airframe) -> u64 {
    kind.meshes().map_or(HASH, |files| crate::spin_files::FILES[files.end - 1].1)
}

include!("spin.rs");

use crate::gait;
#[path = "sleigh.rs"]
mod sleigh;

/// Use the very same position and basis as the visible assembly. The host
/// continues to supply the FOV and relative camera axes even with props off.
pub fn sleigh_camera(camera: zrox::Camera, at: Vec3, rotation: [f32; 4], p: &crate::bridge::Props) {
    let cg = gait::Pose { at, rows: rows(rotation) };
    let Some((eye, fov)) = gait::eye_pose(cg, p.axes, p.tan) else { return };
    let r = zrox_rt::math::rotation_of(eye.rows);
    let _ = camera.set_position(eye.at);
    let _ = camera.set_rotation(r);
    let _ = camera.set_fov(fov);
}

pub struct Model {
    pub kind: Airframe,
    spin: Spin,
    team: sleigh::Team,
    // Parking suppresses radio input. Preserve the last live LED position.
    leds_off: bool,
    unlit: UnlitBody,
    obj: usize,
    slot: u32,
    /// The alpha state last set (None: set it at the next place).
    hidden: Option<bool>,
    guard: crate::reflection::Guard,
    drawn: bool,
    glass_mode: &'static str,
    glass_report: u64,
    drop_m: f32,
    samples: u8,
    last_gap: f32,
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
    pub fn spawn(at: Vec3, rows: [Vec3; 3], kind: Airframe) -> Option<Model> {
        // As with the radio prop, the object factory is authoritative. The model
        // store may not have a streaming ID for a prop even if creation works.
        let drop_m = kind.drop_m();
        let hash = complete_hash(kind);
        let origin = at - rows[2] * drop_m;
        if !origin.is_finite() || !rows.iter().all(|v| v.is_finite()) { return None; }
        // The single complete wing must work independently of the animated parts.
        if kind.wing() && !crate::native_quad::model_ready(hash) { return None; }
        let known = engine::lookup_model(hash).is_some();
        let obj = engine::create_object(hash, origin, 0.0);
        let Some(slot) = Pool::Objects.slot_of(obj).filter(|_| obj != 0) else {
            if !known && kind == Airframe::Stock {crate::native_quad::request_types();}
            crate::native_quad::report_refusal("drone", hash, known, obj);
            return None;
        };
        // SAFETY: the factory returned a live object in the object pool.
        let actual = unsafe { engine::model_of(obj) };
        if actual != hash {
            zrox::log!("larp-fpv: drone model mismatch {actual:#x}, lookup={known}");
            unsafe { engine::delete_object(obj) };
            return None;
        }
        zrox::log!("larp-fpv: drone model created, kind={kind:?}, lookup={known}, slot={slot}");
        // Apply the full attitude immediately, including on a resumed flight.
        unsafe { set_rows(obj, rows) };
        Some(Model { kind, spin: Spin::default(), team: sleigh::Team::default(), leds_off: false, unlit: UnlitBody::default(), obj, slot, drop_m, samples: 0, last_gap: 0.0, hidden: None, guard: Default::default(), drawn: false, glass_mode: "", glass_report: 0 })
    }

    // Reuse the straight-down contact. Do not follow changing terrain in flight.
    pub fn calibrate(&mut self, at: Vec3, up: Vec3, still: bool, planes: &[crate::bridge::Plane]) {
        if self.samples == 6 || self.kind == Airframe::Stock || self.kind.wing() { return; }
        let gap = planes.iter().find_map(|p| {
            let [x,y,z] = p.point;
            let h = at.z - z;
            (still && up.z > 0.995 && p.object == 0 && p.normal[2] > 0.995 &&
             (x-at.x).abs() < 0.003 && (y-at.y).abs() < 0.003 && (0.025..=0.095).contains(&h)).then_some(h)
        });
        let Some(h) = gap else { self.samples=0; return };
        if (h-self.last_gap).abs() > 0.001 { self.samples=0; }
        self.last_gap=h;
        self.samples+=1;
        if self.samples==6 {
            self.drop_m=h-0.002;
            zrox::log!("native quad: resting height {:.1} mm, visual drop {:.1} mm", h*1000.0, self.drop_m*1000.0);
        }
    }

    pub fn status(&self) -> &'static str {
        if !self.alive() { "removed" }
        else if !self.drawn { "waiting for drawable" }
        else { "drawable ready" }
    }

    pub fn alive(&self) -> bool {
        Pool::Objects.slot_of(self.obj) == Some(self.slot) && unsafe {engine::model_of(self.obj)} == complete_hash(self.kind)
    }

    /// The prop's address, to tell it apart in line probe hits.
    pub fn address(&self) -> usize {
        self.obj
    }

    /// Leave the real drone parked at the live pose while the pilot watches
    /// another flight. Keep its objects so Stop can resume without streaming.
    pub fn suspend(&mut self, game: &Game<'_>) {
        self.team.hide(game);
        if self.spin.parts[0].is_some() && !self.spin.park(game, self.kind) { self.stop_spin(); }
        self.unlit.hide(game);
        self.set_hidden(game, true);
    }

    /// Playback uses native render objects with a second, disjoint set of
    /// probe exclusions. The full static model covers streaming delays.
    pub fn place_recorded(
        &mut self, game: &Game<'_>, at: Vec3, rows: [Vec3; 3],
        track: &crate::bridge::Track, paused: bool, draw: bool,
    ) -> bool {
        if !self.alive() { return false; }
        PARTS[RECORDED_MODEL].store(self.obj, Ordering::Relaxed);
        self.spin.replay_rate = Some(track.rate);
        if self.kind == Airframe::Sleigh {
            let eyes = track.mode == crate::bridge::Track::GOGGLES;
            return self.place_sleigh(game, at, rows, track.props(), eyes, draw);
        }
        let shown = if let Some(props) = track.props().filter(|_| self.kind != Airframe::Stock) {
            let origin = at - rows[2] * self.drop_m;
            self.leds_off = props.leds_off();
            self.spin.update(game, self.kind, origin, rows, &props, paused, draw)
        } else {
            if self.spin.parts[0].is_some() { self.stop_spin(); }
            false
        };
        self.place(game, at, rows, !draw || shown)
    }

    fn stop_spin(&mut self) { self.spin=Spin::default(); }

    fn reflective_whoop(&self) -> bool {
        self.kind.preset_key().is_some() && REFLECTIONS.load(Ordering::Relaxed)
    }

    pub fn park(&mut self, game: &Game<'_>) {
        if self.kind == Airframe::Sleigh {
            self.team.stride = 0.;
            self.team.bend = Vec3::ZERO;
            return;
        }
        if self.reflective_whoop() && self.alive() && self.spin.park(game, self.kind) {
            zrox::log!("native spin: {:?} parked frame and rotors", self.kind);
        } else {
            self.stop_spin();
        }
        self.set_hidden(game, false);
    }

    /// Held F2 starts a fresh simulation. Keep only the render objects. The
    /// usual live geometry and preset check will replace a mismatched model.
    pub fn relaunch(&mut self, game: &Game<'_>, at: Vec3, rows: [Vec3; 3]) -> bool {
        if self.kind == Airframe::Sleigh {
            // Keep the live coach and its harness together across the camera
            // handoff. The provisional quad centre would bury the runners.
            // Wait for the new sleigh pose before moving any of the props.
            if self.spin.replay_rate.is_some() || !self.alive() { return false; }
            self.team.relaunch(game.now_ms());
            self.hidden = None;
            zrox::log!("sleigh: fresh flight retaining coach slot={} and harness", self.slot);
            return true;
        }
        // The single complete whoop can also be the only object the game
        // accepted. Reuse it even when none of the animated parts fit.
        if !self.reflective_whoop() { return false; }
        self.drop_m = self.kind.drop_m();
        self.samples = 0;
        self.last_gap = 0.0;
        self.glass_mode = "";
        self.place(game, at, rows, true)
    }

    pub fn place_flight(
        &mut self, game: &Game<'_>, at: Vec3, rows: [Vec3; 3], fpv: Option<zrox::Camera>,
        b: &crate::bridge::Bridge, outside: bool, paused: bool, geometry: Option<crate::bridge::Props>,
    ) -> bool {
        if !self.alive() { return false; }
        if self.kind == Airframe::Sleigh {
            // Use the same host sample as the eye camera, including its switches.
            return self.place_sleigh(game, at, rows, geometry, !outside, true);
        }
        // A wing spans both sides of the lens. Always hide the native objects
        // in the goggles and keep the real CG for outside and parked poses.
        let glass = self.kind != Airframe::Stock && !self.kind.wing()
            && REFLECTIONS.load(Ordering::Relaxed);
        let live = if self.kind.wing() || glass || (outside && self.kind != Airframe::Stock) { b.props() } else { None };
        if self.kind.wing() {
            if let Some(p) = live.filter(|p| Airframe::candidate(p) == self.kind) {
                self.leds_off = p.leds_off();
            }
        }
        if self.kind != Airframe::Stock && (outside || glass) {
            let now = game.now_ms();
            if let Some(p) = self.spin.sample(self.kind, live, now) {
                let setback = if outside {
                    self.guard = Default::default();
                    Some(0.0)
                } else {
                    fpv.and_then(|cam| cam.view().ok()).and_then(|view| {
                        let margin = if self.kind.open_five() {
                            self.guard.clearance(now, b.hazards(), rows, at, b.velocity(), &p)?
                        } else { 0.0 };
                        crate::reflection::setback(&p, rows, at, view.position, b.velocity(), self.drop_m, margin)
                    })
                };
                // Keep the parts together even when lens clearance requires temporarily
                // hiding them. A quick reversal must not delete and recreate the assembly.
                let draw = setback.is_some();
                let pos = at - rows[1] * setback.unwrap_or(0.0);
                let origin = pos - rows[2] * self.drop_m;
                let shown = self.spin.update(game, self.kind, origin, rows, &p, paused, draw);
                let alive = self.place(game, pos, rows, !draw || shown);
                if shown && self.hidden != Some(true) { self.stop_spin(); }
                if alive && glass && inspection_enabled() {
                    let mode = if outside { "outside" } else if !draw { "guarded" } else { "FPV" };
                    self.check_glass(game, now, mode, origin, setback);
                }
                return alive;
            }
        }
        if !self.spin.parked && self.spin.parts[0].is_some() { self.stop_spin(); }
        // During camera handoff a missing FPV camera does not mean the user
        // selected the outside view. Keep the fallback clear of the lens too.
        let alive = self.place(game, at, rows, !outside);
        if alive && glass && inspection_enabled() {
            self.check_glass(game, game.now_ms(), "no active geometry", at - rows[2] * self.drop_m, None);
        }
        alive
    }

    // Query the game after its alpha reset has had time to apply. A drawable with
    // alpha 255 proves visibility was requested, not that a pane reflects it.
    fn check_glass(
        &mut self, game: &Game<'_>, now: u64, mode: &'static str, origin: Vec3, setback: Option<f32>,
    ) {
        if self.glass_mode != mode {
            self.glass_mode = mode;
            self.glass_report = now + 100;
            zrox::log!("glass: {mode}, setback mm {:.0}, kind={:?}", setback.unwrap_or(0.0) * 1000.0, self.kind);
        }
        if now < self.glass_report { return; }
        self.glass_report = now + 3000;
        let alpha = |obj| {
            // SAFETY: the caller checked our model and we check each part's slot below.
            let handle = ScriptHandle(unsafe { engine::script_handle(obj) });
            game.entity_from_handle(handle).ok().and_then(|e| e.alpha().ok())
        };
        let mut parts = [None; MAX_PARTS];
        for (v, part) in parts.iter_mut().zip(self.spin.parts.iter()) {
            if let Some(part) = part.as_ref().filter(|part| part.valid()) {
                *v = alpha(part.obj);
            }
        }
        let error = unsafe { engine::position(self.obj) }.distance(origin);
        zrox::log!(
            "glass: {mode}, setback {:.0}mm, error {:.1}mm, complete alpha {:?}, frame + rotors {:?}, ready {}",
            setback.unwrap_or(0.0) * 1000.0, error * 1000.0, alpha(self.obj), parts, self.spin.shown
        );
    }

    // The game tick owns the eye camera and the whole visible assembly.
    // Both use the same CG pose, including during recorded playback.
    fn place_sleigh(
        &mut self, game: &Game<'_>, at: Vec3, rows: [Vec3; 3],
        props: Option<crate::bridge::Props>, eyes: bool, draw: bool,
    ) -> bool {
        if let Some(p) = props.filter(|p| p.sleigh()) {
            self.leds_off = p.leds_off();
            let [airborne, phase] = [p.hubs[6], p.hubs[7]];
            if airborne.is_finite() && phase.is_finite() {
                self.team.stride = airborne.clamp(0., 1.);
                self.team.bend = gait::bend(&p.hubs);
                self.team.phase = phase.clamp(0., 1.);
            }
        }
        if !self.alive() { return false; }
        let coach = gait::Pose { at: at - rows[2] * self.drop_m, rows };
        if !coach.at.is_finite() || !rows.iter().all(|v| v.is_finite()) { return true; }
        // This shell includes Santa, hands and reins. Only a separate
        // string of bulbs changes visibility with the LED switch.
        let recorded = self.spin.replay_rate.is_some();
        if self.team.place_coach(game, self.obj, coach, draw, recorded) {
            self.hidden = None;
        }
        self.drawn = self.team.coach_ready();
        self.set_hidden(game, !draw);
        if draw {
            self.team.place(game, coach, recorded, eyes, self.leds_off);
        } else {
            self.team.hide(game);
        }
        true
    }

    /// Moves and turns it to the pose, optionally hidden. False once the game
    /// removed it.
    pub fn place(&mut self, game: &Game<'_>, at: Vec3, rows: [Vec3; 3], hide: bool) -> bool {
        if self.kind == Airframe::Sleigh {
            return self.place_sleigh(game, at, rows, None, false, !hide);
        }
        self.place_body(game, at, rows, hide)
    }

    fn place_body(&mut self, game: &Game<'_>, at: Vec3, rows: [Vec3; 3], hide: bool) -> bool {
        if !self.alive() {
            return false;
        }
        // SAFETY: our live object (slot checked above).
        unsafe {
            set_rows(self.obj, rows);
            set_position(self.obj, at - rows[2] * self.drop_m);
            // The alpha set before the drawable arrives may not reach it: set it again then.
            if !self.drawn && rd::<usize>(self.obj + g::ENTITY_DRAWABLE) != 0 {
                zrox::log!("larp-fpv: drone model drawable ready, hidden={hide}");
                self.drawn = true;
                self.hidden = None;
            }
        }
        let unlit = self.unlit.place(
            game, self.kind, true, self.spin.replay_rate.is_some(),
            at - rows[2] * self.drop_m, rows, !hide && self.leds_off,
        );
        self.set_hidden(game, hide || unlit);
        if unlit && self.hidden != Some(true) { self.unlit.hide(game); }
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
        let _ = PARTS[RECORDED_MODEL].compare_exchange(self.obj, 0, Ordering::Relaxed, Ordering::Relaxed);
        if self.alive() {
            // SAFETY: still our live object.
            unsafe { engine::delete_object(self.obj) };
        }
    }
}

/// Apply a pose to a live mod-owned prop, as for the parts of a drone.
/// The caller must verify object ownership and finite coordinates.
pub(crate) unsafe fn place_prop(obj: usize, at: Vec3, basis: [Vec3; 3]) {
    set_rows(obj, basis);
    set_position(obj, at);
}

/// The entity's own SetPosition virtual (vtable +0x178); Z-ROX's wrapper only calls slots it knows,
/// so a CObject override is called directly (same virtual, same signature).
unsafe fn set_position(obj: usize, at: Vec3) {
    if !engine::set_entity_position(obj, at, false) {
        #[repr(C, align(16))]
        struct F4([f32; 4]);
        let f: extern "win64" fn(usize, *const F4, u8, u8, u8) = core::mem::transmute(rd::<usize>(rd::<usize>(obj) + g::VT_SET_POSITION as usize));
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
