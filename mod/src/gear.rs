//! Pilot gear: while the FPV view is on (pilot_gear On), the
//! character wears the clothing goggles and holds a stand-in radio prop in the right hand.
//! One serialized reconciler: at most one outfit apply is outstanding, and each next step is
//! decided from what the ped wears and the last completed apply. Home thread only.

use alloc::vec::Vec;
use core::cell::UnsafeCell;

use zrox::appearance::{Item, Outfit};
use zrox::commands::Args;
use zrox::{Game, ScriptHandle, Vec3};
use zrox_rt::engine::{self, rd, Pool};
use zrox_rt::layout::game as g;

/// (hash, handler RVA the static reading found): bone index by bone hash, attach entity to entity.
const BONE_INDEX: (u64, usize) = (0x3893_edb1_4535_7016, 0x03c0_9b00);
const ATTACH: (u64, usize) = (0x54f8_6920_9464_42c7, 0x03c0_5b90);
/// joaat32 bone name of the right hand's prop bone.
pub const PH_R_HAND: u32 = 0x81d2_d8be;
/// The variant every worn item had in testing (0x44e21c90); variant 0 is refused.
const WORN_VARIANT: u32 = 1_155_669_136;
/// gogglestech catalogue preset id: a black VR-style headset; the game drops the cap for it.
const GOGGLES: u32 = 0xbea2_cbb6;
/// prop_am_game_controller_01a: small, held in the fist.
pub const RADIO: u64 = 0xe563_c2f9_9c47_e125;
/// Restore (and put-on) submissions per want phase before giving up.
const TRIES: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    PutOn,
    Restore,
}

/// The outfit captured before the goggles went on: the only record of the cap.
struct Worn {
    ped: ScriptHandle,
    addr: usize,
    captured: Vec<Item>,
}

struct Radio {
    obj: usize,
    slot: u32,
    since: u64,
    attached: bool,
}

struct State {
    worn: Option<Worn>,
    /// The one outstanding apply (set when apply returns Ok, cleared by its callback).
    busy: Option<Op>,
    /// The last completed apply and whether it ended Ok.
    last: Option<(Op, bool)>,
    /// After the first completed put-on: (the capture it was made from, what the ped wore then).
    /// Applying that list matches exactly, so later put-ons finish in a few frames.
    on: Option<(Vec<Item>, Vec<Item>)>,
    tries: u8,
    gave_up: bool,
    was_want: bool,
    radio: Option<Radio>,
    radio_failed: bool,
    radio_request: u16,
}

struct Slot(UnsafeCell<State>);
// SAFETY: only touched on Z-ROX's home thread, like lib.rs's FLIGHT (apply callbacks run there too).
unsafe impl Sync for Slot {}
static STATE: Slot = Slot(UnsafeCell::new(State {
    worn: None,
    busy: None,
    last: None,
    on: None,
    tries: 0,
    gave_up: false,
    was_want: false,
    radio: None,
    radio_failed: false,
    radio_request: 0,
}));

fn state() -> &'static mut State {
    // SAFETY: home thread only, see `Slot`; callers don't hold the reference across another call.
    unsafe { &mut *STATE.0.get() }
}

fn sorted(mut v: Vec<Item>) -> Vec<Item> {
    v.sort_unstable_by_key(|i| (i.hash, i.variant));
    v
}

/// What a ped wears now, sorted by (hash, variant).
fn wearing(game: &Game<'_>, ped: &zrox::Ped<'_>) -> Option<Vec<Item>> {
    let o = Outfit::of(game, ped).ok()?;
    let v = o.items(game);
    o.release(game);
    Some(sorted(v))
}

fn checksum(items: &[Item]) -> u64 {
    items.iter().fold(0xcbf2_9ce4_8422_2325, |s, i| (s ^ (i.hash as u64 | (i.variant as u64) << 32)).wrapping_mul(0x100_0000_01b3))
}

