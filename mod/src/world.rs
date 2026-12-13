//! What the drone can hit, found with the game's own line probes on the game thread. Each call
//! casts rays in 26 directions around the drone and a fan along its velocity, and hands every
//! hit to fpvhost as a small flat disc. fpvhost answers libfpv's own rays (hundreds a second)
//! from those discs between our calls.

use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use zrox::query::{Hits, RayHit};
use zrox::{Entity, EntityKind, Game, ScriptHandle, Vec3};
use zrox_rt::math::heading_of;

use crate::bridge::{Plane, MAX_PLANES};

/// The map, vehicles, peds and objects.
const HITS: Hits = Hits(1 | 2 | 4 | 8 | 16);

fn unit(v: Vec3) -> Vec3 {
    let l = v.length();
    if l > 1e-6 { v * (1.0 / l) } else { Vec3::UP }
}

/// The surfaces around the drone, and the water height (fpvhost slows the drone a little in it).
/// `own` is the drone's prop (0: none): the probes look past it.
pub fn surroundings(game: &Game<'_>, at: Vec3, velocity: Vec3, ignore: Option<&Entity<'_>>, own: usize) -> (Vec<Plane>, Option<f32>) {
    let planes = probe(game, at, velocity, ignore, own);
    let water = game.water_height(at).ok().flatten();
    (planes, water)
}

/// Probes around `at` (the drone's centre) for a drone moving at `velocity`.
pub fn probe(game: &Game<'_>, at: Vec3, velocity: Vec3, ignore: Option<&Entity<'_>>, own: usize) -> Vec<Plane> {
    // The moment the moving things' poses are for: the game does not move them while we probe,
    // so this, not the end of the ~45 probes, is when they were where the planes say.
    PROBED_US.store(zrox_rt::sys::now_us(), Ordering::Relaxed);
    let speed = velocity.length();
    let reach = (4.0 + speed * 0.3).min(20.0);
    let mut rays: Vec<(Vec3, f32)> = Vec::with_capacity(48);
    // Straight down reaches far: the ground under the drone, for its altitude.
    rays.push((Vec3::new(0.0, 0.0, -1.0), 40.0));
    for d in sphere() {
        rays.push((d, reach));
    }
    if speed > 2.0 {
        let v = unit(velocity);
        let ahead = (3.0 + speed * 0.5).min(40.0);
        rays.push((v, ahead));
        // Four more about 20 degrees around it.
        let side = unit(if v.z.abs() < 0.9 { Vec3::new(-v.y, v.x, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) });
        let lift = Vec3::new(
            v.y * side.z - v.z * side.y,
            v.z * side.x - v.x * side.z,
            v.x * side.y - v.y * side.x,
        );
        for off in [side, side * -1.0, lift, lift * -1.0] {
            rays.push((unit(v + off * 0.36), ahead * 0.8));
        }
    }

    // The fan along the velocity matters most: cast it first.
    let fan = rays.len() - 43;
    rays.rotate_right(fan);
    let down_ray = fan;
    let mut planes = Vec::with_capacity(rays.len());
    // Every ray's free stretch (from the centre to its hit, or its whole length), for the cuts below.
    let mut free: Vec<(Vec3, f32)> = Vec::with_capacity(rays.len() + 1);
    let mut down_plane = None;
    let mut down_gap = None;
    let mut spins: Vec<(u32, [f32; 4], [f32; 3])> = Vec::new();
    let now = zrox_rt::sys::now_us();
    let mut touches: Vec<Contact> = Vec::new();
    for (k, (d, len)) in rays.into_iter().enumerate() {
        let Some(hit) = cast(game, at, d, len, ignore, own) else {
            free.push((d, len));
            continue;
        };
        let dist = (hit.position - at).length();
        note_touch(&mut touches, &hit, dist);
        free.push((d, dist));
        if k == down_ray {
            down_gap = Some(dist);
        }
        if planes.len() >= MAX_PLANES {
            continue;
        }
        if k == down_ray {
            down_plane = Some(planes.len());
        }
        planes.push(plane_of(&hit, d, at, now, &mut spins));
    }

    // Sunk in: the drone's centre went into the floor or a car roof it was resting on, and every
    // ray from the centre starts inside it and misses (the game's line probes do not see a surface
    // from behind). The drone then falls through. When the floor was close under it last round and
    // the straight-down ray now finds nothing near, look down from a little above the centre: a
    // surface there is the one it sank into, and libfpv pushes the drone back up onto it.
    let last_gap = LAST_FLOOR.swap(down_gap.map_or(f32::INFINITY, |g| g).to_bits(), Ordering::Relaxed);
    let last_gap = f32::from_bits(last_gap);
    if last_gap < SUNK_LAST_GAP && down_gap.is_none_or(|g| g > SUNK_DOWN_GAP) {
        let from = at + Vec3::UP * SUNK_LOOK_FROM;
        let down = Vec3::new(0.0, 0.0, -1.0);
        if let Some(hit) = cast(game, from, down, SUNK_LOOK_FROM + SUNK_DOWN_GAP, ignore, own) {
            let mut p = plane_of(&hit, down, at, now, &mut spins);
            p.radius = SUNK_RADIUS;
            match down_plane {
                Some(i) => planes[i] = p,
                None if planes.len() < MAX_PLANES => planes.push(p),
                None => {
                    let last = planes.len() - 1;
                    planes[last] = p;
                }
            }
            LAST_FLOOR.store(0.0f32.to_bits(), Ordering::Relaxed);
            // Found below the centre: the straight-down ray only missed it (a seam); not sunk.
            if hit.position.z > at.z {
                note_sunk(at, hit.position.z);
            }
        }
    }

    cut(&mut planes, at, &free);
    // SAFETY: home thread only, like TRACKS.
    unsafe { *TOUCHES.0.get() = touches };
    planes
}

