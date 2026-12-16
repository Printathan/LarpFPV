//! Keeps the controller (and the keyboard and mouse, which Larp hands the game as a controller)
//! from the character while a drone flies.
//!
//! The game reads its controller through GameInput, which Larp provides: every reading's
//! `GetGamepadState` goes through one table of Larp's. That entry is swapped for ours, which asks
//! Larp's own and then, during a flight, hands the game a controller at rest (only Menu, the pause
//! button, gets through). The drone is not affected: libfpv reads the radio and the gamepad itself.
//! Found at run time from the game's own import of `GameInputCreate`, so it follows Larp updates.
//! Vodka, a relative of Larp, provides GameInput the same way from `vodka.exe`.
//!
//! The hook is lazy: in only while a flight is on or libfpv's settings window is open, and taken out again (Larp's
//! entry restored) after. With it in from the start, the game died with a GPU page fault about 3 s after the phone
//! came out in 4 of 5 runs on 2026-12-12 (runs C3, C3b, C3c with a hook that also shared the controller with a menu,
//! E2 with the older one under the exe name `larp.exe`); without it, about 10 runs opened the phone and one crashed. The cause is not known (nothing in the
//! hook's path touches the GPU), so the hook stays out whenever the player can open the phone: during a flight the
//! pad is zeroed. `FPVHOST_PAD_DEBUG=eager` puts it in at start as before, for comparison runs.

mod lazy;

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};

/// GameInput's `IGameInputReading::GetGamepadState`: slot 22 of the reading's table.
const GAMEPAD_STATE_SLOT: usize = 22;
/// `GameInputGamepadMenu`: the pause button (Start, Esc).
const MENU: u32 = 0x1;
const VK_ESCAPE: i32 = 0x1B;
/// The programs that run the game and hold its GameInput. Larp is looked for first.
const TRANSLATORS: [&str; 2] = ["larp.exe", "vodka.exe"];

static BLOCKING: AtomicBool = AtomicBool::new(false);
/// libfpv's settings window is open: Esc and Start are its too (Esc closes it).
static SETTINGS: AtomicBool = AtomicBool::new(false);
/// When the mod last asked for the block (ms, `sys::now_ms`): a mod that stopped running (the
/// game paused its scripts, a loading screen) must not leave the controller blocked.
static RENEWED: AtomicU64 = AtomicU64::new(0);
/// How long a block lasts without being asked for again.
const BLOCK_HOLD_MS: u64 = 250;
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// OUT, IN, or OFF: gave up, or could not take it out again (then it stays in, passing readings through outside
/// flights), for the session.
static STATE: AtomicUsize = AtomicUsize::new(OUT);
const OUT: usize = 0;
const IN: usize = 1;
const OFF: usize = 2;
/// Larp's table entry our hook replaces (0 until the first install found it).
static SLOT: AtomicUsize = AtomicUsize::new(0);
/// `update` ran once (the debug flags read).
static STARTED: AtomicBool = AtomicBool::new(false);
/// Ticks that wanted the hook in without getting it, since the last install.
static TRIES: AtomicUsize = AtomicUsize::new(0);
/// Where the last try stopped (for the log): 1 import, 2 reading.
static STAGE: AtomicUsize = AtomicUsize::new(0);
/// `FPVHOST_PAD_DEBUG` (`lazy::debug_flags`), read at the first `update`: parts turned off for test runs.
static DEBUG: AtomicU8 = AtomicU8::new(0);

#[repr(C)]
struct PadState {
    buttons: u32,
    left_trigger: f32,
    right_trigger: f32,
    left_x: f32,
    left_y: f32,
    right_x: f32,
    right_y: f32,
}

type GetGamepadState = unsafe extern "system" fn(*const c_void, *mut PadState) -> bool;

