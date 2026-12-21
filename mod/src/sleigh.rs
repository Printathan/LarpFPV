//! Native sleigh parts share the coach's game-tick transform. The two
//! instances (live and recorded) have separate self-hit exclusions.
use super::{engine, g, gait, rd, Airframe, Game, Part, Vec3, TEAM_SLOTS};
use crate::spin_files::{FILES, SANTA_INDEX};
use alloc::vec::Vec;

#[derive(Default)]
pub(super) struct Team {
    parts: Vec<Part>,
    retry: u64,
    deadline: u64,
    pub phase: f32,
    pub stride: f32,
    pub bend: Vec3,
    shown: bool,
    next_suit_check: u64,
    next_report: u64,
    suit_resets: u32,
    last_eye: Option<Vec3>,
}

impl Team {
    pub fn hide(&mut self, game: &Game<'_>) {
        self.shown = false;
        self.last_eye = None;
        if !self
            .parts
            .iter_mut()
            .all(|p| p.valid() && p.visible(game, false))
        {
            self.parts.clear();
        }
    }

    pub fn place(
        &mut self,
        game: &Game<'_>,
        at: Vec3,
        rows: [Vec3; 3],
        recorded: bool,
        eyes: bool,
    ) {
        let now = game.now_ms();
        if now < self.retry {
            return;
        }
        let poses = gait::poses(gait::Pose { at, rows }, self.phase, self.stride, self.bend);
        if !self.update(game, &poses, recorded, eyes, now) {
            zrox::log!("sleigh: lost a native part, retrying the team");
            self.shown = false;
            self.parts.clear();
            self.retry = now + 2500;
        }
    }

    fn update(
        &mut self,
        game: &Game<'_>,
        poses: &[gait::Pose; gait::COUNT],
        recorded: bool,
        eyes: bool,
        now: u64,
    ) -> bool {
        if self.parts.is_empty() {
            if !crate::native_quad::spin_ready(Airframe::Sleigh, false) {
                self.retry = now + 300;
                return true;
            }
            self.deadline = now + 10000;
        }
        // Limit object creation per tick when switching from a tiny quad.
        let start = TEAM_SLOTS + if recorded { gait::COUNT } else { 0 };
        for (i, pose) in poses.iter().enumerate().skip(self.parts.len()).take(8) {
            let mesh = gait::mesh_for(i);
            let hash = FILES[SANTA_INDEX + mesh].1;
            let Some(part) = Part::spawn(hash, start + i, pose.at) else {
                return false;
            };
            self.parts.push(part);
        }
        let mut ready = self.parts.len() == gait::COUNT;
        for (part, pose) in self.parts.iter_mut().zip(poses) {
            if !part.valid() || !pose.at.is_finite() {
                return false;
            }
            // SAFETY: each object is still in its original slot with the
            // expected hash. Only the game thread places native props.
            let drawn = unsafe {
                super::place_prop(part.obj, pose.at, pose.rows);
                let err = engine::position(part.obj).distance(pose.at);
                if !err.is_finite() || err > 0.012 {
                    return false;
                }
                rd::<usize>(part.obj + g::ENTITY_DRAWABLE) != 0
            };
            if drawn != part.drawable {
                part.visible = None;
            }
            part.drawable = drawn;
            ready &= drawn;
        }
        if !ready && now >= self.deadline {
            return false;
        }
        if ready && eyes {
            let suit = &mut self.parts[0];
            let eye =
                poses[0].at + poses[0].rows[2] * (Airframe::Sleigh.drop_m() + gait::EYE_ABOVE_CG);
            // The engine can fade a prop near the lens after the first
            // reset. Check only the visible suit, never the hidden head.
            if let Some(previous) = self
                .last_eye
                .filter(|_| self.shown && now >= self.next_suit_check)
            {
                self.next_suit_check = now + 100;
                // SAFETY: the update loop just verified the slot and hash.
                let handle = super::ScriptHandle(unsafe { engine::script_handle(suit.obj) });
                let alpha = game
                    .entity_from_handle(handle)
                    .ok()
                    .and_then(|e| e.alpha().ok());
                if alpha.is_some_and(|a| a < 255) {
                    suit.visible = None;
                    self.suit_resets += 1;
                }
                if now >= self.next_report {
                    self.next_report = now + 5000;
                    let lens = game.rendered_camera().position;
                    zrox::log!(
                        "sleigh: FPV suit alpha {alpha:?}, resets {}, eye step {:.2} m, rendered lens to current/previous eye {:.2}/{:.2} m, replay={recorded}",
                        self.suit_resets, previous.distance(eye), lens.distance(eye), lens.distance(previous)
                    );
                }
            }
            self.last_eye = Some(eye);
        } else {
            self.last_eye = None;
        }
        for (i, part) in self.parts.iter_mut().enumerate() {
            // Only the head and beard surround the lens. The player's own
            // hands, traces and team are part of the world in every view.
            if !part.visible(game, ready && !(eyes && i == 1)) {
                return false;
            }
        }
        if ready && !self.shown {
            zrox::log!(
                "sleigh: harness ready, {} pairs, Santa eye view={eyes}, replay={recorded}",
                gait::ROWS
            );
        }
        self.shown = ready;
        true
    }
}