/// What a probe of the last round hit close to the drone (war mode, war.rs).
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    /// Where the probe hit it.
    pub point: Vec3,
    /// From the drone's centre to there, m.
    pub distance: f32,
    /// How fast it moves, m/s (zero for the map).
    pub velocity: Vec3,
    pub kind: Touched,
    /// 0 for the map.
    pub address: usize,
    /// For a person or animal: their script handle (war.rs tells people from animals with it).
    pub handle: Option<ScriptHandle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touched {
    Map,
    Vehicle,
    Ped,
    Object,
}

/// Probe hits within this of the drone's centre are kept for war.rs.
const TOUCH_KEEP_M: f32 = 2.0;

struct TouchSlot(UnsafeCell<Vec<Contact>>);
unsafe impl Sync for TouchSlot {}
static TOUCHES: TouchSlot = TouchSlot(UnsafeCell::new(Vec::new()));

/// War mode's front trigger: probes of `reach` metres from the drone's centre along `dirs` (in its
/// own plane), past its prop and the character, as touches.
pub fn trigger_probes(game: &Game<'_>, at: Vec3, dirs: &[Vec3], reach: f32, ignore: Option<&Entity<'_>>, own: usize) -> Vec<Contact> {
    let mut out = Vec::new();
    for &d in dirs {
        if let Some(hit) = cast(game, at, d, reach, ignore, own) {
            let dist = (hit.position - at).length();
            note_touch(&mut out, &hit, dist);
        }
    }
    out
}

/// The probe hits of the last round within TOUCH_KEEP_M of the drone.
pub fn touches() -> Vec<Contact> {
    // SAFETY: home thread only, like TRACKS.
    unsafe { (*TOUCHES.0.get()).clone() }
}

fn note_touch(touches: &mut Vec<Contact>, hit: &RayHit<'_>, dist: f32) {
    if dist > TOUCH_KEEP_M {
        return;
    }
    let e = hit.entity.as_ref();
    let kind = match e.map(|e| e.kind()) {
        None => Touched::Map,
        Some(EntityKind::Vehicle) => Touched::Vehicle,
        Some(EntityKind::Ped) => Touched::Ped,
        Some(_) => Touched::Object,
    };
    touches.push(Contact {
        point: hit.position,
        distance: dist,
        velocity: e.and_then(|e| e.velocity().ok()).unwrap_or(Vec3::ZERO),
        kind,
        address: e.map_or(0, |e| e.address()),
        handle: if kind == Touched::Ped { e.and_then(|e| e.handle().ok()) } else { None },
    });
}

