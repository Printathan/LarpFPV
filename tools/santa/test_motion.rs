//! Compiled against the production gait, camera and probe code by test_native.ps1.
use super::{chase, gait, model, world, Airframe, Game, Props, Vec3};
use gait::Pose;

fn point(pose: Pose, y: f32, z: f32) -> Vec3 {
    pose.at + pose.rows[1] * y + pose.rows[2] * z
}

pub fn sleigh() {
    let rotation = [0., 0., 0., 1.];
    let rows = model::rows(rotation);
    let coach = Pose {
        at: Vec3::ZERO,
        rows,
    };
    let kind = Airframe::Sleigh;
    let p = Props {
        broken: (1 << 31) | (1 << 28),
        radius: 0.1016,
        blades: 2,
        ..Props::default()
    };
    assert_eq!(kind.drop_m(), 0.9);
    assert!(p.sleigh() && !p.mojito() && p.matches_count(1));
    assert!(kind.supports_los(&p) && !Airframe::MojitoGT.supports_los(&p));
    assert_eq!(
        Airframe::candidate(&Props {
            broken: p.broken | (1 << 29),
            ..p
        }),
        kind
    );
    assert!(!Props {
        broken: 1 << 28,
        ..p
    }
    .sleigh());
    assert_eq!(gait::COUNT, 55);
    assert_eq!(gait::mesh_for(gait::LIGHTS), 13);
    assert_eq!(gait::mesh_for(gait::HEAD), 1);
    for eyes in [false, true] {
        for i in 0..gait::COUNT {
            let lit = gait::visible(i, eyes, false);
            let dark = gait::visible(i, eyes, true);
            assert_eq!(lit != dark, i == gait::LIGHTS);
            assert_eq!(lit, !(eyes && i == gait::HEAD));
            assert!(gait::mesh_for(i) < 14); // main coach is never a switched part
        }
    }
    let straight = gait::stations(coach, Vec3::ZERO);
    assert!(
        gait::stations(coach, Vec3::new(f32::NAN, 0., 0.))[3]
            .at
            .distance(straight[3].at)
            < 1.0e-5
    );
    // Sweep through signed pitch, yaw, bank and simultaneous motion.
    for k in -60..=60 {
        let a = k as f32 * 0.01;
        for bend in [
            Vec3::new(a, 0., 0.),
            Vec3::new(0., a, 0.),
            Vec3::new(0., 0., a),
            Vec3::new(a * 0.5, -a * 0.5, a * 0.7),
        ] {
            let stations = gait::stations(coach, bend);
            let lead = stations[3];
            if a.abs() > 0.01 {
                if bend.x == a {
                    assert!((lead.at.z - straight[3].at.z) * a > 0.);
                }
                if bend.y == a {
                    assert!(lead.rows[0].z * a < 0. && lead.at.x.abs() < 0.0001);
                }
                if bend.z == a {
                    assert!(lead.at.x * a < 0.);
                }
            }
            let poses = gait::poses(coach, a, 1., bend);
            for (i, &pose) in poses.iter().enumerate() {
                assert!(!gait::disturbed(pose, pose));
                let mut bumped = pose;
                bumped.at = pose.at + rows[0] * 0.02;
                assert!(gait::disturbed(pose, bumped));
                let mut twisted = pose;
                twisted.rows[2] = rows[0];
                assert!(gait::disturbed(pose, twisted));
                if i < gait::FIRST_PAIR {
                    assert_eq!(pose.at.distance(coach.at), 0.);
                }
            }
            let mut moving = p;
            moving.hubs[6] = 1.;
            moving.hubs[8..11].copy_from_slice(&[bend.x, bend.y, bend.z]);
            let mut paths = Vec::new();
            world::tip_tracks(&moving, rows, rows[1], |v| paths.push(v));
            assert_eq!(paths.len(), 32);
            let nose = lead.at + lead.rows[0] * 0.80 + lead.rows[1] * 0.81 + lead.rows[2] * 0.348
                - rows[2] * 0.90;
            assert!(paths[25].distance(nose) < 1.0e-5);
            for (i, line) in poses[gait::FIRST_STRAP..].iter().enumerate() {
                let row = i / 4;
                let side = if i % 4 < 2 { -1. } else { 1. };
                let inner = i % 2 == 0;
                let mesh = gait::mesh_for(gait::FIRST_STRAP + i);
                assert_eq!(mesh, if row == 0 && inner { 2 } else { 12 });
                let end = point(*line, if mesh == 2 { 2.20 } else { 2.65 }, 0.);
                let pair = poses[gait::FIRST_PAIR + row * gait::PER_PAIR];
                let pin = pair.at + pair.rows[0] * (side * if inner { 0.538 } else { 1.062 });
                assert!(pin.distance(end) < 0.00001);
                assert!((0.82..1.12).contains(&line.rows[1].length()));
                if row < 3 {
                    assert!(end.distance(poses[gait::FIRST_STRAP + i + 4].at) < 0.00001);
                }
                if row == 0 {
                    let guide = if inner {
                        Vec3::new(side * 0.482, 1.15, 1.235)
                    } else {
                        Vec3::new(side * 0.668, 1.03, 0.515)
                    };
                    assert!(line.at.distance(guide) < 0.00001);
                }
            }
        }
    }

    for stride in [0., 0.5, 1.] {
        let mut bounds = [(f32::MAX, f32::MIN); 4];
        let initial = gait::poses(coach, 0., stride, Vec3::ZERO);
        for tick in 0..=360 {
            let poses = gait::poses(coach, tick as f32 / 360., stride, Vec3::ZERO);
            for (i, pose) in poses.iter().enumerate() {
                for axis in 0..3 {
                    if i < gait::FIRST_STRAP || axis != 1 {
                        assert!((pose.rows[axis].length() - 1.).abs() < 1e-5);
                    }
                    assert!(pose.rows[axis].dot(pose.rows[(axis + 1) % 3]).abs() < 1e-5);
                }
                if tick == 360 || stride == 0. || i < gait::FIRST_PAIR {
                    assert!(initial[i].at.distance(pose.at) < 1e-5);
                    assert!(initial[i].rows[2].distance(pose.rows[2]) < 1e-5);
                }
            }
            for (row, pair) in poses[gait::FIRST_PAIR..gait::FIRST_STRAP]
                .chunks_exact(gait::PER_PAIR)
                .enumerate()
            {
                let mut feet = [Vec3::ZERO; 4];
                for leg in 0..4 {
                    let upper = pair[1 + 2 * leg];
                    let lower = pair[2 + 2 * leg];
                    // Independent measurements from reindeer.py in metres.
                    let (knee, hoof) = if leg < 2 {
                        (point(upper, -0.018, -0.499), point(lower, 0.020, -0.438))
                    } else {
                        (point(upper, -0.142, -0.524), point(lower, 0.095, -0.430))
                    };
                    assert!(knee.distance(lower.at) < 0.00001);
                    if stride == 0. {
                        assert!(hoof.z.abs() < 0.00001);
                    }
                    feet[leg] = hoof;
                    if row == 0 {
                        bounds[leg].0 = bounds[leg].0.min(hoof.y);
                        bounds[leg].1 = bounds[leg].1.max(hoof.y);
                    }
                }
                for side in 0..2 {
                    assert!(feet[side].y - feet[side + 2].y > 0.18);
                }
            }
        }
        if stride == 1. {
            assert!(bounds.iter().all(|(min, max)| max - min > 0.72));
        }
    }

    // Even at speed, the gloves and eyes must move together. This uses
    // the same axes as project_props for a camera pitched about body X.
    for turn in -36..=36 {
        let (sr, cr) = (turn as f32 * 2.5).to_radians().sin_cos();
        let rows = model::rows([0., sr, 0., cr]);
        let at = Vec3::new(-400., 20. * turn as f32, 110.);
        for angle in [-30.0_f32, -9., 0., 30.] {
            let (s, c) = angle.to_radians().sin_cos();
            let axes = [1., 0., 0., 0., -s, c, 0., c, s];
            let (eye, fov) = gait::eye_pose(Pose { at, rows }, axes, 1.).unwrap();
            let floor = at - rows[2] * kind.drop_m();
            assert!(eye.at.distance(floor + rows[2] * 1.74) < 0.0001);
            assert!(eye.rows[0].distance(rows[0]) < 1e-5);
            assert!(eye.rows[1].distance(rows[1] * c + rows[2] * s) < 1e-5);
            assert!(eye.rows[2].distance(rows[2] * c - rows[1] * s) < 1e-5);
            assert!((fov - 90.).abs() < 1e-4);
        }
    }
    assert!(gait::eye_pose(coach, [0.; 9], 1.).is_none());
    let mut paths = Vec::new();
    world::tip_tracks(&p, rows, rows[1], |v| paths.push(v));
    assert_eq!(paths.len(), 32);
    for side in [-1.0_f32, 1.] {
        assert!(paths
            .iter()
            .any(|v| v.distance(Vec3::new(side * 0.8, 12.04, 0.29)) < 1e-5));
    }
    // At 2 m/s the generic central fan can't reach this wall. The leading
    // pair should spot it, even though the sleigh is twelve metres back.
    let wall = Game {
        width: 1.4,
        horizontal: false,
        _m: &(),
    };
    let at = Vec3::new(0., -12.35, 10.);
    let sweep = world::sweep(Some(&p), kind, rotation);
    let (planes, _) = world::surroundings(&wall, at, rows[1] * 2., None, 0, sweep);
    assert!(planes.iter().any(|q| (q.point[0].abs() - 0.8).abs() < 1e-5));
    let mut camera = chase::Chase::default();
    camera.frame_sleigh();
    let (eye, dir) = camera.pose(Vec3::ZERO, rows, &[], 100).unwrap();
    assert!(eye.y < -6. && eye.z > 3. && dir.y > 0.9);
    camera.frame_wing(false);
    let (eye, _) = camera.pose(Vec3::ZERO, rows, &[], 120).unwrap();
    assert!((eye.length() - chase::RANGE).abs() < 1e-4);
    println!("Sleigh preset, 32 probes, lead pair collision, chase, 484 bends and 1083 gait samples passed");
}
