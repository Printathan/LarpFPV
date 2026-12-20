//! Calibrate once in the pilot's own frame. PH_*_Hand converge on a single
//! object origin, so they cannot supply the span of an anatomical grip.
use super::{
    fit::{cross, unit, Fit},
    pose, Ordering, WRIST_FIT,
};
use zrox::{Game, ScriptHandle, Vec3};

type Pair = [Vec3; 2];
type Tags = Option<[u32; 2]>;
type Fingers = [Option<Pair>; 3];

// Full-size contact centres from tools/pilot/boxer.py, in metres.
const STICK_X: f32 = 0.050;
const SHELL_X: f32 = 0.089;
const MAX_REACH: f32 = 0.032;
// For a top grip the stick must end below the estimated pad centre.
// A curved grip can also touch the outside of the stick near its tip.
const PAD_HEIGHT: f32 = 0.007;
const PAD_Z: f32 = 0.045 + PAD_HEIGHT;
const MAX_LIFT: f32 = PAD_HEIGHT - 0.001;
// Lucia's thumb roots disappear into the raised gimbal rims well before
// the ends of her thumbs do. Keep the pads near the 45 mm stick caps.
const LUCIA_MIN_PAD_Z: f32 = 0.040;
const LUCIA_DROP: f32 = PAD_Z - MAX_LIFT - LUCIA_MIN_PAD_Z;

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
// tilted radio frame. Begin close to the measured full-size hold.
fn nominal(at: Vec3, span: f32, lucia: bool) -> Vec3 {
    let shift = if lucia {
        Vec3::new(0., -0.043, -0.047)
    } else {
        Vec3::new(0.002, -0.030, -0.032)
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
    drop: f32,
    min_pad_z: f32,
    supports: u8,
}

impl Plan {
    // Prefer the index pads behind the shoulders over having them break
    // through the switch panel. The clip owns the finger curls, so only
    // lower a whole hand if the thumb can stay on the upper stick.
    fn tuck_index(&mut self, tips: Pair, index: Pair) {
        if self.drop == 0. || !pair_ok(index, self.at, 0.035, 0.220) {
            return;
        }
        let [x, y, z] = self.axes;
        for i in 0..2 {
            let shift = self.goals[i] - self.wrists[i];
            let p = index[i] + shift - self.at;
            if !(0.025..0.087).contains(&p.dot(x).abs()) || !(0.020..0.070).contains(&p.dot(y)) {
                continue;
            }
            let room = ((tips[i] + shift - self.at).dot(z) - self.min_pad_z).clamp(0., 0.003);
            // The panel is 19–21 mm high. Reserve room for the fingertip.
            let tuck = (p.dot(z) - 0.010).clamp(0., room);
            let goal = self.goals[i] - z * tuck;
            if goal.distance(self.wrists[i]) <= MAX_REACH {
                self.goals[i] = goal;
            }
        }
    }
    // The unmodified hold puts both PH markers at the same point.
    // Project our two offsets once from this point into the final radio
    // frame. Reading the moving PH markers back would accumulate reach.
    fn offsets(self, marker: Vec3) -> Pair {
        let [x, y, z] = self.axes;
        core::array::from_fn(|i| {
            let d = marker - self.at + (self.goals[i] - self.wrists[i]);
            Vec3::new(d.dot(x), d.dot(y), d.dot(z))
        })
    }
    // Test each wrist separately. A successful command dispatch does not
    // tell us whether the clip allowed either arm to move.
    fn response(&self, w: Pair, elapsed: u32) -> Result<bool, &'static str> {
        let mut responsive = true;
        for (i, actual) in w.into_iter().enumerate() {
            let request = self.goals[i] - self.wrists[i];
            let travel = request.length();
            if travel < 0.003 {
                continue;
            }
            let moved = (actual - self.wrists[i]).dot(request) / travel;
            if actual.distance(self.wrists[i]) > MAX_REACH + 0.018 {
                return Err("wrist out of reach");
            }
            if elapsed >= 200 && (moved < -0.006 || moved > travel + 0.012) {
                return Err("wrist moved away or overshot");
            }
            // A brief return to the base clip is recoverable. Keep the
            // bounds above for actual movement in the wrong direction.
            responsive &= elapsed < 200 || moved >= travel * 0.45;
        }
        Ok(responsive)
    }
}

