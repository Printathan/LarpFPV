//! Calibrate once in the pilot's own frame. PH_*_Hand converge on a single
//! object origin, so they cannot supply the span of an anatomical grip.
use super::{
    fit::{cross, unit, Fit, HELD_SCALE},
    pose, Ordering, WRIST_FIT,
};
use zrox::{Game, ScriptHandle, Vec3};

type Pair = [Vec3; 2];
type Tags = Option<[u32; 2]>;

#[derive(Clone, Copy)]
struct Frame {
    p: Vec3,
    x: Vec3,
    y: Vec3,
}
impl Frame {
    fn local(self, v: Vec3) -> Vec3 {
        self.project(v - self.p)
    }
    fn project(self, d: Vec3) -> Vec3 {
        Vec3::new(d.dot(self.x), d.dot(self.y), d.z)
    }
    fn rotate(self, v: Vec3) -> Vec3 {
        self.x * v.x + self.y * v.y + Vec3::UP * v.z
    }
    fn world(self, v: Vec3) -> Vec3 {
        self.p + self.rotate(v)
    }
}
fn mid([a, b]: Pair) -> Vec3 {
    a + (b - a) * 0.5
}
fn width([a, b]: Pair) -> f32 {
    b.x - a.x
}
fn limit(v: Vec3, r: f32) -> Vec3 {
    v * (r / v.length().max(r))
}
fn pair_ok(p: Pair, at: Vec3, min: f32, max: f32) -> bool {
    let delta = p[1] - p[0];
    (min..=max).contains(&delta.x)
        && delta.x > 0.66 * delta.length()
        && mid(p).distance(at) < 0.155
        && p.iter().all(|v| v.is_finite() && v.distance(at) < 0.26)
}

// Before contact, blend in the measured correction as the hands close.
// +Y points towards the antenna. These are in the pilot frame, not the
// tilted radio frame. Use the four settled Boxer 3 observations as the
// starting point, including the shallower shell in this build.
fn nominal(at: Vec3, span: f32, lucia: bool) -> Vec3 {
    let shift = if lucia {
        Vec3::new(0., -0.041, -0.042)
    } else {
        Vec3::new(0.002, -0.028, -0.027)
    };
    at + shift * ((0.155 - span) / 0.13).clamp(0., 1.)
}

// A distal phalanx origin isn't the pad. Interpolate towards the end
// marker, or advance 13 mm along the last available segment.
fn pads(distal: Pair, ends: Option<Pair>, prev: Option<Pair>) -> Option<Pair> {
    let mut out = distal;
    for i in 0..2 {
        let usable = |v: &Vec3| (0.006..0.050).contains(&v.length());
        let delta = if let Some(d) = ends.map(|p| p[i] - distal[i]).filter(usable) {
            d * 0.72
        } else {
            unit(prev.map(|p| distal[i] - p[i]).filter(usable)?)? * 0.013
        };
        out[i] = out[i] + delta;
    }
    Some(out)
}

// The pose timer starts when the clip is requested. On a slow entry the
// hands can still travel several centimetres after 730 ms. Keep drawing
// from the moving prop markers until they meet and both hands are still.
#[derive(Default)]
struct Settling {
    start: Option<(u32, [Vec3; 5])>,
    last: u32,
    samples: u8,
}
impl Settling {
    fn ready(&mut self, age: u32, points: [Vec3; 5]) -> bool {
        // Compare with the start of the window to catch slow cumulative drift.
        if let Some((since, first)) = self.start {
            if age.wrapping_sub(self.last) <= 150
                && first
                    .iter()
                    .zip(points)
                    .all(|(a, b)| a.distance(b) <= 0.0015)
            {
                self.last = age;
                self.samples = self.samples.saturating_add(1);
                return self.samples >= 3 && age.wrapping_sub(since) >= 150;
            }
        }
        self.start = Some((age, points));
        self.last = age;
        self.samples = 1;
        false
    }
}

#[derive(Clone, Copy)]
struct Plan {
    anchor: Vec3,
    at: Vec3,
    axes: [Vec3; 3],
    contacts: Pair,
    wrists: Pair,
    goals: Pair,
    before: f32,
    lift: f32,
    supports: u8,
}

