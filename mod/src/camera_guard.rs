//! Keeps the game from handing the screen back to its own camera while the drone flies: the
//! game's scripts call the script camera director's StopRendering at odd moments. While a
//! flight is on, those calls are dropped. From the earlier camera prototype.

#[cfg(not(target_os = "linux"))]
use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

#[cfg(not(target_os = "linux"))]
use zrox::hooks;
use zrox_rt::layout::game::CAM_DIRECTOR_STOP_RENDERING;
#[cfg(not(target_os = "linux"))]
use zrox_rt::layout::game::SUPPORTED;
use zrox_rt::{engine, sys};

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static DIRECTOR: AtomicUsize = AtomicUsize::new(0);
static HOLD_UNTIL: AtomicU64 = AtomicU64::new(0);
static BLOCKED: AtomicU32 = AtomicU32::new(0);

#[cfg(target_os = "linux")]
pub fn install() {
    let site = CAM_DIRECTOR_STOP_RENDERING;
    let host = crate::pengvin::host();
    let installed = unsafe {
        host.hooks().install_detour_into(
            host.title_base() + site.rva as usize, Some(&site.bytes[..14]),
            stop_rendering as *const () as usize, &ORIGINAL,
        )
    };
    zrox::log!("larp-fpv: PengVIn camera stop guard installed={installed}");
}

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
