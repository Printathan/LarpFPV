// Appended to the offline wall harness by test_native.ps1.
use airframe::Airframe;
use bridge::Props;
mod chase;
mod test_motion;

// Check both ends of the swept hinge in body and world space. The tip
// cannot creep along the hinge, even when the aircraft is inverted.
fn elevon_sweep(plane: [Vec3; 3]) {
    let wing = Airframe::Chupito;
    assert_eq!(part_count(wing), 8);
    assert_eq!(part_count(Airframe::Five), 5);
    let mut p = Props::default();
    for (k, side) in [(0, -1.0), (1, 1.0)] {
        let right = k == 1;
        let pivot = part_poses(wing, plane, &p)[2 + k].offset;
        let point =
            |basis: [Vec3; 3], x: f32, y: f32, z: f32| basis[0] * x + basis[1] * y + basis[2] * z;
        assert!(pivot.distance(point(plane, side * 0.185, -0.08997778, 0.00746346)) < 1e-6);
        assert_eq!(elevon_basis(plane, right, f32::NAN), plane);
        assert_eq!(elevon_basis(plane, right, 0.), plane);
        assert_eq!(
            elevon_basis(plane, right, 2.),
            elevon_basis(plane, right, 1.)
        );
        for input in [-1., -0.8, -0.6, 0.6, 0.8, 1.] {
            p.hubs[4 + k] = input;
            p.hubs[4 + (1 - k)] = -input;
            let poses = part_poses(wing, plane, &p);
            let surface = poses[2 + k].basis;
            assert_eq!(surface, elevon_basis(plane, right, input));
            // Endpoints baked in each object's local coordinates, in metres.
            // The rod eyes must stay on their pins even at the end stops.
            let servo = poses[4 + k];
            let rod = poses[6 + k];
            let horn_pin = pivot
                + point(
                    surface,
                    -side * 0.044,
                    -0.01596936 + 0.0017,
                    -0.001222116 + 0.019,
                );
            let servo_pin = servo.offset + point(servo.basis, 0., 0.0017, 0.019);
            let rod_end = rod.offset + point(rod.basis, 0., 0.077, -0.001);
            assert!(horn_pin.distance(rod.offset) < 1e-6);
            assert!(servo_pin.distance(rod_end) < 1e-6);
            assert!((horn_pin.distance(servo_pin) - 0.07700649).abs() < 1e-6);
            for i in 0..3 {
                assert!((surface[i].length() - 1.).abs() < 1e-5);
                assert!(surface[i].dot(surface[(i + 1) % 3]).abs() < 1e-5);
            }
            let end = |r| point(r, side * 0.104, 0.037746, 0.002889);
            assert!(end(surface).distance(end(plane)) < 0.00001);
            let trailing = -surface[1] * 0.037;
            let lift = trailing.dot(plane[2]);
            assert!(input * lift > 0.);
            if input.abs() == 1. {
                assert!((0.016..0.019).contains(&lift.abs()));
            }
        }
    }
}