/// When the last probe round started (QPC us), for the published set's time stamp.
static PROBED_US: AtomicU64 = AtomicU64::new(0);

/// When the last probe round started (0: none yet).
pub fn probed_us() -> u64 {
    PROBED_US.load(Ordering::Relaxed)
}

/// Last round's distance from the drone's centre to the surface straight under it (f32 bits;
/// infinity: none). Home thread only, like TRACKS.
static LAST_FLOOR: AtomicU32 = AtomicU32::new(0x7f80_0000);
/// The floor was within this of the centre last round...
const SUNK_LAST_GAP: f32 = 0.4;
/// ...and now nothing is within this under it: look again from SUNK_LOOK_FROM above the centre.
const SUNK_DOWN_GAP: f32 = 0.5;
const SUNK_LOOK_FROM: f32 = 0.35;
const SUNK_RADIUS: f32 = 0.35;
static SUNK_LOGGED: AtomicU32 = AtomicU32::new(0);

fn note_sunk(at: Vec3, surface: f32) {
    let n = SUNK_LOGGED.fetch_add(1, Ordering::Relaxed);
    if n < 20 || n.is_multiple_of(100) {
        zrox::log!(
            "larp-fpv: drone sank {:.2} m into the surface under it at ({:.1}, {:.1}, {:.1}); pushed back up ({} times)",
            surface - at.z, at.x, at.y, at.z, n + 1
        );
    }
}

/// The game's line probe from `from` along `d` for `len` m, past the drone's own prop and the
/// player's character. The character is skipped here, not handed to the game as the one entity to
/// ignore: with the character sitting in a car, the game ignored the car too, and the drone fell
/// through it.
fn cast<'g>(game: &'g Game<'_>, from: Vec3, d: Vec3, len: f32, ignore: Option<&Entity<'_>>, own: usize) -> Option<RayHit<'g>> {
    let player = ignore.map_or(0, |e| e.address());
    let to = from + d * len;
    let mut start = from;
    for _ in 0..4 {
        // A probe the game refuses (no free shape test) is tried once more, and counted: read as
        // "nothing there", it took a car out from under the drone for a tick.
        let result = match game.raycast(start, to, HITS, None) {
            Err(_) => {
                note_refused();
                game.raycast(start, to, HITS, None)
            }
            ok => ok,
        };
        let Ok(Some(hit)) = result else { return None };
        let skip = hit.entity.as_ref().is_some_and(|e| {
            let a = e.address();
            (own != 0 && a == own) || (player != 0 && a == player) || crate::model::spin_part(a)
        });
        if !skip {
            return Some(hit);
        }
        // Cast again from just beyond it.
        start = hit.position + d * 0.01;
        if (to - start).dot(d) <= 0.0 {
            return None;
        }
    }
    None
}

static REFUSED: AtomicU32 = AtomicU32::new(0);

fn note_refused() {
    let n = REFUSED.fetch_add(1, Ordering::Relaxed);
    if n < 10 || n.is_multiple_of(500) {
        zrox::log!("larp-fpv: the game refused a probe; tried again ({} so far)", n + 1);
    }
}

