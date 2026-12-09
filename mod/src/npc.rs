//! People extras on top of peds.rs (F4 > Fly > People extras; peds.rs does the looking, stepping
//! away and hit damage): some people cower or put their hands up where peds.rs would have them step
//! away, and some film a slow drone where they would look at it, each person always the same way;
//! with "On, police", three people disturbed by the drone (hit, or made to step away) within a
//! minute bring wanted level 1. peds.rs holds each task it is given here, so a person has one task
//! at a time. Home thread only.

use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, Ordering};

use zrox::commands::{Args, Results};
use zrox::{Game, Ped, Task, TaskKind, Vec3};

use crate::{bridge, peds, standin};

/// One incident per person per this long; three people's incidents within it bring the police (ms).
const INCIDENT_MS: u64 = 60_000;
/// The reactions' commands (name, hash, handler RVA, read from the game's code): TASK_COWER
/// (ped, ms, threat, u32 0), TASK_HANDS_UP (ped, ms, face, i32, bool), TASK_START_SCENARIO_IN_PLACE
/// hash variant (7 args), IS_PED_FLEEING (ped) -> bool.
const R: [(&str, u64, usize); 4] = [
    ("TASK_COWER", 0x716f_71ea_c14e_0161, 0x044c_4a80),
    ("TASK_HANDS_UP", 0x8658_06ef_0d15_4ce6, 0x044c_6a30),
    ("TASK_START_SCENARIO_IN_PLACE", 0xedd6_eab0_adb4_abc9, 0x044c_85f0),
    ("IS_PED_FLEEING", 0xc7e0_7b7d_4433_1ff4, 0x04bd_05e0),
];
const COWER: usize = 0;
const HANDS_UP: usize = 1;
const FILM: usize = 2;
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

/// Every tick, right after peds::update. `mode`: People extras (0 off, 1 on, 2 also police);
/// `drone`: as peds::update has it (None while it is not in the air).
pub fn tick(game: &Game<'_>, mode: i32, drone: Option<(Vec3, Vec3)>) {
    standin::stale(game);
    if let Some((at, velocity)) = drone {
        standin::tick(game, mode, at, velocity);
    }
    let s = state();
    let now = game.now_ms();
    let new = peds::take_incidents();
    s.incidents.retain(|&(_, at)| now - at < INCIDENT_MS);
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

/// The flight ended: the stand-in goes.
pub fn end(game: &Game<'_>) {
    standin::end(game);
}

/// A ped's own way, fixed by its address: at a close pass COWER (25 %), HANDS_UP (15 %) or step
/// away (None); and whether it films a slow drone (30 %).
fn style(addr: usize) -> (Option<usize>, bool) {
    let h = ((addr >> 4) as u32).wrapping_mul(0x9e37_79b1);
    let way = match h >> 24 {
        0..64 => Some(COWER),
        64..102 => Some(HANDS_UP),
        _ => None,
    };
    (way, (h >> 16) & 0xff < 77)
}

/// peds.rs, where an ambient person would step away from a close pass: the task this person
/// cowers or puts their hands up with instead, and when it ends (None: step away).
pub(crate) fn instead_of_step_away(game: &Game<'_>, ped: &Ped<'_>, now: u64) -> Option<(Task, u64)> {
    let way = style(ped.address()).0.filter(|_| crate::option(bridge::OPT_PEOPLE) >= 1)?;
    start(game, ped, way, now)
}

/// peds.rs, where an ambient person would turn to look at the drone `distance` m away flying at
/// `speed` m/s: the filming task it starts instead, and when it ends (None: look).
pub(crate) fn instead_of_look(game: &Game<'_>, ped: &Ped<'_>, distance: f32, speed: f32, now: u64) -> Option<(Task, u64)> {
    let films = style(ped.address()).1 && speed < FILM_SPEED && (FILM_MIN..=FILM_FAR).contains(&distance);
    if !films || crate::option(bridge::OPT_PEOPLE) < 1 {
        return None;
    }
    let r = start(game, ped, FILM, now);
    zrox::log!("larp-fpv: npc: filming: {:#x} at {distance:.1} m: {}", ped.address(), if r.is_some() { "started" } else { "not started" });
    r
}

/// peds.rs, for each held task while the drone flies: whether it is filming, by the person at
/// `addr`, of a drone now over FILM_FAR m away (it ends then).
pub(crate) fn film_too_far(game: &Game<'_>, task: &Task, addr: usize, drone: Vec3) -> bool {
    task.kind() == FILM_TASK
        && game
            .ped_from_handle(task.ped_handle())
            .filter(|p| p.address() == addr)
            .and_then(|p| p.position().ok())
            .is_some_and(|at| at.distance(drone) > FILM_FAR)
}

/// R row `i` through its handler check; the first call this session is logged before and after
/// (as standin.rs does: a fault inside the handler still leaves the line before it).
fn call(game: &Game<'_>, i: usize, a: &Args, slots: u32) -> Option<Results> {
    let (name, hash, rva) = R[i];
    if !standin::checked(game, (hash, rva)) {
        if UNCHECKED.fetch_or(1 << i, Ordering::Relaxed) & (1 << i) == 0 {
            zrox::log!("larp-fpv: npc: {name} handler check failed, skipped");
        }
        return None;
    }
    let first = CALLED.fetch_or(1 << i, Ordering::Relaxed) & (1 << i) == 0;
    if first {
        zrox::log!("larp-fpv: npc: first call {name} args {:x?}", a.slots());
    }
    // SAFETY: the argument shapes read from the game's code (handle 2 slots, bool/u32/i32/f32 1).
    let r = unsafe { game.call_by_hash(hash, a, slots) };
    if first {
        zrox::log!("larp-fpv: npc: first call {name} returned {:x?}", r.as_ref().map(|r| r.u64()));
    }
    r
}

/// Why a ped gets no cower, hands-up or filming task (None: it may): armed (it steps away as
/// usual), an animal, or the game has it fleeing already (or that check is unverified).
fn unfit(game: &Game<'_>, ped: &Ped<'_>, h: zrox::ScriptHandle) -> Option<&'static str> {
    if ped.is_armed() != Ok(false) {
        return Some("armed");
    }
    if !ped.max_health().is_ok_and(|m| m >= 100) {
        return Some("not a person");
    }
    let mut a = Args::new();
    a.handle(h);
    match call(game, 3, &a, 1) {
        Some(f) if f.bool() => Some("game already reacting"),
        Some(_) => None,
        None => Some("reaction check unverified"),
    }
}

/// Gives the ped task `i` (COWER, HANDS_UP or FILM): the task and when it ends; None if the ped
/// is unfit or the handler unverified.
fn start(game: &Game<'_>, ped: &Ped<'_>, i: usize, now: u64) -> Option<(Task, u64)> {
    let h = ped.handle().ok()?;
    if let Some(why) = unfit(game, ped, h) {
        zrox::log!("larp-fpv: npc: {:#x}: no {} ({why})", ped.address(), R[i].0);
        return None;
    }
    let mut a = Args::new();
    a.handle(h);
    // Durations: anything but -1 or above 0 makes the handler return early.
    let (id, ms) = match i {
        COWER => {
            a.i32(COWER_MS as i32).handle(zrox::ScriptHandle::NONE).u32(0);
            (28, COWER_MS)
        }
        HANDS_UP => {
            a.i32(HANDS_UP_MS as i32).handle(zrox::ScriptHandle::NONE).i32(-1).bool(false);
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
