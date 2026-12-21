// The outside camera and FPV reflections share one assembly. The
// complete private drone remains available while individual pieces stream.
use core::sync::atomic::AtomicUsize;
// Disjoint probe exclusions for live and recorded assemblies and the
// complete model covering the recorded aircraft while its parts stream.
const RECORDED_MODEL: usize = 2 * MAX_PARTS;
// Each of live and replay can also own an unlit frame and complete fallback.
const TEAM_SLOTS: usize = RECORDED_MODEL + 1 + 4;
const SLOTS: usize = TEAM_SLOTS + 2 * gait::COUNT;
static PARTS: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
pub fn spin_part(a: usize) -> bool {
    a != 0 && PARTS.iter().any(|p| p.load(Ordering::Relaxed) == a)
}

struct Part {
    obj: usize,
    slot: u32,
    hash: u64,
    idx: usize,
    visible: Option<bool>,
    drawable: bool,
}
impl Part {
    fn valid(&self) -> bool {
        Pool::Objects.slot_of(self.obj) == Some(self.slot)
            && unsafe { engine::model_of(self.obj) == self.hash }
    }
    fn create(kind: Airframe, idx: usize, recorded: bool, at: Vec3) -> Option<Self> {
        let mesh = if kind.wing() { idx }
            else if kind == Airframe::EraNano && idx == 0 { 4 } // same two rotor meshes
            else { [0, 1, 2, 2, 1][idx] };
        let hash = crate::spin_files::FILES[kind.meshes()?.start + mesh].1;
        Self::spawn(hash, if recorded { idx + MAX_PARTS } else { idx }, at)
    }
    fn spawn(hash: u64, idx: usize, at: Vec3) -> Option<Self> {
        let obj = engine::create_object(hash, at, 0.0);
        if obj == 0 {
            crate::native_quad::report_refusal("rotor assembly", hash, true, obj);
            return None;
        }
        let slot = Pool::Objects.slot_of(obj)?;
        if unsafe { engine::model_of(obj) } != hash {
            unsafe { engine::delete_object(obj) };
            return None;
        }
        PARTS[idx].store(obj, Ordering::Relaxed);
        Some(Self {
            obj,
            slot,
            hash,
            idx,
            visible: None,
            drawable: false,
        })
    }
    fn visible(&mut self, game: &Game<'_>, yes: bool) -> bool {
        if self.visible == Some(yes) {
            return true;
        }
        let h = ScriptHandle(unsafe { engine::script_handle(self.obj) });
        let Ok(e) = game.entity_from_handle(h) else {
            return false;
        };
        if (if yes { e.reset_alpha() } else { e.set_alpha(0) }).is_err() {
            return false;
        }
        self.visible = Some(yes);
        true
    }
}
impl Drop for Part {
    fn drop(&mut self) {
        PARTS[self.idx].store(0, Ordering::Relaxed);
        if self.valid() {
            unsafe { engine::delete_object(self.obj) }
        }
    }
}

// The lit wing stays intact. On first use stream its ordinary shell, then
// switch visibility on the two bodies. The pusher and linkages never restart.
// A missing alternative must leave the working lit wing visible.
#[derive(Default)]
struct UnlitBody {
    part: Option<Part>,
    retry: u64,
}
impl UnlitBody {
    fn hide(&mut self, game: &Game<'_>) {
        if let Some(p) = self.part.as_mut() {
            if !p.valid() || !p.drawable || !p.visible(game, false) {
                self.part = None;
            }
        }
    }

    fn place(
        &mut self, game: &Game<'_>, kind: Airframe, complete: bool, recorded: bool,
        at: Vec3, rows: [Vec3; 3], requested: bool,
    ) -> bool {
        use crate::spin_files::{FILES, UNLIT_INDEX};
        if !requested && self.part.is_none() { return false; }
        let index = match kind {
            Airframe::Chupito => UNLIT_INDEX,
            Airframe::MojitoGT => UNLIT_INDEX + 2,
            Airframe::Sleigh => crate::spin_files::SANTA_INDEX + 13,
            _ => return false,
        } + (complete && kind != Airframe::Sleigh) as usize;
        let now = game.now_ms();
        if self.part.is_none() {
            if now < self.retry { return false; }
            self.retry = now + 2500;
            let hash = FILES[index].1;
            if !crate::native_quad::model_ready(hash) { return false; }
            let slot = RECORDED_MODEL + 1 + 2 * recorded as usize + complete as usize;
            self.part = Part::spawn(hash, slot, at);
        }
        let Some(p) = self.part.as_mut().filter(|p| p.valid()) else {
            self.part = None;
            return false;
        };
        // Keep the hidden body at the same pose for instant switching.
        // The lit body covers the first use until the drawable arrives.
        let ready = unsafe {
            place_prop(p.obj, at, rows);
            let err = engine::position(p.obj).distance(at);
            if !err.is_finite() || err > 0.008 {
                self.part = None;
                return false;
            }
            rd::<usize>(p.obj + g::ENTITY_DRAWABLE) != 0
        };
        if p.drawable != ready { p.visible = None; }
        p.drawable = ready;
        if !p.visible(game, requested && ready) {
            self.part = None;
            return false;
        }
        requested && ready
    }
}