/// The disc for `hit`, found by a ray along `d` from near `at`.
fn plane_of(hit: &RayHit<'_>, d: Vec3, at: Vec3, now: u64, spins: &mut Vec<(u32, [f32; 4], [f32; 3])>) -> Plane {
    let mut n = hit.normal;
    if n.x * d.x + n.y * d.y + n.z * d.z > 0.0 {
        n = n * -1.0;
    }
    let dist = (hit.position - at).length();
    // The same pose for every ray that hits it: the game does not move it within our tick.
    let moving = hit.entity.as_ref().and_then(|e| Some((id(e), e.position().ok()?, e.velocity().ok()?, e)));
    let (object, o, v) = moving.as_ref().map_or((0, Vec3::ZERO, Vec3::ZERO), |m| (m.0, m.1, m.2));
    // Rotation and turn rate once per thing per round: a second sample in the same round has no dt.
    let (rotation, angular) = match moving {
        None => (IDENTITY, [0.0; 3]),
        Some((object, _, _, e)) => match spins.iter().find(|s| s.0 == object) {
            Some(&(_, q, w)) => (q, w),
            None => {
                let q = e.basis().ok().and_then(quat_of);
                let w = spin(object, q, now);
                spins.push((object, q.unwrap_or(IDENTITY), w));
                (q.unwrap_or(IDENTITY), w)
            }
        },
    };
    Plane {
        point: [hit.position.x, hit.position.y, hit.position.z],
        normal: [n.x, n.y, n.z],
        // About half the gap to the neighbouring rays (~32 degrees apart): wide enough to
        // join up a wall. cut() trims it back where another ray found open space.
        radius: 0.15 + 0.32 * dist,
        object,
        origin: [o.x, o.y, o.z],
        velocity: [v.x, v.y, v.z],
        rotation,
        angular,
    }
}

/// The smallest a disc is cut back to.
const MIN_RADIUS: f32 = 0.05;
/// How far past a disc's plane a ray must have gone to cut it.
const CUT_DEPTH: f32 = 0.08;

/// Where between a disc's own hit and a ray's crossing of its plane the open space is taken to
/// start (0.5: halfway). A little past halfway: closer in, it opens holes between the discs of a
/// solid wall beside a gap.
const CUT_AT: f32 = 0.6;

/// Trims each disc back from open space. A disc stands for the surface around one ray's hit, out
/// to about half the way to the neighbouring rays' hits; at a gap's edge (a door frame, a window,
/// the space between two cars) it reached across the gap, and the drone could not fly through
/// what it plainly fits through (a 60 cm doorway 80 cm ahead left 8 cm open). A ray that went
/// through a disc's plane, well into its solid side, before reaching anything shows the disc is
/// wrong there (as libfpv's own planes' cuts do, D41). The disc's edge comes back to CUT_AT of the
/// way to that crossing: the disc first slides away from the gap, over the surface it does stand
/// for, as far as it can while still covering its own hit, and only then shrinks.
fn cut(planes: &mut [Plane], at: Vec3, free: &[(Vec3, f32)]) {
    let mut crossings: Vec<(f32, Vec3)> = Vec::new();
    for p in planes.iter_mut() {
        let hit = Vec3::new(p.point[0], p.point[1], p.point[2]);
        let n = Vec3::new(p.normal[0], p.normal[1], p.normal[2]);
        let above = (at - hit).dot(n);
        // The centre behind the plane (sunk in, or a disc seen from behind): nothing to tell.
        if above <= 0.01 {
            continue;
        }
        let mut r = p.radius;
        crossings.clear();
        for &(d, len) in free {
            let into = d.dot(n);
            if into > -1e-3 {
                continue;
            }
            let t = above / -into;
            // Only a ray that went well past the plane proves it: one that stopped at it, or a
            // little behind it (a bumpy floor, a curved car roof under its tangent), does not,
            // and trimming there would leave holes between the discs.
            if (len - t) * -into < CUT_DEPTH {
                continue;
            }
            let crossing = at + d * t;
            let off = (crossing - hit).length();
            if off > 1e-4 && off * CUT_AT < r {
                crossings.push((off, crossing));
            }
        }
        if crossings.is_empty() {
            continue;
        }
        // Nearest first: it decides which way the disc slides.
        crossings.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
        let mut centre = hit;
        for &(off, crossing) in crossings.iter() {
            let u = (crossing - hit) * (1.0 / off);
            let edge = hit + u * (off * CUT_AT);
            let room = (edge - centre).dot(u);
            if room >= r {
                continue;
            }
            let slide = (r - room).min((r - (centre - hit).length() - 0.02).max(0.0));
            centre = centre - u * slide;
            let room = (edge - centre).dot(u);
            if room < r {
                r = room.max(MIN_RADIUS);
            }
        }
        p.point = [centre.x, centre.y, centre.z];
        p.radius = r;
    }
}

