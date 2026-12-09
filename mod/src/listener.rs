//! The game hears from the final rendered camera, which is the drone's while it flies. The game's
//! microphone code asks for the listener matrix through one call of the final-frame getter; while a
//! flight is on, that call gets the player character's head and facing instead, so music, cars and
//! ambience stay where the pilot stands. Rendering and every other user of the frame are untouched.
//! Only with `hear_game_from_character = true` in larp_fpv.toml; without it the game is heard from the drone.

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use zrox::hooks;
use zrox::{Mod, Vec3};
use zrox_rt::hooks::CallSite;
use zrox_rt::layout::game::SUPPORTED;

/// `void GetFinalFrameMatrix(Mat44*)`: rows right, forward, up, position (game build 1.0.2.1).
const FRAME_MATRIX_RVA: u32 = 0x0520_BD90;
/// Its call in the microphone's `GetListenerMatrix(Mat44*, bool)` (0x00B4_3440), which falls back
/// to the script-set microphone matrices only after this call.
const LISTENER_CALL_RVA: u32 = 0x00B4_344B;

/// larp_fpv.toml `hear_game_from_character`.
static ENABLED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Player head x, y, z and facing x, y (f32 bits).
static PLAYER: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];

pub fn configure(module: &mut Mod) {
    ENABLED.store(module.setting_bool("hear_game_from_character").unwrap_or(false), Ordering::Relaxed);
}

pub fn install() {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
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
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    if let Some((p, f)) = head {
        for (slot, v) in PLAYER.iter().zip([p.x, p.y, p.z, f.x, f.y]) {
            slot.store(v.to_bits(), Ordering::Relaxed);
        }
    }
    ACTIVE.store(head.is_some(), Ordering::Release);
}

unsafe extern "system" fn listener_matrix(out: *mut f32) {
    let original: unsafe extern "system" fn(*mut f32) = core::mem::transmute(hooks::game_base() + FRAME_MATRIX_RVA as usize);
    original(out);
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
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