fn mm_error(observed: Pair, desired: Pair) -> f32 {
    (observed[0].distance(desired[0]) + observed[1].distance(desired[1])) * 500.
}
// Centre of the thumb pads on the neutral sticks, including skin thickness.
fn pad_offset([_, y, z]: [Vec3; 3]) -> Vec3 {
    y * (0.012 * HELD_SCALE) + z * (0.045 * HELD_SCALE + 0.007)
}
fn contacts(at: Vec3, axes: [Vec3; 3]) -> Pair {
    let top = at + pad_offset(axes);
    let half = axes[0] * (0.050 * HELD_SCALE);
    [top - half, top + half]
}
// Test both hands together. The bottom cover and the rubber grips have
// different depths. Only accept plausible joint pairs below the case.
fn support_lift(
    at: Vec3,
    [x, y, z]: [Vec3; 3],
    fingers: [Option<Pair>; 2],
    lucia: bool,
) -> (f32, u8) {
    let mut count = 0;
    let mut need = 0_f32;
    for [left, right] in fingers.into_iter().flatten() {
        let mut max_overlap = 0_f32;
        let mut valid = true;
        for (side, v) in [(-1., left - at), (1., right - at)] {
            let lateral = v.dot(x) * side;
            if !(0.005..=0.076).contains(&lateral)
                || !(-0.071..=0.057).contains(&v.dot(y))
                || !(-0.070..=0.002).contains(&v.dot(z))
            {
                valid = false;
                break;
            }
            let depth = if lateral > 0.047 { 0.032 } else { 0.027 };
            let radius = if lucia { 0.007 } else { 0.0085 };
            max_overlap = max_overlap.max(v.dot(z) + depth * HELD_SCALE + radius);
        }
        if valid {
            count += 1;
            need = need.max(max_overlap);
        }
    }
    // Keep the sticks under the thumb pads even when the game supplies
    // a grip much thinner than the case. Never chase finger motion.
    let lift = if count == 0 {
        if lucia {
            0.0025
        } else {
            0.0015
        }
    } else {
        need.min(0.004)
    };
    (lift, count)
}
fn solve(
    origin: Vec3,
    tips: Pair,
    wrists: Pair,
    palms: Option<Pair>,
    fingers: [Option<Pair>; 2],
    lucia: bool,
) -> Option<Plan> {
    if !pair_ok(tips, origin, 0.025, 0.185)
        || !pair_ok(wrists, origin, 0.108, 0.345)
        || (0..2).any(|i| !(0.045..0.196).contains(&wrists[i].distance(tips[i])))
    {
        return None;
    }
    let right = Vec3::new(1., 0., 0.);
    let ahead = Vec3::new(0., 1., 0.);
    // Use both wrists as well as the thumb line. Limit roll and yaw even
    // if the hands close at slightly different times.
    let across = unit(tips[1] - tips[0])? * 0.70 + unit(wrists[1] - wrists[0])? * 0.30;
    let x = unit(right + limit(across - right, 0.21))?;
    let flat = unit(ahead - x * x.y)?;
    // Lift the antenna edge a little, particularly for Lucia's curled grip.
    // Fixed pitch once settled, 22 degrees for Lucia and 21 for Jason.
    let (c, s) = if lucia {
        (0.92718387, 0.37460658)
    } else {
        (0.9335804, 0.35836795)
    };
    let y = flat * c + cross(x, flat) * s;
    let z = unit(cross(x, y))?;
    // Scale the model's neutral contacts, keeping skin thickness in metres.
    let target = mid(tips) - pad_offset([x, y, z]);
    let palms = palms.filter(|v| pair_ok(*v, origin, 0.120, 0.300));
    let centre = if let Some(p) = palms {
        let delta = mid(p) - target;
        target + limit(delta - z * delta.dot(z), 0.025) * 0.10
    } else {
        target
    };
    if centre.distance(origin) > 0.092 {
        return None;
    }
    let at = origin + limit(centre - origin, 0.061);
    let (lift, supports) = support_lift(at, [x, y, z], fingers, lucia);
    let at = at + z * lift;
    let contacts = contacts(at, [x, y, z]);
    let mut goals = wrists;
    for i in 0..2 {
        let mut adjust = contacts[i] - tips[i];
        if let Some(p) = palms {
            // Allow 12 mm between the outside grip and each knuckle.
            let side = if i == 0 { -1. } else { 1. };
            let gap = (0.089 * HELD_SCALE + 0.012) * side - (p[i] - at).dot(x);
            adjust = adjust + x * ((gap - adjust.dot(x)) * 0.22);
        }
        // Small reach offsets only. Never target the case with a wrist.
        goals[i] = goals[i] + limit(adjust, 0.023);
    }
    Some(Plan {
        anchor: origin,
        at,
        axes: [x, y, z],
        contacts,
        wrists,
        goals,
        before: mm_error(tips, contacts),
        lift,
        supports,
    })
}