unsafe extern "system" fn gamepad_state(this: *const c_void, out: *mut PadState) -> bool {
    let original: GetGamepadState = core::mem::transmute(ORIGINAL.load(Ordering::Acquire));
    let ok = original(this, out);
    let fresh = zrox_rt::sys::now_ms().saturating_sub(RENEWED.load(Ordering::Relaxed)) < BLOCK_HOLD_MS;
    if ok && !out.is_null() && BLOCKING.load(Ordering::Relaxed) && fresh {
        // Larp stops passing the keyboard on while a controller's sticks are in use, so Esc is
        // read from Windows too: pausing works while the sticks fly the drone.
        let settings = SETTINGS.load(Ordering::Relaxed);
        let esc = !settings && zrox_rt::win32::focused_window().is_some() && zrox_rt::win32::async_key_down(VK_ESCAPE);
        let menu = if settings { 0 } else { ((*out).buttons & MENU) | if esc { MENU } else { 0 } };
        out.write(PadState { buttons: menu, left_trigger: 0.0, right_trigger: 0.0, left_x: 0.0, left_y: 0.0, right_x: 0.0, right_y: 0.0 });
    }
    ok
}

/// Turns the block on (during a flight, or while libfpv's settings window is open) or off.
pub fn set(flying: bool, settings: bool) {
    SETTINGS.store(settings, Ordering::Relaxed);
    BLOCKING.store(flying || settings, Ordering::Relaxed);
    RENEWED.store(zrox_rt::sys::now_ms(), Ordering::Relaxed);
}

/// Puts the hook in while something needs it (`lazy::wanted`) and takes it out again; called every tick. `flying`:
/// a flight is on (paused too), `settings`: libfpv's settings window is open.
pub fn update(flying: bool, settings: bool) {
    if !STARTED.swap(true, Ordering::Relaxed) {
        start();
    }
    match (lazy::wanted(DEBUG.load(Ordering::Relaxed), flying, settings), STATE.load(Ordering::Relaxed)) {
        (Some(why), OUT) => install(why),
        (None, IN) => remove(),
        _ => {}
    }
}

/// The first tick: FPVHOST_PAD_DEBUG.
fn start() {
    if let Some(v) = zrox_rt::win32::env_var("FPVHOST_PAD_DEBUG") {
        let flags = lazy::debug_flags(&v).unwrap_or_else(|bad| {
            zrox::log!("larp-fpv: controller debug: FAIL FPVHOST_PAD_DEBUG={v}: {bad:?} is none of nohook, eager; all parts stay on");
            0
        });
        DEBUG.store(flags, Ordering::Relaxed);
        let hook = if flags & lazy::NO_HOOK != 0 { "off" } else if flags & lazy::EAGER != 0 { "on from start" } else { "on when needed" };
        zrox::log!("larp-fpv: controller debug FPVHOST_PAD_DEBUG={v}: hook {hook}");
    }
    let flags = DEBUG.load(Ordering::Relaxed);
    if flags & lazy::NO_HOOK != 0 {
        STATE.store(OFF, Ordering::Relaxed);
        zrox::log!("larp-fpv: controller block off (FPVHOST_PAD_DEBUG nohook): the character keeps the controller during flights");
    }
}

