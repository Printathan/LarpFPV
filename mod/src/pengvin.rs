//! Native Linux host for the same game-side module as Larp and Vodka.
//! PengVIn owns dispatch. Calls into the title use Win64, callbacks from the
//! launcher and calls to our Linux host libraries use the x86-64 System V ABI.
use std::ffi::{CStr, CString};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::OnceLock;

use anyhow::{anyhow, ensure, Context, Result};
use pengvin_mod::events::PreUpscaleHookFn;
use pengvin_mod::input::{self, Pad};
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, HostApi, LogLevel, NativeMod};
use zrox_rt::layout::Link;

use crate::bridge::{self, Bridge};

mod install;
mod radio;
pub use install::cache_dir;

static HOST: OnceLock<Host> = OnceLock::new();
pub fn host() -> Host {
    *HOST
        .get()
        .expect("PengVIn initialized before script dispatch")
}

struct SharedObject(*mut libc::c_void);

impl SharedObject {
    fn open(path: &Path, flags: libc::c_int) -> Result<Self> {
        let name = CString::new(path.as_os_str().as_encoded_bytes())?;
        // As in PengVIn, keep code mapped for the process lifetime. The worker
        // and callbacks are explicitly stopped at shutdown.
        let module =
            unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL | flags) };
        ensure!(
            !module.is_null(),
            "loading {} failed, {}",
            path.display(),
            last_error()
        );
        Ok(Self(module))
    }
    fn symbol(&self, name: &CStr) -> Result<*mut libc::c_void> {
        let proc = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        ensure!(!proc.is_null(), "missing {:?}, {}", name, last_error());
        Ok(proc)
    }
}

fn last_error() -> String {
    unsafe {
        let msg = libc::dlerror();
        if msg.is_null() {
            return "unknown dynamic loader error".into();
        }
        CStr::from_ptr(msg).to_string_lossy().into_owned()
    }
}

struct FlightHost {
    gamepads: radio::Read,
    stop: unsafe extern "C" fn(),
    overlay: unsafe extern "C" fn(*const Overlay),
    key: unsafe extern "C" fn(u8, bool, u16, u8) -> bool,
    mouse: unsafe extern "C" fn(u8, i32, i32, i32) -> bool,
}
impl FlightHost {
    fn start(api: Host, dir: &Path, data: &Path) -> Result<Self> {
        let folder = CString::new(data.as_os_str().as_encoded_bytes())?;
        let lib = SharedObject::open(&dir.join("libfpvhost.so"), 0)?;
        // The exported functions and types are defined in fpvhost/linux.
        let (driver, block) = unsafe {
            let start: unsafe extern "C" fn(*const libc::c_char, *const HostApi) -> *mut Bridge =
                std::mem::transmute(lib.symbol(c"fpvhost_start")?);
            let driver = Self {
                // libfpvhost has a direct dependency on our bundled libfpv.
                gamepads: std::mem::transmute(lib.symbol(c"fpv_pengvin_gamepads")?),
                stop: std::mem::transmute(lib.symbol(c"fpvhost_stop")?),
                overlay: std::mem::transmute(lib.symbol(c"fpvhost_overlay")?),
                key: std::mem::transmute(lib.symbol(c"fpvhost_key")?),
                mouse: std::mem::transmute(lib.symbol(c"fpvhost_mouse")?),
            };
            (driver, start(folder.as_ptr(), api.raw()))
        };
        ensure!(!block.is_null(), "fpvhost failed to start, see fpvhost.log");
        bridge::set(block as u64);
        if let Err(e) = bridge::get()
            .map_err(|e| anyhow!("host ABI mismatch: {e}"))
            .and_then(|bridge| {
                ensure!(
                    bridge.state() >= 0,
                    "fpvhost startup failed, see fpvhost.log"
                );
                Ok(())
            })
        {
            unsafe { (driver.stop)() };
            bridge::set(0);
            return Err(e);
        }
        Ok(driver)
    }
}

