//! People react by who they are: while People extras or game reactions are on (and NPC reactions
//! with them), an invisible, frozen, invincible ped without collision stands in for the drone, in
//! its own relationship group, which police, criminals and civilians dislike (People extras On) or
//! hate (On, police), so the game's own AI can target the drone; with People extras Off it is only
//! what game reactions aim at (react.rs), and nobody minds it. It watches armed people near the drone: whether they are in combat with the
//! stand-in, facing it, shooting, with a clear line; a decided hit shoves the drone (fpvhost applies
//! the kick), unless people_shots is false. Without a private relationship group there is no
//! stand-in. Home thread only.

use alloc::vec::Vec;
use core::cell::UnsafeCell;

use zrox::commands::{Args, Results};
use zrox::query::Hits;
use zrox::{Game, Mod, Model, Ped, Relationship, RelationshipGroup, ScriptHandle, Vec3};

use crate::peds::checked;

/// (name, hash, handler RVA read from the game's code), signature in the comment; the first
/// REQUIRED make a stand-in possible.
const B: [(&str, u64, usize); 12] = [
    ("FREEZE_ENTITY_POSITION", 0x294e_68ab_8261_0485, 0x03c0_8a00), // (entity, bool)
    ("SET_ENTITY_COLLISION", 0xf6ba_c473_0990_7df6, 0x03c1_34d0), // (entity, bool, bool, bool)
    ("SET_ENTITY_INVINCIBLE", 0x3bd9_0347_5a3c_78c9, 0x03c1_4370), // (entity, bool)
    ("SET_ENTITY_VISIBLE", 0x37b2_7ed0_e86b_4b03, 0x03c1_4f80), // (entity, bool)
    ("SET_BLOCKING_OF_NON_TEMPORARY_EVENTS", 0x9268_240b_6075_56b2, 0x04bd_5cb0), // (ped, bool)
    ("SET_PED_RELATIONSHIP_GROUP", 0x7d62_226d_37f5_8b53, 0x04bd_a5d0), // (ped, u32 group); called through zrox
    ("SET_PED_KEEP_TASK", 0xf043_fd10_68e2_c789, 0x04bd_95e0), // (ped, bool)
    ("SET_ENTITY_COORDS_NO_OFFSET", 0x53e2_5c7a_dc65_ccae, 0x03c1_36d0), // (entity, vec3, bool, bool, bool, f32)
    ("ADD_RELATIONSHIP_GROUP", 0xd6a6_dbc9_c781_cf9a, 0x04bc_66a0), // (u32 name hash, u32* out) -> bool
    ("IS_PED_IN_COMBAT", 0x9959_d871_b7a6_0e03, 0x03cd_46a0), // (ped, target ped) -> bool
    ("IS_PED_FACING_PED", 0xf5ab_a55c_28e9_b624, 0x04bd_03e0), // (ped, other ped, f32 degrees) -> bool
    ("IS_PED_SHOOTING", 0x32f8_0e5e_cb9e_97d7, 0x04bd_1930), // (ped) -> bool
];
const FREEZE: usize = 0;
const COLLISION: usize = 1;
const INVINCIBLE: usize = 2;
const VISIBLE: usize = 3;
const BLOCKING: usize = 4;
const REQUIRED: usize = 6;
const KEEP_TASK: usize = 6;
const NO_OFFSET: usize = 7;
const ADD_GROUP: usize = 8;
const IN_COMBAT: usize = 9;
const FACING: usize = 10;
const SHOOTING: usize = 11;

/// This game's group names that match a hash (police; criminals; civilians). The other 58 groups
/// are unnamed and may be animals, medics, firemen or mission groups, so they stay untouched.
const HOSTILE: [&str; 5] = ["COP", "CRIMINAL", "CIV", "RURAL", "TOURIST"];
const OWN_GROUP: &str = "LARPFPV_DRONE";
/// The chest, not the pelvis, at the drone.
const CHEST: f32 = 0.35;
const RANGE: f32 = 60.0;
/// A hit's shove (m/s): away from the shooter, up to SCATTER sideways, and DOWN downwards.
const KICK: f32 = 2.5;
const SCATTER: f32 = 0.8;
const DOWN: f32 = 0.5;

