//! Harness and leg kinematics in metres. Match tools/santa/sleigh.py.
//! Each pair shares transverse hinge axes. Mirrored leg groups put the
//! outside and inside legs on different beats without scaling the animal.
use zrox::Vec3;

pub const ROWS: usize = 4;
pub const PER_PAIR: usize = 9;
pub const HEAD: usize = 1;
pub const LIGHTS: usize = 2;
pub const FIRST_PAIR: usize = 3; // cargo, head, lamp string
pub const FIRST_STRAP: usize = FIRST_PAIR + ROWS * PER_PAIR;
pub const COUNT: usize = FIRST_STRAP + ROWS * 4;
pub const EYE_ABOVE_CG: f32 = 0.84;

#[derive(Clone, Copy)]
pub struct Pose {
    pub at: Vec3,
    pub rows: [Vec3; 3],
}

impl Pose {
    fn offset(self, y: f32, z: f32) -> Self {
        Self {
            at: self.at + self.rows[1] * y + self.rows[2] * z,
            ..self
        }
    }
    fn pitch(self, angle: f32) -> Self {
        let (s, c) = libm::sincosf(angle);
        let [x, y, z] = self.rows;
        Self {
            rows: [x, y * c + z * s, z * c - y * s],
            ..self
        }
    }
}

/// The bridge expresses the body axes in camera coordinates (right, up,
/// forward). Transpose that rotation to get the lens in the current game
/// pose. This preserves tilt and roll without advancing the lens on its own.
pub fn eye_pose(cg: Pose, axes: [f32; 9], tan: f32) -> Option<(Pose, f32)> {
    let column =
        |i: usize| cg.rows[0] * axes[i] + cg.rows[1] * axes[i + 3] + cg.rows[2] * axes[i + 6];
    let rows = [column(0), column(2), column(1)];
    if !cg.at.is_finite()
        || !tan.is_finite()
        || tan <= 0.
        || rows.iter().any(|v| !(0.99..=1.01).contains(&v.length()))
    {
        return None;
    }
    let at = cg.at + cg.rows[2] * EYE_ABOVE_CG;
    let fov = (2. * libm::atanf(tan)).to_degrees().clamp(1., 130.);
    Some((Pose { at, rows }, fov))
}

pub fn mesh_for(i: usize) -> usize {
    if i == LIGHTS {
        13
    } else if i < FIRST_PAIR {
        i
    } else if i < FIRST_STRAP {
        3 + (i - FIRST_PAIR) % PER_PAIR
    } else if i < FIRST_STRAP + 4 && (i - FIRST_STRAP) % 2 == 0 {
        2
    } else {
        12
    }
}

/// The coach is always separate. Neither switch affects the other parts.
pub fn visible(i: usize, eyes: bool, leds_off: bool) -> bool {
    !(i == HEAD && eyes || i == LIGHTS && leds_off)
}

