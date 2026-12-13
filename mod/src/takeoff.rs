//! A distant F2 reset can briefly lose map collision even after a successful ground ray.
use crate::bridge::{Plane, MAX_PLANES};
use alloc::vec::Vec;

/// Preserve only the measured launch contact while still sitting at that point.
/// Return true if the live probes needed help. Never rebuild the contact after take-off.
pub fn support(floor: &mut Option<Plane>, at: [f32; 3], planes: &mut Vec<Plane>) -> bool {
    let Some(p) = *floor else { return false };
    let dx = at[0] - p.point[0];
    let dy = at[1] - p.point[1];
    let dz = at[2] - p.point[2];
    if dx * dx + dy * dy > 0.12 * 0.12 || !(-0.05..=0.18).contains(&dz) {
        *floor = None;
        return false;
    }
    // Nearby walls, people, vehicles and lower storeys cannot confirm the launch floor.
    if planes.iter().any(|q| {
        let x = at[0] - q.point[0];
        let y = at[1] - q.point[1];
        q.object == 0 && q.normal[2] > 0.5 && (q.point[2] - p.point[2]).abs() < 0.03
            && x*x + y*y < 0.04*0.04 && q.radius >= 0.10
    }) {
        return false;
    }
    if planes.len() == MAX_PLANES {
        planes.pop();
    }
    planes.push(p);
    true
}