fn chase_flight() {
    // At 30 game ticks/s the wing travels about a metre between draws.
    // Vary the step, speed and city coordinates. A stale world-space camera
    // or smoothed aircraft position would change the apparent wing span.
    let mut camera = chase::Chase::default();
    let mut now = 0;
    let mut at = Vec3::new(-2450., -5100., 170.);
    let mut last = Vec3::ZERO;
    for i in 0..720 {
        let dt = [33, 17, 41, 35, 24, 50][i % 6];
        now += dt;
        let rows = math::basis((i as f32 * 0.01).sin() * 0.55);
        let distance = (15. + (i % 22) as f32) * dt as f32 * 0.001;
        at = at + rows[1] * distance;
        let (eye, _) = camera.pose(at, rows, &[], now).unwrap();
        assert!(eye.distance(at - rows[1] * 1.52 + Vec3::UP * 0.51) < 0.001);
        assert!((eye.distance(at) - chase::RANGE).abs() < 0.001);
        if i > 0 {
            assert!(eye.distance(last) < distance + 0.02);
        }
        last = eye;
    }
    assert_eq!(camera.take_min_range(), chase::RANGE);

    // Use the same game probes as flight, with a wall behind the wing.
    let back = [-Vec3::new(1., 0., 0.), Vec3::new(0., -1., 0.), Vec3::UP];
    let wall = Game {
        width: 0.,
        horizontal: false,
        _m: &(),
    };
    let at = Vec3::new(0., -0.95, 10.);
    let (planes, _) = world::surroundings(&wall, at, back[1] * 20., None, 0, None);
    let (near, _) = camera.pose(at, back, &planes, 30000).unwrap();
    assert!((-0.09..-0.06).contains(&near.y), "eye={near:?}");
    assert!(camera.take_min_range() < 1.);
    // A one-frame miss cannot pump the camera back and forth.
    assert_eq!(camera.pose(at, back, &[], 30033).unwrap().0, near);
    assert_eq!(camera.pose(at, back, &planes, 30066).unwrap().0, near);
    let mut prev = near.distance(at);
    for i in 1..=15 {
        let (eye, _) = camera.pose(at, back, &[], 30066 + i * 33).unwrap();
        let current = eye.distance(at);
        assert!((prev..=prev + 0.100).contains(&current));
        prev = current;
    }
    assert!((prev - chase::RANGE).abs() < 0.001);
    // A wall long behind the lens, a moving object and a real opening
    // should all leave the full chase distance available.
    let far = Vec3::new(0., -2., 10.);
    let (eye, _) = camera.pose(far, back, &planes, 30600).unwrap();
    assert!((eye.distance(far) - chase::RANGE).abs() < 0.001);
    let mut moving = planes;
    for p in &mut moving {
        p.object = 7;
    }
    let (eye, _) = camera.pose(at, back, &moving, 30633).unwrap();
    assert!((eye.distance(at) - chase::RANGE).abs() < 0.001);
    let gap = Game {
        width: 1.4,
        horizontal: false,
        _m: &(),
    };
    let (planes, _) = world::surroundings(&gap, at, back[1] * 20., None, 0, None);
    let (eye, _) = camera.pose(at, back, &planes, 30666).unwrap();
    assert!((eye.distance(at) - chase::RANGE).abs() < 0.001);
    let close = Vec3::new(0., -0.36, 10.);
    let (planes, _) = world::surroundings(&wall, close, Vec3::ZERO, None, 0, None);
    assert!(camera.pose(close, back, &planes, 30700).is_none());
    println!("Chase passed 720 moving poses, wall clearance, missed hit, recovery, moving object, opening and fallback");
}