#[derive(Default)]
struct Spin {
    unlit: UnlitBody,
    parts: [Option<Part>; MAX_PARTS],
    // None for the live aircraft. Recorded poses use their own probe exclusions.
    replay_rate: Option<f32>,
    parked: bool,
    angle: [f32; 4],
    last: u64,
    retry: u64,
    next_report: u64,
    shown: bool,
    deadline: u64,
    sample_cache: Option<(crate::bridge::Props, u64)>,
    offsets: [Vec3; MAX_PARTS - 1],
    drift: u8,
    last_broken: u32,
    gt_peak_mm: [f32; 4],
}
fn phase_step(rpm: f32, dt: f32) -> f32 {
    // Three identical blades repeat every 120 degrees. Stay below half
    // that interval on slow frames and preserve signed rotation.
    if !rpm.is_finite() || dt <= 0.0 {
        return 0.0;
    }
    let r = rpm.abs();
    let shown = if r <= 120.0 {
        r
    } else {
        120.0 + 165.0 * (r - 120.0) / (r + 3380.0)
    };
    (shown * dt * (core::f32::consts::TAU / 60.0)).min(0.94) * rpm.signum()
}
fn motors(p: &crate::bridge::Props) -> Option<[usize; 4]> {
    // The single centreline pusher occupies slot zero.
    if p.wing() { return p.hubs[3].is_finite().then_some([0; 4]); }
    let mut map = [4; 4];
    for i in 0..4 {
        let [x, y, _] = p.motor_offset(i);
        if !x.is_finite() || !y.is_finite() || x.abs() < 0.001 || y.abs() < 0.001 {
            return None;
        }
        let k = (x > 0.0) as usize + 2 * (y < 0.0) as usize;
        if map[k] != 4 {
            return None;
        }
        map[k] = i;
    }
    Some(map)
}
// Both wings start with a frame and a pusher. Each pair of surfaces adds
// two panels, two servo arms and two rods. The GT has two pairs.
const MAX_PARTS: usize = 14;
fn part_count(kind: Airframe) -> usize {
    match kind {
        Airframe::MojitoGT => MAX_PARTS,
        Airframe::Chupito => 8,
        _ => 5,
    }
}

fn hub(kind: Airframe, rows: [Vec3; 3], k: usize) -> Vec3 {
    if kind == Airframe::MojitoGT {
        return rows[2] * 0.016 - rows[1] * 0.486;
    }
    if kind == Airframe::Chupito {
        // Match HUB in tools/chupito/chupito.py in metres about the CG.
        return rows[2] * 0.014 - rows[1] * 0.225;
    }
    let (h, z) = kind.hub();
    let fore = if kind.era() { 0.0675 } else { h };
    rows[0] * if k % 2 == 0 { -h } else { h }
        + rows[1] * if k < 2 { fore } else { -fore }
        + rows[2] * z
}

// Rotate about the swept hinge rather than the aircraft's lateral axis.
// Both axes point right. A positive servo value lifts the trailing edge,
// hence the negative rotation. The simulator has already applied servo lag.
fn elevon_basis(rows: [Vec3; 3], right: bool, travel: f32) -> [Vec3; 3] {
    if !travel.is_finite() || travel == 0.0 {
        return rows;
    }
    let side = if right { 1.0 } else { -1.0 };
    let axis = rows[0] * 0.93968326
        + (rows[1] * 0.34104863 + rows[2] * 0.02610004) * side;
    around_hinge(rows, axis, travel, core::f32::consts::FRAC_PI_6)
}