pub(super) struct Hands {
    wrist: Tags,
    distal: Tags,
    end: Tags,
    prev: Tags,
    palm: Tags,
    middle: Tags,
    ring: Tags,
    lucia: bool,
    standard: bool,
    plan: Option<Plan>,
    settling: Settling,
    settled: u32,
    disabled: bool,
    checked: bool,
}
impl Hands {
    pub fn resolve(game: &Game<'_>, ped: ScriptHandle, model: u64, choice: u64) -> Self {
        let find = |l, r| pose::resolve_pair(game, ped, l, r);
        let h = Self {
            wrist: find("SKEL_L_Hand", "SKEL_R_Hand"),
            distal: find("SKEL_L_Finger02", "SKEL_R_Finger02"),
            end: find("SKEL_L_Finger03", "SKEL_R_Finger03"),
            prev: find("SKEL_L_Finger01", "SKEL_R_Finger01"),
            palm: find("SKEL_L_Finger20", "SKEL_R_Finger20"),
            middle: find("SKEL_L_Finger22", "SKEL_R_Finger22"),
            ring: find("SKEL_L_Finger32", "SKEL_R_Finger32"),
            lucia: model == pose::LUCIA,
            standard: choice == 1,
            plan: None,
            settling: Settling::default(),
            settled: 0,
            disabled: false,
            checked: false,
        };
        zrox::log!(
            "Boxer: joints wrists={} thumb01/02/03={}/{}/{} knuckles={} middle={} ring={} wrist_fit={}",
            h.wrist.is_some(),
            h.prev.is_some(),
            h.distal.is_some(),
            h.end.is_some(),
            h.palm.is_some(),h.middle.is_some(),h.ring.is_some(),WRIST_FIT.load(Ordering::Relaxed)
        );
        h
    }
    pub fn fit(
        &mut self,
        game: &Game<'_>,
        ped: ScriptHandle,
        p: Vec3,
        f: Vec3,
        mut raw: Fit,
        age: u32,
        report: bool,
    ) -> Fit {
        if !self.standard {
            return raw;
        }
        let frame = Frame {
            p,
            x: cross(f, Vec3::UP),
            y: f,
        };
        let origin = nominal(frame.local(raw.at), raw.span, self.lucia);
        raw.at = frame.world(origin);
        if age < 730 || raw.span > 0.080 || (self.plan.is_none() && raw.span > 0.002) {
            self.settling.start = None;
            return raw;
        }
        if self.checked && self.plan.is_none() {
            return raw;
        }
        let read =
            |tags: Tags| pose::pair_coords(game, ped, tags?).map(|q| q.map(|v| frame.local(v)));
        let wrists = read(self.wrist);
        let tips = if report || !self.disabled {
            read(self.distal).and_then(|d| pads(d, read(self.end), read(self.prev)))
        } else {
            None
        };
        let mut palms = None;
        if !self.checked {
            if let (Some(t), Some(w)) = (tips, wrists) {
                if !self.settling.ready(age, [origin, t[0], t[1], w[0], w[1]]) {
                    return raw;
                }
                palms = read(self.palm);
                self.plan = solve(
                    origin,
                    t,
                    w,
                    palms,
                    [read(self.middle), read(self.ring)],
                    self.lucia,
                );
            } else {
                self.settling.start = None;
            }
            self.checked = self.plan.is_some() || age > 3000;
            if let Some(q) = self.plan {
                self.settled = age;
                self.disabled |= WRIST_FIT.load(Ordering::Relaxed) != 1 || q.before < 2.;
                zrox::log!(
                    "Boxer: underside pairs={} lift={:.1}mm stick spacing={:.1}mm",
                    q.supports,
                    q.lift * 1000.,
                    HELD_SCALE * 100.
                );
                zrox::log!("Boxer: calibrated at {age}ms R/F/U={:.0}/{:.0}/{:.0}mm, mean thumb miss={:.1}mm, wrist targets={:.1}/{:.1}mm",
                  q.at.x*1000.,q.at.y*1000.,q.at.z*1000.,q.before,q.goals[0].distance(q.wrists[0])*1000.,q.goals[1].distance(q.wrists[1])*1000.);
            } else if self.checked {
                zrox::log!("Boxer: using pilot-specific grip offsets");
            }
        }
        let Some(q) = self.plan else {
            return raw;
        };
        // Passive placement keeps a fixed offset from the paired prop markers.
        // Never feed an IK displacement back into the wrist targets.
        let shift = if WRIST_FIT.load(Ordering::Relaxed) != 1 {
            origin - q.anchor
        } else {
            Vec3::ZERO
        };
        let safe = origin.distance(q.at) < 0.095
            && wrists.is_some_and(|w| {
                (0..2).all(|i| {
                    let v = w[i] - shift;
                    v.distance(q.wrists[i]) < 0.055 && v.distance(q.goals[i]) < 0.045
                })
            });
        if safe {
            // Ease into the fit without remeasuring after a clip renewal.
            let t = (age.wrapping_sub(self.settled) as f32 / 150.).min(1.);
            let w = t * t * (3. - 2. * t);
            raw.at = frame.world(origin + (q.at + shift - origin) * w);
            let [right, antenna, _] = q.axes.map(|v| frame.rotate(v));
            let x = unit(raw.basis[0] * (1. - w) + right * w).unwrap_or(right);
            let z = unit(cross(x, raw.basis[1] * (1. - w) + antenna * w)).unwrap_or(raw.basis[2]);
            raw.basis = [x, cross(z, x), z];
            if !self.disabled
                && (tips.is_none_or(|t| mm_error(t, q.contacts) > q.before + 9.)
                    || !pose::wrists(game, ped, q.goals.map(|v| frame.world(v))))
            {
                self.disabled = true;
                zrox::log!("Boxer: wrist adjustment stopped, keeping passive fit");
            }
        } else if !self.disabled {
            zrox::log!("Boxer: stopped wrist adjustment, reach out of range");
            self.disabled = true;
        }
        if report {
            // Measure the pose actually submitted, including blending and fallback.
            let placed = contacts(
                frame.local(raw.at),
                raw.basis.map(|axis| frame.project(axis)),
            );
            let palms = palms.or_else(|| read(self.palm));
            zrox::log!(
                "Boxer: width wrist/thumb/palm={:.0}/{:.0}/{:.0}mm mean thumb miss={:.1}mm IK={} fitted={safe}",
                wrists.map(width).unwrap_or(-0.001) * 1000.,
                tips.map(width).unwrap_or(-0.001) * 1000.,
                palms.map(width).unwrap_or(-0.001) * 1000.,
                tips.map_or(-1., |t| mm_error(t, placed)),
                !self.disabled
            );
            if let Some(t) = tips {
                let error = (mid(placed) - mid(t)) * 1000.;
                zrox::log!(
                    "Boxer: stick centre minus thumbs R/F/U={:.1}/{:.1}/{:.1}mm",
                    error.x,
                    error.y,
                    error.z
                );
            }
        }
        raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair(centre: Vec3, spread: f32) -> Pair {
        let v = Vec3::new(spread * 0.5, 0., 0.);
        [centre - v, centre + v]
    }
    #[test]
    fn slow_drift_and_missing_frames_restart_settling() {
        for moving in 0..5 {
            let mut window = Settling::default();
            let mut points = [Vec3::ZERO; 5];
            for n in 0..=10 {
                // Less than a millimetre per frame can still add up to a
                // visible shift of the case during the raising animation.
                points[moving].x = n as f32 * 0.0009;
                assert!(!window.ready(750 + n * 50, points));
            }
            assert!(!window.ready(1650, points)); // gap during a pause
            assert!(!window.ready(1750, points));
            assert!(window.ready(1800, points));
        }
    }
    #[test]
    fn reported_stick_offset_uses_pilot_axes() {
        for i in 0..16 {
            let f = zrox_rt::math::forward(i as f32 * 0.3926991);
            let frame = Frame {
                p: Vec3::new(2008., 1595.9, 24.8),
                x: cross(f, Vec3::UP),
                y: f,
            };
            let at = Vec3::new(-0.011, 0.413, 0.333);
            let axes = [Vec3::new(1., 0., 0.), Vec3::new(0., 1., 0.), Vec3::UP];
            let target = contacts(at, axes);
            let moved = frame.world(at + axes[0] * 0.033);
            let rendered = contacts(
                frame.local(moved),
                axes.map(|v| frame.project(frame.rotate(v))),
            );
            let error = mid(rendered) - mid(target);
            assert!(error.distance(axes[0] * 0.033) < 0.0003);
        }
    }
    #[test]
    fn converged_markers_on_both_pilots() {
        for (m, lucia) in [
            (Vec3::new(-0.016, 0.442, 0.359), false),
            (Vec3::new(-0.015, 0.405, 0.312), true),
        ] {
            let o = nominal(m, 0., lucia);
            assert!(o.y < m.y && o.z < m.z);
            assert!(nominal(m, 0.166, lucia).distance(m) < 1e-6);
            let (c, s) = if lucia {
                (0.92718387, 0.37460658)
            } else {
                (0.9335804, 0.35836795)
            };
            let thumbs = pair(
                o + Vec3::new(0., c * 0.01008 - s * 0.0448, s * 0.01008 + c * 0.0448),
                0.074,
            );
            let wrists = pair(o + Vec3::new(0., -0.076, -0.025), 0.205);
            let curled = pair(o - Vec3::UP * 0.049, 0.080);
            let q = solve(o, thumbs, wrists, None, [Some(curled), None], lucia).unwrap();
            assert!(q.at.distance(o) < 0.001);
            assert!((q.before - 5.).abs() < 0.1);
            assert_eq!(q.supports, 1);
            assert_eq!(q.lift, 0.);
            for i in 0..2 {
                assert!(wrists[i].distance(q.goals[i]) <= 0.0231);
                assert!((thumbs[i] + (q.goals[i] - wrists[i])).distance(q.contacts[i]) < 0.0001);
            }
            assert!(q.goals[0].x < wrists[0].x && q.goals[1].x > wrists[1].x);
        }
    }
    #[test]
    fn boxer3_spans_and_finger_clearance() {
        // Observed widths with synthetic vertical positions. Check physical
        // stick spacing, clearance and independent fallbacks on either rig.
        for (lucia, tw, ww, pw) in [
            (true, 0.073, 0.153, 0.146),
            (true, 0.074, 0.153, 0.147),
            (false, 0.079, 0.164, 0.174),
        ] {
            let o = Vec3::new(-0.014, 0.38, 0.28);
            let tips = pair(o + Vec3::new(0., -0.005, 0.053), tw);
            let wrists = pair(o + Vec3::new(0., -0.085, -0.020), ww);
            let palms = Some(pair(o, pw));
            let base = solve(o, tips, wrists, palms, [None, None], lucia).unwrap();
            let fingers = pair(o - Vec3::UP * 0.006, 0.077);
            let fit = solve(o, tips, wrists, palms, [Some(fingers), None], lucia).unwrap();
            assert_eq!(fit.supports, 1);
            assert_eq!(fit.lift, 0.004);
            assert!(fit.at.z > base.at.z && fit.at.z > o.z + 0.007);
            assert!((width(fit.contacts) - 0.084).abs() < 0.0001);
            assert!(fit.before < 7.5 && fit.before < (0.100 - tw) * 500.);
            assert!(cross(fit.axes[0], fit.axes[1]).dot(fit.axes[2]) > 0.9999);
            let bad = [Some([o * f32::NAN, o]), Some([Vec3::ZERO; 2])];
            let ignored = solve(o, tips, wrists, palms, bad, lucia).unwrap();
            assert_eq!(ignored.supports, 0);
            assert!(ignored.at.distance(base.at) < 1e-6);
        }
    }
    #[test]
    fn rejects_unusable_joints_and_limits_large_reaches() {
        let o = Vec3::new(0., 0.34, 0.26);
        let w = pair(o + Vec3::new(0., -0.07, -0.02), 0.191);
        let check = |t, ws| solve(o, t, ws, None, [None, None], true);
        assert!(check([o, o], w).is_none());
        assert!(check(pair(o, 0.10), [w[1], w[0]]).is_none());
        assert!(check(pair(o, 0.1), [w[1] * f32::NAN, w[0]]).is_none());
        let q = check(pair(o + Vec3::UP * 0.050, 0.038), w).unwrap();
        for i in 0..2 {
            assert!(q.goals[i].distance(w[i]) <= 0.02301);
        }
        let d = pair(o, 0.090);
        assert!(pads(d, Some(d), None).is_none());
        assert!(
            (pads(d, None, Some(pair(o - Vec3::UP * 0.021, 0.090))).unwrap()[0].z - o.z - 0.013)
                .abs()
                < 0.0001
        );
    }
}
