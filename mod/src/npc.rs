//! People extras on top of peds.rs (F4 > Fly > People extras; peds.rs does the looking, stepping
//! away, running off and hit damage). Nothing here acts while NPC reactions are off. With
//! "On, police", three people disturbed by the drone (hit, made to step away or run off) within a
//! minute bring wanted level 1. The stand-in the game's AI can target is standin.rs. Home thread only.

use alloc::vec::Vec;
use core::cell::UnsafeCell;

use zrox::{Game, Vec3};

use crate::{peds, standin};

/// One incident per person per this long; three people's incidents within it bring the police (ms).
const INCIDENT_MS: u64 = 60_000;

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

/// Every tick, right after peds::update. `mode`: People extras (0 off, 1 on, 2 also police), 0
/// while NPC reactions are off; `drone`: as peds::update has it (None while it is not in the air).
pub fn tick(game: &Game<'_>, mode: i32, drone: Option<(Vec3, Vec3)>) {
    standin::stale(game);
    if let Some((at, velocity)) = drone.filter(|(p, v)| p.is_finite() && v.is_finite()) {
        standin::tick(game, mode, at, velocity);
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
