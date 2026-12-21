//! Chase view uses the same game-tick pose and self-filtered surfaces as
//! the native wing. Never smooth its world position separately from the mesh.
use crate::bridge::Plane;
use zrox::Vec3;

// Preserve the original level-flight view (1.52 m behind, 0.51 m above).
pub const RANGE: f32 = 1.60328;
const MIN_RANGE: f32 = 0.48;
const WALL_PAD: f32 = 0.08;

#[derive(Clone, Copy)]
pub struct Chase {
    ratio: f32,
    distance: f32,
    last_ms: u64,
    release_ms: u64,
    shortest: f32,
}

impl Default for Chase {
    fn default() -> Self {
        Self {
            ratio: 1.0,
            distance: RANGE,
            last_ms: 0,
            release_ms: 0,
            shortest: RANGE,
        }
    }
}

// The flight probes have already skipped our own body and pusher and trimmed
// surface discs at gaps. Only a static disc across the camera path can shorten it.
fn clearance(origin: Vec3, back: Vec3, planes: &[Plane], mut limit: f32) -> f32 {
    for p in planes {
        if p.object != 0 || !(p.radius > 0.0) {
            continue;
        }
        let [x, y, z] = p.normal;
        let normal = Vec3::new(x, y, z);
        let into = -back.dot(normal);
        if into < 0.001 {
            continue;
        }
        let [x, y, z] = p.point;
        let relative = Vec3::new(x, y, z) - origin;
        let distance = -relative.dot(normal) / into;
        if !(0.0..limit + WALL_PAD).contains(&distance) {
            continue;
        }
        if (back * distance - relative).length() <= p.radius {
            limit = distance - WALL_PAD;
        }
    }
    limit
}

impl Chase {
    /// Preserve framing on the 1.30 m GT and 0.80 m Chupito. A preset
    /// change also invalidates the prior aircraft's camera obstruction.
    pub fn frame_wing(&mut self, gt: bool) {
        self.frame(if gt { 1.625 } else { 1.0 });
    }

    pub fn frame_sleigh(&mut self) {
        // Allow room for the presents and look down the entire hitch.
        self.frame(4.5);
    }

    fn frame(&mut self, ratio: f32) {
        if self.ratio != ratio {
            let distance = RANGE * ratio;
            *self = Self { ratio, distance, shortest: distance, ..Self::default() };
        }
    }

    pub fn pose(
        &mut self,
        origin: Vec3,
        rows: [Vec3; 3],
        planes: &[Plane],
        now: u64,
    ) -> Option<(Vec3, Vec3)> {
        let nose = rows[1];
        if !origin.is_finite() || !nose.is_finite() {
            return None;
        }
        // Stabilize the horizon in normal turns. Blend to body up in a vertical
        // climb or dive. Normalize so pitch alone cannot zoom the camera.
        let vertical = ((nose.z.abs() - 0.82) / 0.18).clamp(0.0, 1.0);
        let up = Vec3::UP * (1.0 - vertical) + rows[2] * vertical;
        let offset = up * (if self.ratio > 2. { 0.89 } else { 0.51 }) - nose * 1.52;
        let length = offset.length();
        if !length.is_finite() || length < 0.5 {
            return None;
        }
        let back = offset * (1.0 / length);
        let limit = clearance(origin, back, planes, RANGE * self.ratio);
        if limit < MIN_RANGE * self.ratio {
            return None;
        }

        // Pull in immediately at a wall. Bridge a missed probe and then ease
        // only the extension, so a turn or throttle change never adds lag.
        if limit < self.distance {
            self.distance = limit;
            self.release_ms = now + 60;
        } else {
            let dt = now
                .saturating_sub(self.last_ms.max(self.release_ms))
                .min(80);
            self.distance = (self.distance + dt as f32 * 0.003).min(limit);
        }
        self.last_ms = now;
        self.shortest = self.shortest.min(self.distance);
        let look = nose * 0.85 - back * RANGE;
        Some((origin + back * self.distance, look * (1.0 / look.length())))
    }

    pub fn take_min_range(&mut self) -> f32 {
        core::mem::replace(&mut self.shortest, RANGE * self.ratio)
    }
}