fn receiver(api: Host, dir: &Path) -> Result<u64> {
    // The worker loads the receiver synchronously only when analog_gpu is enabled.
    // Keep a reference for the lifetime of any in-flight Vulkan callbacks.
    let lib = SharedObject::open(&dir.join("libanalog.so"), libc::RTLD_NOLOAD)?;
    let callback: PreUpscaleHookFn =
        unsafe { std::mem::transmute(lib.symbol(c"analog_frame_v1")?) };
    api.world()
        .register_pre_upscale(callback, 0)
        .context("no pre-upscale hook")
}

pub mod pad_block {
    use super::*;
    static UNTIL: AtomicU64 = AtomicU64::new(0);
    static ORBIT_UNTIL: AtomicU64 = AtomicU64::new(0);

    // A tap gives control to the gameplay camera. Tracked LOS, chase and
    // inspection also set "outside", but own a scripted camera instead.
    pub(crate) fn orbit_view(outside: bool, tracked: bool, replay: bool) -> bool {
        outside && !tracked && !replay
    }

    pub(crate) fn look_axis(c: zrox::controls::Control) -> bool {
        matches!(c, zrox::controls::LOOK_LR | zrox::controls::LOOK_UD)
    }

    pub(super) fn title_mask(flying: bool, settings: bool, orbit: bool) -> u32 {
        if settings {
            input::BLOCK_KEYBOARD | input::BLOCK_MOUSE | input::BLOCK_ALL_PAD
        } else if flying && !orbit {
            input::BLOCK_MOUSE
        } else {
            0
        }
    }

    pub fn set(flying: bool, settings: bool, orbit: bool) {
        let until = if flying && !settings {
            zrox_rt::sys::now_ms() + 250
        } else {
            0
        };
        UNTIL.store(until, Ordering::Release);
        ORBIT_UNTIL.store(if orbit { until } else { 0 }, Ordering::Release);
        let mask = title_mask(flying, settings, orbit);
        if mask != 0 {
            host().input().block_title(mask);
        }
        if flying && !settings {
            // A whole-keyboard block would also hide the first Escape edge.
            // Suppress title input only. Other mods still receive their events.
            let api = host();
            let ext = api.input_ext();
            for vk in 1..=u8::MAX {
                if vk != input::VK_ESCAPE {
                    ext.block_key(vk);
                }
            }
        }
    }
    // PengVIn delivers motion, buttons and the wheel together. Only a
    // movement-only sample goes to the gameplay camera during orbit.
    pub(super) fn consume_mouse(buttons: u8, wheel: i32) -> bool {
        (buttons != 0 || wheel != 0) && zrox_rt::sys::now_ms() < ORBIT_UNTIL.load(Ordering::Acquire)
    }

    #[test]
    fn orbit_passes_motion_and_still_swallows_clicks_and_wheel() {
        ORBIT_UNTIL.store(zrox_rt::sys::now_ms() + 250, Ordering::Release);
        assert!(!consume_mouse(0, 0));
        assert!(consume_mouse(1, 0));
        assert!(consume_mouse(2, 0));
        assert!(consume_mouse(0, -1));
        ORBIT_UNTIL.store(0, Ordering::Release);
        assert!(!consume_mouse(1, 0));
    }

    pub fn filter(pad: &mut Pad) -> u32 {
        if zrox_rt::sys::now_ms() >= UNTIL.load(Ordering::Acquire) {
            return 0;
        }
        filter_flying(pad)
    }
    pub(super) fn filter_flying(pad: &mut Pad) -> u32 {
        let consumed = pad.buttons & !input::PAD_MENU;
        *pad = Pad {
            buttons: pad.buttons & input::PAD_MENU,
            ..Pad::default()
        };
        consumed
    }
}

// Only a delivered, unmodified-by-Alt-or-Shift Ctrl chord may start an
// action. Keep it latched to the number until release, even if Ctrl goes up
// first. This preserves the shared script's tap/hold timing on both platforms.
#[derive(Default)]
struct FlightKeys(AtomicU8);
static KEYS: FlightKeys = FlightKeys(AtomicU8::new(0));
static MASK_CTRL: AtomicBool = AtomicBool::new(false);

impl FlightKeys {
    const VIEW: u8 = 1;
    const FLY: u8 = 2;
    const FLIP: u8 = 4;
    const CHASE: u8 = 8;