/// Compare before placing the next pose. Large world travel, a flight
/// reset and normal gait changes cannot register as a hit this way.
pub fn disturbed(previous: Pose, observed: Pose) -> bool {
    let close = |a: Vec3, b: Vec3, limit: f32| {
        let d = a - b;
        d.dot(d) <= limit * limit
    };
    // The two unit axes also catch limbs twisting about a stationary
    // joint. The longitudinal axis is intentionally stretched on traces.
    !close(previous.at, observed.at, 0.012)
        || !close(previous.rows[0], observed.rows[0], 0.025)
        || !close(previous.rows[2], observed.rows[2], 0.025)
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

pub fn bend(hubs: &[f32; 16]) -> Vec3 {
    if hubs[6] > 0. {
        Vec3::new(hubs[8], hubs[9], hubs[10])
    } else {
        Vec3::ZERO
    }
}

/// Integrate forward along the curved hitch at constant spacing. Each
/// pair faces the local tangent and inherits a fraction of the bank.
/// Match SleighPath in libfpv. No history to drift on pause or seek.
pub fn stations(coach: Pose, bend: Vec3) -> [Pose; ROWS] {
    let angle = bend.length();
    let [right, forward, up] = coach.rows;
    if !(0.000001..=0.63).contains(&angle) {
        return core::array::from_fn(|i| coach.offset(3.28 + 2.65 * i as f32, 0.842));
    }
    let axis = (right * bend.x + forward * bend.y + up * bend.z) * (1. / angle);
    let turn = |v: Vec3, distance: f32| {
        let (s, c) = libm::sincosf(angle * (distance / 10.11));
        v * c + cross(axis, v) * s + axis * (axis.dot(v) * (1. - c))
    };
    let mut at = coach.offset(1.12, 0.842).at;
    let mut travel = 0.;
    core::array::from_fn(|i| {
        let step = if i == 0 { 2.16 } else { 2.65 };
        at = at + turn(forward, travel + 0.5 * step) * step;
        travel += step;
        Pose {
            at,
            rows: coach.rows.map(|v| turn(v, travel)),
        }
    })
}

/// Stretch just the local length axis to meet both fittings. The outside
/// trace lengthens in a turn while the inside one takes up slack.
fn strap(from: Vec3, to: Vec3, up: Vec3, length: f32) -> Pose {
    let unit = |v: Vec3| v * (1. / v.length().max(0.00001));
    let y = (to - from) * (1. / length);
    let x = unit(cross(y, up));
    Pose {
        at: from,
        rows: [x, y, unit(cross(x, y))],
    }
}

pub fn poses(coach: Pose, cycles: f32, stride: f32, bend: Vec3) -> [Pose; COUNT] {
    let mut out = [coach; COUNT];
    let tau = core::f32::consts::TAU;
    let nodes = stations(coach, bend);
    for (row, parts) in out[FIRST_PAIR..FIRST_STRAP]
        .chunks_exact_mut(PER_PAIR)
        .enumerate()
    {
        let beat = tau * (cycles + [0., 0.31, 0.55, 0.83][row]);
        // Pitch about the harness. The load-bearing traces stay attached to
        // the chest and the short rein sections move with the bridles.
        let pair = nodes[row].pitch(stride * 0.035 * libm::sinf(beat * 2.));
        parts[0] = pair;
        for i in 0..4 {
            let front = i < 2;
            // The fore hoof must already be rising when the hind leg
            // reaches forward. Keep space between them at full gallop.
            let phase = beat + if i % 2 == 0 { 0. } else { 1.06 } + if front { 0. } else { 4.05 };
            let (s, c) = libm::sincosf(phase);
            // The foreleg folds rearward at the carpus, the hind leg
            // forward at the hock. Extend on the power stroke.
            let recovery = (0.5 + 0.5 * c) * (0.5 + 0.5 * c);
            let (hip, knee, swing, flex) = if front {
                (
                    (0.375, 0.937),
                    (0.357, 0.438),
                    0.105 + 0.45 * s,
                    -0.08 - 0.94 * recovery,
                )
            } else {
                (
                    (-0.429, 0.954),
                    (-0.571, 0.430),
                    -0.11 + 0.43 * s,
                    0.04 + 0.74 * recovery,
                )
            };
            let upper = pair
                .offset(hip.0 - 0.280, hip.1 - 0.842)
                .pitch(stride * swing);
            let lower = upper
                .offset(knee.0 - hip.0, knee.1 - hip.1)
                .pitch(stride * flex);
            parts[1 + 2 * i] = upper;
            parts[2 + 2 * i] = lower;
        }
    }
    for (i, line) in out[FIRST_STRAP..].iter_mut().enumerate() {
        let row = i / 4;
        let side = if i % 4 < 2 { -1. } else { 1. };
        let inner = i % 2 == 0;
        let ring = |p: Pose| p.at + p.rows[0] * (side * if inner { 0.538 } else { 1.062 });
        let start = if row != 0 {
            ring(nodes[row - 1])
        } else if inner {
            coach.offset(1.15, 1.235).at + coach.rows[0] * (side * 0.482)
        } else {
            coach.offset(1.03, 0.515).at + coach.rows[0] * (side * 0.668)
        };
        let length = if row == 0 && inner { 2.2 } else { 2.65 };
        *line = strap(start, ring(nodes[row]), nodes[row].rows[2], length);
    }
    out
}
