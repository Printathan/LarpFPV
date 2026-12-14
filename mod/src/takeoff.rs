//! Ground at launch, including an F4 return to a launch site that streamed out.
use crate::bridge::{Plane, MAX_PLANES};
use alloc::vec::Vec;

/// The home position passed to libfpv is this far above the measured launch floor.
pub const SPAWN_LIFT: f32 = 0.02;
const SETTLE_MS: u64 = 3000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Settle {
    Flying,
    /// F2 start or resume. A parked drone may still be airborne.
    Start { until: u64 },
    /// F4 returns to a known ground spawn. The timer is only for the recovery hint.
    Respawn { warn_at: u64 },
}

impl Settle {
    pub fn start(now: u64) -> Self {
        Self::Start { until: now + SETTLE_MS }
    }

    pub fn respawn(now: u64) -> Self {
        Self::Respawn { warn_at: now + SETTLE_MS }
    }

    pub fn show_help(self, now: u64) -> bool {
        matches!(self, Self::Respawn { warn_at } if now >= warn_at)
    }

    pub fn ready(self, now: u64, idle: bool, planes: &[Plane], floor: Option<&Plane>) -> bool {
        match self {
            Self::Flying => true,
            Self::Start { until } => (idle && !planes.is_empty()) || now >= until,
            Self::Respawn { .. } => idle && floor.is_some(),
        }
    }
}

/// Only a jump back to the launch point should wait for the launch floor.
pub fn returned_home(distance: f32, elapsed_ms: u64, at: [f32; 3], home: [f32; 3]) -> bool {
    const JUMP_SPEED: f32 = 150.0;
    const JUMP_SLACK_M: f32 = 5.0;
    let (dx, dy) = (at[0] - home[0], at[1] - home[1]);
    distance > JUMP_SLACK_M + JUMP_SPEED * elapsed_ms as f32 / 1000.0
        && dx * dx + dy * dy <= 0.12 * 0.12
        // A hitch can put the first sample below the missing floor. Still hold it.
        && at[2].is_finite() && at[2] <= home[2] + 0.18
}

pub fn map_floor(point: [f32; 3], normal: [f32; 3]) -> Plane {
    Plane { point, normal, radius: 0.22, rotation: [0.0, 0.0, 0.0, 1.0], ..Default::default() }
}

/// Check the contact directly under the drone, on the expected storey.
pub fn confirms_floor(at: [f32; 3], floor_z: f32, floor: &Plane) -> bool {
    let (dx, dy) = (floor.point[0] - at[0], floor.point[1] - at[1]);
    floor.object == 0 && floor.radius >= 0.10
        && floor.normal.iter().all(|n| n.is_finite()) && floor.normal[2] > 0.5
        && dx * dx + dy * dy < 0.04 * 0.04
        && (floor.point[2] - floor_z).abs() < 0.03
}

/// Preserve only the measured launch contact while still sitting at that point.
/// Return true if the live probes needed help. Discard the contact on departure.
pub fn support(floor: &mut Option<Plane>, at: [f32; 3], planes: &mut Vec<Plane>) -> bool {
    let Some(p) = *floor else { return false };
    let dx = at[0] - p.point[0];
    let dy = at[1] - p.point[1];
    let dz = at[2] - p.point[2];
    if dx * dx + dy * dy > 0.12 * 0.12 || !(-0.05..=0.18).contains(&dz) {
        *floor = None;
        return false;
    }
    // Nearby walls, people, vehicles and lower storeys cannot confirm the launch floor.
    if planes.iter().any(|q| confirms_floor(at, p.point[2], q)) {
        return false;
    }
    if planes.len() == MAX_PLANES {
        planes.pop();
    }
    planes.push(p);
    true
}