struct Track {
    addr: usize,
    /// Seconds engaged, halved by each sample it is not.
    track: f32,
    /// Last sample with IS_PED_SHOOTING true (0: never).
    shot_at: u64,
}

struct Live {
    h: ScriptHandle,
    addr: usize,
    group: RelationshipGroup,
    mode: i32,
    last_tick: u64,
    /// Where it was put last tick (read back this tick).
    target: Option<Vec3>,
    no_offset: bool,
    /// Since when the read-back error is above 0.5 m (0: it is not).
    err_since: u64,
    next_sample: u64,
    last_hit: u64,
    rng: u64,
    tracks: Vec<Track>,
}

#[derive(Default)]
struct State {
    /// people_standin = false in larp_fpv.toml.
    disabled: bool,
    /// people_shots (default true): a hit shoves the drone; false: hits are only logged.
    shots: bool,
    /// Session: bindings checked (Some(false): a required one is bad).
    bound: Option<bool>,
    hits_on: bool,
    /// Session: no stand-in any more (logged once).
    off: bool,
    added: bool,
    hostile: Option<Vec<(&'static str, RelationshipGroup)>>,
    /// This flight: spawning gave up; when model streaming started (0: not streaming).
    gave_up: bool,
    streaming_since: u64,
    /// This flight: the stand-in's group (resolved once, also while the model streams).
    group: Option<RelationshipGroup>,
    live: Option<Live>,
}

struct Slot(UnsafeCell<Option<State>>);
// SAFETY: only touched on Z-ROX's home thread, like lib.rs's FLIGHT.
unsafe impl Sync for Slot {}
static STATE: Slot = Slot(UnsafeCell::new(None));

fn state() -> &'static mut State {
    // SAFETY: home thread only; callers don't hold it across another call into here.
    unsafe { &mut *STATE.0.get() }.get_or_insert_with(State::default)
}

/// The stand-in's address: every other ped scan skips it.
pub fn address() -> Option<usize> {
    // SAFETY: home thread only.
    unsafe { &*STATE.0.get() }.as_ref().and_then(|s| s.live.as_ref()).map(|l| l.addr)
}

/// The stand-in's handle: game reactions aim at it.
pub fn handle() -> Option<ScriptHandle> {
    // SAFETY: home thread only.
    unsafe { &*STATE.0.get() }.as_ref().and_then(|s| s.live.as_ref()).map(|l| l.h)
}

/// Reads people_standin and people_shots from larp_fpv.toml (both default true).
pub fn configure(module: &mut Mod) {
    let s = state();
    s.disabled = !module.setting_bool("people_standin").unwrap_or(true);
    s.shots = module.setting_bool("people_shots").unwrap_or(true);
}

/// B row `i` through its handler check.
fn call(game: &Game<'_>, i: usize, a: &Args, slots: u32) -> Option<Results> {
    let (_, hash, rva) = B[i];
    if !checked(game, (hash, rva)) {
        return None;
    }
    // SAFETY: row i's signature (comment in B), read from the game's code; handle 2 slots,
    // bool/u32/f32 1, vec3 2; the handler is the one it was read from (checked above).
    unsafe { game.call_by_hash(hash, a, slots) }
}

fn set(game: &Game<'_>, i: usize, h: ScriptHandle, v: bool) -> bool {
    let mut a = Args::new();
    a.handle(h).bool(v);
    call(game, i, &a, 0).is_some()
}

fn two(game: &Game<'_>, i: usize, ped: ScriptHandle, other: ScriptHandle) -> Option<Results> {
    let mut a = Args::new();
    a.handle(ped).handle(other);
    if i == FACING {
        a.f32(30.0);
    }
    call(game, i, &a, 1)
}

