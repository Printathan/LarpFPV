//! Game reactions (F4 > Fly > People: game reactions) on top of peds.rs: people look at the drone,
//! startle at a fast pass and get angry once back on their feet after a knock-over, with the
//! game's own reaction task (TASK_REACT) in place of a plain turn or step-away. peds/decide.rs
//! picks, peds.rs holds the task. Only people get one: no animals, no one armed or already fleeing.
//! A reaction aims at where the drone was at the call, else at the stand-in (standin.rs, it follows
//! the drone); a form the game does not take is not tried again this session, and with none left
//! people turn and step away as before. Nothing here acts while NPC reactions are off. People also
//! speak (react/speech.rs has the lines): a startled or angry person, or one the drone bumps, says
//! the first line of a list, and the next one a moment later while none plays. A drone that misses
//! someone by a hair at speed makes them flinch away from it. Home thread only.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use zrox::commands::Args;
use zrox::{Game, Mod, Ped, ScriptHandle, Task, TaskKind, Vec3};

use crate::peds::checked;
use crate::peds::decide::{Form, Kind, Streak, FORM_FAILS};
use crate::standin;

pub(crate) mod speech;

/// TASK_REACT (ped, target ped, vec3 at, u32 reaction, f32 seconds, f32, i32 flags), no result: the
/// handler takes `at` when the target is 0 or no entity. Called only if the game's handler is it.
const TASK_REACT: (u64, usize) = (0x6df1_e48f_3b3c_d3ce, 0x044c_7ef0);
/// IS_PED_GETTING_UP (ped) -> bool.
const GETTING_UP: (u64, usize) = (0x0d0f_f113_d58b_1e2a, 0x044c_0660);
/// PLAY_PED_AMBIENT_SPEECH_NATIVE (ped, request*) -> bool, IS_AMBIENT_SPEECH_PLAYING (ped) -> bool
/// and _GET_PLAYING_SPEECH_CONTEXT (ped) -> u32.
const SPEAK: (u64, usize) = (0xd72b_db9d_71fb_0122, 0x04bf_3050);
const SPEAKING: (u64, usize) = (0x66f8_4052_6f8d_374b, 0x04bf_5270);
const PLAYING_CONTEXT: (u64, usize) = (0x56c9_2433_b567_1dd7, 0x04bf_4970);
/// _REQUEST_PED_FLINCH_AT_ENTITY (ped, u32 type, entity, f32 angle), no result.
const FLINCH: (u64, usize) = (0x13cb_5954_f167_afce, 0x04bd_4830);
/// What the game's one script call passes.
const FLINCH_TYPE: u32 = 0x551f_fe92;
const FLINCH_ANGLE: f32 = -90.0;
/// Whether a flinch at no entity is asked for while there is no stand-in.
const FLINCH_NO_ENTITY: bool = false;
/// peds.rs holds a flinch this long (ms).
pub(crate) const FLINCH_MS: u64 = 800;
/// TASK_REACT's task id.
const REACT_TASK: TaskKind = TaskKind(162);
/// What the game's own scripts pass: 3 s, flags 4.
const REACT_S: f32 = 3.0;
const REACT_FLAGS: i32 = 4;
/// peds.rs calls a reaction off after this long (ms).
pub(crate) const REACT_MS: u64 = 4000;
/// A reaction over this soon after the call: the game did not take its form (ms).
const FORM_CHECK_MS: u64 = 500;
/// The forms tried, in this order (in testing both turned people to the drone, the stand-in more
/// slowly).
const FORM_COORDS: bool = true;
const FORM_STANDIN: bool = true;

/// people_react_task = false in larp_fpv.toml.
static OFF: AtomicBool = AtomicBool::new(false);
/// people_speech = false in larp_fpv.toml (the default).
static QUIET: AtomicBool = AtomicBool::new(false);
/// people_flinch = false in larp_fpv.toml (the default).
static STILL: AtomicBool = AtomicBool::new(false);
/// Forms the game did not take this session (bit per Form).
static FAILED: AtomicU32 = AtomicU32::new(0);
/// Each form's early ends since one of it last ran (index Form).
struct Streaks(UnsafeCell<[Streak; 2]>);
// SAFETY: home thread only (see the module comment).
unsafe impl Sync for Streaks {}
static STREAKS: Streaks = Streaks(UnsafeCell::new([Streak::NEW; 2]));
/// Commands whose failed handler check this session was logged (bit 0 TASK_REACT, 1 GETTING_UP,
/// 2 SPEAK, 3 SPEAKING, 4 PLAYING_CONTEXT, 5 FLINCH).
static UNCHECKED: AtomicU32 = AtomicU32::new(0);