fn mm_error(observed: Pair, desired: Pair) -> f32 {
    (observed[0].distance(desired[0]) + observed[1].distance(desired[1])) * 500.
}
// Centre of the thumb pads on the neutral sticks, including skin thickness.
fn pad_offset([_, y, z]: [Vec3; 3]) -> Vec3 {
    y * 0.012 + z * PAD_Z
}
fn contacts(at: Vec3, axes: [Vec3; 3]) -> Pair {
    let top = at + pad_offset(axes);
    let half = axes[0] * STICK_X;
    [top - half, top + half]
}
// A smaller drop still needs the full lateral correction for Lucia's grip.
fn wrap_amount(drop: f32, lucia: bool) -> f32 {
    (drop / if lucia { LUCIA_DROP } else { 0.008 }).min(1.)
}
fn pad_targets(at: Vec3, axes: [Vec3; 3], drop: f32, lift: f32, lucia: bool) -> Pair {
    let [x, y, z] = axes;
    let wrap = wrap_amount(drop, lucia);
    let top = contacts(at, axes);
    // For a side grip, measure contact at the upper stick instead of
    // comparing against a point several mm above the cap.
    core::array::from_fn(|i| {
        let side = if i == 0 { -1. } else { 1. };
        let reach = if lucia { 0. } else { 0.002 };
        top[i] + (x * (side * 0.010) + y * reach) * wrap - z * (drop + lift * wrap)
    })
}
// The wrists and thumbs don't form parallel lines in the two-handed clip.
// Centre the housing along the reach of the hands, then bring each thumb
// to its own stick. In particular, the right wrist can be much farther
// inboard than the left one even with the thumb midpoint dead centre.
fn grip_axis(tips: Pair, wrists: Pair, adjust: bool) -> Option<Vec3> {
    let right = Vec3::new(1., 0., 0.);
    let thumbs = unit(tips[1] - tips[0])?;
    let across = unit(wrists[1] - wrists[0])?;
    let centred = unit(mid(tips) - mid(wrists))
        .and_then(|reach| unit(across - reach * reach.dot(across)))
        .filter(|v| v.x > 0.75)
        .unwrap_or(across);
    // With no arm adjustment, retain more of the existing thumb line.
    let weight = if adjust { 0.90 } else { 0.35 };
    let line = centred * weight + thumbs * (1. - weight);
    unit(right + limit(line - right, 0.28))
}
fn spread(x: Vec3, tips: Pair, palms: Option<Pair>, lucia: bool) -> Pair {
    let centre = mid(tips);
    // Finger21 is the middle finger root on these rigs. Widen the grip
    // until the palm clears the side wall or the pad runs out of reach.
    let edge = if lucia { 0.011 } else { 0.010 };
    let to_stick = STICK_X - (tips[1] - tips[0]).dot(x) * 0.5;
    let bias = palms.map_or(0., |[l, r]| {
        let half_width = (r - l).dot(x) * 0.5 + to_stick;
        (SHELL_X + 0.010 - half_width).clamp(0., edge)
    });
    core::array::from_fn(|i| {
        let out = if i == 0 { -x } else { x };
        let delta = centre + out * (STICK_X + bias) - tips[i];
        let lateral = out * delta.dot(out);
        limit(lateral + limit(delta - lateral, 0.017), MAX_REACH)
    })
}
// Clearance at the curled middle, ring and little fingers in the resulting
// grip. The centre cover, rubber rails and shoulders have different depths.
// A positive value is how far the back of the case still overlaps the skin.
fn underside(at: Vec3, [x, y, z]: [Vec3; 3], fingers: Fingers, lucia: bool) -> (f32, u8) {
    let radius = if lucia { 0.007 } else { 0.0085 };
    let mut count = 0;
    let mut worst = -f32::INFINITY;
    for [left, right] in fingers.into_iter().flatten() {
        let mut overlap = -f32::INFINITY;
        for (side, v) in [(-1., left - at), (1., right - at)] {
            let lateral = v.dot(x) * side;
            let forward = v.dot(y);
            let height = v.dot(z);
            if !(0.005..=SHELL_X).contains(&lateral)
                || !(-0.076..=0.060).contains(&forward)
                || !(-0.080..=0.020).contains(&height)
            {
                overlap = f32::NAN;
                break;
            }
            let depth = if lateral >= 0.055 {
                // Rubber cheeks rise towards the shoulder switches.
                0.032 - 0.012 * ((forward - 0.025) / 0.014).clamp(0., 1.)
            } else if forward >= 0.038 {
                0.032 // folded carrying strap
            } else {
                0.028 // module bay and battery cover
            };
            overlap = overlap.max(height + depth + radius);
        }
        if overlap.is_finite() {
            count += 1;
            worst = worst.max(overlap);
        }
    }
    (worst, count)
}

// A closed hand can touch the side of a stick while the heel and fingers
// sit lower. Only use this contact if the palm is outboard, all three
// supporting fingers are present and the grip really is too shallow.
fn cup_depth(tips: Pair, fingers: Fingers, z: Vec3, lucia: bool) -> f32 {
    let [Some(middle), Some(ring), Some(little)] = fingers else {
        return 0.;
    };
    let curl = (mid(middle) - mid(little)).dot(z);
    if !(0.015..0.055).contains(&curl) {
        return 0.;
    }
    // Allow for the knurled stick, the rubber cheek and the finger pad.
    let gap = (mid(tips) - mid(ring)).dot(z);
    if !(0.040..0.080).contains(&gap) {
        return 0.;
    }
    // About 4 mm of pad compression at a comfortable hold.
    (0.080 - gap).min(if lucia { LUCIA_DROP } else { 0.009 })
}

