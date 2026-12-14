//! A rigid head-mounted prop with the origin between the eyes. Read the
//! pilot's current joints on the home thread. No wardrobe mutation.
use super::{
    fit::{cross, unit},
    forward, gear, model, pose, DeathState, Game, Player, Prop, ScriptHandle, Step, Stream, Vec3,
    VISOR,
};
use zrox_rt::hash::joaat;

const HEAD: u32 = joaat("SKEL_Head");
const NOSE: u32 = joaat("FACIAL_C_Nose");
const STEP: f32 = 0.08;
type Axes = [Vec3; 3];
type Eyes = [Vec3; 2];

fn eyes_ok([l, r]: Eyes, pilot: Vec3, f: Vec3) -> bool {
    let d = r - l;
    let offset = l + d * 0.5 - pilot;
    (0.042..0.090).contains(&d.length())
        && d.dot(cross(f, Vec3::UP)) > 0.025
        && (0.30..0.99).contains(&offset.z)
        && offset.length() < 1.08
}

// The local axis names differ between rigs. Identify the head's forward
// axis by its direction at acquisition, then keep that signed axis through
// the head dip. Eye *positions* supply roll, never eyeball rotations.
fn pick(a: Axes, desired: Vec3) -> (usize, f32) {
    let mut best = (0, 0.0_f32);
    for (i, v) in a.iter().enumerate() {
        let dot = v.dot(desired);
        if dot.abs() > best.1.abs() {
            best = (i, dot);
        }
    }
    (best.0, if best.1 < 0. { -1. } else { 1. })
}
fn axes(o: Vec3, points: Axes) -> Option<Axes> {
    let mut a = points;
    for v in &mut a {
        let d = *v - o;
        if !(0.055..0.106).contains(&d.length()) {
            return None;
        }
        *v = unit(d)?;
    }
    (cross(a[0], a[1]).dot(a[2]).abs() > 0.97).then_some(a)
}
#[derive(Default)]
struct Align {
    axis: Option<(usize, f32)>,
    side: Option<(usize, f32)>,
    eye_offset: Option<Vec3>,
}
impl Align {
    fn fit(
        &mut self,
        p: Vec3,
        f: Vec3,
        lucia: bool,
        eyes: Option<Eyes>,
        head: Option<Vec3>,
        basis: Option<Axes>,
        nose: Option<Vec3>,
    ) -> Option<(Vec3, Axes)> {
        let eyes = eyes.filter(|v| eyes_ok(*v, p, f));
        let head = head.filter(|v| (0.30..0.96).contains(&(v.z - p.z)) && v.distance(p) < 1.);
        let mid = eyes.map(|[l, r]| l + (r - l) * 0.5);
        let across = unit(cross(f, Vec3::UP))?;
        let hint = f * 0.94 - Vec3::UP * 0.342;
        let (lateral, front) = if let Some(a) = basis.filter(|_| head.is_some()) {
            let (i, s) = *self.axis.get_or_insert_with(|| pick(a, hint));
            let (j, t) = *self.side.get_or_insert_with(|| pick(a, across));
            (a[j] * t, a[i] * s)
        } else {
            // If only the eye pair is exported, use the bridge of the nose
            // as a pitch cue and reject distant or missing facial joints.
            let dir = nose
                .zip(mid)
                .map(|(n, m)| n - m)
                .filter(|d| d.dot(f) > 0.007 && d.length() < 0.070)
                .and_then(|d| unit(d + Vec3::UP * 0.012))
                .map_or(hint, |v| v * 0.60 + hint * 0.40);
            (across, dir)
        };
        let x = unit(eyes.map_or(lateral, |[l, r]| r - l))?;
        let z = unit(cross(x, front))?;
        let y = unit(cross(z, x))?;
        if y.dot(f) < 0.12 || z.z < 0.12 || x.dot(across) < 0.20 {
            return None;
        }
        // Boxer 3 reported valid head axes but no usable eye pair on both
        // pilots. Keep the brow in contact and clear the lower cheek. Apply
        // the correction in head space so it follows the downward head dip.
        let trim = if lucia {
            y * 0.002 + z * 0.001
        } else {
            y * 0.004 + z * 0.004
        };
        let at = trim
            + if let Some(m) = mid {
                if let Some(h) = head.filter(|_| basis.is_some()) {
                    let d = m - h;
                    if d.length() < 0.18 {
                        self.eye_offset = Some(Vec3::new(d.dot(x), d.dot(y), d.dot(z)));
                    }
                }
                // The face seal is behind the lenses. Allow a few mm of pad
                // compression and seat the smaller face a little lower.
                if lucia {
                    m + y * 0.010 - z * 0.003
                } else {
                    m + y * 0.012
                }
            } else if let (Some(d), Some(h), Some(_)) = (self.eye_offset, head, basis) {
                let eyes = h + x * d.x + y * d.y + z * d.z;
                if lucia {
                    eyes + y * 0.010 - z * 0.003
                } else {
                    eyes + y * 0.012
                }
            } else {
                // Lower facial LOD may not expose eyes. Use the head pivot.
                let (reach, rise) = if lucia {
                    (0.090, 0.049)
                } else {
                    (0.097, 0.055)
                };
                head? + y * reach + z * rise
            };
        (at.is_finite() && at.distance(p) < 1.10).then_some((at, [x, y, z]))
    }
}