/// Submits one apply of `items` on `ped` (apply dresses from a copy, so the list is the outfit).
fn submit(game: &Game<'_>, s: &mut State, ped: &zrox::Ped<'_>, op: Op, items: &[Item]) {
    let done = move |game: &Game<'_>, r: zrox::Result<()>| {
        let s = state();
        s.busy = None;
        s.last = Some((op, r.is_ok()));
        let me = game.player().ok();
        let goggles = me.as_ref().map(|p| p.is_wearing(GOGGLES));
        zrox::log!("larp-fpv: gear: {op:?} done: {r:?}, goggles {goggles:?}");
        // Recorded again whenever the capture changed (other clothes), so later put-ons match exactly.
        let base = s.worn.as_ref().map(|w| &w.captured);
        if op == Op::PutOn && goggles == Some(Ok(true)) && s.on.as_ref().map(|(b, _)| b) != base {
            if let (Some(w), Some(now)) = (s.worn.as_ref(), me.as_ref().and_then(|p| wearing(game, p))) {
                zrox::log!("larp-fpv: gear: worn with the goggles: {} items (kept for later put-ons)", now.len());
                s.on = Some((w.captured.clone(), now));
            }
        }
        Ok(())
    };
    let r = Outfit::new(game).and_then(|o| {
        let r = items.iter().try_for_each(|&i| o.add(game, i)).and_then(|_| o.apply(game, ped, done));
        o.release(game);
        r
    });
    zrox::log!("larp-fpv: gear: {op:?} submitted: {r:?}");
    if r.is_ok() {
        s.busy = Some(op);
    }
}

/// The reconciler, every tick, flight or not. `want`: the FPV view is on and pilot_gear was On.
pub fn tick(game: &Game<'_>, want: bool) {
    let now = game.now_ms();
    let s = state();
    if want != s.was_want {
        s.was_want = want;
        s.tries = 0;
        s.gave_up = false;
    }
    let Ok(me) = game.player() else { return };
    radio_tick(game, s, &me, want, now);
    if s.busy.is_some() {
        return;
    }
    if want {
        if s.worn.is_none() {
            let (Some(captured), Ok(h)) = (wearing(game, &me), me.handle()) else { return };
            zrox::log!("larp-fpv: gear: captured the outfit: {} items, sum {:#x}", captured.len(), checksum(&captured));
            s.worn = Some(Worn { ped: h, addr: me.address(), captured });
        }
        let Some(w) = s.worn.as_ref() else { return };
        // Handle too: a new player ped reusing the pool slot must not get the old character's clothes.
        if w.addr != me.address() || me.handle().ok() != Some(w.ped) || me.is_wearing(GOGGLES) != Ok(false) {
            return;
        }
        if s.tries >= TRIES {
            if !s.gave_up {
                s.gave_up = true;
                zrox::log!("larp-fpv: gear: FAILED to put the goggles on after {TRIES} tries");
            }
            return;
        }
        s.tries += 1;
        // `on` belongs to the capture it was made from: another ped or other clothes need a fresh one.
        let items = match s.on.as_ref().filter(|(base, _)| *base == w.captured) {
            Some((_, on)) => on.clone(),
            None => {
                let mut v = w.captured.clone();
                v.push(Item { hash: GOGGLES, variant: WORN_VARIANT });
                v
            }
        };
        submit(game, s, &me, Op::PutOn, &items);
        return;
    }
    let Some(w) = s.worn.as_ref() else { return };
    let ped = game.ped_from_handle(w.ped).filter(|p| p.address() == w.addr);
    let Some(ped) = ped else {
        zrox::log!("larp-fpv: gear: the dressed ped is gone; captured outfit released");
        s.worn = None;
        return;
    };
    if s.last == Some((Op::Restore, true)) {
        let now = wearing(game, &ped);
        zrox::log!(
            "larp-fpv: gear: released: equal {}, {} items",
            now.as_ref() == Some(&w.captured),
            now.as_ref().map_or(0, |v| v.len())
        );
        s.worn = None;
    } else if s.tries < TRIES {
        s.tries += 1;
        let items = w.captured.clone();
        submit(game, s, &ped, Op::Restore, &items);
    } else if !s.gave_up {
        s.gave_up = true;
        // The capture is kept: the next flight's restore still has the cap.
        zrox::log!("larp-fpv: gear: FAILED to restore the outfit after {TRIES} tries; captured outfit kept; goggles stripped as a last resort: {:?}", ped.take_off(GOGGLES));
    }
}

