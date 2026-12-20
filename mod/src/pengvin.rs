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
    pub fn set(flying: bool, settings: bool) {
        let until = if flying && !settings {
            zrox_rt::sys::now_ms() + 250
        } else {
            0
        };
        UNTIL.store(until, Ordering::Release);
        if settings {
            host()
                .input()
                .block_title(input::BLOCK_KEYBOARD | input::BLOCK_MOUSE | input::BLOCK_ALL_PAD);
        } else if flying {
            // A whole-keyboard block would also hide the first Escape edge.
            // Suppress title input only. Other mods still receive their events.
            let api = host();
            api.input().block_title(input::BLOCK_MOUSE);
            let ext = api.input_ext();
            for vk in 1..=u8::MAX {
                if vk != input::VK_ESCAPE {
                    ext.block_key(vk);
                }
            }
        }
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

// The SDK's raw key table also includes keys captured by other menus and by
// the binding wizard. Only an event actually delivered here can start a hold.
struct FlightKeys(AtomicU8);
static KEYS: FlightKeys = FlightKeys(AtomicU8::new(0));

impl FlightKeys {
    fn event(&self, vk: u8, down: bool, repeats: u16, consumed: bool) {
        if !(input::VK_F1..=input::VK_F3).contains(&vk) {
            return;
        }
        let bit = 1 << (vk - input::VK_F1);
        if !down || consumed {
            self.0.fetch_and(!bit, Ordering::AcqRel);
        } else if repeats == 0 {
            self.0.fetch_or(bit, Ordering::AcqRel);
        }
    }
    fn accepts(&self, vk: u8) -> bool {
        !(input::VK_F1..=input::VK_F3).contains(&vk)
            || self.0.load(Ordering::Acquire) & (1 << (vk - input::VK_F1)) != 0
    }
    fn clear(&self) {
        self.0.store(0, Ordering::Release);
    }
}

fn flight_focus() -> bool {
    host().input().window_focused() && !host().input_ext().focus_held()
}

fn key_down(vk: u8) -> bool {
    if !KEYS.accepts(vk) {
        return false;
    }
    let input = host().input();
    input.is_key_down(vk)
        || (vk == input::VK_CONTROL
            && (input.is_key_down(input::VK_LCONTROL) || input.is_key_down(input::VK_RCONTROL)))
}

struct LarpFpv {
    api: Host,
    worker: FlightHost,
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
                "LarpFPV {} ready, bridge v16, title={}, receiver={}",
                env!("CARGO_PKG_VERSION"),
                link.is_some(),
                video.is_some()
            ),
        );
        Ok(Self {
            api,
            link,
            worker,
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
        if bridge::get().is_ok_and(|b| b.overlay_open()) {
            pad_block::set(false, true);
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
        let consumed = unsafe { (self.worker.key)(vk, down, repeats, modifiers) };
        KEYS.event(vk, down, repeats, consumed);
        consumed
    }
    fn on_mouse(&self, buttons: u8, dx: i32, dy: i32, wheel: i32) -> bool {
        !self.stopped.load(Ordering::Acquire)
            && unsafe { (self.worker.mouse)(buttons, dx, dy, wheel) }
    }
    fn on_gamepad(&self, _: u32, connected: bool, pad: &mut Pad) -> u32 {
        if connected && !self.stopped.load(Ordering::Acquire) {
            pad_block::filter(pad)
        } else {
            0
        }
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
    fn only_delivered_presses_can_start_flight_actions() {
        let keys = FlightKeys(AtomicU8::new(0));
        for vk in input::VK_F1..=input::VK_F3 {
            assert!(!keys.accepts(vk));
            keys.event(vk, true, 0, true);
            assert!(!keys.accepts(vk));
            keys.event(vk, true, 0, false);
            assert!(keys.accepts(vk));
            keys.clear();
            keys.event(vk, true, 1, false);
            assert!(!keys.accepts(vk));
            keys.event(vk, true, 0, false);
            keys.event(vk, false, 0, false);
            assert!(!keys.accepts(vk));
        }
        assert!(keys.accepts(input::VK_CONTROL));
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