/// Swaps the table entry in; called each tick that wants it until it worked (no GameInput reading yet in the game's
/// first moments). Gives up for the session after a few thousand such ticks.
fn install(why: &str) {
    let tries = TRIES.fetch_add(1, Ordering::Relaxed);
    if tries == 300 || tries == 3000 {
        // SAFETY: as in try_install.
        let base = zrox::hooks::game_base();
        zrox::log!("larp-fpv: controller block: still waiting (stage {}, game at {base:#x}, translator {})", STAGE.load(Ordering::Relaxed), unsafe { translator() }.map_or("not found", |(name, _)| name));
    }
    if tries > 6000 {
        STATE.store(OFF, Ordering::Relaxed);
        // SAFETY: as in try_install.
        let bound = unsafe { game_import("GameInputCreate") };
        zrox::log!("larp-fpv: controller block: no GameInput reading found (GameInputCreate bound at {bound:?}); the character keeps the controller during flights");
        return;
    }
    // SAFETY: reads the game's mapped PE headers and calls Larp's GameInput as the game does.
    match unsafe { try_install() } {
        Ok(()) => {
            STATE.store(IN, Ordering::Relaxed);
            TRIES.store(0, Ordering::Relaxed);
            // SAFETY: only looks the module up.
            let name = unsafe { translator() }.map_or("?", |(name, _)| name);
            zrox::log!("larp-fpv: controller hook in for {why} (GameInput GetGamepadState in {name})");
        }
        Err(Some(e)) => {
            STATE.store(OFF, Ordering::Relaxed);
            zrox::log!("larp-fpv: controller block: {e}");
        }
        Err(None) => {} // no reading yet: next tick
    }
}

/// Puts Larp's entry back: no flight, the settings window closed.
fn remove() {
    // SAFETY: SLOT is the entry `patch` swapped (set before STATE became IN).
    match unsafe { unpatch(SLOT.load(Ordering::Acquire) as *mut usize) } {
        Ok(()) => {
            STATE.store(OUT, Ordering::Relaxed);
            zrox::log!("larp-fpv: controller hook out, Larp's GetGamepadState restored: no flight, settings window closed");
        }
        Err(e) => {
            STATE.store(OFF, Ordering::Relaxed);
            zrox::log!("larp-fpv: controller hook: FAIL taking it out: {e}; it stays in for the session (readings pass through outside flights)");
        }
    }
}

unsafe fn try_install() -> Result<(), Option<&'static str>> {
    let known = SLOT.load(Ordering::Acquire);
    if known != 0 {
        // Again later in the session: only over the same entry as before, holding Larp's function as we left it.
        let ours = gamepad_state as *const () as usize;
        if !in_translator(known) {
            return Err(Some("the remembered GetGamepadState entry is no longer in Larp's image; not patched again"));
        }
        let current = (known as *const usize).read_volatile();
        if current != ORIGINAL.load(Ordering::Acquire) && current != ours {
            return Err(Some("the remembered GetGamepadState entry changed since the hook went out; not patched again"));
        }
        return patch(known as *mut usize);
    }
    // Not bound yet in the first moments: next tick.
    STAGE.store(1, Ordering::Relaxed);
    let create = game_import("GameInputCreate").ok_or(None)?;
    STAGE.store(2, Ordering::Relaxed);
    let create: unsafe extern "system" fn(*mut *const *const usize) -> i32 = core::mem::transmute(create);
    let mut input: *const *const usize = core::ptr::null();
    if create(&mut input) < 0 || input.is_null() {
        return Err(Some("GameInputCreate failed"));
    }
    let table = *input;
    if !in_translator(*table.add(4)) {
        return Err(Some("GameInput's table is not code"));
    }
    // IGameInput::GetCurrentReading(kind, device, reading): slot 4; any kind.
    let current: unsafe extern "system" fn(*const c_void, u32, *const c_void, *mut *const *const usize) -> i32 =
        core::mem::transmute(*table.add(4));
    let mut reading: *const *const usize = core::ptr::null();
    if current(input.cast(), u32::MAX, core::ptr::null(), &mut reading) < 0 || reading.is_null() {
        return Err(None);
    }
    let rtable = *reading as *mut usize;
    let release: unsafe extern "system" fn(*const c_void) -> u32 = core::mem::transmute(*rtable.add(2));
    let slot = rtable.add(GAMEPAD_STATE_SLOT);
    let result = patch(slot);
    if result.is_ok() {
        SLOT.store(slot as usize, Ordering::Release);
    }
    release(reading.cast());
    result
}

