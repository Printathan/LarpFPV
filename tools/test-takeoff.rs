//! Offline test from the project root: rustc --edition 2021 --test tools/test-takeoff.rs -o build/test-takeoff.exe
extern crate alloc;

// Only the contact fields read by takeoff.rs. No game or Windows imports.
mod bridge {
    pub const MAX_PLANES: usize = 48;
    #[derive(Default, Clone, Copy)]
    pub struct Plane {
        pub point: [f32; 3],
        pub normal: [f32; 3],
        pub radius: f32,
        pub object: u32,
        pub rotation: [f32; 4],
    }
}

#[path = "../mod/src/takeoff.rs"]
mod takeoff;

use bridge::{Plane, MAX_PLANES};
use takeoff::{confirms_floor, map_floor, returned_home, support, Settle, SPAWN_LIFT};

const HOME: [f32; 3] = [100.0, 200.0, 20.0 + SPAWN_LIFT];
const AT: [f32; 3] = [100.0, 200.0, 20.06];
const UP: [f32; 3] = [0.0, 0.0, 1.0];

fn roof() -> Plane {
    map_floor([100.0, 200.0, 20.0], UP)
}

#[test]
fn jump_detection_distinguishes_flight_and_returns() {
    for dt in [8, 16, 33, 67, 100, 500, 1000] {
        assert!(returned_home(496.0, dt, AT, HOME));
        assert!(returned_home(900.0, dt, AT, HOME));
        for speed in [0.0, 33.3, 100.0, 150.0] {
            assert!(!returned_home(speed * dt as f32 / 1000.0, dt, AT, HOME));
        }
    }
    assert!(!returned_home(0.3, 33, AT, HOME)); // F3 flip
    assert!(!returned_home(496.0, 33, [100.0, 201.0, 20.06], HOME));
    assert!(!returned_home(496.0, 33, [100.0, 200.0, 21.0], HOME));
}

#[test]
fn nearby_contacts_and_lower_storeys_cannot_release_a_respawn() {
    let wait = Settle::respawn(0);
    for other in [
        map_floor(roof().point, [1.0, 0.0, 0.0]),
        map_floor(roof().point, [0.0, 0.0, -1.0]),
        map_floor([100.0, 200.0, 0.0], UP),
        map_floor([100.0, 200.0, 19.90], UP),
        map_floor([100.20, 200.0, 20.0], UP),
        Plane { object: 42, ..roof() },
        map_floor(roof().point, [f32::NAN, 0.0, 1.0]),
        map_floor([100.0, 200.0, f32::NAN], UP),
    ] {
        assert!(!confirms_floor(AT, HOME[2] - SPAWN_LIFT, &other));
        assert!(!wait.ready(5000, true, &[other], None));
    }
}

#[test]
fn delay_shows_help_and_keeps_retrying() {
    let wait = Settle::respawn(800);
    assert!(!wait.show_help(3799));
    assert!(wait.show_help(3800));
    for now in [800, 3799, 3800, 30_000] {
        assert!(!wait.ready(now, true, &[], None));
        assert!(!wait.ready(now, false, &[roof()], Some(&roof())));
        assert!(wait.ready(now, true, &[roof()], Some(&roof())));
    }
    assert!(!Settle::Flying.show_help(30_000));
}

#[test]
fn fresh_measurement_covers_a_probe_miss_only_until_departure() {
    let measured = map_floor([100.0, 200.0, 20.0], [0.0, 0.6, 0.8]);
    assert!(confirms_floor(AT, HOME[2] - SPAWN_LIFT, &measured));
    let mut floor = Some(measured);
    let wall = map_floor(AT, [1.0, 0.0, 0.0]);
    let mut planes = vec![wall; MAX_PLANES];
    assert!(support(&mut floor, AT, &mut planes));
    assert_eq!(planes.len(), MAX_PLANES);
    assert_eq!(planes.last().unwrap().rotation[3], 1.0);
    assert_eq!(planes.last().unwrap().point, measured.point);
    assert!(Settle::respawn(42).ready(42, true, &planes, floor.as_ref()));
    assert!(!support(&mut floor, AT, &mut planes));
    planes.clear();
    assert!(support(&mut floor, AT, &mut planes));
    assert!(!support(&mut floor, [100.0, 200.0, 21.0], &mut planes));
    assert!(floor.is_none());
    assert!(!support(&mut floor, AT, &mut planes));
}

#[test]
fn ordinary_f2_start_and_airborne_resume_keep_their_timing() {
    let start = Settle::start(700);
    assert!(start.ready(700, true, &[roof()], Some(&roof())));
    assert!(start.ready(700, true, &[roof()], None));
    assert!(!start.ready(700, false, &[roof()], None));
    assert!(!start.ready(3699, true, &[], None));
    assert!(start.ready(3700, true, &[], None));
    assert!(!start.show_help(3700));
}

#[test]
fn late_first_sample_cannot_release_a_drone_below_its_roof() {
    let below = [100.0, 200.0, 18.8];
    assert!(returned_home(496.0, 500, below, HOME));
    let mut floor = Some(roof());
    let mut planes = vec![roof()];
    assert!(!support(&mut floor, below, &mut planes));
    let wait = Settle::respawn(500);
    assert!(!wait.ready(4000, true, &planes, floor.as_ref()));
    assert!(wait.show_help(4000));
}
