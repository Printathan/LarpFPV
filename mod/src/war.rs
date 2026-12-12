//! War mode (F4 > War mode, larpfpv.ini war_mode): fpvhost flies the war drone only (a 7" made 25%
//! heavier), and it explodes when it hits a vehicle or a person. A cinematic camera then shows the
//! blast for a few seconds before the view goes back to the character; F2 takes off a new drone.
//!
//! The hit comes from the world probes (world.rs): a vehicle or person within reach of the drone,
//! met fast enough, or met just as the drone was knocked off its path (a fast drone bounces off
//! between two ticks). Landing gently on a car or hovering beside someone does nothing.
//!
//! Animals are left out: hitting one sets nothing off, and the animals around a blast are kept
//! from its damage, fire and knock-down for a few seconds. A person has hands (the PH_R_Hand or
//! PH_L_Hand prop bone, as the pilot gear uses); the game's animals don't.

use alloc::vec::Vec;
use core::cell::UnsafeCell;

use zrox::query::Hits;
use zrox::{Camera, DamageType, Entity, EntityKind, Game, Mod, Rotation, ScriptHandle, Vec3};

use crate::gear;
use crate::world::{self, Contact, Touched};

/// joaat32 of PH_L_Hand (PH_R_Hand is gear::PH_R_HAND).
const PH_L_HAND: u32 = 0x3331_f5d7;
/// Animals this close to a blast are kept from it...
const SHIELD_RADIUS_M: f32 = 30.0;
/// ...for this long (the fireball, burning bits and the shock wave are over by then).
const SHIELD_MS: u64 = 10_000;

/// An animal kept from a blast, with what to give back afterwards.
struct Shielded {
    address: usize,
    slot: u32,
    explosion: f32,
    fire: f32,
    ragdoll: bool,
}

/// `[mod]` settings `war_*` in larp_fpv.toml.
#[derive(Clone, Copy, Debug)]
struct Tuning {
    /// `war_explosion`: the kind of explosion, an index into the game's explosion table.
    kind: u32,
    /// `war_min_speed` (m/s): slower meetings with a vehicle or person don't set it off.
    min_speed: f32,
    /// `war_camera_ms`: how long the cinematic camera shows the blast.
    camera_ms: u64,
}

/// From the drone's centre: a 7" reaches about this far with its props and frame.
const CONTACT_M: f32 = 0.45;
/// A change of velocity this big in one tick is a knock: the drone hit something.
const KNOCK_MPS: f32 = 3.0;
/// The front trigger: a half disc in the drone's plane reaching this far ahead of its centre (a
/// little past the front props of a 7")...
const TRIGGER_M: f32 = 0.35;
/// ...starting this far ahead of the centre...
const TRIGGER_AHEAD_M: f32 = 0.05;
/// ...and this far above or below the drone's plane.
const TRIGGER_HALF_THICK_M: f32 = 0.06;
/// For this long after arming the trigger is off (the drone may sit on the ground).
const ARM_GRACE_MS: u64 = 1000;
/// The trigger's own probes: degrees from straight ahead, towards the right.
const TRIGGER_DIRS: [f32; 5] = [0.0, -40.0, 40.0, -80.0, 80.0];

/// The drone at a tick.
struct Tick {
    at: Vec3,
    velocity: Vec3,
    /// Its right, forward and up axes.
    axes: Option<[Vec3; 3]>,
    touches: Vec<Contact>,
    when: u64,
}

/// The cinematic camera: how far back from the blast and how high it starts, its field of view,
/// and how it drifts (degrees per second around the blast, metres per second up).
const CAM_BACK: f32 = 9.0;
const CAM_UP: f32 = 3.5;
const CAM_FOV: f32 = 55.0;
const CAM_ORBIT_DEG_S: f32 = 7.0;
const CAM_RISE_M_S: f32 = 0.35;

struct Cinematic {
    camera: Camera,
    blast: Vec3,
    /// Angle (radians about +Z) and distance of the camera from the blast, sideways, and its height.
    angle: f32,
    distance: f32,
    height: f32,
    started: u64,
}