fn mojito_gt() {
    let gt = Airframe::MojitoGT;
    assert_eq!(mojito_travel(f32::NAN), 0.);
    assert_eq!(mojito_travel(f32::INFINITY), 0.);
    assert_eq!(mojito_travel(2.), 1.);
    assert_eq!(mojito_travel(-2.), -1.);
    let mut last = 0.;
    for n in 1..=1000 {
        let command = n as f32 / 1000.;
        let travel = mojito_travel(command);
        assert!(travel > last && travel <= 1.);
        assert_eq!(mojito_travel(-command), -travel);
        last = travel;
    }
    let mut p = Props {
        radius: 0.1016,
        blades: 2,
        broken: 3 << 30,
        axes: [1., 0., 0., 0., 0., 1., 0., 1., 0.],
        center: [0., -0.008, -0.392],
        ..Default::default()
    };
    p.hubs[..4].copy_from_slice(&[0., 0.008, -0.878, 18_000.]);
    assert!(p.mojito() && p.matches_count(1) && !p.matches_count(4));
    assert_eq!(Airframe::candidate(&p), gt);
    assert!(gt.supports_los(&p) && !Airframe::Chupito.supports_los(&p));
    assert!(!Props {
        broken: 1 << 30,
        ..p
    }
    .mojito());
    assert_eq!(part_count(gt), 14);
    assert_eq!(motors(&p).unwrap()[0], 0);
    let body = p.motor_offset(0);
    let level = math::basis(0.);
    assert!(hub(gt, level, 0).distance(Vec3::new(body[0], body[1], body[2])) < 1e-6);
    assert_eq!(
        rotor_basis(gt, level, 0., 1.),
        [level[0], level[2], -level[1]]
    );
    let mut camera = chase::Chase::default();
    for (gt_view, scale) in [(true, 1.625), (false, 1.), (true, 1.625)] {
        camera.frame_wing(gt_view);
        let (eye, _) = camera.pose(Vec3::ZERO, level, &[], 48).unwrap();
        assert!((eye.length() - chase::RANGE * scale).abs() < 1e-5);
    }
    for roll in -18..=18 {
        let (s, c) = (roll as f32 * 5.0).to_radians().sin_cos();
        let rotation = [0., s, 0., c];
        let rows = model::rows(rotation);
        // Acro spends most of a flight near centre. Cover small corrections,
        // pitch, roll, independent inputs and the actual mechanical stops.
        for [left, right] in [
            [0., 0.], [0.1, 0.1], [-0.1, -0.1], [0., 0.1], [-0.1, 0.],
            [0.24, -0.26], [-0.5, 0.5], [0.5, -0.5], [-1., 1.], [1., -1.],
        ] {
            p.hubs[4] = left;
            p.hubs[5] = right;
            let poses = part_poses(gt, rows, &p);
            for i in 0..2 {
                for (slot, link, length) in [(2, 0.106883116, 0.107), (8, 0.08184742, 0.082)] {
                    let flap = poses[slot + i];
                    let servo = poses[slot + 2 + i];
                    let rod = poses[slot + 4 + i];
                    let pin = |p: PartPose| p.offset + p.basis[1] * 0.0017 + p.basis[2] * 0.019;
                    let end = rod.offset + rod.basis[1] * link + rod.basis[2] * 0.005;
                    assert!(pin(flap).distance(rod.offset) < 1e-6);
                    assert!(pin(servo).distance(end) < 1e-6);
                    assert!((pin(servo).distance(pin(flap)) - length).abs() < 1e-6);
                    assert_eq!(servo.basis, flap.basis);
                    let input = p.hubs[4 + i];
                    if input == 0. {
                        assert_eq!(flap.basis, rows);
                        continue;
                    }
                    // Distance behind the hinge at each horn in mojito.py.
                    let chord_mm = if slot == 2 { 60.73 } else { 52.49 };
                    let lift = (-flap.basis[1]).dot(rows[2]) * chord_mm * input.signum();
                    assert!(lift > 0.);
                    if input.abs() == 0.1 {
                        assert!((6.5..8.).contains(&lift), "slot {slot} side {i}: {lift} mm");
                    }
                    if input.abs() == 1. {
                        let limit = if slot == 2 { 19_f32 } else { 23_f32 };
                        // Recover the rotation angle independently of hinge sweep and dihedral.
                        let trace: f32 = (0..3).map(|j| flap.basis[j].dot(rows[j])).sum();
                        assert!((0.5 * (trace - 1.) - limit.to_radians().cos()).abs() < 1e-5);
                        assert!((18.0..20.0).contains(&lift));
                    }
                }
            }
        }
        let sweep = world::sweep(Some(&p), gt, rotation);
        assert!(sweep.is_some());
        let mut paths = Vec::new();
        world::tip_tracks(&p, rows, rows[1], |v| paths.push(v));
        assert_eq!(paths.len(), 22);
        // At 70 m/s the GT needs to see beyond the Chupito's 4 m horizon.
        for horizontal in [true, false] {
            for width in [1.24, 1.32] {
                let wall = Game {
                    width,
                    horizontal,
                    _m: &(),
                };
                let (planes, _) = world::surroundings(
                    &wall,
                    Vec3::new(0., -5., 10.),
                    rows[1] * 70.,
                    None,
                    0,
                    sweep,
                );
                // The neighbouring station sits 25 mm inboard. A clear ray
                // there can trim the tip's 60 mm disc at the edge of the gap.
                let project = |v: Vec3| if horizontal { v.z.abs() } else { v.x.abs() };
                let tip = planes.iter().any(|p| {
                    let [x, y, z] = p.point;
                    p.radius > 0.
                        && p.radius <= 0.060
                        && y.abs() < 1e-5
                        && project(Vec3::new(x, y, z - 10.)) >= width * 0.5
                });
                let reach = 0.650 * project(rows[0]) + 0.016 * project(rows[2]);
                assert_eq!(
                    tip,
                    reach >= width * 0.5,
                    "GT roll={roll} wall={horizontal} gap={width}"
                );
            }
        }
    }
    println!(
        "Mojito GT selection, framing, pusher, four moving surfaces and linkages and 148 high-speed wall scans passed"
    );
}

