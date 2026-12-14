//! Place the fixed-size mesh in the character's horizontal reference frame.
use zrox_rt::math::Vec3;

/// Uniform scale baked by tools/pilot/boxer.py. Always place a rigid prop.
pub const HELD_SCALE: f32 = 0.84;
pub const SPAN: f32 = 0.166 * HELD_SCALE;

// Use the tight entry check only before posing. The pilot origin shifts a
// little as the arms rise. Large displacements still cancel the hold.
pub struct Stationary(Option<(u32, Vec3)>);
impl Stationary {
    pub const fn new() -> Self {
        Self(None)
    }
    pub fn sample(&mut self, now: u32, at: Option<Vec3>, active: bool) -> bool {
        let Some(p) = at.filter(|p| p.is_finite()) else {
            self.0 = None;
            return false;
        };
        if let Some((since, anchor)) = self.0 {
            let diff = p - anchor;
            if active {
                return diff.length() <= 0.55 && diff.z.abs() <= 0.35;
            }
            if diff.length() < 0.065 {
                return now.wrapping_sub(since) >= 200;
            }
        }
        self.0 = Some((now, p));
        false
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fit {
    pub at: Vec3,
    pub basis: [Vec3; 3],
    pub span: f32,
    pub aligned: bool,
}
pub fn presentable(grip: &Fit, pilot: Vec3, forward: Vec3, visible: bool) -> bool {
    let rel = grip.at - pilot;
    rel.dot(forward) > 0.15 && rel.z > -0.105 && grip.span <= if visible { 0.34 } else { 0.255 }
}
pub(super) fn unit(v: Vec3) -> Option<Vec3> {
    let n = v.length();
    (n.is_finite() && n > 0.0001).then(|| v * (1.0 / n))
}
pub(super) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

// Mesh axes are right, antenna, stick tops. Start with the original
// 18-degree tilt while the hands close, then fit to the fingers.
pub fn measure(pilot: Vec3, forward: Vec3, left: Vec3, right: Vec3) -> Option<Fit> {
    if !pilot.is_finite()
        || !left.is_finite()
        || !right.is_finite()
        || left.distance(pilot) > 1.30
        || right.distance(pilot) > 1.30
    {
        return None;
    }
    let f = unit(forward)?;
    let across = unit(cross(f, Vec3::UP))?;
    let delta = right - left;
    let span = delta.length();
    let at = left + delta * 0.5;
    let local = at - pilot;
    // The two PH markers are prop origins, not an anatomical hand width.
    // Two hands on one object can have coincident markers. Require them
    // both in front, and reject missing bones at the pelvis or world origin.
    if span > 0.66
        || (left - pilot).dot(f) < 0.02
        || (right - pilot).dot(f) < 0.02
        || !(0.085..0.85).contains(&local.dot(f))
        || local.z.abs() > 0.76
        || local.dot(across).abs() > 0.50
    {
        return None;
    }
    // A very short baseline amplifies tiny wrist rotations. Fade to the
    // pilot's right axis rather than dropping or flipping the radio.
    let reliability = ((delta.dot(across) - 0.045) / 0.080).clamp(0., 1.);
    let aligned = span > 0.045 && delta.dot(across) > 0.70 * span;
    let x = if aligned {
        unit(across * (1. - reliability) + unit(delta)? * reliability)?
    } else {
        across
    };
    let flat = unit(f - x * x.dot(f))?;
    let y = flat * 0.95105654 + cross(x, flat) * 0.309017;
    let z = unit(cross(x, y))?;
    Some(Fit {
        at,
        basis: [x, y, z],
        span,
        aligned,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_or_missing_pilot_loses_the_hold() {
        let mut test = Stationary::new();
        assert!(!test.sample(u32::MAX - 100, Some(Vec3::UP), false));
        assert!(!test.sample(50, Some(Vec3::UP), false));
        assert!(test.sample(101, Some(Vec3::UP * 1.01), false));
        assert!(test.sample(300, Some(Vec3::UP * 1.18), true));
        assert!(!test.sample(500, Some(Vec3::UP * 1.5), true));
        assert!(!test.sample(800, None, true));
        assert!(!test.sample(1000, Some(Vec3::UP * 1.5), false));
        assert!(test.sample(1300, Some(Vec3::UP * 1.5), false));
    }
    #[test]
    fn both_grips_land_on_the_hand_pivots_at_any_heading() {
        for i in 0..32 {
            let f = zrox_rt::math::forward(i as f32 * 0.19634954);
            let p = Vec3::new(-2031.0, 375.0, 158.03);
            let x = cross(f, Vec3::UP);
            let at = p + f * 0.32 + Vec3::UP * 0.26;
            let l = at - x * (SPAN * 0.5);
            let r = at + x * (SPAN * 0.5);
            let m = measure(p, f, l, r).unwrap();
            assert!(m.aligned && (m.span - SPAN).abs() < 0.0003);
            assert!(l.distance(m.at - m.basis[0] * (SPAN * 0.5)) < 0.0003);
            assert!(r.distance(m.at + m.basis[0] * (SPAN * 0.5)) < 0.0003);
            assert!((m.basis[1].z - 0.309017).abs() < 0.0001);
            assert!(cross(m.basis[0], m.basis[1]).dot(m.basis[2]) > 0.9999);
        }
    }
    #[test]
    fn bad_samples_do_not_move_the_prop_to_the_origin_or_flip_it() {
        let f = Vec3::new(0., 1., 0.);
        let p = Vec3::ZERO;
        let l = Vec3::new(-0.09, 0.28, 0.23);
        let r = Vec3::new(0.09, 0.28, 0.23);
        assert!(measure(p, f, p, l).is_none());
        assert!(measure(p, f, p, p).is_none());
        assert!(measure(p, f, r * 100., l).is_none());
        assert!(measure(p, f, r * f32::NAN, l).is_none());
        assert!(measure(p, f, -r, -l).is_none());
        assert!(measure(p, p, l, r).is_none());
        let crossed = measure(p, f, r, l).unwrap();
        assert!(!crossed.aligned && crossed.basis[0].x > 0.99);
    }
    #[test]
    fn observed_closing_sequence_keeps_a_usable_radio_axis() {
        let p = Vec3::new(2008.0, 1595.9, 24.8);
        let f = Vec3::new(0., 1., 0.);
        for (mm, r, y, z) in [
            (523., -3., 155., -151.),
            (403., 23., 274., -93.),
            (276., 16., 374., -5.),
            (166., 2., 432., 100.),
            (87., 1., 451., 197.),
            (37., -8., 453., 277.),
            (12., 0., 450., 300.),
            (0., 0., 450., 300.),
        ] {
            let at = p + Vec3::new(r, y, z) * 0.001;
            let side = Vec3::new(mm * 0.0005, 0., 0.);
            let result = measure(p, f, at - side, at + side).unwrap();
            assert_eq!(presentable(&result, p, f, false), mm <= 166.);
            assert!(result.at.distance(at) < 0.0003 && result.basis[0].x > 0.999);
        }
    }
}
