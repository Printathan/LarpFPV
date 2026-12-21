//! The game hears from the final rendered camera, which is the drone's while it flies. The game's
//! microphone code asks for the listener matrix through one call of the final-frame getter; while a
//! flight is on, that call gets the player character's head and facing instead, so music, cars and
//! ambience stay where the pilot stands. Rendering and every other user of the frame are untouched.
//! Only while libfpv hears the drone from the pilot (its "Hear the drone from" setting: the pilot,
//! nowhere, or Auto on the F1 outside view); otherwise the game is heard from the drone.

#[cfg(not(target_os = "linux"))]
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[cfg(not(target_os = "linux"))]
use zrox::hooks;
use zrox::Vec3;
#[cfg(not(target_os = "linux"))]
use zrox_rt::hooks::CallSite;
#[cfg(not(target_os = "linux"))]
use zrox_rt::layout::game::SUPPORTED;

/// `void GetFinalFrameMatrix(Mat44*)`: rows right, forward, up, position (game build 1.0.2.1).
const FRAME_MATRIX_RVA: u32 = 0x0520_BD90;
/// Its call in the microphone's `GetListenerMatrix(Mat44*, bool)` (0x00B4_3440), which falls back
/// to the script-set microphone matrices only after this call.
const LISTENER_CALL_RVA: u32 = 0x00B4_344B;

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Player head x, y, z and facing x, y (f32 bits).
static PLAYER: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];

#[cfg(not(target_os = "linux"))]
pub fn install() {
    let site = CallSite { call_rva: LISTENER_CALL_RVA, original_rva: FRAME_MATRIX_RVA, replacement: listener_matrix as *const c_void };
    // SAFETY: game build 1.0.2.1 (the loader links only into it); the SDK checks that the site is
    // still a call of the stock getter, and the replacement has the getter's signature.
    match unsafe { hooks::redirect_with_tail_jumps(hooks::game_base(), SUPPORTED.size_of_image as usize, &[site], &[]) } {
        Ok(status) => zrox::log!("larp-fpv: listener hook {status:?}"),
        Err(e) => zrox::log!("larp-fpv: listener hook unavailable ({e}); the game is heard from the drone"),
    }
}

/// The player's head and facing while a flight is on; `None` gives the listener back to the camera.
pub fn set_player(head: Option<(Vec3, Vec3)>) {
    if let Some((p, f)) = head {
        for (slot, v) in PLAYER.iter().zip([p.x, p.y, p.z, f.x, f.y]) {
            slot.store(v.to_bits(), Ordering::Relaxed);
        }
    }
    ACTIVE.store(head.is_some(), Ordering::Release);
}

/// Returns what the getter returned (RAX), in case the caller reads the matrix pointer from it.
#[cfg(not(target_os = "linux"))]
unsafe extern "win64" fn listener_matrix(out: *mut f32) -> *mut f32 {
    let original: unsafe extern "win64" fn(*mut f32) -> *mut f32 =
        core::mem::transmute(hooks::game_base() + FRAME_MATRIX_RVA as usize);
    let ret = original(out);
    update(out);
    ret
}

// PengVIn stages the one call before boot. Only the microphone's copy changes.
#[cfg(target_os = "linux")]
pub fn stage(host: pengvin_mod::Host) -> bool {
    use pengvin_mod::hooks::Regs;
    use std::cell::Cell;
    thread_local! { static FRAME: Cell<usize> = const { Cell::new(0) }; }
    unsafe extern "C" fn save(_: usize, regs: *mut Regs) {
        FRAME.set((*regs).rcx as usize);
    }
    unsafe extern "C" fn finish(_: usize, _: *mut Regs) {
        let out = FRAME.replace(0);
        if out != 0 && out.is_multiple_of(4) { update(out as *mut f32); }
    }
    let base = host.title_base();
    unsafe {
        host.hooks().stage_call(base + LISTENER_CALL_RVA as usize, base + FRAME_MATRIX_RVA as usize,
            Some(save), Some(finish), 0, None, false)
    }
}

unsafe fn update(out: *mut f32) {
    if !ACTIVE.load(Ordering::Acquire) { return; }
    let p = |i: usize| f32::from_bits(PLAYER[i].load(Ordering::Relaxed));
    let (fx, fy) = (p(3), p(4));
    // Only x, y, z of each row: the game's W lanes stay as the getter wrote them.
    let rows = [[fy, -fx, 0.0], [fx, fy, 0.0], [0.0, 0.0, 1.0], [p(0), p(1), p(2)]];
    for (r, row) in rows.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            *out.add(r * 4 + c) = *v;
        }
    }
}