struct State {
    tuning: Tuning,
    /// The drone at the last tick: velocity, the contact found then, the clock.
    last: Option<Tick>,
    /// When the drone armed (None while disarmed).
    armed_since: Option<u64>,
    cinematic: Option<Cinematic>,
    /// Animals kept from the last blasts, and until when.
    shielded: Vec<Shielded>,
    shield_until: u64,
    /// The last animal the drone met (logged once).
    last_animal: usize,
}

struct Slot(UnsafeCell<Option<State>>);
unsafe impl Sync for Slot {}
static STATE: Slot = Slot(UnsafeCell::new(None));

fn state() -> &'static mut State {
    // SAFETY: Z-ROX's home thread only, like the other modules.
    let s = unsafe { &mut *STATE.0.get() };
    s.get_or_insert_with(|| State {
        tuning: Tuning { kind: 0, min_speed: 3.0, camera_ms: 3000 },
        last: None,
        armed_since: None,
        cinematic: None,
        shielded: Vec::new(),
        shield_until: 0,
        last_animal: 0,
    })
}

/// Reads the `war_*` settings.
pub fn configure(module: &mut Mod) {
    let t = &mut state().tuning;
    let text = |key: &str| module.setting(key).map(|s| alloc::string::String::from(s.trim().trim_matches('"')));
    if let Some(s) = text("war_explosion") {
        match s.parse::<u32>() {
            Ok(k) if k <= 255 => t.kind = k,
            _ => zrox::log!("larp-fpv: [mod] war_explosion = {s} is not 0 to 255; using {}", t.kind),
        }
    }
    if let Some(s) = text("war_min_speed") {
        match s.parse::<f32>() {
            Ok(v) if v.is_finite() && v >= 0.0 => t.min_speed = v,
            _ => zrox::log!("larp-fpv: [mod] war_min_speed = {s} is not a number; using {}", t.min_speed),
        }
    }
    if let Some(s) = text("war_camera_ms") {
        match s.parse::<u64>() {
            Ok(v) => t.camera_ms = v.min(30_000),
            _ => zrox::log!("larp-fpv: [mod] war_camera_ms = {s} is not a whole number; using {}", t.camera_ms),
        }
    }
    zrox::log!(
        "larp-fpv: war mode settings: explosion kind {}, from {:.1} m/s, camera {} ms",
        t.kind, t.min_speed, t.camera_ms
    );
}

/// Forgets the last tick (no flight, paused, or war mode off).
pub fn reset() {
    let s = state();
    s.last = None;
    s.armed_since = None;
}