fn solve(
    origin: Vec3,
    tips: Pair,
    wrists: Pair,
    palms: Option<Pair>,
    fingers: Fingers,
    lucia: bool,
    adjust: bool,
) -> Option<Plan> {
    if !pair_ok(tips, origin, 0.025, 0.185)
        || !pair_ok(wrists, origin, 0.108, 0.345)
        || (0..2).any(|i| !(0.045..0.196).contains(&wrists[i].distance(tips[i])))
    {
        return None;
    }
    let ahead = Vec3::new(0., 1., 0.);
    let x = grip_axis(tips, wrists, adjust)?;
    let flat = unit(ahead - x * x.y)?;
    let palms = palms.filter(|v| pair_ok(*v, origin, 0.085, 0.300));
    let by = if adjust {
        spread(x, tips, palms, lucia)
    } else {
        [Vec3::ZERO; 2]
    };
    // When the centre of the pad lands outboard of the stick, seat the
    // cap a little more firmly into the inner part of the pad.
    let outside = (tips[1] + by[1] - tips[0] - by[0]).dot(x) * 0.5 - STICK_X;
    let seat = (outside * 0.5).clamp(0., 0.003);

    // A flatter screen gives the heels of the hands room at the back.
    // Pivot about the caps, with a few degrees of play for finger curl.
    let (s, c) = if lucia {
        (0.24192190, 0.97029573) // 14 degrees
    } else {
        (0.25881904, 0.96592583) // 15 degrees
    };
    let resting = flat * c + cross(x, flat) * s;
    let normal = cross(x, resting);
    let drop = if adjust
        && palms.is_some()
        && outside > 0.006
        && fingers
            .iter()
            .all(|pair| pair.is_some_and(|p| pair_ok(p, origin, 0.020, 0.235)))
    {
        cup_depth(tips, fingers, normal, lucia)
    } else {
        0.
    };
    let wrap = wrap_amount(drop, lucia);
    let bias = palms.map_or(0., |roots| {
        ((mid(tips) - mid(roots)).dot(x) * 0.25).clamp(-0.0015, 0.0015)
    });
    // The arm solver opens the thumb line as it reaches. Lucia's thumbs
    // also move towards the antenna. Start them just behind the sticks
    // and seat her heels on the rounded shell above the rubber rails.
    let (edge, offset, reach, heel_depth) = if lucia {
        (0.0075, bias * 0.5, -0.002, 0.019)
    } else {
        (0.0085, bias, 0.002, 0.033)
    };
    let mut best = None;
    let mut score = f32::INFINITY;
    let mut supports = 0;
    for slope in [0., -0.045, 0.045, -0.09, 0.09, -0.135, -0.18, -0.225, -0.27] {
        if slope < -0.09 && wrap == 0. {
            break;
        }
        let y = unit(resting + normal * slope)?;
        let z = unit(cross(x, y))?;
        let axes = [x, y, z];
        let centre = mid(tips) - pad_offset(axes) - y * (wrap * reach);
        if centre.distance(origin) > 0.092 {
            continue;
        }
        let at = origin + limit(centre - origin, 0.061);
        let moved: Pair = core::array::from_fn(|i| {
            let side = if i == 0 { -1. } else { 1. };
            let lateral = offset + side * (edge - outside);
            limit(by[i] - z * drop + x * (lateral * wrap), MAX_REACH)
        });
        let goals = [wrists[0] + moved[0], wrists[1] + moved[1]];
        let adjusted = fingers.map(|pair| pair.map(|[l, r]| [l + moved[0], r + moved[1]]));
        let (overlap, count) = underside(at, axes, adjusted, lucia);
        // Seat the heel level with the underside. Pivot around the
        // controls instead of trying to open a closed hand by lifting
        // the stick through the thumb.
        let heel = (mid(goals) - at).dot(z) - MAX_LIFT;
        let heel_error = (heel + heel_depth).abs();
        // Don't win a comparison by rotating a joint out of the valid range.
        let cost = overlap.max(0.) + slope.abs() * 0.009 + wrap * heel_error;
        if count > supports || (count == supports && cost < score) {
            supports = count;
            score = cost;
            // A tilted resting hand or a reach limit can leave one thumb
            // lower than the other. The lower pad limits the rise.
            let headroom = (0..2)
                .map(|i| (tips[i] + moved[i] - at).dot(z) - (PAD_Z - MAX_LIFT - drop))
                .fold(MAX_LIFT, f32::min);
            let lift = overlap.clamp(seat, MAX_LIFT).min(headroom.max(0.));
            best = Some((at + z * lift, axes, lift, goals));
        }
    }
    let (at, axes, lift, goals) = best?;
    let contacts = pad_targets(at, axes, drop, lift, lucia);
    Some(Plan {
        anchor: origin,
        at,
        axes,
        contacts,
        wrists,
        goals,
        before: mm_error(tips, contacts),
        lift,
        drop,
        min_pad_z: if lucia { LUCIA_MIN_PAD_Z } else { 0.0325 },
        supports,
    })
}