fn era_models() {
    let rows = model::rows([0.,0.,0.,1.]);
    let mut p = Props { radius: 0.06477, blades: 3,
        axes: [1.,0.,0.,0.,0.,1.,0.,1.,0.], ..Default::default() };
    for i in 0..4 {
        let x = if i<2 {0.090} else {-0.090};
        let y = if i%2==1 {0.0675} else {-0.0675};
        p.hubs[4*i..4*i+4].copy_from_slice(&[x,0.005,y,1800.]);
    }
    for (kind,flags) in [(Airframe::Era,1<<27),(Airframe::EraNano,3<<26)] {
        p.broken = flags | 5;
        assert_eq!(Airframe::candidate(&p), kind);
        assert!(kind.supports_los(&p) && !p.wing() && !p.leds_off());
        let map=motors(&p).unwrap();
        assert_eq!(map,[3,1,2,0]);
        for (i,&motor) in map.iter().enumerate() {
            let [x,y,_]=p.motor_offset(motor);
            assert!(hub(kind,rows,i).distance(Vec3::new(x,y,0.030))<1e-6);
        }
        let mut probes=Vec::new();
        world::tip_tracks(&p,rows,rows[0],|v| probes.push(v));
        assert!(probes.iter().any(|v| (v.y.abs()-0.13227).abs()<1e-5));
        assert!(probes.iter().all(|v| v.y.abs()<0.133));
    }
    p.broken=15;
    assert_eq!(Airframe::candidate(&p), Airframe::Five);
    println!("Both ERA frames, native hubs, LOS, compressed-X probes and stock fallback passed");
}