/// Each tick of a war mode flight, after the world probes: where the drone sets off now, if it
/// does: the point, the drone's velocity coming in, and what it hit (for the log).
#[allow(clippy::too_many_arguments)]
pub fn hit(game: &Game<'_>, at: Vec3, velocity: Vec3, rotation: [f32; 4], armed: bool, ignore: Option<&Entity<'_>>, own: usize) -> Option<(Vec3, Vec3)> {
    let s = state();
    let now = game.now_ms();
    let axes = rotation.iter().all(|v| v.is_finite()).then(|| crate::model::rows(rotation));
    let mut touches = world::touches();
    // The trigger's own probes, across the half disc in front: the world probes are fixed to the
    // world's axes and miss a thin plate in a tilted drone's plane.
    if armed {
        if let Some([right, forward, _]) = axes {
            let dirs = TRIGGER_DIRS.map(|deg: f32| {
                let r = deg.to_radians();
                forward * libm::cosf(r) + right * libm::sinf(r)
            });
            touches.extend(world::trigger_probes(game, at, &dirs, TRIGGER_M, ignore, own));
        }
    }
    let last = s.last.replace(Tick { at, velocity, axes, touches: touches.clone(), when: now });
    if !armed {
        s.armed_since = None;
        return None;
    }
    // Just armed: the drone may still sit on the ground with its trigger next to it.
    if now.saturating_sub(*s.armed_since.get_or_insert(now)) < ARM_GRACE_MS {
        return None;
    }
    let last = last.filter(|l| now.saturating_sub(l.when) <= 500);
    let last_velocity = last.as_ref().map_or(velocity, |l| l.velocity);
    // The faster of the two is the speed it came in with (it may have bounced already).
    let incoming = if last_velocity.length() > velocity.length() { last_velocity } else { velocity };
    let knocked = (velocity - last_velocity).length() >= KNOCK_MPS;

    // The trigger on the front: anything at all touching it now, or anything it was about to touch
    // last tick when the drone was knocked off its path since.
    let front_now = axes.and_then(|a| touches.iter().copied().find(|c| on_trigger(c, at, a, TRIGGER_M) && !animal(game, s, c)));
    let front_last = last.as_ref().filter(|_| knocked).and_then(|l| {
        let a = l.axes?;
        let reach = TRIGGER_M + l.velocity.length() * 0.1;
        l.touches.iter().copied().find(|c| on_trigger(c, l.at, a, reach) && !animal(game, s, c))
    });
    // Or knocked back from the front by anything close ahead (too fast for the probes to see it
    // on the trigger itself).
    let dv = velocity - last_velocity;
    let front_knock = last.as_ref().and_then(|l| {
        let [_, forward, _] = l.axes?;
        if !(knocked && dv.dot(forward) < -0.6 * dv.length()) {
            return None;
        }
        let reach = TRIGGER_M + 0.3 + l.velocity.length() * 0.1;
        let ahead = |c: &&Contact, from: Vec3| (c.point - from).dot(forward) > 0.0 && c.distance <= reach;
        touches.iter().find(|c| ahead(c, at)).or_else(|| l.touches.iter().find(|c| ahead(c, l.at))).copied()
    }).filter(|c| !animal(game, s, c));
    if let Some(c) = front_now.or(front_last).or(front_knock) {
        zrox::log!(
            "larp-fpv: war mode: the front trigger touched {} at {:.1} m/s{}",
            what(c.kind), (incoming - c.velocity).length(),
            if front_now.is_none() { " (knocked off its path)" } else { "" }
        );
        return Some((c.point, incoming));
    }

    // A vehicle or a person anywhere around the drone, met fast enough.
    let people = |c: &&Contact| matches!(c.kind, Touched::Vehicle | Touched::Ped);
    let nearest = |list: &[Contact], reach: f32| list.iter().filter(people).filter(|c| c.distance <= reach).min_by(|a, b| a.distance.total_cmp(&b.distance)).copied();
    let touching = nearest(&touches, CONTACT_M);
    let knocked_into = last.as_ref().filter(|_| knocked).and_then(|l| nearest(&l.touches, CONTACT_M + l.velocity.length() * 0.1));
    let c = touching.or(knocked_into)?;
    if animal(game, s, &c) {
        return None;
    }
    let speed = (incoming - c.velocity).length();
    if speed < s.tuning.min_speed {
        return None;
    }
    zrox::log!(
        "larp-fpv: war mode: the drone hit {} ({:#x}) at {:.1} m/s{}",
        what(c.kind), c.address, speed,
        if touching.is_none() { " (knocked off its path)" } else { "" }
    );
    Some((c.point, incoming))
}

/// Whether a probe hit lies on the front trigger: a half disc of `reach` metres in the drone's
/// own plane, ahead of its centre, a few centimetres thick.
fn on_trigger(c: &Contact, at: Vec3, [right, forward, up]: [Vec3; 3], reach: f32) -> bool {
    let d = c.point - at;
    let (side, ahead, height) = (d.dot(right), d.dot(forward), d.dot(up));
    ahead >= TRIGGER_AHEAD_M && height.abs() <= TRIGGER_HALF_THICK_M && ahead * ahead + side * side <= reach * reach
}

/// Whether the hit is an animal (they never set the drone off); logged once per animal.
fn animal(game: &Game<'_>, s: &mut State, c: &Contact) -> bool {
    let is = c.kind == Touched::Ped && c.handle.is_some_and(|h| is_human(game, h) == Some(false));
    if is && s.last_animal != c.address {
        s.last_animal = c.address;
        zrox::log!("larp-fpv: war mode: the drone met an animal ({:#x}); no explosion", c.address);
    }
    is
}