/// Every tick the drone is in the air (npc::tick). `mode`: People extras; `react`: game reactions
/// give reaction tasks.
pub fn tick(game: &Game<'_>, mode: i32, react: bool, drone: Vec3, vel: Vec3) {
    let s = state();
    if mode < 1 && !react || s.disabled {
        remove(game, s);
        return;
    }
    if s.off {
        return;
    }
    let now = game.now_ms();
    let Some(l) = s.live.as_mut() else {
        create(game, s, mode, drone, now);
        return;
    };
    let Some(ped) = game.ped_from_handle(l.h).filter(|q| q.address() == l.addr) else {
        zrox::log!("larp-fpv: npc: stand-in {:#x} gone (the game removed it); no new one this flight", l.addr);
        s.gave_up = true;
        remove(game, s);
        return;
    };
    l.last_tick = now;
    if mode != l.mode {
        l.mode = mode;
        relationships(game, s.hostile.as_deref().unwrap_or(&[]), l.group, mode);
    }
    // The read-back error of last tick's move.
    if let (Some(t), Ok(at)) = (l.target, ped.position()) {
        let err = (at - t).length();
        l.err_since = if err <= 0.5 { 0 } else if l.err_since == 0 { now } else { l.err_since };
    }
    let target = drone - Vec3::UP * CHEST;
    let mut a = Args::new();
    a.handle(l.h).vec3(target).bool(false).bool(false).bool(false).f32(0.0);
    let moved = if l.no_offset && call(game, NO_OFFSET, &a, 0).is_some() { Ok(()) } else { ped.entity().set_position(target) };
    if !l.no_offset && (moved.is_err() || (l.err_since != 0 && now - l.err_since >= 1000)) {
        l.no_offset = true;
    }
    l.target = Some(target);
    let speed = vel.length();
    if l.mode >= 1 && now >= l.next_sample {
        l.next_sample = now + 100;
        sample(game, l, s.hits_on, s.shots, drone, speed, now);
    }
}

/// Removes a stand-in whose drone has not been in the air for 1 s (paused, settling). Every tick.
pub fn stale(game: &Game<'_>) {
    let s = state();
    if s.live.as_ref().is_some_and(|l| game.now_ms() > l.last_tick + 1000) {
        remove(game, s);
    }
}

/// The flight ended: no stand-in, and the next flight may try again.
pub fn end(game: &Game<'_>) {
    let s = state();
    remove(game, s);
    s.gave_up = false;
    s.streaming_since = 0;
    s.group = None;
}

fn remove(game: &Game<'_>, s: &mut State) {
    let Some(l) = s.live.take() else { return };
    for &(_, g) in s.hostile.iter().flatten() {
        let _ = game.set_relationship(g, l.group, Relationship::Neutral);
    }
    if let Some(q) = game.ped_from_handle(l.h).filter(|q| q.address() == l.addr) {
        let _ = q.entity().delete();
    }
}

/// Checks every binding once a session; false (and off) if a required one is bad.
fn bind(game: &Game<'_>, s: &mut State) -> bool {
    if let Some(ok) = s.bound {
        return ok;
    }
    let ok = |&(_, hash, rva): &(&str, u64, usize)| checked(game, (hash, rva));
    let required = B[..REQUIRED].iter().all(ok);
    s.hits_on = [IN_COMBAT, FACING, SHOOTING].iter().all(|&i| ok(&B[i]));
    if !required {
        s.off = true;
        zrox::log!("larp-fpv: npc: stand-in off for this session: a required command's handler is not the expected one");
    }
    s.bound = Some(required);
    required
}

/// The stand-in's private group (ADD_RELATIONSHIP_GROUP, tried once a session), or None. Resolves
/// the hostile groups once.
fn group(game: &Game<'_>, s: &mut State) -> Option<RelationshipGroup> {
    if s.hostile.is_none() {
        s.hostile = Some(HOSTILE.iter().map(|&n| (n, RelationshipGroup::from_name(n))).filter(|&(_, g)| game.has_relationship_group(g)).collect());
    }
    let own = RelationshipGroup::from_name(OWN_GROUP);
    if !s.added {
        s.added = true;
        add_group(game, own);
    }
    game.has_relationship_group(own).then_some(own)
}

/// ADD_RELATIONSHIP_GROUP as the longest-running script: Z-ROX's groups.rs says the game creates
/// groups only for a running script, and its docs say such commands go through `run_as`.
fn add_group(game: &Game<'_>, own: RelationshipGroup) {
    let (_, hash, rva) = B[ADD_GROUP];
    if !checked(game, (hash, rva)) {
        return;
    }
    let Some(script) = game.scripts().into_iter().min_by_key(|t| t.id()) else {
        return;
    };
    let mut out = 0u32;
    let _ = script.run_as(|| {
        let mut a = Args::new();
        // Never a null pointer: the handler writes a u32 through it.
        a.u32(own.hash()).ptr(&mut out as *mut u32);
        // SAFETY: ADD_RELATIONSHIP_GROUP (u32 name hash, u32* out) -> bool, read from the game's
        // code; handler checked above; `out` lives across the call.
        unsafe { game.call_by_hash(hash, &a, 1) }.map(|r| r.bool())
    });
}