fn main() {
    era_models();
    test_motion::sleigh();
    mojito_gt();
    chase_flight();
    let mut p = Props {
        radius: 0.0635,
        blades: 3,
        broken: 1 << 31,
        axes: [1., 0., 0., 0., 0., 1., 0., 1., 0.],
        center: [0., -0.008, -0.190],
        ..Default::default()
    };
    p.hubs[..4].copy_from_slice(&[0., 0.006, -0.415, 20_000.]);
    let wing = Airframe::Chupito;
    assert!(p.matches_count(1) && !p.matches_count(4) && !p.matches_count(0));
    assert_eq!(Airframe::candidate(&p), wing);
    assert!(!p.leds_off());
    for (bit, model) in [(0, wing), (1 << 30, Airframe::MojitoGT)] {
        let off = Props { broken: p.broken | bit | (1 << 29), ..p };
        assert!(off.leds_off() && off.matches_count(1));
        assert_eq!(Airframe::candidate(&off), model);
        assert_eq!(off.broken & 15, 0);
    }
    assert!(!Props { broken: 1 << 29, ..p }.leds_off());
    assert!(!p.five_inch() && !p.five_inch_or_larger());
    assert!(wing.supports_los(&p) && !Airframe::Five.supports_los(&p));
    assert_eq!(wing.drop_m(), 0.0);
    assert_eq!(wing.fpv_guards(&mut p), None);
    assert_eq!(motors(&p).unwrap()[0], 0);
    assert!(phase_step(p.hubs[3], 1. / 30.) > 0.);
    assert_eq!(phase_step(0., 1. / 30.), 0.);
    let body = p.motor_offset(0);
    let rows = math::basis(0.);
    assert!(hub(wing, rows, 0).distance(Vec3::new(body[0], body[1], body[2])) < 1e-6);
    assert_eq!(
        rotor_basis(wing, rows, 0., 1.),
        [rows[0], rows[2], -rows[1]]
    );
    assert_eq!(
        rotor_basis(wing, rows, 1., 0.),
        [rows[2], -rows[0], -rows[1]]
    );
    for broken in 0..16 {
        let quad = Props { broken, ..p };
        assert!(!quad.matches_count(1) && quad.matches_count(4));
        assert_eq!(Airframe::candidate(&quad), Airframe::Five);
        assert!(quad.five_inch() && quad.five_inch_or_larger());
        assert_eq!(rotor_basis(Airframe::Five, rows, 0., 1.), rows);
    }
    let mut samples = 0;
    for roll in -18..=18 {
        let (s, c) = (roll as f32 * 5.0).to_radians().sin_cos();
        let rotation = [0., s, 0., c];
        let basis = model::rows(rotation);
        let sweep = world::sweep(Some(&p), wing, rotation);
        assert!(sweep.is_some());
        for pitch in -9..=9 {
            let (s, c) = (pitch as f32 * 10.0).to_radians().sin_cos();
            let travel = Vec3::new(0., c, s);
            let right = Vec3::new(basis[0].x, -s * basis[0].z, c * basis[0].z);
            let up = Vec3::new(basis[2].x, -s * basis[2].z, c * basis[2].z);
            let plane = [right, travel, up];
            elevon_sweep(plane);
            let at = Vec3::new(-6800., -100., 45.);
            let mut camera = chase::Chase::default();
            let (eye, dir) = camera.pose(at, plane, &[], 0).unwrap();
            assert!((eye.distance(at) - chase::RANGE).abs() < 0.001);
            assert!((eye - at).dot(travel) < -0.99 && dir.dot(travel) > 0.94);
            assert!((dir.length() - 1.).abs() < 1e-5);
            let mut paths = Vec::new();
            world::tip_tracks(&p, basis, travel, |v| paths.push(v));
            assert!((8..=14).contains(&paths.len()));
            assert!(paths
                .iter()
                .all(|v| v.is_finite() && v.dot(travel).abs() < 1e-5));
            samples += 1;
        }
        // Only offset hits have the 60 mm support radius at this range.
        // The level wing spans 800 mm. A 90 degree roll swaps the axes.
        for horizontal in [true, false] {
            for width in [0.74, 0.82] {
                let wall = Game {
                    width,
                    horizontal,
                    _m: &(),
                };
                let (planes, _) = world::surroundings(
                    &wall,
                    Vec3::new(0., -1., 10.),
                    Vec3::new(0., 25., 0.),
                    None,
                    0,
                    sweep,
                );
                let tip = planes.iter().any(|p| (p.radius - 0.060).abs() < 1e-5);
                let reach = if horizontal {
                    0.400 * basis[0].z.abs() + 0.012 * basis[2].z.abs()
                } else {
                    0.400 * basis[0].x.abs() + 0.012 * basis[2].x.abs()
                };
                assert_eq!(
                    tip,
                    reach >= width * 0.5,
                    "roll={roll} wall={horizontal} gap={width}"
                );
            }
        }
    }
    println!("Chupito native selection, pusher basis, both elevons and linkages, {samples} camera poses and sweeps and 148 wall scans passed");
}
