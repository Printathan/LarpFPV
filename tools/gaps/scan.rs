// Stand-in for the game's map queries. Only the two halves of the wall at y = 0 are solid.
#![allow(unused)]
extern crate alloc;
extern crate self as zrox;
extern crate self as zrox_rt;
mod sys {
    pub fn now_us() -> u64 {
        123456
    }
}
#[path = "../../zrox/crates/zrox-rt/src/math.rs"]
mod math;
pub use math::Vec3;
#[macro_export]
macro_rules! log {
    ($($tt:tt)*) => {
        ()
    };
}
pub type ScriptHandle = i32;
pub enum EntityKind {
    Vehicle,
    Ped,
    Object,
}
pub struct Entity<'e>(&'e ());
impl Entity<'_> {
    pub fn address(&self) -> usize {
        42
    }
    pub fn position(&self) -> Result<Vec3, ()> {
        Err(())
    }
    pub fn velocity(&self) -> Result<Vec3, ()> {
        Err(())
    }
    pub fn basis(&self) -> Result<[Vec3; 3], ()> {
        Err(())
    }
    pub fn kind(&self) -> EntityKind {
        EntityKind::Object
    }
    pub fn handle(&self) -> Result<i32, ()> {
        Err(())
    }
}
pub mod query {
    use super::*;
    #[derive(Clone, Copy)]
    pub struct Hits(pub u32);
    pub struct RayHit<'e> {
        pub position: Vec3,
        pub normal: Vec3,
        pub entity: Option<Entity<'e>>,
    }
}
use query::*;
pub struct Game<'g> {
    width: f32,
    horizontal: bool,
    _m: &'g (),
}
impl Game<'_> {
    pub fn water_height(&self, _: Vec3) -> Result<Option<f32>, ()> {
        Ok(None)
    }
    pub fn raycast(
        &self,
        a: Vec3,
        b: Vec3,
        _: Hits,
        _: Option<&Entity>,
    ) -> Result<Option<RayHit<'_>>, ()> {
        if !(a.y < 0. && b.y >= 0.) {
            return Ok(None);
        }
        let pos = a + (b - a) * (-a.y / (b.y - a.y));
        let across = if self.horizontal { pos.z - 10.0 } else { pos.x };
        if across.abs() < self.width * 0.5 {
            return Ok(None);
        }
        Ok(Some(RayHit {
            position: pos,
            normal: Vec3::new(0., -1., 0.),
            entity: None,
        }))
    }
}
mod bridge {
    include!("bridge.inc");
}
// The synthetic wall scene contains no pilot equipment.
mod boxer {
    pub fn is_pilot_gear(_: usize) -> bool {
        false
    }
}
mod model {
    use super::*;
    pub fn spin_part(_: usize) -> bool {
        false
    }
    include!("rows.inc");
}
mod airframe;
mod gait;
#[path = "world.rs"]
mod world;
#[no_mangle]
pub unsafe extern "C" fn game_scan(
    out: *mut bridge::Plane,
    pos: *const [f32; 3],
    rotation: *const [f32; 4],
    velocity: *const [f32; 3],
    width: f32,
    prop_radius: f32,
    ducted: u32,
    blades: u32,
    motors: *const [f32; 12],
    horizontal: u32,
) -> u32 {
    let vec = |[x, y, z]: [f32; 3]| Vec3::new(x, y, z);
    let at = vec(*pos);
    let v = vec(*velocity);
    let g = Game { width, horizontal: horizontal != 0, _m: &() };
    // Recreate the host’s camera-space motor telemetry with 30 degrees of uptilt.
    let mut p = bridge::Props {
        radius: prop_radius,
        blades,
        ducted: ducted != 0,
        axes: [1., 0., 0., 0., -0.5, 0.8660254, 0., 0.8660254, 0.5],
        center: [0., -0.015, -0.063],
        ..Default::default()
    };
    for i in 0..4 {
        for j in 0..3 {
            p.hubs[4 * i + j] = p.center[j]
                + (0..3)
                    .map(|k| p.axes[3 * k + j] * (*motors)[3 * i + k])
                    .sum::<f32>();
        }
    }
    let kind = airframe::Airframe::candidate(&p);
    let sweep = world::sweep(Some(&p), kind, *rotation);
    if p.ducted {
        // All ducted tests here use a native preset. Check that a stale key
        // cannot turn on the same tracks for a mismatched or unknown preset.
        let other = match kind {
            airframe::Airframe::Air65 => airframe::Airframe::Meteor75,
            airframe::Airframe::Meteor75 => airframe::Airframe::Air65,
            _ => return u32::MAX,
        };
        if sweep.is_none() || world::sweep(Some(&p), other, *rotation).is_some()
            || world::sweep(Some(&p), airframe::Airframe::Stock, *rotation).is_some()
        {
            return u32::MAX;
        }
    }
    let (planes, _) = world::surroundings(&g, at, v, None, 0, sweep);
    std::ptr::copy_nonoverlapping(planes.as_ptr(), out, planes.len());
    planes.len() as u32
}
