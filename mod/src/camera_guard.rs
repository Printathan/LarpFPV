//! Keeps the game from handing the screen back to its own camera while the drone flies: the
//! stop override can fire even when the script camera is still in use. Release the guard
//! before deliberately showing the gameplay camera. A stale flight must expire on its own.

#[cfg(not(target_os = "linux"))]
use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

#[cfg(not(target_os = "linux"))]
use zrox::hooks;
use zrox_rt::layout::game::CAM_DIRECTOR_STOP_RENDERING;
#[cfg(not(target_os = "linux"))]
use zrox_rt::layout::game::SUPPORTED;
use zrox_rt::{engine, sys};

#[cfg(not(target_os = "linux"))]
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static DIRECTOR: AtomicUsize = AtomicUsize::new(0);
static HOLD_UNTIL: AtomicU64 = AtomicU64::new(0);
static BLOCKED: AtomicU32 = AtomicU32::new(0);

#[cfg(target_os = "linux")]
mod pengvin {
    use super::*;
    use core::sync::atomic::AtomicBool;
    use pengvin_mod::{hooks::Regs, Host};

    // PengVIn route/flight.rs: HELD_FROM is the return address of the
    // empty-script-list override in 1.0.2.1. Its benchmark guard already
    // owns the StopRendering entry. Only intercept this one direct call.
    const OVERRIDE_RETURN: usize = 0x018e_dde6;
    const OVERRIDE_CALL: usize = OVERRIDE_RETURN - 5;
    static STAGED: AtomicBool = AtomicBool::new(false);

    // Win64 director argument is in RCX. For a skippable PengVIn call,
    // RAX must be set explicitly on both paths, even if originally nonzero.
    unsafe extern "C" fn before_stop(_: usize, regs: *mut Regs) {
        let regs = unsafe { &mut *regs };
        let director = regs.rcx as usize;
        let expires = HOLD_UNTIL.load(Ordering::Acquire);
        let hold = director != 0
            && expires != 0
            && director == DIRECTOR.load(Ordering::Relaxed)
            && sys::now_ms() < expires;
        if hold {
            BLOCKED.fetch_add(1, Ordering::Relaxed);
        }
        regs.rax = u64::from(hold);
    }

    pub fn stage(host: Host) -> bool {
        let base = host.title_base();
        // SAFETY: Called only at mod entry after the supported title check.
        // The SDK verifies both the direct call and its expected destination.
        // The callback and the deadline gate live for the process lifetime.
        let staged = unsafe {
            host.hooks().stage_call(
                base + OVERRIDE_CALL,
                base + CAM_DIRECTOR_STOP_RENDERING.rva as usize,
                Some(before_stop),
                None,
                0,
                Some(&HOLD_UNTIL),
                true,
            )
        };
        STAGED.store(staged, Ordering::Release);
        staged
    }

    // on_start runs after the loader has committed the staged calls.
    pub fn report() {
        let host = crate::pengvin::host();
        let mut call = [0u8; 5];
        let staged = STAGED.load(Ordering::Acquire);
        let read = host
            .memory()
            .read(host.title_base() + OVERRIDE_CALL, &mut call);
        let original = (CAM_DIRECTOR_STOP_RENDERING.rva as i64 - OVERRIDE_RETURN as i64) as i32;
        let installed = staged && read && call[0] == 0xe8 && call[1..] != original.to_le_bytes();
        zrox::log!("larp-fpv: PengVIn camera stop guard installed={installed} staged={staged} readable={read} (override call)");
    }

    pub fn blocked() -> u32 {
        BLOCKED.load(Ordering::Relaxed)
    }

    #[test]
    fn stop_only_the_live_flight_director_and_yield_on_release_or_timeout() {
        let call = |director| {
            let mut regs = Regs {
                rcx: director,
                rax: 99,
                ..Regs::default()
            };
            unsafe { before_stop(0, &mut regs) };
            regs.rax
        };
        DIRECTOR.store(42, Ordering::Relaxed);
        BLOCKED.store(0, Ordering::Relaxed);
        release();
        assert_eq!(call(42), 0);
        renew(sys::now_ms() + 1500);
        assert_eq!(call(0), 0);
        assert_eq!(call(43), 0);
        assert_eq!(call(42), 1);
        assert_eq!(release(), 1);
        assert_eq!(call(42), 0);
        renew(sys::now_ms());
        assert_eq!(call(42), 0);
        renew(sys::now_ms() + 1500);
        assert_eq!(call(42), 1);
        assert_eq!(release(), 2);
        DIRECTOR.store(0, Ordering::Relaxed);
        BLOCKED.store(0, Ordering::Relaxed);
    }
}

#[cfg(target_os = "linux")]
pub use pengvin::{blocked, report, stage};

#[cfg(not(target_os = "linux"))]
pub fn install() {
    // These 14 bytes are whole instructions ending in TEST EDX,EDX. The SDK trampoline returns
    // at the following branch with those flags intact.
    let site = CAM_DIRECTOR_STOP_RENDERING;
    let prologue = &site.bytes[..14];
    let installed = unsafe {
        hooks::detour_prologue(
            hooks::game_base(),
            SUPPORTED.size_of_image as usize,
            site.rva,
            prologue,
            stop_rendering as *const c_void,
            Some(&ORIGINAL),
        )
    };
    match installed {
        Ok(Some(_)) => zrox::log!("larp-fpv: camera stop guard installed"),
        Ok(None) => zrox::log!("larp-fpv: camera stop already hooked; the flight re-takes the screen instead"),
        Err(error) => zrox::log!("larp-fpv: camera stop guard unavailable ({error}); the flight re-takes the screen instead"),
    }
}

pub fn begin(until: u64) {
    BLOCKED.store(0, Ordering::Relaxed);
    DIRECTOR.store(engine::cam_director(), Ordering::Relaxed);
    renew(until);
}

pub fn renew(until: u64) {
    HOLD_UNTIL.store(until, Ordering::Release);
}

pub fn release() -> u32 {
    HOLD_UNTIL.store(0, Ordering::Release);
    BLOCKED.load(Ordering::Relaxed)
}

#[cfg(not(target_os = "linux"))]
unsafe extern "win64" fn stop_rendering(director: usize, blend_ms: u32, reset: u8) {
    let expires = HOLD_UNTIL.load(Ordering::Acquire);
    if expires != 0 && director == DIRECTOR.load(Ordering::Relaxed) && sys::now_ms() < expires {
        BLOCKED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    let original = ORIGINAL.load(Ordering::Acquire);
    if original != 0 {
        let call: unsafe extern "win64" fn(usize, u32, u8) = core::mem::transmute(original);
        call(director, blend_ms, reset);
    }
}