/// A non-zero id for `e`, stable while it lives.
fn id(e: &Entity<'_>) -> u32 {
    // shortcut: address reuse after deletion; libfpv's 0.5 s gap / 1 m teleport rule restarts the path
    let a = e.address() as u64;
    ((a >> 4) as u32 ^ (a >> 36) as u32).max(1)
}

const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// A thing not sampled for this long turns at 0 until sampled twice again (the mod publishes
/// every ~30 ms, ~53 ms in the slowest 5 s seen).
const GAP_US: u64 = 100_000;
const MAX_SPIN: f32 = 3.0;

/// Per moving thing: when it was last sampled, its rotation then, its filtered turn rate (rad/s,
/// world axes) and whether that rate comes from two samples within GAP_US.
struct Track {
    id: u32,
    us: u64,
    q: [f32; 4],
    w: Vec3,
    fresh: bool,
}
struct Tracks(UnsafeCell<Vec<Track>>);
// SAFETY: only touched on Z-ROX's home thread, like lib.rs's FLIGHT.
unsafe impl Sync for Tracks {}
static TRACKS: Tracks = Tracks(UnsafeCell::new(Vec::new()));
static BASIS_REJECTED: AtomicBool = AtomicBool::new(false);

fn tracks() -> &'static mut Vec<Track> {
    // SAFETY: home thread only; callers don't hold it across another call into here.
    unsafe { &mut *TRACKS.0.get() }
}

/// The turn rate of `object` from its rotation now and at its last sample: rotvec(q * conj(prev)) / dt,
/// low-passed (alpha 0.5) and capped at MAX_SPIN. Zero without a rotation, on first sight or after a gap.
fn spin(object: u32, q: Option<[f32; 4]>, now: u64) -> [f32; 3] {
    let tracks = tracks();
    tracks.retain(|t| now.saturating_sub(t.us) <= GAP_US);
    let Some(q) = q else {
        tracks.retain(|t| t.id != object);
        return [0.0; 3];
    };
    let Some(t) = tracks.iter_mut().find(|t| t.id == object) else {
        tracks.push(Track { id: object, us: now, q, w: Vec3::ZERO, fresh: false });
        return [0.0; 3];
    };
    let dt = (now - t.us) as f32 * 1e-6;
    if dt > 0.005 {
        let p = t.q;
        // d = q * conj(p): the turn since the last sample, in world axes; the short way round.
        let mut d = [
            -q[3] * p[0] + q[0] * p[3] - q[1] * p[2] + q[2] * p[1],
            -q[3] * p[1] + q[1] * p[3] - q[2] * p[0] + q[0] * p[2],
            -q[3] * p[2] + q[2] * p[3] - q[0] * p[1] + q[1] * p[0],
            q[3] * p[3] + q[0] * p[0] + q[1] * p[1] + q[2] * p[2],
        ];
        if d[3] < 0.0 {
            d = d.map(|c| -c);
        }
        let s = Vec3::new(d[0], d[1], d[2]).length();
        // heading_of(-s, w) is atan2(s, w): the mod has no libm of its own.
        let k = if s > 1e-6 { 2.0 * heading_of(Vec3::new(-s, d[3], 0.0)) / s } else { 2.0 } / dt;
        let raw = Vec3::new(d[0] * k, d[1] * k, d[2] * k);
        // Seeded on the first fresh sample, so a turn starts at its full rate.
        let mut w = if t.fresh { (t.w + raw) * 0.5 } else { raw };
        let l = w.length();
        if l > MAX_SPIN {
            w = w * (MAX_SPIN / l);
        }
        *t = Track { id: object, us: now, q, w, fresh: true };
    }
    [t.w.x, t.w.y, t.w.z]
}

