//! Keep the native assembly in the scene for glass. This only places
//! render objects. The game decides which objects participate in reflections.
use crate::airframe::Airframe;
use crate::bridge::Props;
use zrox::Vec3;

/// Project the frame and all four swept rotors separately onto the lens axis.
/// Bounds in metres cover both the complete mesh and every animated blade angle.
fn five_reach(x: f32, y: f32, z: f32) -> f32 {
    let frame = 0.095 * (x.abs() + y) + 0.094 * z.max(0.0);
    let hubs = 0.07955 * (x.abs() + y) + 0.0303 * z;
    let blades = 0.066 * libm::sqrtf(x * x + y * y) + 0.0045 * z.abs();
    frame.max(hubs + blades)
}

/// The camera is written much faster than the native model. Protect the
/// next game frame as well as this one, including impacts between ticks.
/// Only the visual assembly is hidden. The camera and probes never move.
#[derive(Default)]
pub struct Guard {
    last: Option<(u64, i32, Vec3, Vec3, Vec3)>,
    hidden_until: u64,
}

impl Guard {
    pub fn clearance(
        &mut self, now: u64, hazards: i32, rows: [Vec3; 3], centre: Vec3,
        velocity: Vec3, p: &Props,
    ) -> Option<f32> {
        let axis = rows[0] * p.axes[2] + rows[1] * p.axes[5] + rows[2] * p.axes[8];
        if !axis.is_finite() || !centre.is_finite() || !velocity.is_finite() {
            self.last = None;
            return None;
        }
        let (then, before, last_axis, last_at, last_v) =
            self.last.replace((now, hazards, axis, centre, velocity))?;
        let elapsed = now.saturating_sub(then);
        let dt = elapsed.clamp(5, 80) as f32 * 0.001;
        let turn = (axis - last_axis).length() / dt;
        let dv = (velocity - last_v).length();
        let speed = velocity.length();
        let residual = (centre - last_at - last_v * dt).length();
        let along = velocity.dot(axis);
        let side = (velocity - axis * along).length();
        if hazards != before || elapsed > 80 || turn > 3.0 || turn * side > 6.0
            || (side > 8.0 && side > 0.5 * speed)
            || dv > 2.5 || residual > 0.12 + speed * 0.022
        {
            // Avoid flashing the model on alternate frames while bouncing.
            self.hidden_until = now + 110;
        }
        if now < self.hidden_until { return None; }
        // Turning sweeps the whole model plus any sideways travel across
        // the near plane. Credit only forward motion, never reverse motion.
        let horizon = (1.5 * dt).clamp(0.050, 0.080);
        let sweep = (0.22 + side * horizon) * (turn + 0.35) * horizon;
        let braking = 0.012 * dv;
        Some(0.008 + (sweep + braking - along.max(0.0) * horizon).max(0.0)
            + (-along).max(0.0) * (horizon - 0.050))
    }
}

/// Slide along body forward only. This keeps the resting height on the ground,
/// leaves the 2 cm near clip alone and avoids a second set of props in FPV.
pub fn setback(
    p: &Props,
    rows: [Vec3; 3],
    centre: Vec3,
    lens: Vec3,
    velocity: Vec3,
    drop_m: f32,
    motion_margin: f32,
) -> Option<f32> {
    let (x, y, z) = (p.axes[2], p.axes[5], p.axes[8]);
    let axis = rows[0] * x + rows[1] * y + rows[2] * z;
    if !p.center[2].is_finite() || !lens.is_finite() || !centre.is_finite()
        || !velocity.is_finite() || !drop_m.is_finite() || !(0.98..=1.02).contains(&axis.length())
        || y < 0.25
    {
        return None;
    }
    // Only reached with a preset-confirmed native model and matching Spin sample.
    // Both whoops' swept blades fit inside the guard envelope. The tail of
    // the Air extends farther back, but y is positive for all accepted views.
    let reach = match Airframe::candidate(p) {
        Airframe::Five => five_reach(x, y, z),
        Airframe::Era | Airframe::EraNano => {
            let body = 0.112 * x.abs() + 0.092 * y + 0.085 * z.max(0.);
            let hubs = 0.090 * x.abs() + 0.0675 * y + 0.030 * z;
            body.max(hubs + 0.065 * libm::sqrtf(x*x + y*y) + 0.011 * z.abs())
        }
        Airframe::Air65 => 0.0401 * (x.abs() + y) + 0.0381 * z.max(0.0),
        Airframe::Meteor75 => 0.0532 * (x.abs() + y) + 0.0424 * z.max(0.0),
        Airframe::Stock | Airframe::Chupito | Airframe::MojitoGT | Airframe::Sleigh => return None,
    };
    // The host can push the camera back from a wall after computing the rigid
    // prop geometry. Use the closer of those two lens positions for clearance.
    let measured = (centre - lens).dot(axis);
    let front = measured.max(p.center[2]) + reach - drop_m * z;
    let closing = (-velocity.dot(axis)).max(0.0);
    let distance = (front + 0.012 + motion_margin + 0.05 * closing).max(0.0) / y;
    // Never chase the camera down the street after a reset or in a fast reversal.
    (distance.is_finite() && distance <= 0.18).then_some(distance)
}