    fn event(
        &self,
        vk: u8,
        down: bool,
        repeats: u16,
        modifiers: u8,
        focused: impl FnOnce() -> bool,
    ) -> bool {
        let bit = match vk {
            input::VK_1 => Self::VIEW,
            input::VK_2 => Self::FLY,
            input::VK_3 => Self::FLIP,
            input::VK_F1 => Self::CHASE,
            _ => return false,
        };
        if !down {
            return self.0.fetch_and(!bit, Ordering::AcqRel) & bit != 0;
        }
        if repeats != 0 {
            return self.0.load(Ordering::Acquire) & bit != 0;
        }
        if modifiers != input::MOD_CTRL || !focused() {
            self.0.fetch_and(!bit, Ordering::AcqRel);
            return false;
        }
        self.0.fetch_or(bit, Ordering::AcqRel);
        true
    }

    // Expose the original logical keys only inside the script. In particular
    // Ctrl+1 is a normal view press. Only Ctrl+F1 sets the chase modifier.
    fn logical_down(&self, vk: u8, held: impl Fn(u8) -> bool) -> bool {
        let bits = self.0.load(Ordering::Acquire);
        let pressed = |bit, key| bits & bit != 0 && held(key);
        match vk {
            input::VK_F1 => pressed(Self::VIEW, input::VK_1) || pressed(Self::CHASE, input::VK_F1),
            input::VK_F2 => pressed(Self::FLY, input::VK_2),
            input::VK_F3 => pressed(Self::FLIP, input::VK_3),
            input::VK_CONTROL => pressed(Self::CHASE, input::VK_F1),
            _ => held(vk),
        }
    }

    fn clear(&self) {
        self.0.store(0, Ordering::Release);
    }
}

fn flight_focus() -> bool {
    host().input().window_focused() && !host().input_ext().focus_held()
}

fn key_down(vk: u8) -> bool {
    KEYS.logical_down(vk, |key| host().input().is_key_down(key))
}

// Consuming a key does not consume its modifier in PengVIn. Keep Ctrl out
// of the title for the remainder of a shortcut, including the menu close.
fn mask_shortcut_ctrl(api: Host) {
    let ext = api.input_ext();
    for key in [input::VK_CONTROL, input::VK_LCONTROL, input::VK_RCONTROL] {
        ext.block_key(key);
    }
}

struct LarpFpv {
    api: Host,
    worker: FlightHost,
    radio: radio::Router,
    link: Option<&'static Link>,
    video: Option<u64>,
    ready: AtomicBool,
    stopped: AtomicBool,
}

impl LarpFpv {
    fn boot(api: Host) -> Result<Self> {
        ensure!(
            std::env::var("LARP_FPV_OFF").as_deref() != Ok("1"),
            "disabled by LARP_FPV_OFF"
        );
        let dir = Path::new(api.mod_dir())
            .canonicalize()
            .context("mod directory")?;
        std::fs::create_dir_all(api.data_dir()).context("creating PengVIn data directory")?;
        let data = Path::new(api.data_dir())
            .canonicalize()
            .context("mod data directory")?;
        let link = install::link(api, &data)?;
        HOST.set(api).map_err(|_| anyhow!("already initialized"))?;
        zrox_rt::sys::PLATFORM
            .set(zrox_rt::sys::Platform {
                dir: data.to_str().context("expected UTF-8 data path")?.into(),
                key: key_down,
                focus: flight_focus,
            })
            .map_err(|_| anyhow!("platform already initialized"))?;
        let worker = FlightHost::start(api, &dir, &data)?;
        let mut video = None;
        if link.is_some() {
            if !crate::camera_guard::stage(api) {
                api.log(
                    LogLevel::Warn,
                    "Camera guard unavailable, using script camera recovery",
                );
            } else {
                api.log(
                    LogLevel::Info,
                    "Camera guard staged at the script camera override",
                );
            }
            if !crate::listener::stage(api) {
                api.log(
                    LogLevel::Warn,
                    "Pilot listener unavailable, game audio follows the camera",
                );
            }
            video = receiver(api, &dir)
                .map_err(|e| {
                    api.log(
                        LogLevel::Info,
                        &format!("Analog GPU receiver disabled or unavailable: {e}"),
                    );
                })
                .ok();
        }
        api.log(
            LogLevel::Info,
            &format!(
                "LarpFPV {} ready, bridge v16, title={}, receiver={}, shortcuts=Ctrl+1/2/3/4, chase=Ctrl+F1, radio isolation=SDL",
                env!("CARGO_PKG_VERSION"),
                link.is_some(),
                video.is_some()
            ),
        );
        Ok(Self {
            api,
            link,
            worker,
            radio: radio::Router::default(),
            video,
            ready: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
        })
    }
}