fn around_hinge(rows: [Vec3; 3], axis: Vec3, travel: f32, limit: f32) -> [Vec3; 3] {
    if !travel.is_finite() || travel == 0.0 { return rows; }
    let (s, c) = libm::sincosf(-travel.clamp(-1.0, 1.0) * limit);
    rows.map(|v| {
        let cross = Vec3::new(
            axis.y * v.z - axis.z * v.y,
            axis.z * v.x - axis.x * v.z,
            axis.x * v.y - axis.y * v.x,
        );
        v * c + cross * s + axis * (axis.dot(v) * (1.0 - c))
    })
}

#[derive(Clone, Copy)]
struct PartPose {
    offset: Vec3,
    basis: [Vec3; 3],
}

// The GT chase camera is 1.625x farther back, and small Acro corrections
// often move a trailing edge less than 1 mm. Give the visible linkage more
// travel near centre, easing smoothly to the original stops at +/-1.
// Always use the actual lagged servo, including in Manual and replay.
fn mojito_travel(servo: f32) -> f32 {
    if !servo.is_finite() { return 0.0; }
    let x = servo.clamp(-1.0, 1.0);
    let gain = 4.0;
    gain * x / libm::sqrtf(1.0 + (gain * gain - 1.0) * x * x)
}

fn part_poses(kind: Airframe, rows: [Vec3; 3], p: &crate::bridge::Props) -> [PartPose; MAX_PARTS] {
    let mut poses = [PartPose { offset: Vec3::ZERO, basis: rows }; MAX_PARTS];
    if !kind.wing() {
        for k in 0..4 {
            poses[k + 1].offset = hub(kind, rows, k);
        }
        return poses;
    }
    poses[1].offset = hub(kind, rows, 0);
    if kind == Airframe::MojitoGT {
        // Match tools/mojito/mojito.py. Each arm is parallel to its horn.
        // The larger inboard flaperon needs less throw for the same lift
        // at the trailing edge. Each actuator moves around its own pivot.
        for (i, side) in [(0, -1.0), (1, 1.0)] {
            let travel = mojito_travel(p.hubs[4 + i]);
            let axis = rows[0] * 0.9437222 + (rows[1] * 0.33030277 + rows[2] * 0.016987) * side;
            for (slot, x, y, z, link, limit) in [
                (2, 0.213, -0.2182, 0.007834, 0.106883116, 19.0_f32),
                (8, 0.419, -0.1461, 0.011542, 0.08184742, 23.0_f32),
            ] {
                let basis = around_hinge(rows, axis, travel, limit.to_radians());
                let horn = rows[0] * (side * x) + rows[1] * y + rows[2] * z;
                let servo = horn + rows[1] * link + rows[2] * 0.005;
                poses[slot + i] = PartPose { offset: horn, basis };
                poses[slot + 2 + i] = PartPose { offset: servo, basis };
                poses[slot + 4 + i].offset = horn + basis[1] * 0.0017 + basis[2] * 0.019;
            }
        }
        return poses;
    }
    // Dimensions in metres match the mesh pivots in tools/chupito/chupito.py.
    // Each servo arm and horn are parallel cranks. They rotate about
    // distinct pivots by the same angle. The rigid rod translates between
    // the two pins, keeping its length and orientation in the wing frame.
    for (i, side) in [(0, -1.0), (1, 1.0)] {
        let basis = elevon_basis(rows, i == 1, p.hubs[4 + i]);
        let hinge = rows[0] * (side * 0.185) - rows[1] * 0.08997778 + rows[2] * 0.007463457;
        let horn = rows[0] * (side * 0.141) - rows[1] * 0.10594714 + rows[2] * 0.0062413414;
        let servo = horn + rows[1] * 0.077 - rows[2] * 0.001;
        let pin = horn + basis[1] * 0.0017 + basis[2] * 0.019;
        poses[2 + i] = PartPose { offset: hinge, basis };
        poses[4 + i] = PartPose { offset: servo, basis };
        poses[6 + i].offset = pin;
    }
    poses
}