struct Mount {
    ped: ScriptHandle,
    addr: usize,
    model: u64,
    since: u32,
    next_log: u32,
    stream: Stream,
    head: bool,
    nose: bool,
    eyes: [Option<[u32; 2]>; 2],
    align: Align,
}
impl Mount {
    fn begin(
        game: &Game<'_>,
        me: &Player<'_>,
        ped: ScriptHandle,
        model: u64,
        now: u32,
        parked: Option<Prop>,
    ) -> Self {
        let has = |tag| gear::bone_index(game, ped, tag).is_some_and(|i| i >= 0);
        let eyes = [
            pose::resolve_pair(game, ped, "FACIAL_L_Eyeball", "FACIAL_R_Eyeball"),
            pose::resolve_pair(game, ped, "FB_L_Eye", "FB_R_Eye"),
        ];
        let head = has(HEAD);
        let nose = has(NOSE);
        zrox::log!(
            "Visor: pilot={model:#x} head={head} eye pairs={}/{} nose={nose}",
            eyes[0].is_some(),
            eyes[1].is_some()
        );
        let mut stream = Stream::default();
        stream.prop = parked;
        Self {
            ped,
            addr: me.address(),
            model,
            since: now,
            next_log: 0,
            stream,
            head,
            nose,
            eyes,
            align: Align::default(),
        }
    }
    fn update(&mut self, game: &Game<'_>, me: &Player<'_>, now: u32, tracking: bool) -> Step {
        let age = now.wrapping_sub(self.since);
        if !self.stream.prop.as_ref().is_some_and(|v| v.drawn)
            && !self.stream.ready(game, me, age, VISOR)?
        {
            return Ok(());
        }
        let prop = self.stream.prop.as_mut().ok_or("visor unavailable")?;
        if !prop.live() {
            return Err("visor no longer ours");
        }
        // A first-person tracking camera must never look through the shell.
        if tracking {
            return prop.show(game, false);
        }
        let p = me.position().map_err(|_| "lost pilot position")?;
        let f = forward(me.heading().map_err(|_| "lost pilot heading")?);
        let ped = self.ped;
        let eye = self
            .eyes
            .iter()
            .flatten()
            .find_map(|&pair| pose::pair_coords(game, ped, pair).filter(|v| eyes_ok(*v, p, f)));
        let sample = |v| pose::joint(game, ped, HEAD, v);
        let head = if self.head { sample(Vec3::ZERO) } else { None };
        let basis = head.and_then(|h| {
            axes(
                h,
                [
                    sample(Vec3::new(STEP, 0., 0.))?,
                    sample(Vec3::new(0., STEP, 0.))?,
                    sample(Vec3::UP * STEP)?,
                ],
            )
        });
        let nose = if basis.is_none() && self.nose {
            pose::joint(game, ped, NOSE, Vec3::ZERO)
        } else {
            None
        };
        let placement = self
            .align
            .fit(p, f, self.model == pose::LUCIA, eye, head, basis, nose);
        if age >= self.next_log {
            self.next_log = age + if age < 2000 { 600 } else { 8000 };
            let at = placement.map_or(p, |v| v.0) - p;
            let tilt = placement.map_or(0., |v| v.1[1].z);
            zrox::log!("Visor: eye span={:.1}mm axes={} forward.z={tilt:.2} origin R/F/U={:.0}/{:.0}/{:.0}mm valid={}",
                eye.map_or(0.,|[l,r]|l.distance(r)*1000.),basis.is_some(),
                at.dot(cross(f,Vec3::UP))*1000.,at.dot(f)*1000.,at.z*1000.,placement.is_some());
        }
        let Some((at, rows)) = placement else {
            return prop.show(game, false);
        };
        // SAFETY: live visor with a finite right-handed frame.
        unsafe { model::place_prop(prop.obj, at, rows) };
        prop.show(game, true)
    }
}
pub struct Headset {
    active: Option<Mount>,
    parked: Option<Prop>,
    blocked: bool,
}
impl Headset {
    pub const fn new() -> Self {
        Self {
            active: None,
            parked: None,
            blocked: false,
        }
    }
    fn park(&mut self, game: &Game<'_>) {
        if let Some(mut m) = self.active.take() {
            self.parked = m.stream.park(game);
        }
        self.blocked = false;
    }
    pub fn unload(&mut self, game: &Game<'_>) {
        self.park(game);
        self.parked = None;
    }
    pub fn tick(
        &mut self,
        game: &Game<'_>,
        me: &Player<'_>,
        want: bool,
        paused: bool,
        tracking: bool,
    ) {
        if !want {
            self.park(game);
            return;
        }
        if paused || self.blocked {
            return;
        }
        let (Ok(ped), Ok(m)) = (me.handle(), me.model()) else {
            self.park(game);
            return;
        };
        let key = m.hash();
        if ped.is_none()
            || !matches!(key, pose::JASON | pose::LUCIA)
            || !matches!(me.death_state(), Ok(DeathState::Alive))
            || game.cutscene_active()
            || !matches!(me.vehicle(), Ok(None))
            || crate::peds::is_ragdoll(game, ped) != Some(false)
        {
            self.park(game);
            return;
        }
        if self
            .active
            .as_ref()
            .is_some_and(|v| v.ped != ped || v.addr != me.address() || key != v.model)
        {
            self.park(game);
        }
        let now = zrox::commands::game_timer(game);
        if self.active.is_none() {
            self.active = Some(Mount::begin(
                game,
                me,
                ped,
                key,
                now,
                self.parked.take().filter(|p| p.live()),
            ));
        }
        if let Some(v) = &mut self.active {
            if let Err(reason) = v.update(game, me, now, tracking) {
                self.unload(game);
                self.blocked = true;
                zrox::log!("Visor: skipped until next flight ({reason})");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stays_at_eye_level_in_both_rigs_through_head_dip_and_lod() {
        let p = Vec3::new(2008., 1595.9, 24.8);
        for lucia in [false, true] {
            for angle in 0..32 {
                let f = forward(angle as f32 * 0.19634954);
                let x = cross(f, Vec3::UP);
                let mut align = Align::default();
                for y in [f, f * 0.8 - Vec3::UP * 0.6, f * 0.6 - Vec3::UP * 0.8] {
                    let z = cross(x, y);
                    let h = p + Vec3::UP * 0.665;
                    let mid = h + y * 0.082 + z * 0.046;
                    let eyes = [mid - x * 0.032, mid + x * 0.032];
                    let rows = axes(h, [h + z * STEP, h - x * STEP, h - y * STEP]).unwrap();
                    let (at, [r, s, t]) = align
                        .fit(p, f, lucia, Some(eyes), Some(h), Some(rows), None)
                        .unwrap();
                    assert!(s.dot(y) > 0.999 && t.dot(z) > 0.999 && r.dot(x) > 0.999);
                    assert!(
                        ((at - mid).dot(z) - if lucia { -0.002 } else { 0.004 }).abs() < 0.0005
                    );
                    let (at2, _) = align
                        .fit(p, f, lucia, None, Some(h), Some(rows), None)
                        .unwrap();
                    assert!(at2.distance(at) < 0.0006);
                }
            }
        }
    }
    #[test]
    fn boxer3_head_only_mount_and_rear_pack() {
        // The actual pilots provided a head frame but neither eye pair.
        let p = Vec3::new(2008., 1595.9, 24.8);
        let f = Vec3::new(0., 1., 0.);
        let x = Vec3::new(1., 0., 0.);
        let y = unit(Vec3::new(0., 0.777, -0.63)).unwrap();
        let z = cross(x, y);
        for (lucia, reach, rise) in [(true, 0.090, 0.049), (false, 0.097, 0.055)] {
            let previous = p + if lucia {
                Vec3::new(0.003, 0.179, 0.497)
            } else {
                Vec3::new(-0.001, 0.186, 0.624)
            };
            let head = previous - y * reach - z * rise;
            let (at, a) = Align::default()
                .fit(p, f, lucia, None, Some(head), Some([z, -x, -y]), None)
                .unwrap();
            let correction = at - previous;
            assert!((correction.dot(a[1]) - if lucia { 0.002 } else { 0.004 }).abs() < 0.0004);
            assert!((correction.dot(a[2]) - if lucia { 0.001 } else { 0.004 }).abs() < 0.0004);
            let pack = at - a[1] * 0.235 + a[2] * 0.017;
            assert!((pack - previous).dot(y) < -0.230);
            assert!((pack - previous).dot(z) < 0.022);
        }
    }
    #[test]
    fn invalid_eye_pairs_never_create_a_floating_visor() {
        let mut a = Align::default();
        let f = Vec3::new(0., 1., 0.);
        let p = Vec3::ZERO;
        assert!(a.fit(p, f, true, Some([p, p]), None, None, None).is_none());
        assert!(a
            .fit(p, f, false, None, Some(p * f32::NAN), None, None)
            .is_none());
        assert!(axes(p, [p, p, p]).is_none());
        assert!(a
            .fit(p, f, true, None, Some(Vec3::UP * 0.62), None, None)
            .is_some());
    }
}