impl NativeMod for LarpFpv {
    const HAS_OVERLAY: bool = true;
    const HAS_KEY_LISTENER: bool = true;
    const HAS_MOUSE_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;

    fn init(api: Host) -> Result<Self, String> {
        Self::boot(api).map_err(|err| format!("LarpFPV: {err:#}"))
    }
    fn tick(&self, _: u32, _: f64, player_ready: bool) {
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        if MASK_CTRL.load(Ordering::Acquire) {
            let input = self.api.input();
            if input.window_focused()
                && [input::VK_LCONTROL, input::VK_RCONTROL, input::VK_CONTROL]
                    .iter()
                    .any(|&vk| input.is_key_down(vk))
            {
                mask_shortcut_ctrl(self.api);
            } else {
                MASK_CTRL.store(false, Ordering::Release);
            }
        }
        if bridge::get().is_ok_and(|b| b.overlay_open()) {
            pad_block::set(false, true, false);
        }
        let Some(link) = self.link else { return };
        if !flight_focus() {
            KEYS.clear();
        }
        // Wait for the initial save. Once running, the shared dispatcher must
        // also see loss of the player, pause and character switches.
        if !self.ready.load(Ordering::Relaxed) {
            if !player_ready {
                return;
            }
            self.ready.store(true, Ordering::Relaxed);
        }
        // SAFETY: the SDK serializes ticks on the title script thread. The
        // process-owned link has already passed install::link's build checks.
        unsafe {
            zrox::__private::dispatch(link, crate::register, "larp-fpv", env!("CARGO_PKG_VERSION"));
        }
    }
    fn overlay(&self, surface: &Overlay) {
        if !self.stopped.load(Ordering::Acquire) {
            unsafe { (self.worker.overlay)(surface) }
        }
    }
    fn on_key(&self, vk: u8, down: bool, repeats: u16, modifiers: u8) -> bool {
        if self.stopped.load(Ordering::Acquire) {
            return false;
        }
        let flight = KEYS.event(vk, down, repeats, modifiers, flight_focus);
        let consumed = flight || unsafe { (self.worker.key)(vk, down, repeats, modifiers) };
        if consumed
            && down
            && repeats == 0
            && modifiers == input::MOD_CTRL
            && (flight || vk == input::VK_4)
        {
            MASK_CTRL.store(true, Ordering::Release);
            mask_shortcut_ctrl(self.api);
        }
        if matches!(
            vk,
            input::VK_LCONTROL | input::VK_RCONTROL | input::VK_CONTROL
        ) && modifiers & input::MOD_CTRL == 0
        {
            MASK_CTRL.store(false, Ordering::Release);
        }
        consumed
    }
    fn on_mouse(&self, buttons: u8, dx: i32, dy: i32, wheel: i32) -> bool {
        !self.stopped.load(Ordering::Acquire)
            && (unsafe { (self.worker.mouse)(buttons, dx, dy, wheel) }
                || pad_block::consume_mouse(buttons, wheel))
    }
    fn on_gamepad(&self, slot: u32, connected: bool, pad: &mut Pad) -> u32 {
        if self.stopped.load(Ordering::Acquire) {
            return 0;
        }
        self.radio.route(self.worker.gamepads, slot, connected, pad)
    }
    fn shutdown(&self) {
        if self.stopped.swap(true, Ordering::AcqRel) {
            return;
        }
        // This is not a title script callback. Never call game methods here.
        crate::camera_guard::release();
        crate::listener::set_player(None);
        if let Ok(b) = bridge::get() {
            b.set_game_running(false);
            let _ = b.detach_camera();
        }
        if let Some(id) = self.video {
            self.api.world().unregister_pre_upscale(id);
        }
        unsafe { (self.worker.stop)() };
        self.api.log(LogLevel::Info, "LarpFPV stopped");
    }
}