/// How the hostile groups see the stand-in: People extras 0 Neutral, 1 Dislike, 2 Hate.
fn relationships(game: &Game<'_>, hostile: &[(&str, RelationshipGroup)], standin: RelationshipGroup, mode: i32) {
    let rel = match mode {
        ..=0 => Relationship::Neutral,
        1 => Relationship::Dislike,
        _ => Relationship::Hate,
    };
    for &(_, g) in hostile {
        let _ = game.set_relationship(g, standin, rel);
    }
}

fn create(game: &Game<'_>, s: &mut State, mode: i32, drone: Vec3, now: u64) {
    if s.gave_up || !bind(game, s) {
        return;
    }
    let Ok(me) = game.player() else { return };
    let Some(group) = s.group.or_else(|| group(game, s)) else {
        s.off = true;
        zrox::log!("larp-fpv: npc: stand-in off for this session: no private relationship group");
        return;
    };
    s.group = Some(group);
    // The model of a person near by (max health 100 or more, so not an animal), else the character's.
    let human = game.peds_near(drone, RANGE).into_iter().find(|q| q.entity().health().is_ok_and(|(_, max)| max >= 100.0));
    let src: &Ped<'_> = human.as_ref().unwrap_or(&me);
    let model = src.model().unwrap_or(Model::from_hash(0));
    let at = drone - Vec3::UP * CHEST;
    let ped = match game.spawn_ped(model, at, 0.0) {
        Ok(ped) => ped,
        Err(zrox::Error::ModelStreaming) => {
            if s.streaming_since == 0 {
                s.streaming_since = now;
            } else if now - s.streaming_since > 5000 {
                s.gave_up = true;
                zrox::log!("larp-fpv: npc: stand-in model {model} still streaming after 5 s; no stand-in this flight");
            }
            return;
        }
        Err(e) => {
            s.gave_up = true;
            zrox::log!("larp-fpv: npc: stand-in spawn failed: {e}; no stand-in this flight");
            return;
        }
    };
    s.streaming_since = 0;
    let Ok(h) = ped.handle() else {
        s.gave_up = true;
        zrox::log!("larp-fpv: npc: stand-in has no handle: {:?}; no stand-in this flight", ped.entity().delete());
        return;
    };
    let invincible = set(game, INVINCIBLE, h, true);
    let ragdoll = ped.set_can_ragdoll(false);
    let blocking = set(game, BLOCKING, h, true);
    let keep = set(game, KEEP_TASK, h, true);
    let still = ped.stand_still(None).map(|_| ());
    let frozen = set(game, FREEZE, h, true);
    let mut a = Args::new();
    a.handle(h).bool(false).bool(false).bool(false);
    let collision = call(game, COLLISION, &a, 0).is_some();
    let visible = set(game, VISIBLE, h, false);
    let grouped = ped.set_relationship_group(group);
    zrox::log!(
        "larp-fpv: npc: stand-in {:#x} handle {h:?} model {model} group {:#x} at {at:?}: invincible {invincible}, frozen {frozen}, collision {collision}, visible {visible}, blocking {blocking}, keep task {keep}, ragdoll off {ragdoll:?}, stand still {still:?}, group {grouped:?}",
        ped.address(), group.hash()
    );
    let addr = ped.address();
    let steps = [
        ("FREEZE_ENTITY_POSITION", frozen),
        ("SET_ENTITY_COLLISION", collision),
        ("SET_ENTITY_INVINCIBLE", invincible),
        ("SET_ENTITY_VISIBLE", visible),
        ("SET_PED_RELATIONSHIP_GROUP", grouped.is_ok()),
    ];
    if let Some((step, _)) = steps.iter().find(|&&(_, ok)| !ok) {
        s.off = true;
        zrox::log!("larp-fpv: npc: stand-in off for this session: {step} failed; deleted {:?}", ped.entity().delete());
        return;
    }
    // Last, once every step held: a failed setup never leaves a relationship changed.
    relationships(game, s.hostile.as_deref().unwrap_or(&[]), group, mode);
    s.live = Some(Live {
        h, addr, group, mode, last_tick: now, target: None, no_offset: false, err_since: 0, next_sample: now, last_hit: 0,
        rng: now | 1, tracks: Vec::new(),
    });
}

