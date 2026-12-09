//! What the drone can hit, found with the game's own line probes on the game thread. Each call
//! casts rays in 26 directions around the drone and a fan along its velocity, and hands every
//! hit to fpvhost as a small flat disc. fpvhost answers libfpv's own rays (hundreds a second)
//! from those discs between our calls.

use alloc::vec::Vec;

use zrox::query::Hits;
use zrox::{Entity, Game, Vec3};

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
        planes.push(Plane {
            point: [hit.position.x, hit.position.y, hit.position.z],
            normal: [n.x, n.y, n.z],
            // About half the gap to the neighbouring rays (~32 degrees apart): wide enough to
            // join up a wall, narrow enough not to stick out past an edge.
            radius: 0.15 + 0.32 * dist,
            object: hit.entity.is_some() as u32,
        });
    }
    planes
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