unsafe fn patch(slot: *mut usize) -> Result<(), Option<&'static str>> {
    let api = zrox_rt::win32::api().ok_or(Some("no Win32 API"))?;
    let ours = gamepad_state as *const () as usize;
    let current = slot.read_volatile();
    if current == ours {
        return Ok(());
    }
    if current == 0 {
        return Err(Some("empty GetGamepadState entry"));
    }
    ORIGINAL.store(current, Ordering::Release);
    let mut old = 0u32;
    if (api.virtual_protect)(slot as *const c_void, 8, 0x04 /* PAGE_READWRITE */, &mut old) == 0 {
        return Err(Some("VirtualProtect failed"));
    }
    slot.write_volatile(ours);
    let mut unused = 0u32;
    (api.virtual_protect)(slot as *const c_void, 8, old, &mut unused);
    Ok(())
}

/// The inverse of `patch`: Larp's entry back under the same protection change, as one aligned 8-byte store. A game
/// thread that read our entry just before still runs `gamepad_state`, which calls ORIGINAL (kept, never cleared).
unsafe fn unpatch(slot: *mut usize) -> Result<(), &'static str> {
    let api = zrox_rt::win32::api().ok_or("no Win32 API")?;
    if slot.is_null() || slot.read_volatile() != gamepad_state as *const () as usize {
        return Err("the entry is no longer ours");
    }
    let mut old = 0u32;
    if (api.virtual_protect)(slot as *const c_void, 8, 0x04 /* PAGE_READWRITE */, &mut old) == 0 {
        return Err("VirtualProtect failed");
    }
    slot.write_volatile(ORIGINAL.load(Ordering::Acquire));
    let mut unused = 0u32;
    (api.virtual_protect)(slot as *const c_void, 8, old, &mut unused);
    Ok(())
}

/// The game's import slot for GameInput.dll's ordinal 1 (GameInputCreate), game build 1.0.2.1 (the
/// only build the loader links this mod into). Larp clears the import table after binding, so the
/// slot is taken from the file's table, not looked up at run time.
const GAMEINPUT_CREATE_IAT_RVA: u32 = 0x0679_3F10;

/// Where Larp bound the game's GameInputCreate, once it has (`name` is for the log only).
unsafe fn game_import(_name: &str) -> Option<usize> {
    if zrox::hooks::game_base() == 0 {
        return None;
    }
    let bound = (zrox_rt::link::game_addr(GAMEINPUT_CREATE_IAT_RVA) as *const usize).read_volatile();
    // Only once bound to Larp's code (before binding it still holds the import's thunk).
    in_translator(bound).then_some(bound)
}

/// The program running the game: its name and where its image is. Larp's test builds have other file names
/// (`larp-schubert-1.4.1.exe`), so the process's own program counts too, unless it is the game.
unsafe fn translator() -> Option<(&'static str, *const u8)> {
    TRANSLATORS.iter().find_map(|&name| zrox_rt::win32::find_module(name).map(|base| (name, base))).or_else(|| {
        let exe = main_image();
        (!exe.is_null() && exe as usize != zrox::hooks::game_base()).then_some(("the process's program", exe))
    })
}

/// The process's own program: `PEB.ImageBaseAddress`.
unsafe fn main_image() -> *const u8 {
    let peb: *const u8;
    core::arch::asm!("mov {}, gs:[0x60]", out(reg) peb, options(nostack, readonly, preserves_flags));
    if peb.is_null() {
        return core::ptr::null();
    }
    *(peb.add(0x10) as *const *const u8)
}

/// Whether `addr` lies in the translator's image (larp.exe or vodka.exe), where its GameInput code
/// and tables are.
unsafe fn in_translator(addr: usize) -> bool {
    let Some((_, base)) = translator() else { return false };
    let base = base as usize;
    let nt = base + (base as *const u8).add(0x3C).cast::<u32>().read_unaligned() as usize;
    let size = ((nt + 24 + 56) as *const u32).read_unaligned() as usize; // SizeOfImage
    addr >= base && addr < base + size
}