/// Reads people_react_task (default true), people_speech and people_flinch (default false:
/// experimental) from larp_fpv.toml.
pub fn configure(module: &mut Mod) {
    OFF.store(!module.setting_bool("people_react_task").unwrap_or(true), Ordering::Relaxed);
    QUIET.store(!module.setting_bool("people_speech").unwrap_or(false), Ordering::Relaxed);
    STILL.store(!module.setting_bool("people_flinch").unwrap_or(false), Ordering::Relaxed);
}

/// Whether the game row may give reaction tasks (people_react_task).
pub(crate) fn enabled() -> bool {
    !OFF.load(Ordering::Relaxed)
}

/// Whether the game row may make people speak (people_speech).
pub(crate) fn speech_enabled() -> bool {
    !QUIET.load(Ordering::Relaxed)
}

fn bound(game: &Game<'_>, name: &str, cmd: (u64, usize), bit: u32) -> bool {
    let ok = checked(game, cmd);
    if !ok && UNCHECKED.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        zrox::log!("larp-fpv: react: {name} handler check failed, skipped");
    }
    ok
}

/// The form a reaction takes now: the drone's position, else the stand-in while there is one;
/// None once the game took neither.
pub(crate) fn form() -> Option<Form> {
    let failed = FAILED.load(Ordering::Relaxed);
    let left = |f: Form| failed & (1 << f as u32) == 0;
    if FORM_COORDS && left(Form::Coords) {
        Some(Form::Coords)
    } else if FORM_STANDIN && left(Form::StandIn) && standin::handle().is_some() {
        Some(Form::StandIn)
    } else {
        None
    }
}

fn streak(form: Form) -> &'static mut Streak {
    // SAFETY: home thread only; callers don't hold it across another call into here.
    unsafe { &mut (*STREAKS.0.get())[form as usize] }
}

/// Gives the person reaction `kind` aimed by `form`: the task and when peds.rs calls it off; None
/// if the form has no target now or the handler is not the expected one.
pub(crate) fn start(game: &Game<'_>, ped: &Ped<'_>, kind: Kind, form: Form, drone: Vec3, now: u64) -> Option<(Task, u64)> {
    let h = ped.handle().ok()?;
    let (target, at) = match form {
        Form::StandIn => (standin::handle()?, Vec3::ZERO),
        Form::Coords => (ScriptHandle::NONE, drone),
    };
    if !bound(game, "TASK_REACT", TASK_REACT, 1) {
        return None;
    }
    let mut a = Args::new();
    a.handle(h).handle(target).vec3(at).u32(kind.hash()).f32(REACT_S).f32(0.0).i32(REACT_FLAGS);
    // SAFETY: TASK_REACT (Handle ped, Handle target, Vector3 at, u32 reaction, f32 seconds, f32,
    // i32 flags), no result, read from the game's code; the handler is that one (checked above).
    unsafe { game.call_by_hash(TASK_REACT.0, &a, 0) }?;
    zrox::log!("larp-fpv: react: {:#x}: {kind:?} at the {form:?}", ped.address());
    Some((Task::new(h, REACT_TASK), now + REACT_MS))
}

/// A reaction peds.rs finds still on (`until`: its end): past FORM_CHECK_MS the game took `form`.
pub(crate) fn running(form: Form, until: u64, now: u64) {
    if now + REACT_MS >= until + FORM_CHECK_MS {
        streak(form).ran();
    }
}

/// A reaction on the person at `who` peds.rs found over before its time (`until`): over within
/// FORM_CHECK_MS of the call, on FORM_FAILS people in a row, means the game does not take `form`,
/// which is then not tried again this session.
pub(crate) fn ended(form: Form, who: usize, until: u64, now: u64) {
    let bit = 1 << form as u32;
    if now + REACT_MS < until + FORM_CHECK_MS && streak(form).ended(who) && FAILED.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        zrox::log!("larp-fpv: react: reactions at the {form:?} did not run on {FORM_FAILS} people in a row; that form is off for this session");
    }
}