/// The rotation of matrix rows right, forward, up (Entity::basis, game world: X east, Y north, Z up,
/// right-handed) as a unit quaternion x, y, z, w that maps local right/forward/up to world, as
/// libfpv's object_rotation does with fpvhost's axes (right +X, forward +Y, up +Z). `basis(h)` gives
/// (0, 0, sin h/2, cos h/2). None if the rows are not finite, nearly parallel or left-handed.
fn quat_of([right, forward, up]: [Vec3; 3]) -> Option<[f32; 4]> {
    let all = [right, forward, up];
    if !all.iter().all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite()) || right.length() < BASIS_EPS {
        return rejected(all);
    }
    // Gram-Schmidt: the game's matrix carries scale and shear on some things.
    let r = unit(right);
    let f0 = forward - r * r.dot(forward);
    if f0.length() < BASIS_EPS {
        return rejected(all);
    }
    let f = unit(f0);
    let u = Vec3::new(r.y * f.z - r.z * f.y, r.z * f.x - r.x * f.z, r.x * f.y - r.y * f.x);
    // Direction only: the rows carry the thing's scale.
    if u.dot(up) < 0.5 * up.length() {
        return rejected(all);
    }
    // Shepperd's method on the matrix whose columns are r, f, u, each branch scaled by its divisor
    // (no square root needed until the normalising).
    let (m00, m10, m20, m01, m11, m21, m02, m12, m22) = (r.x, r.y, r.z, f.x, f.y, f.z, u.x, u.y, u.z);
    let tr = m00 + m11 + m22;
    let q = if tr > 0.0 {
        [m21 - m12, m02 - m20, m10 - m01, 1.0 + tr]
    } else if m00 > m11 && m00 > m22 {
        [1.0 + m00 - m11 - m22, m01 + m10, m02 + m20, m21 - m12]
    } else if m11 > m22 {
        [m01 + m10, 1.0 + m11 - m00 - m22, m12 + m21, m02 - m20]
    } else {
        [m02 + m20, m12 + m21, 1.0 + m22 - m00 - m11, m10 - m01]
    };
    let n = Vec3::new(Vec3::new(q[0], q[1], q[2]).length(), q[3], 0.0).length();
    if !(n > 0.5) {
        return rejected(all);
    }
    Some(q.map(|c| c / n))
}

const BASIS_EPS: f32 = 1e-3;

/// None for quat_of, logged once: such a thing gets no rotation and the drone does not turn with it.
fn rejected(rows: [Vec3; 3]) -> Option<[f32; 4]> {
    if !BASIS_REJECTED.swap(true, Ordering::Relaxed) {
        let [r, f, u] = rows;
        zrox::log!(
            "larp-fpv: basis rejected (degenerate or left-handed), no turn: right ({:.3}, {:.3}, {:.3}) forward ({:.3}, {:.3}, {:.3}) up ({:.3}, {:.3}, {:.3})",
            r.x, r.y, r.z, f.x, f.y, f.z, u.x, u.y, u.z
        );
    }
    None
}

/// 42 directions about 32 degrees apart: an icosahedron's 12 corners and 30 edge midpoints.
fn sphere() -> Vec<Vec3> {
    const P: f32 = 1.618_034;
    let mut corners = Vec::with_capacity(12);
    for a in [-1.0f32, 1.0] {
        for b in [-P, P] {
            corners.push(Vec3::new(0.0, a, b));
            corners.push(Vec3::new(a, b, 0.0));
            corners.push(Vec3::new(b, 0.0, a));
        }
    }
    let mut out: Vec<Vec3> = corners.iter().map(|&c| unit(c)).collect();
    for i in 0..corners.len() {
        for j in i + 1..corners.len() {
            let d = corners[i] - corners[j];
            if (d.x * d.x + d.y * d.y + d.z * d.z - 4.0).abs() < 0.01 {
                out.push(unit(corners[i] + corners[j]));
            }
        }
    }
    out
}