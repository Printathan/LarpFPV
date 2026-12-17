// The outside camera and FPV reflections share one assembly. The
// complete private drone remains available while individual pieces stream.
use core::sync::atomic::AtomicUsize;
// 0..5 live parts, 5..10 recorded parts, 10 the complete recorded model.
static PARTS: [AtomicUsize; 11] = [const { AtomicUsize::new(0) }; 11];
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
        let hash = crate::spin_files::FILES[kind.meshes()?.start + [0, 1, 2, 2, 1][idx]].1;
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
        let idx = if recorded { idx + 5 } else { idx };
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

#[derive(Default)]
struct Spin {
    parts: [Option<Part>; 5],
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
    offsets: [Vec3; 4],
    drift: u8,
    last_broken: u32,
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
    // Chupito publishes the single centreline motor in slot zero.
    if p.chupito() { return p.hubs[3].is_finite().then_some([0; 4]); }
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
fn hub(kind: Airframe, rows: [Vec3; 3], k: usize) -> Vec3 {
    if kind == Airframe::Chupito {
        // Match HUB in tools/chupito/chupito.py in metres about the CG.
        return rows[2] * 0.014 - rows[1] * 0.225;
    }
    let (h, z) = kind.hub();
    rows[0] * if k % 2 == 0 { -h } else { h }
        + rows[1] * if k < 2 { h } else { -h }
        + rows[2] * z
}

fn rotor_basis(kind: Airframe, rows: [Vec3; 3], s: f32, c: f32) -> [Vec3; 3] {
    // The pusher's disc spans right and up. Its shaft faces aft.
    let [u, v, axis] = if kind == Airframe::Chupito {
        [rows[0], rows[2], rows[1] * -1.0]
    } else {
        rows
    };
    [u * c + v * s, v * c - u * s, axis]
}
impl Spin {
    // Keep the five streamed objects together across the F2 camera handoff.
    // The complete quad is the only visible object while parked.
    fn park(&mut self, game: &Game<'_>) -> bool {
        for slot in &mut self.parts {
            let Some(part) = slot.as_mut().filter(|p| p.drawable && p.valid()) else { return false };
            if !part.visible(game, false) { return false; }
        }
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
        let count = if kind == Airframe::Chupito { 2 } else { 5 };
        if self.parked {
            // A temporary gap in geometry or camera ownership can span several ticks.
            if !draw || paused { return false; }
            self.parked = false;
            if !self.parts.iter().all(|p| p.as_ref().is_some_and(Part::valid)) {
                zrox::log!("native spin: {kind:?} parked parts streamed out, using complete quad");
                self.clear(now);
                return false;
            }
            self.deadline = now + 6000;
            zrox::log!("native spin: {kind:?} reusing frame and rotors after F2");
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
                    if i == 0 {
                        origin
                    } else {
                        origin + hub(kind, rows, i - 1)
                    },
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
            for i in 0..count {
                let Some(part) = self.parts[i].as_ref().filter(|o| o.valid()) else {
                    zrox::log!("native spin: lost part {i}, using complete model");
                    self.clear(now);
                    return false;
                };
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
            let mut at = origin;
            let mut basis = rows;
            if i > 0 {
                let k = i - 1;
                let rpm = p.hubs[4 * map[k] + 3];
                let a = &mut self.angle[k];
                *a = libm::fmodf(*a + phase_step(rpm, dt * self.replay_rate.unwrap_or(1.0)), core::f32::consts::TAU);
                let (s, c) = libm::sincosf(*a + if k >= 2 { core::f32::consts::PI } else { 0.0 });
                basis = rotor_basis(kind, rows, s, c);
                self.offsets[k] = hub(kind, rows, k);
                at = origin + self.offsets[k];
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
        for i in 0..count {
            let show = draw && ready && (i == 0 || damaged & (1 << map[i - 1]) == 0);
            let Some(part) = self.parts[i].as_mut() else {
                return false;
            };
            if !part.visible(game, show) {
                self.clear(now);
                return false;
            }
        }
        if draw && ready && (!self.shown || report) && kind == Airframe::Chupito {
            zrox::log!("native spin: Chupito visible, pusher rpm {:.0}", p.hubs[3]);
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
