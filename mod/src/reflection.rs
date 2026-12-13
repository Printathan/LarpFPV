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

/// Slide along body forward only. This keeps the resting height on the ground,
/// leaves the 2 cm near clip alone and avoids a second set of props in FPV.
pub fn setback(
    p: &Props,
    rows: [Vec3; 3],
    centre: Vec3,
    lens: Vec3,
    velocity: Vec3,
    drop_m: f32,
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
        Airframe::Air65 => 0.0401 * (x.abs() + y) + 0.0381 * z.max(0.0),
        Airframe::Meteor75 => 0.0532 * (x.abs() + y) + 0.0424 * z.max(0.0),
        Airframe::Stock => return None,
    };
    // The host can push the camera back from a wall after computing the rigid
    // prop geometry. Use the closer of those two lens positions for clearance.
    let measured = (centre - lens).dot(axis);
    let front = measured.max(p.center[2]) + reach - drop_m * z;
    let closing = (-velocity.dot(axis)).max(0.0);
    let distance = (front + 0.012 + 0.05 * closing).max(0.0) / y;
    // Never chase the camera down the street after a reset or in a fast reversal.
    (distance.is_finite() && distance <= 0.18).then_some(distance)
}