pengvin_mod::declare_mod!(LarpFpv);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pengvin_chords_keep_their_action_until_the_trigger_is_released() {
        use input::*;
        for (trigger, logical) in [(VK_1, VK_F1), (VK_2, VK_F2), (VK_3, VK_F3), (VK_F1, VK_F1)] {
            let keys = FlightKeys::default();
            let held = |key| key == trigger || key == VK_LCONTROL;
            for modifiers in [0, MOD_SHIFT, MOD_CTRL | MOD_ALT, MOD_CTRL | MOD_SHIFT] {
                assert!(!keys.event(trigger, true, 0, modifiers, || true));
                assert!(!keys.logical_down(logical, held));
            }
            assert!(!keys.event(trigger, true, 0, MOD_CTRL, || false));
            assert!(!keys.event(trigger, true, 1, MOD_CTRL, || true));
            assert!(keys.event(trigger, true, 0, MOD_CTRL, || true));
            assert!(keys.logical_down(logical, held));
            assert_eq!(keys.logical_down(VK_CONTROL, held), trigger == VK_F1);
            assert!(!keys.logical_down(logical, |_| false));
            assert!(!keys.event(VK_LCONTROL, false, 0, 0, || true));
            assert!(keys.event(trigger, true, 1, 0, || true));
            assert!(keys.logical_down(logical, |key| key == trigger));
            assert!(keys.event(trigger, false, 0, 0, || true));
            assert!(!keys.logical_down(logical, held));
            assert!(keys.event(trigger, true, 0, MOD_CTRL, || true));
            keys.clear();
            assert!(!keys.event(trigger, true, 1, MOD_CTRL, || true));
            assert!(!keys.logical_down(logical, held));
        }
    }

    #[test]
    fn bare_function_keys_and_numpad_do_not_start_flights() {
        use input::*;
        let keys = FlightKeys::default();
        for vk in [VK_F1, VK_F2, VK_F3, VK_F4, VK_1, VK_2, VK_3, VK_4] {
            assert!(!keys.event(vk, true, 0, 0, || true));
        }
        for vk in [VK_F2, VK_F3, VK_F4, VK_4, 0x61, 0x62, 0x63, 0x64] {
            assert!(!keys.event(vk, true, 0, MOD_CTRL, || true));
        }
        for vk in [VK_F1, VK_F2, VK_F3, VK_CONTROL] {
            assert!(!keys.logical_down(vk, |_| true));
        }
        assert!(keys.logical_down(VK_ESCAPE, |_| true));
    }

    #[test]
    fn mouse_look_only_in_the_regular_outside_view() {
        use pad_block::{look_axis, orbit_view, title_mask};
        assert!(orbit_view(true, false, false));
        assert!(!orbit_view(false, false, false));
        assert!(!orbit_view(true, true, false));
        assert!(!orbit_view(true, false, true));
        assert_eq!(title_mask(true, false, true), 0);
        assert_eq!(title_mask(true, false, false), input::BLOCK_MOUSE);
        assert_eq!(title_mask(false, false, false), 0);
        assert_eq!(
            title_mask(true, true, true),
            input::BLOCK_MOUSE | input::BLOCK_KEYBOARD | input::BLOCK_ALL_PAD
        );
        let allowed: Vec<_> = crate::FLY_BLOCKED
            .into_iter()
            .filter(|c| look_axis(*c))
            .collect();
        assert_eq!(allowed, [zrox::controls::LOOK_LR, zrox::controls::LOOK_UD]);
    }

    #[test]
    fn keep_pause_but_no_player_motion_while_flying() {
        let mut pad = Pad {
            buttons: input::PAD_A | input::PAD_MENU,
            left_x: 0.5,
            right_y: 0.6,
            left_trigger: 0.7,
            ..Pad::default()
        };
        assert_eq!(pad_block::filter_flying(&mut pad), input::PAD_A);
        assert_eq!(pad.buttons, input::PAD_MENU);
        assert_eq!((pad.left_x, pad.right_y, pad.left_trigger), (0.0, 0.0, 0.0));
    }
}