/// Every 100 ms: who shoots the drone; with `shots` a hit kicks it through the bridge.
fn sample(game: &Game<'_>, l: &mut Live, hits_on: bool, shots: bool, drone: Vec3, speed: f32, now: u64) {
    let Ok(me) = game.player() else { return };
    let mut casts = 0u32;
    let mut engaged: Vec<usize> = Vec::new();
    for ped in game.peds_near(drone, RANGE).into_iter().filter(|q| q.address() != me.address() && q.address() != l.addr).take(24) {
        if ped.is_armed() != Ok(true) {
            continue;
        }
        let (Ok(h), Ok(at)) = (ped.handle(), ped.position()) else { continue };
        let addr = ped.address();
        let d = (drone - at).length();
        let los = |casts: &mut u32| {
            *casts += 1;
            matches!(game.raycast(at + Vec3::UP * 0.6, drone, Hits::MAP, Some(&ped.entity())), Ok(None))
        };
        if !hits_on || two(game, IN_COMBAT, h, l.h).is_none_or(|r| !r.bool()) {
            continue;
        }
        let face = two(game, FACING, h, l.h).is_some_and(|r| r.bool());
        let mut a = Args::new();
        a.handle(h);
        let shoots = call(game, SHOOTING, &a, 1).is_some_and(|r| r.bool());
        let i = match l.tracks.iter().position(|t| t.addr == addr) {
            Some(i) => i,
            None => {
                l.tracks.push(Track { addr, track: 0.0, shot_at: 0 });
                l.tracks.len() - 1
            }
        };
        if shoots {
            l.tracks[i].shot_at = now;
        }
        if !face {
            continue;
        }
        if casts >= 8 || !los(&mut casts) {
            continue;
        }
        let t = &mut l.tracks[i];
        t.track += 0.1;
        engaged.push(addr);
        if t.shot_at == 0 || now - t.shot_at > 500 {
            continue;
        }
        let lambda = 0.8 * ((40.0 - d) / 35.0).clamp(0.0, 1.0) * ((t.track - 0.5) / 2.0).clamp(0.0, 1.0) / (1.0 + speed / 10.0);
        // 1 - e^(-x) by its series: x <= 0.08 here, the error is below 1e-6.
        let x = lambda * 0.1;
        let p = x * (1.0 - x * (0.5 - x / 6.0));
        l.rng ^= l.rng << 13;
        l.rng ^= l.rng >> 7;
        l.rng ^= l.rng << 17;
        if ((l.rng >> 40) as f32 / (1u64 << 24) as f32) < p && now - l.last_hit >= 400 {
            l.last_hit = now;
            // Away from the shooter, scattered sideways by up to SCATTER, and a little down.
            let dir = if d > 1e-3 { (drone - at) * (1.0 / d) } else { Vec3::UP };
            let side = Vec3::new(dir.y, -dir.x, 0.0);
            let side = if side.length() > 1e-3 { side * (1.0 / side.length()) } else { Vec3::new(1.0, 0.0, 0.0) };
            let r = (l.rng & 0xff_ffff) as f32 / (1u32 << 23) as f32 - 1.0;
            let dv = dir * KICK + side * (r * SCATTER) - Vec3::UP * DOWN;
            let n = if shots { crate::bridge::get().ok().map(|b| b.kick(dv)) } else { None };
            zrox::log!(
                "larp-fpv: npc: hit from {addr:#x} at {d:.1} m, track {:.1} s, lambda {lambda:.2}, drone {speed:.1} m/s, wanted {:?}: kick ({:.2}, {:.2}, {:.2}) seq {n:?}{}",
                t.track, me.wanted_level().ok(), dv.x, dv.y, dv.z, if shots { "" } else { " (people_shots off: nothing pushed)" }
            );
        }
    }
    for t in l.tracks.iter_mut().filter(|t| !engaged.contains(&t.addr)) {
        t.track *= 0.5;
    }
    l.tracks.retain(|t| t.track > 0.01 || (t.shot_at != 0 && now - t.shot_at <= 500));
}