fn what(kind: Touched) -> &'static str {
    match kind {
        Touched::Map => "the map (ground, a wall, a building)",
        Touched::Vehicle => "a vehicle",
        Touched::Ped => "a person",
        Touched::Object => "an object",
    }
}

/// Sets off the explosion at `at` and shows it with the cinematic camera, which is rendering when
/// this returns (the FPV camera can go). `incoming`: the drone's velocity, to look from behind it.
pub fn detonate(game: &Game<'_>, at: Vec3, incoming: Vec3) {
    let s = state();
    s.last = None;
    let t = s.tuning;
    shield_animals(game, s, at);
    match game.add_explosion(at, t.kind, 1.0, true, false, 1.0) {
        Ok(()) => zrox::log!("larp-fpv: war mode: explosion (kind {}) at ({:.1}, {:.1}, {:.1})", t.kind, at.x, at.y, at.z),
        Err(e) => zrox::log!("larp-fpv: war mode: no explosion: {e}"),
    }
    // Stream the world around the blast while the camera looks at it.
    let _ = game.set_streaming_focus(Some(at), 2500);
    if t.camera_ms == 0 {
        return;
    }
    // From behind where the drone came from, a little to the side; the clearest of four sides.
    let back = Vec3::new(-incoming.x, -incoming.y, 0.0);
    let base = if back.length() > 0.5 { libm::atan2f(back.y, back.x) } else { 0.0 } + 0.35;
    let mut best = (base, 0.0f32);
    for k in 0..4 {
        let angle = base + k as f32 * core::f32::consts::FRAC_PI_2;
        let room = clear_distance(game, at, angle);
        if room > best.1 + 0.5 {
            best = (angle, room);
        }
        if room >= CAM_BACK {
            break;
        }
    }
    let (angle, room) = best;
    let distance = room.clamp(2.5, CAM_BACK);
    let from = place(at, angle, distance, CAM_UP);
    let camera = match game.create_camera(from, Rotation::default(), CAM_FOV) {
        Ok(c) => c,
        Err(e) => {
            zrox::log!("larp-fpv: war mode: no cinematic camera: {e}");
            return;
        }
    };
    let _ = camera.look_at(from, at);
    if let Err(e) = game.render_cameras(&camera, 0) {
        zrox::log!("larp-fpv: war mode: the cinematic camera did not show: {e}");
        camera.destroy();
        return;
    }
    crate::camera_guard::begin(game.now_ms() + 1500);
    zrox::log!("larp-fpv: war mode: cinematic camera {:.1} m from the blast for {} ms", distance, t.camera_ms);
    s.cinematic = Some(Cinematic { camera, blast: at, angle, distance, height: CAM_UP, started: game.now_ms() });
}

/// Whether the cinematic camera is showing.
pub fn cinematic() -> bool {
    state().cinematic.is_some()
}

/// Whether a ped is a person (has hands); None if the bone lookup isn't available.
fn is_human(game: &Game<'_>, h: ScriptHandle) -> Option<bool> {
    let right = gear::bone_index(game, h, gear::PH_R_HAND)?;
    Some(right >= 0 || gear::bone_index(game, h, PH_L_HAND).is_some_and(|b| b >= 0))
}

