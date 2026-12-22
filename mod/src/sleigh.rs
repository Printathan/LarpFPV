//! Render the sleigh as one simulated vehicle. The game still owns the
//! drawables, but a passer-by must not start physics on an individual limb.
use super::{engine, g, gait, rd, Airframe, Game, Part, ScriptHandle, Vec3, TEAM_SLOTS};
use crate::spin_files::{FILES, SANTA_INDEX};
use alloc::vec::Vec;

#[derive(Default)]
struct Mount {
    last: Option<gait::Pose>,
    drawable: usize,
    isolated: bool,
    next_prepare: u64,
    drift: u8,
}

fn alpha(game: &Game<'_>, obj: usize) -> Option<u8> {
    // SAFETY: the caller just checked our slot and model.
    let h = ScriptHandle(unsafe { engine::script_handle(obj) });
    let entity = game.entity_from_handle(h).ok()?;
    (entity.address() == obj)
        .then(|| entity.alpha().ok())
        .flatten()
}

impl Mount {
    // SAFETY: caller owns this live, slot-checked prop on the game thread.
    // Returns true on a new drawable so its visibility is applied afresh.
    unsafe fn align(&mut self, game: &Game<'_>, obj: usize, pose: gait::Pose, now: u64) -> bool {
        let drawable = rd::<usize>(obj + g::ENTITY_DRAWABLE);
        let changed = self.last.is_none() || drawable != self.drawable;
        self.drawable = drawable;
        let moved = self.last.is_some_and(|previous| {
            gait::disturbed(
                previous,
                gait::Pose {
                    at: engine::position(obj),
                    rows: engine::basis(obj),
                },
            )
        });
        self.drift = if moved {
            self.drift.saturating_add(1)
        } else {
            0
        };
        // Apply at creation and again when streaming attaches the drawable.
        // A hit can wake up an object between ticks. Remove its impulse
        // before placing it, without touching the actual flight velocity.
        if changed || self.drift == 1 || (!self.isolated || moved) && now >= self.next_prepare {
            let h = ScriptHandle(engine::script_handle(obj));
            self.isolated = game.entity_from_handle(h).is_ok_and(|entity| {
                if entity.address() != obj {
                    return false;
                }
                if moved && entity.velocity().is_ok_and(|v| v.dot(v) > 0.0001) {
                    let _ = entity.set_velocity(Vec3::ZERO);
                }
                super::prepare_prop(game, h)
            });
            self.next_prepare = now + 500;
        }
        super::place_prop(obj, pose.at, pose.rows);
        self.last = Some(pose);
        changed
    }
}

#[derive(Default)]
struct Attachment {
    part: Option<Part>,
    mount: Mount,
    deadline: u64,
    retry: u64,
}

impl Attachment {
    fn retire(&mut self, retry: u64) {
        // Drop clears just this part's probe exclusion and deletes the
        // original object only if the slot and model still match.
        self.part = None;
        self.mount = Mount::default();
        self.retry = retry;
    }
}

// A single reading at the log interval can miss a one-frame fade or a
// camera jump. Keep extremes only, without emitting a line per frame.
#[derive(Default)]
struct EyeWindow {
    step: f32,
    error: f32,
    near: f32,
    min_alpha: Option<u8>,
}

#[derive(Default)]
pub(super) struct Team {
    coach: Mount,
    parts: Vec<Attachment>,
    pub phase: f32,
    pub stride: f32,
    pub bend: Vec3,
    shown: bool,
    next_reset: u64,
    next_report: u64,
    next_rebuild: u64,
    last_eye: Option<Vec3>,
    window: EyeWindow,
    last_leds_off: Option<bool>,
    bumps: u32,
    last_bump: Option<usize>,
    restored: u32,
    coach_alpha: Option<u8>,
}

impl Team {
    pub fn relaunch(&mut self, now: u64) {
        // Keep the validated parts, their collision setup and previous
        // world poses. Only the animation and camera history start over.
        self.phase = 0.;
        self.stride = 0.;
        self.bend = Vec3::ZERO;
        self.last_eye = None;
        self.window = EyeWindow::default();
        self.coach_alpha = None;
        self.next_reset = now;
        self.next_report = now + 250;
        self.last_leds_off = None;
    }

    pub fn hide(&mut self, game: &Game<'_>) {
        self.shown = false;
        self.last_eye = None;
        self.last_leds_off = None;
        for slot in &mut self.parts {
            if let Some(p) = &mut slot.part {
                if !p.valid() || !p.visible(game, false) {
                    slot.retire(0);
                }
            }
        }
    }

    pub fn coach_ready(&self) -> bool {
        self.coach.drawable != 0
    }

    pub fn place_coach(
        &mut self,
        game: &Game<'_>,
        obj: usize,
        coach: gait::Pose,
        draw: bool,
        recorded: bool,
    ) -> bool {
        let now = game.now_ms();
        // SAFETY: Model::place_sleigh checked the primary prop.
        let changed = unsafe { self.coach.align(game, obj, coach, now) };
        if changed {
            self.coach_alpha = None;
            self.next_reset = now + 100;
            zrox::log!(
                "sleigh: coach and Santa drawable={} isolated={} draw={draw} replay={recorded}",
                self.coach_ready(),
                self.coach.isolated
            );
        }
        if self.coach.drift == 1 {
            self.bumps = self.bumps.saturating_add(1);
        }
        if draw && self.coach_ready() {
            self.coach_alpha = alpha(game, obj);
            if let Some(value) = self.coach_alpha {
                let min = self.window.min_alpha.get_or_insert(value);
                *min = (*min).min(value);
                if value != 255 && now >= self.next_reset {
                    self.next_reset = now + 250;
                    self.restored = self.restored.saturating_add(1);
                    return true;
                }
            }
        }
        changed
    }