// A quiet frame can occur even after a minute of successful IK. Keep
// the fixed target through pauses. Shorten the blend only after the
// hands have stayed inside the grips for longer than the initial blend.
#[derive(Default)]
struct Reach {
    weak_since: Option<u32>,
    invalid_since: Option<u32>,
    recovering: bool,
}
impl Reach {
    // Never submit a target on a bad sample. A dropped joint during a
    // clip renewal must not disqualify the remaining minutes of a hold.
    fn invalid(&mut self, now: u32) -> bool {
        let since = *self.invalid_since.get_or_insert(now);
        now.wrapping_sub(since) >= 250
    }
    fn observe(&mut self, now: u32, responsive: bool) {
        self.invalid_since = None;
        if responsive {
            self.weak_since = None;
            if self.recovering {
                zrox::log!("Boxer: both hands reached the grips again");
                self.recovering = false;
            }
        } else {
            let since = *self.weak_since.get_or_insert(now);
            if !self.recovering && now.wrapping_sub(since) >= 350 {
                self.recovering = true;
                zrox::log!("Boxer: weak reach, restoring the original targets");
            }
        }
    }
}

pub(super) struct Hands {
    wrist: Tags,
    distal: Tags,
    end: Tags,
    prev: Tags,
    palm: Tags,
    middle: Tags,
    ring: Tags,
    little: Tags,
    lucia: bool,
    standard: bool,
    reach: Reach,
    pending: Option<Pair>,
    plan: Option<Plan>,
    passive: Option<Plan>,
    marker: Vec3,
    samples: u8,
    settling: Settling,
    settled: u32,
    disabled: bool,
    checked: bool,
    recorded: bool,
}
impl Hands {
    pub fn resolve(game: &Game<'_>, ped: ScriptHandle, model: u64, choice: u64) -> Self {
        let find = |l, r| pose::resolve_pair(game, ped, l, r);
        let h = Self {
            wrist: find("SKEL_L_Hand", "SKEL_R_Hand"),
            distal: find("SKEL_L_Finger02", "SKEL_R_Finger02"),
            end: find("SKEL_L_Finger03", "SKEL_R_Finger03"),
            prev: find("SKEL_L_Finger01", "SKEL_R_Finger01"),
            palm: find("SKEL_L_Finger21", "SKEL_R_Finger21"),
            middle: find("SKEL_L_Finger22", "SKEL_R_Finger22"),
            ring: find("SKEL_L_Finger32", "SKEL_R_Finger32"),
            little: find("SKEL_L_Finger42", "SKEL_R_Finger42"),
            lucia: model == pose::LUCIA,
            standard: choice == 1,
            reach: Reach::default(),
            pending: None,
            plan: None,
            passive: None,
            marker: Vec3::ZERO,
            samples: 0,
            settling: Settling::default(),
            settled: 0,
            disabled: WRIST_FIT.load(Ordering::Relaxed) != 1,
            checked: false,
            recorded: false,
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
    // Called only after we have submitted the pose for this frame.
    pub fn drive(
        &mut self,
        game: &Game<'_>,
        ped: ScriptHandle,
        radio: &super::Prop,
    ) -> super::Step {
        if let Some(points) = self.pending.take() {
            if !pose::hand_contacts(game, ped, radio.handle()?, self.reach.recovering, points) {
                self.disabled = true;
                zrox::log!("Boxer: radio target unavailable, keeping passive fit");
            }
        }
        Ok(())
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
        self.pending = None;
        if !self.standard {
            return raw;
        }
        let frame = Frame {
            p,
            x: cross(f, Vec3::UP),
            y: f,
        };
        let marker = frame.local(raw.at);
        let origin = nominal(marker, raw.span, self.lucia);
        raw.at = frame.world(origin);
        // PH separation tells us when the original clip has closed. Once
        // reaching, it is expected to change. Check the actual joints then.
        if age < 730 || (self.plan.is_none() && raw.span > 0.002) {
            self.settling.start = None;
            return raw;
        }
        if self.checked && self.plan.is_none() {
            return raw;
        }
        let read =
            |tags: Tags| pose::pair_coords(game, ped, tags?).map(|q| q.map(|v| frame.local(v)));
        let wrists = read(self.wrist);
        let (thumb_distal, thumb_base) =
            if !self.checked || report || !self.disabled || !self.recorded {
                (read(self.distal), read(self.prev))
            } else {
                (None, None)
            };
        let tips = thumb_distal.and_then(|d| pads(d, read(self.end), thumb_base));
        let mut palms = None;
        if !self.checked {
            if let (Some(t), Some(w)) = (tips, wrists) {
                if !self.settling.ready(age, [origin, t[0], t[1], w[0], w[1]]) {
                    return raw;
                }
                palms = read(self.palm);
                self.marker = marker;
                let fingers = [read(self.middle), read(self.ring), read(self.little)];
                // Both fits come from the same unmodified hands. If the
                // clip ignores a request the casing must fit the original
                // thumbs, not the positions we hoped to get.
                self.passive = solve(origin, t, w, palms, fingers, self.lucia, false);
                if !self.disabled {
                    self.plan = solve(origin, t, w, palms, fingers, self.lucia, true);
                    if let Some(plan) = &mut self.plan {
                        let tags =
                            pose::resolve_pair(game, ped, "SKEL_L_Finger13", "SKEL_R_Finger13");
                        if let Some(index) = read(tags) {
                            plan.tuck_index(t, index);
                        }
                    }
                }
                if self.plan.is_none() {
                    self.plan = self.passive;
                    self.disabled = true;
                }
            } else {
                self.settling.start = None;
            }
            self.checked = self.plan.is_some() || age > 3000;
            if let Some(q) = self.plan {
                self.settled = age;
                self.disabled |= (0..2).all(|i| q.goals[i].distance(q.wrists[i]) < 0.002);
                zrox::log!(
                    "Boxer: underside pairs={} lift={:.1}mm hand drop={:.1}mm stick spacing={:.1}mm, wrist targets enabled={}",
                    q.supports,
                    q.lift * 1000.,
                    q.drop * 1000.,
                    STICK_X * 2000.,
                    !self.disabled
                );
                zrox::log!("Boxer: calibrated at {age}ms R/F/U={:.0}/{:.0}/{:.0}mm, mean thumb miss={:.1}mm, wrist targets={:.1}/{:.1}mm",
                  q.at.x*1000.,q.at.y*1000.,q.at.z*1000.,q.before,q.goals[0].distance(q.wrists[0])*1000.,q.goals[1].distance(q.wrists[1])*1000.);
            } else if self.checked {
                zrox::log!("Boxer: using pilot-specific grip offsets");
            }
        }
        let Some(q) = (if self.disabled {
            self.passive
        } else {
            self.plan
        }) else {
            return raw;
        };
        let elapsed = age.wrapping_sub(self.settled);
        // After a failed request the prop markers may still be blending
        // out independently. Track common motion of the wrists instead.
        let shift = if self.disabled {
            wrists.map_or(Vec3::ZERO, |w| mid(w) - mid(q.wrists))
        } else {
            Vec3::ZERO
        };
        let safe = shift.length() < 0.095
            && wrists.is_some_and(|w| {
                (0..2).all(|i| {
                    let v = w[i] - shift;
                    v.distance(q.wrists[i]) < 0.055 && v.distance(q.goals[i]) < 0.045
                })
            });
        let reaching = elapsed.saturating_sub(160);
        if !self.disabled && elapsed >= 160 && (self.samples < 6 || (report && elapsed < 1400)) {
            self.samples = self.samples.saturating_add(1);
            if let (Some(w), Some(t)) = (wrists, tips) {
                let [l, r] = [0, 1].map(|i| (w[i] - q.wrists[i]) * 1000.);
                zrox::log!("Boxer: radio reach {reaching}ms PH={:.0}mm wrist delta L={:.1}/{:.1}/{:.1} R={:.1}/{:.1}/{:.1}mm thumb miss={:.1}mm",
                    raw.span * 1000.,l.x,l.y,l.z,r.x,r.y,r.z,mm_error(t,q.contacts));
            }
        }
        if !self.disabled && elapsed >= 160 {
            let check = wrists
                .filter(|_| safe)
                .ok_or("wrist out of range")
                .and_then(|v| {
                    let responsive = q.response(v, reaching)?;
                    let slack = if reaching < 200 { 19. } else { 7. };
                    if tips.is_none_or(|t| mm_error(t, q.contacts) > q.before + slack) {
                        return Err("lost thumb contact");
                    }
                    Ok(responsive)
                });
            match check {
                Ok(responsive) => {
                    self.reach.observe(reaching, responsive);
                    self.pending = Some(q.offsets(self.marker));
                }
                Err(reason) if self.reach.invalid(reaching) => {
                    self.disabled = true;
                    zrox::log!("Boxer: wrist adjustment stopped ({reason}), keeping passive fit");
                }
                Err(_) => {}
            }
        }
        if safe || !self.disabled {
            // Ease into the fit without remeasuring after a clip renewal.
            let t = (elapsed as f32 / 150.).min(1.);
            let w = t * t * (3. - 2. * t);
            raw.at = frame.world(q.anchor + (q.at + shift - q.anchor) * w);
            let [right, antenna, _] = q.axes.map(|v| frame.rotate(v));
            let x = unit(raw.basis[0] * (1. - w) + right * w).unwrap_or(right);
            let z = unit(cross(x, raw.basis[1] * (1. - w) + antenna * w)).unwrap_or(raw.basis[2]);
            raw.basis = [x, cross(z, x), z];
        }
        let sample = !self.recorded && safe && elapsed >= 1200;
        if report || sample {
            // Measure the pose actually submitted, including blending and fallback.
            let centre = frame.local(raw.at);
            let axes = raw.basis.map(|axis| frame.project(axis));
            let placed = pad_targets(centre, axes, q.drop, q.lift, self.lucia);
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
                    "Boxer: pad target minus thumbs R/F/U={:.1}/{:.1}/{:.1}mm",
                    error.x,
                    error.y,
                    error.z
                );
            }
            let fingers = [read(self.middle), read(self.ring), read(self.little)];
            let (overlap, count) = underside(centre, axes, fingers, self.lucia);
            if count > 0 {
                zrox::log!(
                    "Boxer: measured underside pairs={count} estimated clearance={:.1}mm",
                    -overlap * 1000.
                );
            }
            if let Some(w) = wrists {
                let depths = w.map(|v| (v - centre).dot(axes[2]) * 1000.);
                zrox::log!(
                    "Boxer: heel Z L/R={:.1}/{:.1}mm recovering={}",
                    depths[0],
                    depths[1],
                    self.reach.recovering
                );
            }
            // A single settled sample for comparing the real grip from
            // either side. Coordinates are in radio space, in millimetres.
            if sample {
                self.recorded = true;
                let [x, y, _] = axes;
                zrox::log!(
                    "Boxer: seated axes X={:.4}/{:.4}/{:.4} Y={:.4}/{:.4}/{:.4}",
                    x.x,
                    x.y,
                    x.z,
                    y.x,
                    y.y,
                    y.z
                );
                // Some skeletons only expose the previous joint. Read the
                // chain once for checking which joints sit behind the grips.
                let joint = |l, r| {
                    read(pose::resolve_pair(game, ped, l, r))
                        .filter(|v| v.iter().all(|p| p.distance(centre) < 0.26))
                };
                for (name, pair) in [
                    ("thumb", tips),
                    ("thumb base", thumb_base),
                    ("thumb distal", thumb_distal),
                    ("wrist", wrists),
                    ("knuckle", joint("SKEL_L_Finger20", "SKEL_R_Finger20")),
                    ("index", joint("SKEL_L_Finger12", "SKEL_R_Finger12")),
                    ("index end", joint("SKEL_L_Finger13", "SKEL_R_Finger13")),
                    ("middle base", palms),
                    ("middle", fingers[0]),
                    ("middle end", joint("SKEL_L_Finger23", "SKEL_R_Finger23")),
                    ("ring base", joint("SKEL_L_Finger31", "SKEL_R_Finger31")),
                    ("ring", fingers[1]),
                    ("ring end", joint("SKEL_L_Finger33", "SKEL_R_Finger33")),
                    ("little base", joint("SKEL_L_Finger41", "SKEL_R_Finger41")),
                    ("little", fingers[2]),
                    ("little end", joint("SKEL_L_Finger43", "SKEL_R_Finger43")),
                ] {
                    if let Some([l, r]) = pair {
                        let local = |v: Vec3| axes.map(|axis| (v - centre).dot(axis) * 1000.);
                        let [lx, ly, lz] = local(l);
                        let [rx, ry, rz] = local(r);
                        zrox::log!(
                            "Boxer: {name} mm L={lx:.1}/{ly:.1}/{lz:.1} R={rx:.1}/{ry:.1}/{rz:.1}"
                        );
                    }
                }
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
                o + Vec3::new(0., c * 0.012 - s * 0.052, s * 0.012 + c * 0.052),
                0.074,
            );
            let wrists = pair(o + Vec3::new(0., -0.076, -0.025), 0.205);
            let curled = pair(o - Vec3::UP * 0.049, 0.080);
            let q = solve(
                o,
                thumbs,
                wrists,
                None,
                [Some(curled), None, None],
                lucia,
                true,
            )
            .unwrap();
            // Pivoting from the initial clip angle moves the centre,
            // but the two pad targets must stay centred on the hands.
            assert!(q.at.distance(o) < 0.012);
            assert!(mid(q.contacts).distance(mid(thumbs)) < 0.0001);
            assert!((q.before - 13.).abs() < 0.1);
            assert_eq!(q.supports, 1);
            assert_eq!(q.lift, 0.);
            for i in 0..2 {
                assert!(wrists[i].distance(q.goals[i]) <= MAX_REACH + 1e-6);
                assert!((thumbs[i] + (q.goals[i] - wrists[i])).distance(q.contacts[i]) < 0.0001);
            }
            assert!(q.goals[0].x < wrists[0].x && q.goals[1].x > wrists[1].x);
        }
    }
    #[test]
    fn stock_grip_fits_both_observed_spans_without_chasing_the_lift() {
        // Recorded widths, synthetic finger depths in the radio frame.
        for (lucia, tw, ww, pw) in [
            (true, 0.073, 0.153, 0.146),
            (true, 0.074, 0.153, 0.147),
            (false, 0.079, 0.164, 0.174),
        ] {
            let o = Vec3::new(-0.014, 0.38, 0.28);
            let tips = pair(o + Vec3::new(0., -0.008, 0.053), tw);
            let wrists = pair(o + Vec3::new(0., -0.085, -0.020), ww);
            let palms = pair(o, pw);
            let run = |fingers, active| {
                solve(o, tips, wrists, Some(palms), fingers, lucia, active).unwrap()
            };
            let passive = run([None; 3], false);
            assert_eq!(mm_error(passive.goals, wrists), 0.);
            let base = run([None; 3], true);
            let [x, y, z] = base.axes;
            let centre = mid(tips) - pad_offset(base.axes);
            // Simulate a curl 3 mm into each rubber grip, in the new location.
            let radius = if lucia { 0.007 } else { 0.0085 };
            let reach = base.goals[1] - wrists[1];
            let finger = pair(
                centre + y * 0.012 - z * (0.029 + radius),
                0.140 - reach.x * 2.,
            );
            let fit = run([Some(finger); 3], true);
            assert_eq!(fit.supports, 3);
            assert!((fit.lift - 0.003).abs() < 0.0001);
            assert!((width(fit.contacts) - 0.100).abs() < 0.0001);
            assert!(cross(x, y).dot(z) > 0.9999);
            let mut moved = finger;
            for i in 0..2 {
                let by = fit.goals[i] - wrists[i];
                assert!(by.dot(z).abs() < 1e-6 && by.dot(y).abs() < 1e-6);
                assert!(by.length() < MAX_REACH);
                // The contact can sit on the inner edge of the pad. Check
                // against the physical cap, not the centred pad estimate.
                let cap = fit.contacts[i] - z * PAD_HEIGHT;
                assert!((tips[i] + by).distance(cap) < 0.012);
                assert!((palms[i] + by - fit.at).dot(x).abs() > SHELL_X);
                moved[i] = moved[i] + by;
            }
            let (overlap, n) = underside(fit.at, fit.axes, [Some(moved), None, None], lucia);
            assert_eq!(n, 1);
            assert!(overlap.abs() < 0.0001);
            let bad = [Some([o * f32::NAN, o]), Some([Vec3::ZERO; 2]), None];
            let ignored = run(bad, true);
            assert_eq!(ignored.supports, 0);
            assert!(ignored.at.distance(base.at) < 1e-6);
        }
    }
    #[test]
    fn tilt_relaxes_the_worst_curl_and_preserves_stick_contact() {
        let o = Vec3::new(0., 0.34, 0.26);
        let tips = pair(o + Vec3::new(0., -0.008, 0.053), 0.079);
        let w = pair(o + Vec3::new(0., -0.075, -0.025), 0.164);
        let check = |f| solve(o, tips, w, None, [None, None, f], false, true).unwrap();
        let start = check(None);
        let [_, y, z] = start.axes;
        let fingers = pair(mid(tips) - y * 0.046 - z * 0.085, 0.116);
        let q = check(Some(fingers));
        assert!(q.axes[1].z < y.z && q.lift < 0.006);
        assert!(q.at.distance(start.at) < 0.01);
        assert!(q.response(w, 300).is_ok());
        assert_eq!(q.response(w, 900), Ok(false));
        assert_eq!(q.response([q.goals[0], w[1]], 900), Ok(false));
        assert_eq!(q.response(q.goals, 90_000), Ok(true));
        assert!(q.response([q.goals[1], q.goals[0]], 30).is_err());
    }
    #[test]
    fn skewed_wrist_line_and_closed_fingers_do_not_push_caps_through_thumbs() {
        let o = Vec3::new(0., 0.38, 0.31);
        for lucia in [true, false] {
            let tw = if lucia { 0.074 } else { 0.080 };
            let ww = if lucia { 0.154 } else { 0.164 };
            let offset = if lucia { 0.008 } else { 0.019 };
            let mut t = pair(o + Vec3::UP * 0.044, tw);
            t[1] = t[1] + Vec3::new(0., 0.011, 0.005);
            let wrists = pair(o + Vec3::new(-offset, -0.084, -0.029), ww);
            let near_wrist = pair(mid(wrists) + Vec3::new(0., 0.021, 0.004), ww);
            let bent = pair(o + Vec3::new(0., 0.025, -0.009), 0.073);
            let plan = |active| {
                solve(
                    o,
                    t,
                    wrists,
                    Some(near_wrist),
                    [Some(bent); 3],
                    lucia,
                    active,
                )
                .unwrap()
            };
            let active = plan(true);
            let passive = plan(false);
            let [x, y, z] = active.axes;
            assert!(cross(x, y).dot(z) > 0.999);
            assert_eq!(passive.goals, wrists);
            assert!(active.lift <= MAX_LIFT && passive.lift <= MAX_LIFT);
            for i in 0..2 {
                assert!((t[i] - passive.at).dot(passive.axes[2]) >= 0.045);
                let by = active.goals[i] - wrists[i];
                let at = t[i] + by - active.at;
                let side = if i == 0 { -1. } else { 1. };
                assert!((at.dot(x) - side * STICK_X).abs() < 0.0111);
                assert!((at.dot(y) - 0.012).abs() < 0.002);
                assert!(at.dot(z) >= 0.045);
                assert!(by.length() <= MAX_REACH + 1e-6);
                assert!((active.goals[i] - active.at).dot(x) * side > SHELL_X);
            }
            // Allow a short blending error, never a large arm excursion.
            let mut blend = wrists;
            blend[0] = blend[0] + (wrists[0] - active.goals[0]) * 0.6;
            assert!(active.response(blend, 50).is_ok());
            assert!(active.response(blend, 400).is_err());
            blend[0] = wrists[0] + Vec3::UP * 0.085;
            assert!(active.response(blend, 50).is_err());
        }
    }
    #[test]
    fn brief_dropouts_do_not_latch_or_accumulate() {
        let mut r = Reach::default();
        r.observe(83_000, false);
        r.observe(83_033, true);
        r.observe(84_000, false);
        assert!(!r.recovering);
        r.observe(84_360, false);
        assert!(r.recovering);
        r.observe(84_450, true);
        assert!(!r.recovering && r.weak_since.is_none());
    }
    #[test]
    fn invalid_samples_must_be_consecutive() {
        let mut r = Reach::default();
        assert!(!r.invalid(5_000));
        r.observe(5_050, true);
        assert!(!r.invalid(9_000));
        assert!(!r.invalid(9_150));
        assert!(r.invalid(9_250));
    }
    #[test]
    fn curl_seats_the_heel_below_the_shell_without_resizing() {
        for lucia in [true, false] {
            let o = Vec3::new(0., 0.4, 0.31);
            let t = pair(o + Vec3::UP * 0.048, 0.074);
            let w = pair(o + Vec3::new(0., -0.078, -0.021), 0.155);
            let root = pair(o, 0.135);
            let curled =
                [0.004, -0.009, -0.023].map(|z| Some(pair(o + Vec3::new(0., 0.022, z), 0.068)));
            let active = solve(o, t, w, Some(root), curled, lucia, true).unwrap();
            let plain = solve(o, t, w, Some(root), [None; 3], lucia, true).unwrap();
            assert_eq!(plain.drop, 0.);
            if lucia {
                assert!((active.drop - 0.006).abs() < 1e-6);
            } else {
                assert!(active.drop >= 0.008);
            }
            let [x, _, z] = active.axes;
            assert!((width(contacts(active.at, active.axes)) - 0.100).abs() < 0.0001);
            for i in 0..2 {
                let hand = active.goals[i] - active.at;
                assert!(hand.dot(x).abs() > SHELL_X);
                let heel_limit = if lucia { -0.015 } else { -0.025 };
                assert!(hand.dot(z) < heel_limit);
                assert!(hand.dot(z) < (plain.goals[i] - plain.at).dot(plain.axes[2]) - 0.010);
                let thumb = t[i] + (active.goals[i] - w[i]);
                assert!(thumb.distance(active.contacts[i]) < 0.005);
            }
        }
    }
    #[test]
    fn tuck_only_lowers_the_hand_crossing_the_panel() {
        let o = Vec3::new(0., 0.4, 0.31);
        let t = pair(o + Vec3::UP * 0.048, 0.074);
        let w = pair(o + Vec3::new(0., -0.078, -0.021), 0.155);
        let fingers =
            [0.004, -0.009, -0.023].map(|z| Some(pair(o + Vec3::new(0., 0.022, z), 0.068)));
        let mut plan = solve(o, t, w, Some(pair(o, 0.135)), fingers, false, true).unwrap();
        let [x, y, z] = plan.axes;
        let initial = plan.goals;
        let index = core::array::from_fn(|i| {
            let (side, h) = if i == 0 { (-1., 0.016) } else { (1., -0.026) };
            plan.at + x * (side * 0.054) + y * 0.042 + z * h - (initial[i] - w[i])
        });
        plan.tuck_index(t, index);
        let by = initial[0] - plan.goals[0];
        assert!(by.dot(z) > 0.002 && by.length() <= 0.00301);
        assert_eq!(initial[1], plan.goals[1]);
        assert!((t[0] + (plan.goals[0] - w[0]) - plan.at).dot(z) >= 0.03249);
    }
    #[test]
    fn lucia_keeps_both_thumbs_by_the_caps_when_the_index_fingers_curl() {
        let o = Vec3::new(0., 0.35, 0.26);
        let t = pair(o + Vec3::UP * 0.050, 0.074);
        let w = pair(o + Vec3::new(-0.005, -0.076, -0.018), 0.153);
        let palms = pair(o + Vec3::new(-0.007, -0.005, -0.002), 0.131);
        let fingers =
            [0.009, -0.006, -0.020].map(|h| Some(pair(o + Vec3::new(0., 0.022, h), 0.068)));
        let mut q = solve(o, t, w, Some(palms), fingers, true, true).unwrap();
        let [x, y, z] = q.axes;
        let index = pair(o + Vec3::new(0., 0.032, 0.030), 0.063);
        q.tuck_index(t, index);
        for (i, sign) in [(0, -1.), (1, 1.)] {
            let shift = q.goals[i] - w[i];
            let pad = t[i] + shift - q.at;
            let cap = x * (sign * 0.050) + y * 0.012 + z * 0.045;
            assert!(pad.dot(z) >= 0.03999);
            assert!(pad.distance(cap) < 0.011);
            assert!((q.goals[i] - q.at).dot(x) * sign > 0.090);
            assert!((fingers[2].unwrap()[i] + shift - q.at).dot(z) < -0.025);
        }
    }
    #[test]
    fn rejects_unusable_joints_and_limits_large_reaches() {
        let o = Vec3::new(0., 0.34, 0.26);
        let w = pair(o + Vec3::new(0., -0.07, -0.02), 0.191);
        let check = |t, ws| solve(o, t, ws, None, [None; 3], true, true);
        assert!(check([o, o], w).is_none());
        assert!(check(pair(o, 0.10), [w[1], w[0]]).is_none());
        assert!(check(pair(o, 0.1), [w[1] * f32::NAN, w[0]]).is_none());
        let q = check(pair(o + Vec3::UP * 0.050, 0.038), w).unwrap();
        for i in 0..2 {
            assert!(q.goals[i].distance(w[i]) <= MAX_REACH + 1e-6);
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
