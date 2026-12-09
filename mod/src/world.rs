//! What the drone can hit, found with the game's own line probes on the game thread. Each call
//! casts rays in 26 directions around the drone and a fan along its velocity, and hands every
//! hit to fpvhost as a small flat disc. fpvhost answers libfpv's own rays (hundreds a second)
//! from those discs between our calls.

use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

use zrox::query::Hits;
use zrox::{Entity, Game, Vec3};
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
    let mut planes = Vec::with_capacity(rays.len());
    let now = zrox_rt::sys::now_us();
    let mut spins: Vec<(u32, [f32; 4], [f32; 3])> = Vec::new();
    for (d, len) in rays {
        if planes.len() >= MAX_PLANES {
            break;
        }
        // The game takes one entity to ignore (the player): past the prop, cast again from beyond it.
        let mut from = at;
        let mut found = None;
        for _ in 0..3 {
            let Ok(Some(hit)) = game.raycast(from, at + d * len, HITS, ignore) else { break };
            if own == 0 || hit.entity.is_none_or(|e| e.address() != own) {
                found = Some(hit);
                break;
            }
            from = hit.position + d * 0.01;
        }
        let Some(hit) = found else { continue };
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
        planes.push(Plane {
            point: [hit.position.x, hit.position.y, hit.position.z],
            normal: [n.x, n.y, n.z],
            // About half the gap to the neighbouring rays (~32 degrees apart): wide enough to
            // join up a wall, narrow enough not to stick out past an edge.
            radius: 0.15 + 0.32 * dist,
            object,
            origin: [o.x, o.y, o.z],
            velocity: [v.x, v.y, v.z],
            rotation,
            angular,
        });
    }
    planes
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