/// Keeps the animals around a blast at `at` from its damage, its fire and being knocked down.
fn shield_animals(game: &Game<'_>, s: &mut State, at: Vec3) {
    let Ok(near) = game.entities_near(EntityKind::Ped, at, SHIELD_RADIUS_M) else { return };
    let player = game.player().ok().map(|p| p.entity().address());
    let mut count = 0;
    for e in near {
        if Some(e.address()) == player || s.shielded.iter().any(|a| a.address == e.address() && a.slot == e.slot()) {
            continue;
        }
        let Some(p) = e.as_ped() else { continue };
        let Ok(h) = p.handle() else { continue };
        if is_human(game, h) != Some(false) {
            continue;
        }
        let explosion = p.damage_multiplier(DamageType::EXPLOSION).unwrap_or(1.0);
        let fire = p.damage_multiplier(DamageType::FIRE).unwrap_or(1.0);
        let ragdoll = p.can_ragdoll().unwrap_or(true);
        let _ = p.set_proof(DamageType::EXPLOSION, true);
        let _ = p.set_proof(DamageType::FIRE, true);
        let _ = p.set_can_ragdoll(false);
        s.shielded.push(Shielded { address: e.address(), slot: e.slot(), explosion, fire, ragdoll });
        count += 1;
    }
    s.shield_until = game.now_ms() + SHIELD_MS;
    if count > 0 {
        zrox::log!("larp-fpv: war mode: {count} animal(s) within {SHIELD_RADIUS_M:.0} m kept from the blast");
    }
}

/// Gives the shielded animals their own damage and fall settings back.
fn unshield(game: &Game<'_>, s: &mut State) {
    if s.shielded.is_empty() {
        return;
    }
    let peds = game.peds();
    for a in s.shielded.drain(..) {
        if let Some(p) = peds.iter().find(|p| p.address() == a.address && p.slot() == a.slot) {
            let _ = p.set_damage_multiplier(DamageType::EXPLOSION, a.explosion);
            let _ = p.set_damage_multiplier(DamageType::FIRE, a.fire);
            let _ = p.set_can_ragdoll(a.ragdoll);
        }
    }
    zrox::log!("larp-fpv: war mode: animals back to normal");
}

/// The mod unloads: the camera back, the animals as they were.
pub fn unload(game: &Game<'_>) {
    end(game);
    unshield(game, state());
}

/// Each tick: drifts the cinematic camera around the blast, and gives the view back to the
/// character when its time is up; gives shielded animals back to the game once the blast is over.
pub fn tick(game: &Game<'_>) {
    let s = state();
    let now = game.now_ms();
    if !s.shielded.is_empty() && now >= s.shield_until {
        unshield(game, s);
    }
    let Some(c) = s.cinematic.as_mut() else { return };
    let elapsed = now.saturating_sub(c.started);
    if elapsed >= s.tuning.camera_ms || !c.camera.exists() {
        end(game);
        return;
    }
    let secs = elapsed as f32 / 1000.0;
    let angle = c.angle + CAM_ORBIT_DEG_S.to_radians() * secs;
    let from = place(c.blast, angle, c.distance, c.height + CAM_RISE_M_S * secs);
    let _ = c.camera.set_position(from);
    let _ = c.camera.look_at(from, c.blast);
    crate::camera_guard::renew(now + 1500);
    if !game.cameras_rendering() || !c.camera.is_rendering() {
        let _ = game.render_cameras(&c.camera, 0);
    }
}

/// The view back to the character.
pub fn end(game: &Game<'_>) {
    let Some(c) = state().cinematic.take() else { return };
    crate::camera_guard::release();
    let _ = game.stop_rendering_cameras(0);
    if c.camera.exists() {
        c.camera.destroy();
    }
    let _ = game.set_streaming_focus(None, 0);
    zrox::log!("larp-fpv: war mode: camera back to the character");
}

fn place(blast: Vec3, angle: f32, distance: f32, height: f32) -> Vec3 {
    blast + Vec3::new(libm::cosf(angle) * distance, libm::sinf(angle) * distance, height)
}

/// How far the camera can go from the blast towards `angle` (up to CAM_BACK) before a wall.
fn clear_distance(game: &Game<'_>, blast: Vec3, angle: f32) -> f32 {
    let from = blast + Vec3::UP * 1.0;
    let to = place(blast, angle, CAM_BACK, CAM_UP);
    match game.raycast(from, to, Hits::MAP | Hits::VEHICLES | Hits::OBJECTS, None) {
        Ok(Some(hit)) => (hit.position.distance(from) - 0.8).max(0.0) * CAM_BACK / to.distance(from).max(0.01),
        _ => CAM_BACK,
    }
}
