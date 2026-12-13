//! The game's wind, for the drone to fly in. libfpv moves the quad through the air its host
//! gives it (`fpv_wind_set` in fpvhost.c) and adds the gusts, the stronger wind higher up and the
//! lee of what the probes found; the game's weather says how that air moves.

use core::cell::UnsafeCell;
use zrox::{Game, Vec3};

/// libfpv is given the mean over this many seconds: it makes its own gusts, and the game's
/// would pile on top of them.
const MEAN_S: f32 = 4.0;
/// No weather is this fast (m/s): such a value is not a wind.
const MOST: f32 = 100.0;
/// A gap this long between two reads (ms; a pause, a loading screen): the mean starts anew.
const ANEW_MS: u64 = 10_000;

struct State {
    mean: Option<Vec3>,
    at: u64,
}

struct Slot(UnsafeCell<State>);
// SAFETY: read and written only by the game thread's tick (lib.rs).
unsafe impl Sync for Slot {}
static STATE: Slot = Slot(UnsafeCell::new(State { mean: None, at: 0 }));

/// The wind for the drone at `now_ms`: the game's, horizontal, as its mean over [`MEAN_S`]
/// (m/s, the way the air moves; x east, y north). None: still air.
pub fn mean(game: &Game<'_>, now_ms: u64) -> Option<[f32; 2]> {
    // SAFETY: the game thread's tick only (see Slot).
    let state = unsafe { &mut *STATE.0.get() };
    let Some(wind) = game.wind().filter(|w| w.x.abs() + w.y.abs() <= MOST).map(|w| Vec3::new(w.x, w.y, 0.0)) else {
        state.mean = None;
        return None;
    };
    let gap = now_ms.saturating_sub(state.at);
    state.at = now_ms;
    let mean = match state.mean {
        Some(mean) if gap < ANEW_MS => mean + (wind - mean) * (1.0 - libm::expf(-(gap as f32) / (MEAN_S * 1000.0))),
        _ => wind,
    };
    state.mean = Some(mean);
    Some([mean.x, mean.y])
}