/// The stand-in radio follows `want`: spawned, then attached to PH_R_Hand once drawn (or after 5 s).
fn radio_tick(game: &Game<'_>, s: &mut State, me: &zrox::Player<'_>, want: bool, now: u64) {
    if !want {
        remove_radio(s);
        return;
    }
    if s.radio_failed {
        return;
    }
    let Some(r) = s.radio.as_mut() else {
        if s.radio_request == 0 {
            s.radio_request = engine::lookup_model(RADIO).map_or(0, |i| engine::request_model(i.id));
        }
        match spawn(RADIO, me.position().unwrap_or(Vec3::ZERO) + Vec3::UP * 2.0, me.heading().unwrap_or(0.0)) {
            Some((obj, slot)) => s.radio = Some(Radio { obj, slot, since: now, attached: false }),
            None => {
                s.radio_failed = true;
                zrox::log!("larp-fpv: gear: the radio prop could not be created");
            }
        }
        return;
    };
    if Pool::Objects.slot_of(r.obj) != Some(r.slot) {
        // Not re-created this flight: the game removed it for a reason.
        zrox::log!("larp-fpv: gear: the game removed the radio prop");
        s.radio = None;
        s.radio_failed = true;
        return;
    }
    // SAFETY: our live object (slot checked above).
    let drawable = unsafe { rd::<usize>(r.obj + g::ENTITY_DRAWABLE) };
    if r.attached || (drawable == 0 && now < r.since + 5000) {
        return;
    }
    r.attached = true;
    let Ok(h) = me.handle() else { return };
    let Some(bone) = bone_index(game, h, PH_R_HAND).filter(|&b| b >= 0) else {
        zrox::log!("larp-fpv: gear: no PH_R_Hand bone; the radio stays unattached");
        return;
    };
    // SAFETY: our live object.
    let child = ScriptHandle(unsafe { engine::script_handle(r.obj) });
    let a = attach(game, child, h, bone, Vec3::ZERO, Vec3::ZERO);
    zrox::log!("larp-fpv: gear: radio attached to bone {bone} after {} ms (drawable {}): {a:?}", now - r.since, drawable != 0);
}

/// The command's handler is the one the static reading found (else the call is skipped).
pub fn checked(game: &Game<'_>, (hash, rva): (u64, usize)) -> bool {
    game.command_handler(hash) == Some(zrox::hooks::game_base() + rva)
}

/// The bone index of a joaat bone name on an entity (-1: no such bone); None if the command is unverified.
pub fn bone_index(game: &Game<'_>, entity: ScriptHandle, bone: u32) -> Option<i32> {
    if !checked(game, BONE_INDEX) {
        return None;
    }
    let mut a = Args::new();
    a.handle(entity).u32(bone);
    // SAFETY: (Handle entity, u32 bone hash) -> i32, as tested in the game.
    unsafe { game.call_by_hash(BONE_INDEX.0, &a, 1) }.map(|r| r.i32())
}

/// Attaches `child` to `parent`'s bone index with offset and rotation in the bone's axes.
pub fn attach(game: &Game<'_>, child: ScriptHandle, parent: ScriptHandle, bone: i32, offset: Vec3, rotation: Vec3) -> Option<u64> {
    if !checked(game, ATTACH) {
        return None;
    }
    let mut a = Args::new();
    a.handle(child).handle(parent).i32(bone).vec3(offset).vec3(rotation);
    // Four bools false and rotation order 2 work in the game; their meaning is still unknown.
    a.bool(false).bool(false).bool(false).bool(false).i32(2);
    // SAFETY: the layout read off the handler, verified in the game.
    unsafe { game.call_by_hash(ATTACH.0, &a, 0) }.map(|r| r.u64())
}

/// Deletes the radio prop and releases its model request.
fn remove_radio(s: &mut State) {
    if let Some(r) = s.radio.take() {
        if Pool::Objects.slot_of(r.obj) == Some(r.slot) {
            // SAFETY: our live object (slot checked).
            unsafe { engine::delete_object(r.obj) };
        }
        zrox::log!("larp-fpv: gear: radio removed");
    }
    if s.radio_request != 0 {
        engine::release_model_request(s.radio_request);
        s.radio_request = 0;
    }
    s.radio_failed = false;
}

/// Module unload: the radio prop must not outlive the mod.
pub fn unload() {
    remove_radio(state());
}

/// Creates the prop with engine::create_object and returns it with its pool slot.
pub fn spawn(hash: u64, at: Vec3, heading: f32) -> Option<(usize, u32)> {
    let obj = engine::create_object(hash, at, heading);
    Pool::Objects.slot_of(obj).filter(|_| obj != 0).map(|s| (obj, s))
}