    pub fn place(
        &mut self,
        game: &Game<'_>,
        coach: gait::Pose,
        recorded: bool,
        eyes: bool,
        leds_off: bool,
    ) {
        let now = game.now_ms();
        if self.parts.is_empty() {
            if !crate::native_quad::spin_ready(Airframe::Sleigh, false) {
                return;
            }
            self.parts.resize_with(gait::COUNT, Attachment::default);
        }
        let poses = gait::poses(coach, self.phase, self.stride, self.bend);
        let start = TEAM_SLOTS + if recorded { gait::COUNT } else { 0 };
        let mut budget = 8;
        let mut loaded = 0;
        let mut isolated = 0;
        let mut ready = true;
        let mut lamp_alpha = None;
        let report = now >= self.next_report;
        for (i, (slot, &pose)) in self.parts.iter_mut().zip(&poses).enumerate() {
            if !pose.at.is_finite() || pose.rows.iter().any(|v| !v.is_finite()) {
                ready = false;
                continue;
            }
            if slot.part.as_ref().is_some_and(|p| !p.valid()) {
                slot.retire(now);
                zrox::log!("sleigh: lost slot {i}, replacing just that part");
            }
            if slot.part.is_none() && now >= slot.retry && budget > 0 {
                budget -= 1;
                let hash = FILES[SANTA_INDEX + gait::mesh_for(i)].1;
                slot.part = Part::spawn(hash, start + i, pose.at);
                slot.deadline = now + 10000;
                slot.retry = now + 2500;
            }
            let Some(part) = &mut slot.part else {
                ready &= i == gait::LIGHTS;
                continue;
            };
            // SAFETY: just validated the slot and model or freshly spawned it.
            let changed = unsafe { slot.mount.align(game, part.obj, pose, now) };
            if changed {
                part.visible = None;
                slot.deadline = now + 10000;
            }
            part.drawable = slot.mount.drawable != 0;
            if slot.mount.drift == 1 {
                self.bumps = self.bumps.saturating_add(1);
                self.last_bump = Some(i);
            }
            // Only replace persistent outliers. Never clear a healthy team
            // over a bad limb or a delayed lamp. Limit pool churn on repeated hits.
            let stuck = slot.mount.drift >= 3 && now >= self.next_rebuild;
            let error = unsafe { engine::position(part.obj) }.distance(pose.at);
            if stuck
                || !error.is_finite()
                || error > 0.012
                || (!part.drawable && now >= slot.deadline)
            {
                zrox::log!("sleigh: repairing slot {i}, drift ticks={} placement error={error:.3} drawable={}",
                    slot.mount.drift, part.drawable);
                self.next_rebuild = now + 1500;
                slot.retire(now + 100);
                ready &= i == gait::LIGHTS;
                continue;
            }
            isolated += slot.mount.isolated as usize;
            loaded += part.drawable as usize;
            ready &= part.drawable || i == gait::LIGHTS;
            if report && i == gait::LIGHTS && part.drawable {
                lamp_alpha = alpha(game, part.obj);
                if part.visible == Some(!leds_off)
                    && lamp_alpha != Some(if leds_off { 0 } else { 255 })
                {
                    part.visible = None;
                }
            }
        }
        // Keep the initial reveal together. A later single-part recovery
        // must leave the rest of a visible team alone.
        let show = self.shown || ready;
        for (i, slot) in self.parts.iter_mut().enumerate() {
            let Some(p) = &mut slot.part else { continue };
            let yes = show && p.drawable && gait::visible(i, eyes, leds_off);
            if !p.valid() || !p.visible(game, yes) {
                slot.retire(now + 500);
            }
        }
        if ready && !self.shown {
            zrox::log!(
                "sleigh: harness ready, {} pairs, isolated {isolated}/{loaded}, replay={recorded}",
                gait::ROWS
            );
            self.next_report = now + 250;
        }
        self.shown = show;
        if self.last_leds_off.replace(leds_off) != Some(leds_off) {
            zrox::log!(
                "sleigh: lamps on={} eyes={eyes} replay={recorded}",
                !leds_off
            );
        }
        let eye = coach.at + coach.rows[2] * (Airframe::Sleigh.drop_m() + gait::EYE_ABOVE_CG);
        if let Some(previous) = self.last_eye.filter(|_| eyes) {
            // The rendered camera is from the preceding draw. Comparing
            // against this tick would count forward travel as camera error.
            self.window.step = self.window.step.max(previous.distance(eye));
            let error = game.rendered_camera().position.distance(previous);
            self.window.error = self.window.error.max(error);
            self.window.near = self.window.near.max(game.rendered_clip().0);
        }
        if report {
            self.next_report = now + 5000;
            let w = core::mem::take(&mut self.window);
            zrox::log!(
                "sleigh: eyes={eyes} coach alpha={:?} min={:?} lamps on={} alpha={lamp_alpha:?} loaded={loaded} isolated={isolated} bumps={} last slot={:?} alpha repairs={} max step={:.3} lens error={:.3} near={:.3} replay={recorded}",
                self.coach_alpha, w.min_alpha, !leds_off, self.bumps, self.last_bump, self.restored,
                w.step, w.error, w.near
            );
        }
        self.last_eye = eyes.then_some(eye);
    }
}
