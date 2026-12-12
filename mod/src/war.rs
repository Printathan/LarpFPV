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
use zrox::{Camera, DamageType, EntityKind, Game, Mod, Rotation, ScriptHandle, Vec3};

use crate::gear;
use crate::world::{self, Contact};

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
    last: Option<(Vec3, Option<Contact>, u64)>,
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
    state().last = None;
}

/// Each tick of a war mode flight, after the world probes: where the drone hits a vehicle or a
/// person, if it does now: where, the drone's velocity coming in, and whether a vehicle. `velocity` is the drone's now.
pub fn hit(game: &Game<'_>, velocity: Vec3, armed: bool) -> Option<(Vec3, Vec3, bool)> {
    let s = state();
    let now = game.now_ms();
    let contact = world::contact();
    let last = s.last.replace((velocity, contact, now));
    if !armed {
        return None;
    }
    let (last_velocity, last_contact) = match last {
        // A gap of more than half a second (a pause, a hitch): start over.
        Some((v, c, t)) if now.saturating_sub(t) <= 500 => (v, c),
        _ => (velocity, None),
    };
    // The faster of the two is the speed it came in with (it may have bounced already).
    let incoming = if last_velocity.length() > velocity.length() { last_velocity } else { velocity };
    let knocked = (velocity - last_velocity).length() >= KNOCK_MPS;
    // Touching it now, or knocked while it was just ahead (within the last tick's travel).
    let reach_last = CONTACT_M + last_velocity.length() * 0.1;
    let touching = contact.filter(|c| c.distance <= CONTACT_M);
    let knocked_into = last_contact.filter(|c| knocked && c.distance <= reach_last);
    let c = touching.or(knocked_into)?;
    // An animal: nothing goes off.
    if !c.vehicle && c.handle.is_some_and(|h| is_human(game, h) == Some(false)) {
        if s.last_animal != c.address {
            s.last_animal = c.address;
            zrox::log!("larp-fpv: war mode: the drone met an animal ({:#x}); no explosion", c.address);
        }
        return None;
    }
    let speed = (incoming - c.velocity).length();
    if speed < s.tuning.min_speed {
        return None;
    }
    zrox::log!(
        "larp-fpv: war mode: the drone hit a {} ({:#x}) at {:.1} m/s{}",
        if c.vehicle { "vehicle" } else { "person" },
        c.address,
        speed,
        if touching.is_none() { " (knocked off its path)" } else { "" }
    );
    Some((c.point, incoming, c.vehicle))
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