/// Whether the person is getting up; None if the command is not the expected one.
pub(crate) fn getting_up(game: &Game<'_>, h: ScriptHandle) -> Option<bool> {
    if !bound(game, "IS_PED_GETTING_UP", GETTING_UP, 2) {
        return None;
    }
    let mut a = Args::new();
    a.handle(h);
    // SAFETY: IS_PED_GETTING_UP (Handle ped) -> bool, read from the game's code; handler checked.
    unsafe { game.call_by_hash(GETTING_UP.0, &a, 1) }.map(|r| r.bool())
}

/// Asks the person to say line `ctx` in their own voice: whether the game took it; None if the
/// command is not the expected one.
pub(crate) fn say(game: &Game<'_>, h: ScriptHandle, ctx: u32) -> Option<bool> {
    if !bound(game, "PLAY_PED_AMBIENT_SPEECH_NATIVE", SPEAK, 4) {
        return None;
    }
    let block = speech::block(ctx);
    let mut a = Args::new();
    a.handle(h).ptr(&block);
    // SAFETY: PLAY_PED_AMBIENT_SPEECH_NATIVE (Handle ped, request*) -> bool, read from the game's
    // code: it reads the 0x80-byte request during the call only; handler checked.
    unsafe { game.call_by_hash(SPEAK.0, &a, 1) }.map(|r| r.bool())
}

/// Whether a line of the person's plays now; None if the command is not the expected one.
pub(crate) fn speaking(game: &Game<'_>, h: ScriptHandle) -> Option<bool> {
    if !bound(game, "IS_AMBIENT_SPEECH_PLAYING", SPEAKING, 8) {
        return None;
    }
    let mut a = Args::new();
    a.handle(h);
    // SAFETY: IS_AMBIENT_SPEECH_PLAYING (Handle ped) -> bool, read from the game's code; handler
    // checked.
    unsafe { game.call_by_hash(SPEAKING.0, &a, 1) }.map(|r| r.bool())
}

/// The line the person says now (0: none); None if the command is not the expected one.
pub(crate) fn playing(game: &Game<'_>, h: ScriptHandle) -> Option<u32> {
    if !bound(game, "_GET_PLAYING_SPEECH_CONTEXT", PLAYING_CONTEXT, 16) {
        return None;
    }
    let mut a = Args::new();
    a.handle(h);
    // SAFETY: _GET_PLAYING_SPEECH_CONTEXT (Handle ped) -> u32, read from the game's code; handler
    // checked.
    unsafe { game.call_by_hash(PLAYING_CONTEXT.0, &a, 1) }.map(|r| r.u32())
}

/// What a flinch is aimed at now: the stand-in, else no entity if FLINCH_NO_ENTITY; None if people
/// do not flinch (people_flinch, or no target).
pub(crate) fn flinch_target() -> Option<ScriptHandle> {
    if STILL.load(Ordering::Relaxed) {
        return None;
    }
    standin::handle().or(FLINCH_NO_ENTITY.then_some(ScriptHandle::NONE))
}

/// Makes the person flinch away from the drone: when peds.rs lets go of them; None if there is no
/// target or the command is not the expected one.
pub(crate) fn flinch(game: &Game<'_>, ped: &Ped<'_>, now: u64) -> Option<u64> {
    let target = flinch_target()?;
    let h = ped.handle().ok()?;
    if !bound(game, "_REQUEST_PED_FLINCH_AT_ENTITY", FLINCH, 32) {
        return None;
    }
    let mut a = Args::new();
    a.handle(h).u32(FLINCH_TYPE).handle(target).f32(FLINCH_ANGLE);
    // SAFETY: _REQUEST_PED_FLINCH_AT_ENTITY (Handle ped, u32 type, Handle entity, f32 angle), no
    // result, read from the game's code; the handler is that one (checked above).
    unsafe { game.call_by_hash(FLINCH.0, &a, 0) }?;
    zrox::log!("larp-fpv: react: {:#x} flinches", ped.address());
    Some(now + FLINCH_MS)
}
