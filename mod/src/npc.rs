//! People extras on top of peds.rs (F4 > Fly > People extras; peds.rs does the looking, stepping
//! away, running off and hit damage). Nothing here acts while NPC reactions are off. Some people
//! cower or put their hands up where peds.rs would have them step away, and some film a slow drone
//! where they would look at it, each person always the same way (peds/decide.rs picks, peds.rs
//! holds the task). With "On, police", three people disturbed by the drone (hit, made to step away,
//! cowering, hands up or run off) within a minute bring wanted level 1. The stand-in the game's AI
//! can target is standin.rs; game reactions are react.rs. Home thread only.

use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, Ordering};

use zrox::commands::{Args, Results};
use zrox::{Game, Mod, Ped, ScriptHandle, Task, TaskKind, Vec3};

use crate::peds::{self, checked, decide::{self, Held}};
use crate::standin;

/// One incident per person per this long; three people's incidents within it bring the police (ms).
const INCIDENT_MS: u64 = 60_000;
/// (name, hash, handler RVA read from the game's code), signature in the comment.
const R: [(&str, u64, usize); 4] = [
    ("TASK_COWER", 0x716f_71ea_c14e_0161, 0x044c_4a80), // (ped, i32 ms, threat ped, u32 0)
    ("TASK_HANDS_UP", 0x8658_06ef_0d15_4ce6, 0x044c_6a30), // (ped, i32 ms, face ped, i32, bool)
    ("TASK_START_SCENARIO_IN_PLACE", 0xedd6_eab0_adb4_abc9, 0x044c_85f0), // (ped, u32 scenario hash, i32, bool, u32, f32, bool)
    ("IS_PED_FLEEING", 0xc7e0_7b7d_4433_1ff4, 0x04bd_05e0), // (ped) -> bool
];
const COWER: usize = 0;
const HANDS_UP: usize = 1;
const FILM: usize = 2;
const FLEEING: usize = 3;
/// The game's task id of FILM's scenario.
const FILM_TASK: TaskKind = TaskKind(182);
/// R rows whose first call this session was logged (bit per row).
static CALLED: AtomicU32 = AtomicU32::new(0);
/// R rows whose failed handler check this session was logged (bit per row).
static UNCHECKED: AtomicU32 = AtomicU32::new(0);
/// The scenario "Stand Cellphone Camera" (joaat); tried on the player, it showed no phone.
const PHONE_SCENARIO: u32 = 0xf735_6024;
/// Task lengths (ms): peds.rs calls each task off at its end.
const COWER_MS: u64 = 6000;
const HANDS_UP_MS: u64 = 5000;
const FILM_MS: u64 = 8000;
/// Filming: a drone under FILM_SPEED m/s, FILM_MIN to FILM_FAR m away.
const FILM_MIN: f32 = 4.0;
const FILM_FAR: f32 = 20.0;
const FILM_SPEED: f32 = 3.0;

#[derive(Default)]
struct State {
    /// people_cower_hands_up = false, people_film = false in larp_fpv.toml.
    no_cower: bool,
    no_film: bool,
    /// Each person's last incident: ped address, when.
    incidents: Vec<(usize, u64)>,
    police_until: u64,
}

struct Slot(UnsafeCell<Option<State>>);
// SAFETY: only touched on Z-ROX's home thread, like lib.rs's FLIGHT.
unsafe impl Sync for Slot {}
static STATE: Slot = Slot(UnsafeCell::new(None));

fn state() -> &'static mut State {
    // SAFETY: home thread only; callers don't hold it across another call into here.
    unsafe { &mut *STATE.0.get() }.get_or_insert_with(State::default)
}

/// Reads people_cower_hands_up and people_film from larp_fpv.toml (default true).
pub fn configure(module: &mut Mod) {
    let s = state();
    s.no_cower = !module.setting_bool("people_cower_hands_up").unwrap_or(true);
    s.no_film = !module.setting_bool("people_film").unwrap_or(true);
}

/// Every tick, right after peds::update. `mode`: People extras (0 off, 1 on, 2 also police), 0
/// while NPC reactions are off; `game_row`: game reactions on (false while NPC reactions are off);
/// `drone`: as peds::update has it (None while it is not in the air).
pub fn tick(game: &Game<'_>, mode: i32, game_row: bool, drone: Option<(Vec3, Vec3)>) {
    standin::stale(game);
    if let Some((at, velocity)) = drone.filter(|(p, v)| p.is_finite() && v.is_finite()) {
        standin::tick(game, mode, game_row && crate::react::enabled(), at, velocity);
    }
    let s = state();
    let now = game.now_ms();
    let new = peds::take_incidents();
    // Only "On, police" keeps counting: with the row Off, On or NPC reactions off they are dropped.
    s.incidents.retain(|&(_, at)| mode >= 2 && now.saturating_sub(at) < INCIDENT_MS);
    if mode < 2 || new.is_empty() {
        return;
    }
    let peds = game.peds();
    for addr in new {
        if s.incidents.iter().any(|&(a, _)| a == addr) {
            continue;
        }
        // People only: animals (max health under 100) don't count for the police.
        if peds.iter().any(|p| p.address() == addr && p.max_health().is_ok_and(|m| m >= 100)) {
            s.incidents.push((addr, now));
        }
    }
    let n = s.incidents.len();
    let Ok(me) = game.player() else { return };
    if n >= 3 && now >= s.police_until && me.wanted_level() == Ok(0) {
        s.police_until = now + INCIDENT_MS;
        zrox::log!("larp-fpv: npc: {n} incidents in 60 s: wanted level 1 {:?}", me.set_wanted_level(1));
    }
}