fn rotor_basis(kind: Airframe, rows: [Vec3; 3], s: f32, c: f32) -> [Vec3; 3] {
    // The pusher's disc spans right and up. Its shaft faces aft.
    let [u, v, axis] = if kind.wing() {
        [rows[0], rows[2], rows[1] * -1.0]
    } else {
        rows
    };
    [u * c + v * s, v * c - u * s, axis]
}
impl Spin {
    // Keep only this aircraft's streamed parts across an F2 or replay handoff.
    // The complete model is the only visible object while parked.
    fn park(&mut self, game: &Game<'_>, kind: Airframe) -> bool {
        for slot in &mut self.parts[..part_count(kind)] {
            let Some(part) = slot.as_mut().filter(|p| p.drawable && p.valid()) else { return false };
            if !part.visible(game, false) { return false; }
        }
        self.unlit.hide(game);
        self.parked = true;
        self.shown = false;
        self.drift = 0;
        self.sample_cache = None;
        self.last = 0;
        self.next_report = 0;
        true
    }

    // A racing bridge read can fail for one tick. Keep rotating the same
    // objects, using the live aircraft pose even during that short gap.
    fn sample(
        &mut self,
        kind: Airframe,
        live: Option<crate::bridge::Props>,
        now: u64,
    ) -> Option<crate::bridge::Props> {
        match live {
            Some(p) if Airframe::candidate(&p) != kind => self.sample_cache = None,
            Some(p) if motors(&p).is_some() => self.sample_cache = Some((p, now)),
            _ => {}
        }
        self.sample_cache
            .filter(|(_, t)| now.saturating_sub(*t) <= 200)
            .map(|(p, _)| p)
    }
    fn clear(&mut self, now: u64) {
        self.unlit = UnlitBody::default();
        self.parts = Default::default();
        self.parked = false;
        self.shown = false;
        self.drift = 0;
        self.retry = now + 2500;
    }
    fn update(
        &mut self,
        game: &Game<'_>,
        kind: Airframe,
        origin: Vec3,
        rows: [Vec3; 3],
        p: &crate::bridge::Props,
        paused: bool,
        draw: bool,
    ) -> bool {
        let now = game.now_ms();
        let count = part_count(kind);
        if self.parked {
            // A temporary gap in geometry or camera ownership can span several ticks.
            if !draw || paused { return false; }
            self.parked = false;
            if !self.parts[..count].iter().all(|p| p.as_ref().is_some_and(Part::valid)) {
                zrox::log!("native spin: {kind:?} parked parts streamed out, using complete quad");
                self.clear(now);
                return false;
            }
            self.deadline = now + 6000;
            zrox::log!("native spin: {kind:?} reusing frame and rotors after {}", crate::FLY_LABEL);
        }
        let report = now >= self.next_report;
        if report {
            self.next_report = now + 5000;
        }
        let dt = if paused || self.last == 0 {
            0.0
        } else {
            now.saturating_sub(self.last).min(100) as f32 * 0.001
        };
        self.last = now;
        let Some(map) = motors(p) else {
            if report {
                zrox::log!("native spin: hub mapping unavailable");
            }
            self.clear(now);
            return false;
        };
        let poses = part_poses(kind, rows, p);
        let rotors = if kind.wing() { 1 } else { 4 };
        if self.parts[0].is_none() {
            if !draw || paused || now < self.retry {
                return false;
            }
            self.retry = now + 250;
            if !crate::native_quad::spin_ready(kind, report) {
                return false;
            }
            for i in 0..count {
                self.parts[i] = Part::create(
                    kind,
                    i,
                    self.replay_rate.is_some(),
                    origin + poses[i].offset,
                );
                if self.parts[i].is_none() {
                    zrox::log!("native spin: creation failed part {i}");
                    self.clear(now);
                    return false;
                }
            }
            self.deadline = now + 6000;
        }
        // Compare relative offsets before overwriting the last tick's poses.
        // A fast pass moves the assembly together and must not count as drift.
        let mut actual = Vec3::ZERO;
        let mut drift = 0.0f32;
        if self.shown {
            let mut body_up = Vec3::ZERO;
            for i in 0..count {
                let Some(part) = self.parts[i].as_ref().filter(|o| o.valid()) else {
                    zrox::log!("native spin: lost part {i}, using complete model");
                    self.clear(now);
                    return false;
                };
                // Measure the previous native pose before replacing it. Use
                // body-relative lift at the horns so banking doesn't count.
                if kind == Airframe::MojitoGT {
                    if i == 0 {
                        body_up = unsafe { engine::basis(part.obj) }[2];
                    } else if matches!(i, 2 | 3 | 8 | 9) {
                        let (index, chord_mm) = if i < 4 { (i - 2, 60.73) } else { (i - 6, 52.49) };
                        let forward = unsafe { engine::basis(part.obj) }[1];
                        let lift = forward.dot(body_up).abs() * chord_mm;
                        self.gt_peak_mm[index] = self.gt_peak_mm[index].max(lift);
                    }
                }
                let pos = unsafe { engine::position(part.obj) };
                if i == 0 {
                    actual = pos;
                } else {
                    drift = drift.max((pos - actual).distance(self.offsets[i - 1]));
                }
            }
        }
        self.drift = if drift > 0.012 { self.drift + 1 } else { 0 };
        if self.drift >= 2 {
            zrox::log!(
                "native spin: relative drift {:.1} mm, rebuilding assembly",
                drift * 1000.0
            );
            self.clear(now);
            return false;
        }
        let damaged = p.broken & 0xf;
        if self.last_broken != damaged {
            self.last_broken = damaged;
            zrox::log!("native spin: broken prop mask {damaged:#x}");
        }
        let mut ready = true;
        for i in 0..count {
            let Some(part) = self.parts[i].as_mut().filter(|o| o.valid()) else {
                self.clear(now);
                return false;
            };
            let at = origin + poses[i].offset;
            let mut basis = poses[i].basis;
            if i > 0 {
                self.offsets[i - 1] = poses[i].offset;
            }
            if i > 0 && i <= rotors {
                let k = i - 1;
                let rpm = p.hubs[4 * map[k] + 3];
                let a = &mut self.angle[k];
                *a = libm::fmodf(*a + phase_step(rpm, dt * self.replay_rate.unwrap_or(1.0)), core::f32::consts::TAU);
                let (s, c) = libm::sincosf(*a + if k >= 2 { core::f32::consts::PI } else { 0.0 });
                basis = rotor_basis(kind, rows, s, c);
            }
            unsafe {
                set_rows(part.obj, basis);
                set_position(part.obj, at);
                let pos = engine::position(part.obj);
                if i == 0 {
                    actual = pos;
                }
                let err = if i == 0 {
                    pos.distance(origin)
                } else {
                    (pos - actual).distance(self.offsets[i - 1])
                };
                if !err.is_finite() || err > 0.008 {
                    zrox::log!(
                        "native spin: part {i} placement error {:.1} mm, using complete model",
                        err * 1000.0
                    );
                    self.clear(now);
                    return false;
                }
                let drawable = rd::<usize>(part.obj + g::ENTITY_DRAWABLE) != 0;
                // An alpha applied before streaming completed may not reach the new drawable.
                if drawable && !part.drawable { part.visible = None; }
                part.drawable = drawable;
                ready &= drawable;
            }
        }
        if !ready && now >= self.deadline {
            zrox::log!("native spin: drawable timeout");
            self.clear(now);
            return false;
        }
        let unlit = self.unlit.place(
            game, kind, false, self.replay_rate.is_some(), origin, rows, draw && ready && p.leds_off(),
        );
        for i in 0..count {
            // Only rotor indices participate in the propeller damage mask.
            let show = draw && ready && if i == 0 {
                !unlit
            } else {
                i > rotors || damaged & (1 << map[i - 1]) == 0
            };
            let Some(part) = self.parts[i].as_mut() else {
                return false;
            };
            if !part.visible(game, show) {
                self.clear(now);
                return false;
            }
        }
        if draw && ready && (!self.shown || report) && kind.wing() {
            zrox::log!("native spin: {kind:?} visible, pusher rpm {:.0}, servo L/R {:.2}/{:.2}, LEDs off={unlit}",
                       p.hubs[3], p.hubs[4], p.hubs[5]);
            if kind == Airframe::MojitoGT {
                if self.shown {
                    zrox::log!("native spin: GT measured peak mm [inner L/R, outer L/R] {:.1?}", self.gt_peak_mm);
                }
                self.gt_peak_mm = [0.0; 4];
            }
        } else if draw && ready && (!self.shown || report) {
            zrox::log!(
                "native spin: visible, FL/FR/RL/RR rpm {:.0} {:.0} {:.0} {:.0}",
                p.hubs[4 * map[0] + 3],
                p.hubs[4 * map[1] + 3],
                p.hubs[4 * map[2] + 3],
                p.hubs[4 * map[3] + 3]
            );
        }
        self.shown = draw && ready;
        self.shown
    }
}