/// The end of a flight or of the mod: the stand-in goes, and incidents, counted or not yet handed
/// over by peds.rs, are dropped.
pub fn end(game: &Game<'_>) {
    standin::end(game);
    peds::clear_deferred();
    state().incidents.clear();
}

/// The person's way at a close pass: Cower, HandsUp or step away (None).
pub(crate) fn way(addr: usize) -> Option<Held> {
    decide::style(addr).0.filter(|_| !state().no_cower)
}

/// Whether the person films the drone `distance` m away flying at `speed` m/s instead of looking.
pub(crate) fn films(addr: usize, distance: f32, speed: f32) -> bool {
    decide::style(addr).1 && !state().no_film && speed < FILM_SPEED && (FILM_MIN..=FILM_FAR).contains(&distance)
}

/// Whether someone filming at `at` lost the drone (over FILM_FAR m away).
pub(crate) fn film_too_far(at: Vec3, drone: Vec3) -> bool {
    at.distance(drone) > FILM_FAR
}

/// R row `i` through its handler check; the first call this session is logged before and after
/// (a fault inside the handler still leaves the line before it).
fn call(game: &Game<'_>, i: usize, a: &Args, slots: u32) -> Option<Results> {
    let (name, hash, rva) = R[i];
    if !checked(game, (hash, rva)) {
        if UNCHECKED.fetch_or(1 << i, Ordering::Relaxed) & (1 << i) == 0 {
            zrox::log!("larp-fpv: npc: {name} handler check failed, skipped");
        }
        return None;
    }
    let first = CALLED.fetch_or(1 << i, Ordering::Relaxed) & (1 << i) == 0;
    if first {
        zrox::log!("larp-fpv: npc: first call {name} args {:x?}", a.slots());
    }
    // SAFETY: row i's signature (comment in R), read from the game's code; handle 2 slots,
    // bool/u32/i32/f32 1; the handler is the one it was read from (checked above).
    let r = unsafe { game.call_by_hash(hash, a, slots) };
    if first {
        zrox::log!("larp-fpv: npc: first call {name} returned {:x?}", r.as_ref().map(|r| r.u64()));
    }
    r
}

/// Why a person gets no cower, hands-up or filming task, nor a game reaction (None: they may):
/// armed (they step away as usual), an animal, or the game has them fleeing already (or that check
/// is unverified).
pub(crate) fn unfit(game: &Game<'_>, ped: &Ped<'_>, h: ScriptHandle) -> Option<&'static str> {
    if ped.is_armed() != Ok(false) {
        return Some("armed");
    }
    if !ped.max_health().is_ok_and(|m| m >= 100) {
        return Some("not a person");
    }
    let mut a = Args::new();
    a.handle(h);
    match call(game, FLEEING, &a, 1) {
        Some(f) if f.bool() => Some("game already reacting"),
        Some(_) => None,
        None => Some("reaction check unverified"),
    }
}

/// Gives the person task `what`: the task and when peds.rs calls it off; None if they are unfit or
/// the handler is not the expected one (peds.rs then does what it would have done).
pub(crate) fn start(game: &Game<'_>, ped: &Ped<'_>, what: Held, now: u64) -> Option<(Task, u64)> {
    let h = ped.handle().ok()?;
    let i = match what {
        Held::Cower => COWER,
        Held::HandsUp => HANDS_UP,
        Held::Film => FILM,
        Held::React(..) | Held::Flinch => return None,
    };
    if let Some(why) = unfit(game, ped, h) {
        zrox::log!("larp-fpv: npc: {:#x}: no {} ({why})", ped.address(), R[i].0);
        return None;
    }
    let mut a = Args::new();
    a.handle(h);
    // Durations: anything but -1 or above 0 makes the handler return early.
    let (id, ms) = match i {
        COWER => {
            a.i32(COWER_MS as i32).handle(ScriptHandle::NONE).u32(0);
            (28, COWER_MS)
        }
        HANDS_UP => {
            a.i32(HANDS_UP_MS as i32).handle(ScriptHandle::NONE).i32(-1).bool(false);
            (97, HANDS_UP_MS)
        }
        _ => {
            a.u32(PHONE_SCENARIO).i32(-1).bool(true).u32(0).f32(-1.0).bool(false);
            (FILM_TASK.0, FILM_MS)
        }
    };
    call(game, i, &a, 0)?;
    zrox::log!("larp-fpv: npc: {:#x}: {} for {ms} ms", ped.address(), R[i].0);
    Some((Task::new(h, TaskKind(id)), now + ms))
}
