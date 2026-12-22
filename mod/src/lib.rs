//! LarpFPV in-game mod. F2 puts an FPV drone on the ground in front of the player and shows its
//! camera; F2 again parks the drone (it disarms and comes to rest) and brings the normal camera
//! back, and F2 once more flies on from there. Holding F2 puts a fresh drone in front of the player.
//! F1 during a flight shows the game's own camera, to watch the drone (the game's drone prop flies
//! where it is) from outside. The flying itself happens in fpvhost.dll
//! (libfpv, the radio, Betaflight), which writes the drone camera into the script camera made
//! here about 500 times a second. This mod runs on the game's thread a few dozen times a second:
//! it creates and keeps the camera, and asks fpvhost to spawn and remove the drone.
#![cfg_attr(not(target_os = "linux"), no_std)]

extern crate alloc;

mod airframe;
mod gait;
mod boxer;
mod bridge;
mod camera_guard;
mod chase;
mod gear;
mod game_hud;
mod listener;
mod los;
mod menu;
mod model;
mod native_quad;
#[cfg(not(target_os = "linux"))]
mod spin_files;
#[cfg(target_os = "linux")]
use quad_cache::manifest as spin_files;
mod overlay;
#[cfg(not(target_os = "linux"))]
mod pad_block;
#[cfg(target_os = "linux")]
mod pengvin;
#[cfg(target_os = "linux")]
#[path = "../../loader/src/quad_cache.rs"]
mod quad_cache;
#[cfg(target_os = "linux")]
use pengvin::pad_block;
mod peds;
mod preset;
mod reflection;
mod replay;
mod spots;
mod takeoff;
mod war;
mod wind;
mod world;

use airframe::Airframe;
use core::cell::UnsafeCell;
use takeoff::Settle;

use zrox::controls::{self, Control};
use zrox::query::Hits;
use zrox::{look_direction, Camera, Error, Flow, Game, Mod, Result, Rotation, Vec3};

/// `camBaseCamera* GetCameraFromHandle(i32)`: what the SET_CAM_* commands resolve a handle with
/// (game build 1.0.2.1).
const CAM_FROM_HANDLE_RVA: u32 = 0x0585_5030;
/// How long the stop guard holds without a renewal (the mod renews it every call).
const HOLD_MS: u64 = 1500;
/// VK_F2: start and stop a flight. Larp has F5-F10 (F5 on-foot keys, F6 the mouse, F7 first
/// person, F8 vehicle camera auto-center, F9 its panel, F10 its menu); F4 is the settings window.
const FLY_KEY: i32 = 0x71;
/// Holding F2 this long gives a fresh drone in front of the player; a shorter press parks the
/// drone or flies on.
const FRESH_HOLD_MS: u64 = 600;
/// VK_F3: flip the drone upright.
const FLIP_KEY: i32 = 0x72;
/// Holding F3 this long while no drone flies saves a map spot (or removes the one nearby).
const SPOT_HOLD_MS: u64 = 600;
/// VK_F1: during a flight, the game's own camera (to see the drone from outside) or the FPV view.
const VIEW_KEY: i32 = 0x70;

// The PengVIn adapter maps the physical shortcuts to the same logical
// keys the shared flight script already uses on Windows.
const FLY_LABEL: &str = if cfg!(target_os = "linux") { "Ctrl+2" } else { "F2" };
const FLY_HELD_LABEL: &str = if cfg!(target_os = "linux") { "Ctrl+2 held" } else { "F2 held" };
const FLIP_LABEL: &str = if cfg!(target_os = "linux") { "Ctrl+3" } else { "F3" };

/// The game counts as paused once its timer has stood still this long.
const PAUSE_AFTER_MS: u64 = 150;

/// Kept from the game during a flight (with every action on the same inputs), so the controller,
/// keyboard and mouse don't move, turn or act with the character while the drone flies. Pause
/// (Start / Esc) stays with the game.
const FLY_BLOCKED: [Control; 51] = [
    controls::MOVE_LR,
    controls::MOVE_UD,
    controls::LOOK_LR,
    controls::LOOK_UD,
    Control::named("INPUT_MOVE_UP_ONLY"),
    Control::named("INPUT_MOVE_DOWN_ONLY"),
    Control::named("INPUT_MOVE_LEFT_ONLY"),
    Control::named("INPUT_MOVE_RIGHT_ONLY"),
    controls::SPRINT,
    controls::JUMP,
    controls::DUCK,
    controls::COVER,
    controls::ENTER,
    controls::CONTEXT,
    Control::named("INPUT_CONTEXT_SECONDARY"),
    controls::PHONE,
    controls::ATTACK,
    Control::named("INPUT_ATTACK2"),
    controls::AIM,
    controls::RELOAD,
    Control::named("INPUT_MELEE_ATTACK_LIGHT"),
    Control::named("INPUT_MELEE_ATTACK_HEAVY"),
    Control::named("INPUT_MELEE_BLOCK"),
    Control::named("INPUT_CLIMB"),
    Control::named("INPUT_DIVE"),
    Control::named("INPUT_PICKUP"),
    Control::named("INPUT_TALK"),
    Control::named("INPUT_NEXT_CAMERA"),
    Control::named("INPUT_LOOK_BEHIND"),
    Control::named("INPUT_SELECT_WEAPON"),
    Control::named("INPUT_OPEN_WHEEL_MENU"),
    Control::named("INPUT_CHARACTER_WHEEL"),
    controls::VEH_ACCELERATE,
    Control::named("INPUT_VEH_BRAKE"),
    Control::named("INPUT_VEH_HANDBRAKE"),
    Control::named("INPUT_VEH_EXIT"),
    Control::named("INPUT_VEH_HORN"),
    Control::named("INPUT_SCRIPT_RDOWN"),
    Control::named("INPUT_SCRIPT_RRIGHT"),
    Control::named("INPUT_SCRIPT_RLEFT"),
    Control::named("INPUT_SCRIPT_RUP"),
    Control::named("INPUT_SCRIPT_LB"),
    Control::named("INPUT_SCRIPT_RB"),
    Control::named("INPUT_SCRIPT_LT"),
    Control::named("INPUT_SCRIPT_RT"),
    Control::named("INPUT_SCRIPT_LS"),
    Control::named("INPUT_SCRIPT_RS"),
    Control::named("INPUT_SCRIPT_PAD_UP"),
    Control::named("INPUT_SCRIPT_PAD_DOWN"),
    Control::named("INPUT_SCRIPT_PAD_LEFT"),
    Control::named("INPUT_SCRIPT_PAD_RIGHT"),
];

struct Flight {
    camera: Camera,
    started: u64,
    next_report: u64,
    next_model_check: u64,
    model_attempts: u32,
    recoveries: u32,
    /// World probe rounds since the last report.
    probes: u32,
    next_focus: u64,
    /// Where the drone is until fpvhost has handled the take-off (or flying on).
    start: Vec3,
    /// The take-off point of this drone: the OSD altitude is the height above it.
    home: Vec3,
    /// Whether physics is waiting for collision at a launch, resume or F4 respawn.
    settle: Settle,
    /// Where the drone was at the last call, and when, to notice a jump home.
    seen: Option<(Vec3, u64)>,
    /// Last uninterrupted armed FPV tick, for the velocity at the last rendered pose.
    last_fpv: Option<(u64, Vec3)>,
    /// Map contact measured at launch or respawn, discarded on departure.
    launch_floor: Option<bridge::Plane>,
    /// pilot_gear was On at take-off or flying on: the character wears the gear while flying.
    gear: bool,
    /// The game's drone prop where the drone is (larpfpv.ini drone_model).
    model: Option<model::Model>,
    recorded: replay::Scene,
    /// F1: the game's own camera shows instead of the drone's; the drone flies on.
    outside: bool,
    /// Pilot tracking, wing chase or glass inspection. The host keeps its FPV camera.
    los: Option<los::Tracking>,
    /// Confirmed flight geometry, independent of which render object we got.
    kind: Airframe,
    candidate: Airframe,
    next_selection: u64,
    render_kind: Airframe,
    retry_native_at: u64,
}

#[cfg(target_os = "linux")]
impl Flight {
    fn mouse_orbit(&self) -> bool {
        pad_block::orbit_view(self.outside, self.los.is_some(), self.recorded.track.watching())
    }
}

/// The take-off point of the parked drone, kept for when it flies on.
struct HomeSlot(UnsafeCell<Option<Vec3>>);
unsafe impl Sync for HomeSlot {}
static HOME: HomeSlot = HomeSlot(UnsafeCell::new(None));

fn home() -> &'static mut Option<Vec3> {
    // SAFETY: home thread only, like FLIGHT.
    unsafe { &mut *HOME.0.get() }
}

/// The game's drone prop of the parked drone, left where the drone rests.
struct ModelSlot(UnsafeCell<Option<model::Model>>);
unsafe impl Sync for ModelSlot {}
static PARKED_MODEL: ModelSlot = ModelSlot(UnsafeCell::new(None));

fn parked_model() -> &'static mut Option<model::Model> {
    // SAFETY: home thread only, like FLIGHT.
    unsafe { &mut *PARKED_MODEL.0.get() }
}

/// Only touched on Z-ROX's home thread (actions and timers both run there).
struct Slot(UnsafeCell<Option<Flight>>);
unsafe impl Sync for Slot {}
static FLIGHT: Slot = Slot(UnsafeCell::new(None));

struct MenuSlot(UnsafeCell<menu::Menu>);
unsafe impl Sync for MenuSlot {}
static MENU: MenuSlot = MenuSlot(UnsafeCell::new(menu::Menu::new()));

fn flight() -> &'static mut Option<Flight> {
    // SAFETY: single-threaded use, see `Slot`.
    unsafe { &mut *FLIGHT.0.get() }
}

/// A missing row means the host has not published yet or predates that option.
fn menu_value(i: usize) -> Option<i32> {
    // SAFETY: home thread only, see `MenuSlot`; no `&mut` to MENU is live across this call.
    unsafe { &*MENU.0.get() }.values().get(i).copied()
}

fn option(i: usize) -> i32 {
    menu_value(i).unwrap_or(0)
}

#[cfg(not(target_os = "linux"))]
zrox::register!(register);

fn register(module: &mut Mod) {
    #[cfg(target_os = "linux")]
    module.description("LarpFPV: fly an FPV drone with your radio (Ctrl+2 flies or parks, hold Ctrl+2 for a fresh drone, Ctrl+3 flips it upright (hold Ctrl+3 on foot to save a map spot), Ctrl+1 outside view (hold for tracking LOS, Ctrl+F1 wing chase), Ctrl+4 settings)");
    #[cfg(not(target_os = "linux"))]
    module.description("LarpFPV: fly an FPV drone with your radio (F2 flies or parks, hold F2 for a fresh drone, F3 flips it upright (hold F3 on foot to save a map spot), F1 outside view (hold for tracking LOS, Ctrl+F1 wing chase), F4 settings)");
    #[cfg(not(target_os = "linux"))]
    match module.setting_u64("bridge") {
        Some(at) => bridge::set(at),
        None => zrox::log!("larp-fpv: no bridge in the config; is fpvhost.dll next to LarpFPV.dll's folder?"),
    }
    peds::configure(module);
    model::configure(module);
    boxer::configure(module);
    spots::configure(module);
    war::configure(module);
    module.on_unload(|game| {
        war::unload(game);
        gear::unload(game);
        spots::unload(game);
        // Nothing of ours outlives the mod: the game's sound back to the camera, the drone props gone.
        listener::set_player(None);
        if let Some(c)=flight().as_mut().and_then(|f|f.los.take()){
            camera_guard::release();
            let _=game.stop_rendering_cameras(0);
            los::destroy(Some(c));
        }
        if let Some(f) = flight().as_mut() { f.recorded.clear(); }
        if let Some(m) = flight().as_mut().and_then(|f| f.model.take()) {
            m.remove();
        }
        if let Some(m) = parked_model().take() {
            m.remove();
        }
        native_quad::release_types();
        Ok(())
    });
    module.on_start(|game| {
        #[cfg(target_os = "linux")]
        camera_guard::report();
        #[cfg(not(target_os = "linux"))]
        camera_guard::install();
        #[cfg(not(target_os = "linux"))]
        listener::install();
        overlay::load(game);
        match bridge::get() {
            Ok(b) => zrox::log!("larp-fpv: started; fpvhost says \"{}\" (state {})", b.message(), b.state()),
            Err(e) => zrox::log!("larp-fpv: started without fpvhost: {e}"),
        }
        // Larp does not pass every key into the game's own keyboard table (F9 never arrived
        // there), so read the key from Windows, only while the game window has the focus.
        let (mut was_down, mut pressed_at, mut held) = (false, 0u64, false);
        let mut flip_was_down = false;
        // F3 held while no drone flies: save or remove a map spot (spots.rs).
        let (mut spot_pressed_at, mut spot_done) = (0u64, false);
        // Parking leaves the same physical frame moving until it comes to rest.
        // Keep the confirmed preset even if its drawable was disabled or failed.
        let mut probe_kind = Airframe::Stock;
        let mut view_key = los::Key::default();
        let mut ctrl_view = false;
        let (mut last_timer, mut timer_moved, mut was_paused) = (0u32, 0u64, false);
        game.every(1, move |game| {
            // libfpv's settings window (fpvhost) is a window of this process too: while it is
            // open the keys are its, not the game's or ours.
            let settings_open = bridge::get().map(|b| b.overlay_open()).unwrap_or(false);
            let f1_settings = bridge::get().map(|b| b.f1_is_settings_key()).unwrap_or(false);
            let focused = zrox_rt::win32::focused_window().is_some() && !settings_open;
            let watching = flight().as_ref().is_some_and(|f| f.recorded.track.watching());
            let flip_down = !watching && focused && zrox_rt::win32::async_key_down(FLIP_KEY);
            if flip_down && !flip_was_down && flight().is_some() {
                if let Ok(b) = bridge::get() {
                    if b.idle() {
                        b.flip();
                        zrox::log!("larp-fpv: {FLIP_LABEL}: flip upright");
                    }
                }
            }
            if flip_down && !flip_was_down {
                spot_pressed_at = game.now_ms();
                spot_done = false;
            }
            if flip_down && !spot_done && flight().is_none() && game.now_ms().saturating_sub(spot_pressed_at) >= SPOT_HOLD_MS {
                spot_done = true;
                spots::toggle(game, was_paused);
            }
            flip_was_down = flip_down;
            let view_down = zrox_rt::win32::async_key_down(VIEW_KEY);
            let allowed = !watching && focused && !f1_settings && !was_paused && flight().is_some()
                && !zrox_rt::win32::async_key_down(FLY_KEY) && !was_down;
            // Latch Ctrl while F1 is down so release order doesn't matter.
            if allowed && view_down && zrox_rt::win32::async_key_down(0x11) {
                ctrl_view = true;
            }
            if let Some(action) = view_key.poll(view_down, allowed, game.now_ms()) {
                if let Some(f) = flight().as_mut() {
                    let chase = ctrl_view && f.kind.wing();
                    let inspect = ctrl_view && !chase && !f.outside && model::inspection_enabled();
                    let target = if chase { los::View::Chase }
                        else if inspect { los::View::Inspection } else { los::View::Pilot };
                    match action {
                        _ if chase && f.los.is_some_and(|v| v.view == los::View::Chase) => toggle_view(game, f),
                        los::Action::Tap if !inspect && !chase => toggle_view(game, f),
                        _ if !bridge::get().ok().filter(|b| b.idle() && b.state()==bridge::STATE_FLYING)
                            .and_then(|b| b.props()).is_some_and(|p| f.kind.supports_los(&p)) => {
                            overlay::unsupported_los(game);
                        }
                        _ => if let Err(e)=los::enter(game,f,target) {
                            zrox::log!("larp-fpv: could not enter outside view: {e}");
                        },
                    }
                }
            }
            if !allowed || !view_down { ctrl_view = false; }
            // A tap parks the drone or flies on (on release); a hold gives a fresh drone.
            let down = focused && zrox_rt::win32::async_key_down(FLY_KEY);
            let now = game.now_ms();
            if down && !was_down {
                pressed_at = now;
                held = false;
            }
            let result = if down && !held && now.saturating_sub(pressed_at) >= FRESH_HOLD_MS {
                held = true;
                zrox::log!("larp-fpv: {FLY_HELD_LABEL}: a fresh drone");
                let ended = end_flight(game, FLY_HELD_LABEL);
                let result = take_off(game);
                // No fresh drone after all: the one that flew would fly on with no camera (and its
                // sound) until the next F2, so park it where it is.
                if let Some(settle) = ended.filter(|_| result.is_err()) {
                    park_drone(settle);
                }
                result
            } else if !down && was_down && !held && focused {
                if flight().is_some() {
                    park(game, FLY_LABEL);
                    Ok(())
                } else if bridge::get().is_ok_and(|b| b.state() == bridge::STATE_PARKED) {
                    fly_on(game)
                } else {
                    take_off(game)
                }
            } else {
                Ok(())
            };
            if let Err(e) = result {
                zrox::log!("larp-fpv: {FLY_LABEL}: {e}");
            }
            was_down = down;
            #[cfg(not(target_os = "linux"))]
            pad_block::install();
            // The game's pause menu (and loading screens) stop the game timer: then the drone
            // pauses and the controller goes back to the game, until the timer runs again.
            let timer = zrox::commands::game_timer(game);
            let now = game.now_ms();
            if timer != last_timer {
                last_timer = timer;
                timer_moved = now;
            }
            let paused = now.saturating_sub(timer_moved) >= PAUSE_AFTER_MS;
            if paused != was_paused && flight().is_some() {
                zrox::log!("larp-fpv: game {}", if paused { "paused: drone paused, controller back to the game" } else { "resumed: drone flying again" });
            }
            was_paused = paused;
            // A flight still waiting for the world around it stays held: keep_flying lets it go
            // once the ground is ready. Saying "running" here first would let the drone fly (and
            // fall) for the few ms the probes take, every tick.
            let settling = flight().as_ref().is_some_and(|f| f.settle != Settle::Flying);
            if let Ok(b) = bridge::get() {
                b.set_game_running(!paused && !settling);
                // The game's wind, every tick: for the drone, and for libfpv's window before a
                // flight too (F4 > Fly > Wind turns it off or scales it).
                b.set_wind(wind::mean(game, now));
            }
            let altitude = if flight().is_some() {
                keep_flying(game, paused, &mut probe_kind)
            } else {
                keep_parked(game, probe_kind);
                None
            };
            // War mode: the drone explodes on a vehicle or a person.
            let war_on = !probe_kind.wing() && option(bridge::OPT_WAR_MODE) == 1;
            match reacting_drone().filter(|_| war_on && !paused) {
                Some((at, velocity)) => {
                    let (armed, rotation) = bridge::get().map_or((false, [f32::NAN; 4]), |b| (b.armed(), b.rotation()));
                    let own = flight().as_ref().and_then(|f| f.model.as_ref()).map_or(0, |m| m.address());
                    let player = game.player().ok();
                    let ignore = player.as_ref().map(|p| p.entity());
                    if let Some((blast, incoming)) = war::hit(game, at, velocity, rotation, armed, ignore.as_ref(), own) {
                        detonate(game, blast, incoming);
                    }
                }
                None => war::reset(),
            }
            war::tick(game);
            let cinematic = war::cinematic();
            if cinematic && !paused {
                for c in FLY_BLOCKED {
                    controls::disable_with_related(game, c);
                }
            }
            // People react only to a drone in the air: not parked, not paused, not waiting for
            // the world to load around it.
            let reactions = menu_value(bridge::OPT_NPC_REACTIONS).map(|v| v == 1);
            peds::update(game, if paused { None } else { reacting_drone() }, reactions);
            // Goggles on while a flight is on (take_off/fly_on), off once end_flight (or park) ends it.
            let pilot = flight().as_ref();
            let tracking = pilot.and_then(|f| f.los).is_some_and(|v| v.view == los::View::Pilot);
            gear::tick(game, pilot.is_some_and(|f| f.gear), paused, tracking);
            // None of the game's own UI over the FPV view; all of it back for its pause menu.
            let block_player = (pilot.is_some() || cinematic) && !paused;
            #[cfg(target_os = "linux")]
            let orbit = !cinematic && pilot.is_some_and(Flight::mouse_orbit);
            game_hud::update(game, block_player);
            #[cfg(target_os = "linux")]
            pad_block::set(block_player, settings_open, orbit);
            #[cfg(not(target_os = "linux"))]
            pad_block::set(block_player, settings_open);
            if settings_open {
                for c in FLY_BLOCKED.into_iter().chain(menu::BLOCKED) {
                    controls::disable_with_related(game, c);
                }
            }
            show_overlay(game, focused, altitude, probe_kind);
            spots::tick(game);
            Ok(Flow::Continue)
        });
        Ok(())
    });
}

/// Whether fpvhost can take a new drone or a parked one now.
fn ready(game: &Game<'_>) -> Result<&'static bridge::Bridge> {
    let b = bridge::get()?;
    match b.state() {
        // A drone still flying here has no camera any more (F2 held): the fresh one replaces it.
        bridge::STATE_READY | bridge::STATE_PARKED | bridge::STATE_FLYING => {}
        bridge::STATE_STARTING => return Err(Error::Refused("libfpv is still starting; try again in a moment")),
        _ => {
            zrox::log!("larp-fpv: fpvhost failed: {}", b.message());
            return Err(Error::Refused("libfpv failed to start (see fpvhost.log)"));
        }
    }
    if flight().is_some() {
        return Err(Error::Refused("a drone is already flying"));
    }
    if !b.idle() {
        return Err(Error::Refused("fpvhost is still busy with the last request"));
    }
    if game.cameras_rendering() {
        return Err(Error::Refused("another scripted camera is showing"));
    }
    Ok(b)
}

/// The script camera fpvhost draws the drone's view into, showing from now on, and its object.
fn start_camera(game: &Game<'_>, at: Vec3, yaw: f32) -> Result<(Camera, usize)> {
    let camera = game.create_camera(at, Rotation { yaw, ..Rotation::default() }, 90.0)?;
    if let Err(e) = game.render_cameras(&camera, 0) {
        camera.destroy();
        return Err(e);
    }
    // The game's near clip (about 0.15 m) lets a camera pressed against a wall or roof see
    // through it; a real FPV camera sits a few centimetres behind its lens.
    let (near, far) = game.rendered_clip();
    if let Err(e) = camera.set_clip(0.02, far.max(500.0)) {
        zrox::log!("larp-fpv: could not set the near clip: {e}");
    }
    zrox::log!("larp-fpv: game clip was {near:.3} .. {far:.0}; now 0.02");
    let object = camera_object(camera);
    if object == 0 {
        let _ = game.stop_rendering_cameras(0);
        camera.destroy();
        return Err(Error::Refused("could not find the script camera's object"));
    }
    camera_guard::begin(game.now_ms() + HOLD_MS);
    Ok((camera, object))
}

fn new_flight(game: &Game<'_>, camera: Camera, start: Vec3, home: Vec3, model: Option<model::Model>) -> Flight {
    let now = game.now_ms();
    Flight {
        camera,
        started: now,
        next_report: now + 3000,
        next_model_check: now + 500,
        model_attempts: 0,
        recoveries: 0,
        probes: 0,
        next_focus: now,
        start,
        home,
        settle: Settle::start(now),
        seen: None,
        last_fpv: None,
        launch_floor: None,
        gear: option(bridge::OPT_PILOT_GEAR) == 1,
        kind: Airframe::Stock,
        render_kind: model.as_ref().map_or(Airframe::Stock, |m| m.kind),
        retry_native_at: 0,
        candidate: Airframe::Stock,
        recorded: Default::default(),
        model,
        outside: false,
        los: None,
        next_selection: 0,
    }
}

/// Flies the parked drone on from where it waits.
fn fly_on(game: &Game<'_>) -> Result<()> {
    let b = ready(game)?;
    let drone = b.position();
    if !drone.is_finite() {
        return Err(Error::Refused("the parked drone has no position"));
    }
    let player = game.player().ok();
    let feet = player.as_ref().and_then(|p| p.position().ok());
    // A drone parked far away: let the world there stream in first.
    if feet.is_some_and(|p| p.distance(drone) > 60.0) {
        let _ = game.set_streaming_focus(Some(drone), 2500);
    }
    let yaw = game.gameplay_camera().rotation.yaw;
    let (camera, object) = start_camera(game, drone, yaw)?;
    // Reuse a parked model. For a new one, wait for the flight's geometry
    // instead of allocating a temporary stock prop and immediately deleting it.
    let model = parked_model().take();
    if model.is_none() && b.drone_model() != 0 { native_quad::request_types(); }
    let own = model.as_ref().map_or(0, |m| m.address());
    let ignore = player.as_ref().map(|p| p.entity());
    let (planes, water) = world::surroundings(game, drone, Vec3::ZERO, ignore.as_ref(), own, None);
    b.publish_world(&planes, water, None);
    if planes.is_empty() {
        // Held until surfaces show up around it (see keep_flying).
        b.set_game_running(false);
    }
    b.resume();
    b.attach_camera(object);
    zrox::log!(
        "larp-fpv: flying on from ({:.2}, {:.2}, {:.2}), {} surfaces there, camera {} object {object:#x}",
        drone.x, drone.y, drone.z, planes.len(), camera.id()
    );
    let start_home = home().unwrap_or(drone);
    *flight() = Some(new_flight(game, camera, drone, start_home, model));
    Ok(())
}

/// A fresh drone on the ground in front of the player.
fn take_off(game: &Game<'_>) -> Result<()> {
    let b = ready(game)?;
    let player = game.player()?;
    // The world may still be streaming around the last drone, far away: bring it back here.
    let _ = game.set_streaming_focus(None, 0);
    let at = player.position()?;
    let view = game.gameplay_camera();
    let yaw = view.rotation.yaw;
    let forward = look_direction(Rotation { yaw, ..Rotation::default() });
    let target = at + forward * 2.0;
    let hit = game.raycast(target + Vec3::UP * 2.0, target - Vec3::UP * 10.0, Hits::MAP, Some(&player.entity()))?
        .filter(|h| h.position.is_finite() && h.normal.is_finite() && h.normal.z.abs() > 0.5)
        .ok_or(Error::Refused("no solid take-off surface ahead"))?;
    let ground = hit.position.z;
    let n = if hit.normal.z < 0.0 { hit.normal * -1.0 } else { hit.normal };
    let mut launch_floor = Some(takeoff::map_floor([target.x, target.y, ground], [n.x, n.y, n.z]));
    let spawn = Vec3::new(target.x, target.y, ground + takeoff::SPAWN_LIFT);

    let (camera, object) = start_camera(game, spawn + Vec3::UP * 0.05, yaw)?;
    let centre = spawn + Vec3::UP * 0.1;
    let (mut planes, water) = world::surroundings(game, centre, Vec3::ZERO, Some(&player.entity()), 0, None);
    takeoff::support(&mut launch_floor, [centre.x, centre.y, centre.z], &mut planes);
    b.publish_world(&planes, water, None);
    zrox::log!("larp-fpv: {} surfaces around the take-off point, water {:?}", planes.len(), water);
    b.set_game_running(false);
    b.spawn(spawn, yaw, ground);
    b.attach_camera(object);
    // Keep reusable render objects across the camera and physics handoff.
    let rows = zrox_rt::math::basis(yaw);
    let enabled = b.drone_model() != 0;
    let model = parked_model().take().and_then(|mut m| {
        if enabled && m.relaunch(game, centre, rows) { return Some(m); }
        m.remove();
        None
    });
    if enabled && model.is_none() { native_quad::request_types(); }
    zrox::log!(
        "larp-fpv: take-off at ({:.2}, {:.2}, {:.2}) heading {:.3}, camera {} object {object:#x}",
        spawn.x, spawn.y, spawn.z, yaw, camera.id()
    );
    *home() = Some(spawn);
    let mut fresh = new_flight(game, camera, centre, spawn, model);
    fresh.launch_floor = launch_floor;
    *flight() = Some(fresh);
    Ok(())
}

/// The game's object behind a script camera handle, which fpvhost writes the view into.
fn camera_object(camera: Camera) -> usize {
    let lookup: extern "win64" fn(i32) -> usize =
        // SAFETY: the loader only links this mod into game build 1.0.2.1, where this is the
        // handle lookup the SET_CAM_* commands use; called under the script lock as they do.
        unsafe { core::mem::transmute(zrox::hooks::game_base() + CAM_FROM_HANDLE_RVA as usize) };
    zrox_rt::engine::script_locked(|| lookup(camera.id()))
}

/// The world streams around the drone, not the character, once the drone is this far from him
/// sideways (checked every FOCUS_EVERY_MS). The game keeps vehicles solid only within about 30 m of
/// its focus: with the handover at 60 m, the drone flew through cars and buses between about 30
/// and 68 m from the character and landed on them closer in or farther out.
const FOCUS_FROM_M: f32 = 15.0;
/// Often enough that a fast drone (36 m/s at 130 km/h) does not outrun its own solid zone.
const FOCUS_EVERY_MS: u64 = 300;

fn follow_view(
    game: &Game<'_>, f: &mut Flight, drone: Vec3, rotation: [f32; 4],
    now: u64, surfaces: &[bridge::Plane],
) -> Option<Vec3> {
    let cam = f.los.as_mut()?;
    match los::follow(game, cam, drone, rotation, f.kind, now, surfaces) {
        Ok(dir) => dir,
        Err(e) => {
            zrox::log!("larp-fpv: LOS unavailable ({e}), returning to FPV");
            if cam.view == los::View::Chase {
                // The wing was already placed for this frame. Hide it before switching back.
                if let Some(m) = f.model.as_mut() { m.suspend(game); }
            }
            toggle_view(game, f);
            None
        }
    }
}

/// Keeps the flight going; returns the drone's height above the take-off point.
fn keep_flying(game: &Game<'_>, paused: bool, probe_kind: &mut Airframe) -> Option<f32> {
    let now = game.now_ms();
    let f = flight().as_mut()?;
    if !f.camera.exists() {
        park(game, "the game removed the camera");
        return None;
    }
    // The game clears a disable at its next input update, so this is renewed every call.
    if !paused {
        #[cfg(target_os = "linux")]
        let orbit = f.mouse_orbit();
        for c in FLY_BLOCKED {
            #[cfg(target_os = "linux")]
            if orbit && pad_block::look_axis(c) {
                continue;
            }
            controls::disable_with_related(game, c);
        }
    }
    if !f.outside {
        camera_guard::renew(now + HOLD_MS);
        if !game.cameras_rendering() || !f.camera.is_rendering() {
            if game.render_cameras(&f.camera, 0).is_ok() {
                f.recoveries += 1;
                if f.recoveries <= 5 {
                    zrox::log!("larp-fpv: took the screen back ({})", f.recoveries);
                }
            }
        }
    }
    let b = bridge::get().ok()?;
    // fpvhost handled the take-off but has no drone (it could not create one): give the player
    // the character back, with fpvhost's reason, rather than a camera nothing moves.
    if b.idle() && b.state() == bridge::STATE_READY {
        let why = b.message();
        let _ = end_flight(game, "fpvhost has no drone");
        zrox::log!("larp-fpv: no drone: {why}");
        let _ = game.notify(&alloc::format!("LarpFPV: {why} (see fpvhost.log)"));
        return None;
    }
    // Take a single snapshot for entity placement, overlay and reaction gating.
    // All live bridge fields remain live, including during a seek or view change.
    let was_watching = f.recorded.track.watching();
    if let Some(track) = b.track() { f.recorded.track = track; }
    let track = f.recorded.track;
    if track.watching() && f.outside { toggle_view(game, f); }
    if was_watching != track.watching() {
        f.seen = None;
        f.last_fpv = None;
        f.next_focus = now;
        listener::set_player(None);
        if was_watching {
            let _ = game.set_streaming_focus(None, 0);
            b.set_game_running(false);
            if f.settle == Settle::Flying { f.settle = Settle::start(now); }
        }
    }
    f.recorded.update(game, b.drone_model() != 0 && b.idle(), paused);
    if track.watching() {
        if track.mode == bridge::Track::GOGGLES {
            if let Some(p) = track.props().filter(|p| p.sleigh()) {
                let [x, y, z] = track.at;
                model::sleigh_camera(f.camera, Vec3::new(x, y, z), track.rotation, &p);
            }
        }
        if let Some(m) = &mut f.model { m.suspend(game); }
        // Only the viewing camera streams this part of the map. No world
        // publication, ground recovery, contact calibration or live steering.
        if now >= f.next_focus {
            if let Some(p) = track.focus() {
                let _ = game.set_streaming_focus(Some(p), 2500);
            }
            f.next_focus = now + FOCUS_EVERY_MS;
        }
        return (track.mode == bridge::Track::GOGGLES).then_some(track.altitude);
    }
    // Until fpvhost has handled the spawn, its position is still the last flight's (or zero).
    let idle = b.idle();
    let drone = if idle { b.position() } else { f.start };
    if !drone.is_finite() {
        return None;
    }
    // F4 returns to libfpv's original launch point. Hold before any model work or probes.
    let at = [drone.x, drone.y, drone.z];
    let geometry = b.props();
    // The sleigh rests 90 cm above its runners. Check the reset and retained
    // floor at runner height without widening tolerances for other aircraft.
    let mut contact = at;
    if geometry.as_ref().is_some_and(bridge::Props::sleigh) {
        contact[2] -= Airframe::Sleigh.drop_m();
    }
    let mut jumped = false;
    if idle {
        if let Some((was, when)) = f.seen.replace((drone, now)) {
            let distance = was.distance(drone);
            jumped = takeoff::returned_home(distance, now.saturating_sub(when), contact, [f.home.x, f.home.y, f.home.z]);
            if jumped {
                b.set_game_running(false);
                f.settle = Settle::respawn(now);
                f.launch_floor = None;
                f.next_focus = now;
                zrox::log!("larp-fpv: respawn after a jump of {distance:.0} m; waiting for launch floor");
            }
        }
    }
    // Defer selection until the host publishes this flight's geometry.
    if b.idle() && b.state()==bridge::STATE_FLYING && !paused {
        if let Some(p)=geometry {
            let candidate = Airframe::candidate(&p);
            if candidate != f.candidate || now >= f.next_selection {
                f.candidate = candidate;
                f.next_selection = now + 500;
                let matches_preset = candidate.preset_key()
                    .is_none_or(|key| preset::selected().as_deref() == Some(key));
                let confirmed = if matches_preset { candidate } else { Airframe::Stock };
                if confirmed != f.kind {
                    f.retry_native_at = 0;
                    f.model_attempts = 0;
                }
                f.kind = confirmed;
                *probe_kind = confirmed;
                // A refusal to create a prop must never revoke LOS eligibility.
                // Retry the native model independently of preset revalidation.
                // Reserve the wing even while its pack streams. A stock drone
                // would be the wrong silhouette for a single-pusher aircraft.
                let render = if confirmed.wing() || (b.drone_model() != 0
                    && confirmed != Airframe::Stock
                    && now >= f.retry_native_at
                    && (confirmed == f.render_kind || native_quad::spin_ready(confirmed, false)))
                { confirmed } else { Airframe::Stock };
                if render != f.render_kind {
                    f.render_kind = render;
                    f.model_attempts = 0;
                    f.next_model_check = now;
                }
            }
            if f.los.is_some_and(|v| v.view == los::View::Chase) && !p.wing() {
                toggle_view(game, f);
            } else if f.los.is_some() && !f.kind.supports_los(&p) {
                zrox::log!("larp-fpv: leaving LOS after preset/geometry change, kind={:?}", f.kind);
                toggle_view(game,f);
                overlay::unsupported_los(game);
            }
            // Keep a usable stock fallback until its replacement exists.
            // A different private frame, however, belongs to the old preset.
            if f.model.as_ref().is_some_and(|m| b.drone_model() == 0
                || ((m.kind != Airframe::Stock || f.kind.wing())
                    && m.kind != f.render_kind)) {
                if let Some(old) = f.model.take() { old.remove(); }
                f.next_model_check = now;
                f.model_attempts = 0;
            }
        }
    }
    let rotation = b.rotation();
    if !f.outside && idle {
        if let Some(p) = geometry.as_ref().filter(|p| p.sleigh()) {
            model::sleigh_camera(f.camera, drone, rotation, p);
        }
    }
    let chase = f.los.is_some_and(|cam| cam.view == los::View::Chase);
    let tracking_direction = if !paused && !chase {
        follow_view(game, f, drone, rotation, now, &[])
    } else { None };
    // Only the render prop may move behind the lens. All probes still use the actual position.
    let fpv_view = !f.outside && game.cameras_rendering() && f.camera.is_rendering();
    // The prop's archetype may be missing at takeoff. Probe only on the game
    // thread, without creating a second entity while a drawable streams in.
    if f.model.as_ref().is_none_or(|m| m.kind != f.render_kind)
        && geometry.is_some() && !paused && b.drone_model() != 0 && b.idle()
        && b.state() == bridge::STATE_FLYING && now >= f.next_model_check
        && rotation.iter().all(|v| v.is_finite())
    {
        f.model_attempts += 1;
        if f.model_attempts<=3 || f.model_attempts%10==0 {native_quad::report_types();}
        f.next_model_check = now + if f.model_attempts <= 6 || f.outside { 500 } else { 1500 };
        if let Some(next) = model::Model::spawn(drone, model::rows(rotation), f.render_kind) {
            if let Some(old) = f.model.replace(next) { old.remove(); }
            zrox::log!("larp-fpv: drone model recovered after {} checks", f.model_attempts);
            f.model_attempts = 0;
        } else if f.model.is_none() && f.render_kind != Airframe::Stock && !f.render_kind.wing()
            && f.model_attempts % 10 == 3 {
            // Prefer the correct quad on every retry. Only back off if the
            // fallback actually exists, never when both creations failed.
            if let Some(stock) = model::Model::spawn(drone, model::rows(rotation), Airframe::Stock) {
                f.model = Some(stock);
                f.render_kind = Airframe::Stock;
                f.retry_native_at = now + 10000;
                f.model_attempts = 0;
            }
        }
    }
    if let Some(m) = f.model.as_mut() {
        // The host can finish spawning mid-tick, after we read the placeholder
        // position. Move a retained sleigh only with a confirmed flight sample.
        let ready = m.kind != Airframe::Sleigh || (idle && f.kind == Airframe::Sleigh
            && geometry.as_ref().is_some_and(bridge::Props::sleigh));
        if ready && b.idle() && rotation.iter().all(|v| v.is_finite())
            && !m.place_flight(game, drone, model::rows(rotation), fpv_view.then_some(f.camera),
                b, f.outside, paused, geometry)
        {
            f.model = None;
            f.next_model_check = now;
            zrox::log!("larp-fpv: drone model: the game removed it; flying on without it");
        }
    }
    let own = f.model.as_ref().map_or(0, |m| m.address());
    let player = game.player().ok();
    let ignore = player.as_ref().map(|p| p.entity());
    if idle && matches!(f.settle, Settle::Respawn { .. }) {
        // Only the map at the launch elevation can release F4. Cast from above so a
        // centre that dipped slightly into the ground still gets a front-face hit.
        let origin = Vec3::new(drone.x, drone.y, f.home.z);
        let reach = Vec3::UP * 0.20;
        f.launch_floor = game.raycast(origin + reach, origin - reach, Hits::MAP, ignore.as_ref())
            .ok().flatten().filter(|hit| hit.entity.is_none())
            .map(|hit| {
                let (p, n) = (hit.position, hit.normal);
                takeoff::map_floor([p.x, p.y, p.z], [n.x, n.y, n.z])
            })
            .filter(|floor| takeoff::confirms_floor(at, f.home.z - takeoff::SPAWN_LIFT, floor));
    }
    let sweep = world::sweep(geometry.as_ref(), *probe_kind, rotation);
    let (mut planes, water) = world::surroundings(game, drone, b.velocity(), ignore.as_ref(), own, sweep);
    // Chase needs the current surfaces, after we have moved the visible
    // assembly. A separate ray before placement could see last frame's wing.
    if chase && !paused {
        follow_view(game, f, drone, rotation, now, &planes);
    }
    if takeoff::support(&mut f.launch_floor, contact, &mut planes) && f.probes == 0 {
        zrox::log!("larp-fpv: retaining measured take-off surface during streaming");
    }
    // The camera visible to the script is from the preceding draw. Traffic advances
    // from that draw to the next by the frame duration available on THIS tick.
    // A fresh flight, pause, view switch or large gap gets a clean first frame.
    let step = if fpv_view && f.los.is_none() && !paused && !jumped && idle
        && f.settle == Settle::Flying && b.state() == bridge::STATE_FLYING
        && b.armed() && !b.overlay_open()
    {
        let seconds = zrox::commands::frame_time(game);
        f.last_fpv.replace((now, b.velocity())).and_then(|(then, v)| {
            let gap = now.saturating_sub(then) as f32 * 0.001;
            if !(0.005..0.080).contains(&seconds) || gap < seconds * 0.4 || gap > seconds * 1.7 {
                return None;
            }
            let last = game.rendered_camera();
            let p = last.position;
            let axis = look_direction(last.rotation);
            Some(bridge::CameraStep {
                last_lens: [p.x, p.y, p.z],
                velocity: [v.x, v.y, v.z],
                forward: [axis.x, axis.y, axis.z],
                fov: last.fov,
                seconds,
            })
        })
    } else {
        f.last_fpv = None;
        None
    };
    b.publish_world(&planes, water, step);
    if let Some(m) = f.model.as_mut() {
        m.calibrate(drone, model::rows(rotation)[2], b.idle() && !b.armed() && b.velocity().length() < 0.04, &planes);
    }
    f.probes += 1;
    // Publish the measured floor before allowing the next physics step.
    if f.settle != Settle::Flying && f.settle.ready(now, idle, &planes, f.launch_floor.as_ref()) {
        if matches!(f.settle, Settle::Respawn { .. }) {
            zrox::log!("larp-fpv: respawn floor confirmed at launch elevation");
        }
        zrox::log!("larp-fpv: {} surfaces around the drone; flying", planes.len());
        f.settle = Settle::Flying;
        b.set_game_running(!paused);
    }
    // The drone is heard from the character's feet when the player chose so.
    b.set_pilot(player.as_ref().and_then(|p| p.position().ok()));
    // When libfpv hears the drone from the pilot ("Hear the drone from": the pilot, nowhere, or
    // Auto on the outside view), the game's own sound is heard from the character's head too,
    // facing the character's way. A failed read keeps the last head for this tick.
    if b.flags() & bridge::FLAG_HEARD_FROM_PILOT == 0 {
        listener::set_player(None);
    } else if let Some(head) = player.as_ref().and_then(|p| {
        let facing = look_direction(Rotation { yaw: p.heading().ok()?, ..Rotation::default() });
        Some((p.position().ok()? + Vec3::UP * 0.7, tracking_direction.unwrap_or(facing)))
    }) {
        listener::set_player(Some(head));
    }
    // Let the world (and its collision) stream around the drone once it is away from the player.
    if now >= f.next_focus {
        f.next_focus = now + FOCUS_EVERY_MS;
        // Sideways only: a drone that dived far below the map must not pull the world away
        // from the player.
        let far = player.as_ref().and_then(|p| p.position().ok()).is_some_and(|p| {
            let (dx, dy) = (p.x - drone.x, p.y - drone.y);
            dx * dx + dy * dy > FOCUS_FROM_M * FOCUS_FROM_M && drone.z > p.z - 30.0
        });
        if far {
            let _ = game.set_streaming_focus(Some(drone), 2500);
        } else if jumped {
            // Back beside the player: the focus held for the place the drone left goes at once.
            let _ = game.set_streaming_focus(None, 0);
        }
    }
    if now >= f.next_report {
        let secs = (now + 5000 - f.next_report) as f32 / 1000.0;
        f.next_report = now + 5000;
        zrox::log!("larp-fpv: drone flags {:#x}", b.flags());
        #[cfg(target_os = "linux")]
        zrox::log!("larp-fpv: camera: held back {}, re-taken {}, mouse orbit {}",
            camera_guard::blocked(), f.recoveries, f.mouse_orbit());
        zrox::log!(
            "larp-fpv: {}s: drone at ({:.1}, {:.1}, {:.1}) {:.0} km/h armed {} camera writes {}; {} surfaces, water {:?}, {:.0} probe rounds/s; character {:.0} m away",
            (now - f.started) / 1000, drone.x, drone.y, drone.z, b.speed_kmh(), b.armed(), b.writes(),
            planes.len(), water, f.probes as f32 / secs.max(1.0),
            player.as_ref().and_then(|p| p.position().ok()).map_or(-1.0, |p| p.distance(drone))
        );
        if let Some(cam) = f.los.as_mut().filter(|c| c.view == los::View::Chase) {
            zrox::log!("larp-fpv: chase minimum camera distance {:.3} m", cam.chase.take_min_range());
        }
        f.probes = 0;
    }
    if f.outside {
        return None; // no OSD over the game's own view
    }
    // Betaflight's altitude is the height above where it armed: here, above the take-off point.
    Some(drone.z - f.home.z)
}

/// A parked drone falls and comes to rest: the surfaces around it stay current while it moves.
fn keep_parked(game: &Game<'_>, probe_kind: Airframe) {
    let Ok(b) = bridge::get() else { return };
    let (drone, velocity) = (b.position(), b.velocity());
    if b.state() != bridge::STATE_PARKED || !b.idle() || !drone.is_finite() {
        return;
    }
    // The prop left at the parked drone follows it while it falls and comes to rest.
    let rotation = b.rotation();
    let gone = parked_model()
        .as_mut()
        .is_some_and(|m| rotation.iter().all(|v| v.is_finite()) && !m.place(game, drone, model::rows(rotation), false));
    if gone {
        *parked_model() = None;
        zrox::log!("larp-fpv: drone model: the game removed the parked drone's prop");
    }
    if velocity.length() < 0.1 {
        return;
    }
    let own = parked_model().as_ref().map_or(0, |m| m.address());
    let player = game.player().ok();
    let ignore = player.as_ref().map(|p| p.entity());
    let geometry = b.props();
    let sweep = world::sweep(geometry.as_ref(), probe_kind, rotation);
    let (planes, water) = world::surroundings(game, drone, velocity, ignore.as_ref(), own, sweep);
    // None found: the world there may not be loaded (parked far away); keep the last set.
    if !planes.is_empty() {
        b.publish_world(&planes, water, None);
    }
}

/// F1: hands the screen to the game's own camera, or takes it back for the FPV camera. Only the
/// view changes: the drone flies on and the controls stay kept from the character.
fn toggle_view(game: &Game<'_>, f: &mut Flight) {
    let previous_los=f.los.take();
    f.outside = !f.outside;
    if let Ok(b) = bridge::get() {
        b.set_view(f.outside);
    }
    if f.outside {
        camera_guard::release();
        if f.model.is_none() {
            f.next_model_check = game.now_ms();
        }
        let _ = game.stop_rendering_cameras(0);
    } else {
        camera_guard::renew(game.now_ms() + HOLD_MS);
        // A failure here is retried by keep_flying's take-back.
        let _ = game.render_cameras(&f.camera, 0);
    }
    los::destroy(previous_los);
    zrox::log!("larp-fpv: view: {}, drone model: {}", if f.outside { "outside (the game's camera)" } else { "FPV" },
        f.model.as_ref().map_or("absent", |m| m.status()));
}

/// The flying drone's position and velocity, while people should react to it.
fn reacting_drone() -> Option<(Vec3, Vec3)> {
    let f = flight().as_ref()?;
    let b = bridge::get().ok()?;
    (!f.recorded.track.watching() && f.settle == Settle::Flying && b.idle() && b.state() == bridge::STATE_FLYING).then(|| (b.position(), b.velocity()))
}

/// Puts the menu, the OSD and the props on screen as the options and the flight want them.
fn show_overlay(game: &Game<'_>, focused: bool, altitude: Option<f32>, confirmed: Airframe) {
    // SAFETY: home thread only, like FLIGHT.
    let menu = unsafe { &mut *MENU.0.get() };
    let b = bridge::get().ok();
    let view = menu.tick(game, b, focused);
    let values = menu.values();
    let value = |i: usize| values.get(i).copied().unwrap_or(0);
    let mut cells = [0u8; bridge::OSD_CELLS];
    let mut frame = overlay::Frame { simple: None, grid: None, digital: value(bridge::OPT_VIDEO) == 1, wide: value(bridge::OPT_ASPECT) == 1, props: None, video: None, signal: None, menu: view };
    let mut signal = alloc::vec::Vec::new();
    if flight().as_ref().is_some_and(|f| f.settle.show_help(game.now_ms())) {
        // The game's own hints are hidden in flight. Show recovery even with OSD off.
        cells.fill(b' ');
        let fresh_hint = if cfg!(target_os = "linux") { "HOLD CTRL+2 FOR A FRESH DRONE" } else { "HOLD F2 FOR A FRESH DRONE" };
        for (row, text) in [(7, "WAITING FOR GROUND"), (9, fresh_hint)] {
            let start = row * bridge::OSD_COLS + (bridge::OSD_COLS - text.len()) / 2;
            cells[start..start + text.len()].copy_from_slice(text.as_bytes());
        }
        // Normal grid updates always use even sequence numbers.
        frame.grid = Some((-1, &cells, 16));
    } else if flight().as_ref().is_some_and(|f| f.los.is_some() && f.model.is_none()
        && f.model_attempts >= 3) && b.is_some_and(|b| b.drone_model() != 0) {
        // Tracking is latched while the game is declining new props. Give the
        // pilot a reason for the empty view and a way back to the flight.
        cells.fill(b' ');
        let view_hint = if cfg!(target_os = "linux") { "TAP CTRL+1 FOR FPV" } else { "TAP F1 FOR FPV" };
        for (row, text) in [(12, "WAITING FOR DRONE MODEL"), (13, view_hint)] {
            let start = row * bridge::OSD_COLS + (bridge::OSD_COLS - text.len()) / 2;
            cells[start..start + text.len()].copy_from_slice(text.as_bytes());
        }
        frame.grid = Some((-3, &cells, 16));
    } else if let (Some(b), Some(alt)) = (b, altitude) {
        let replay = flight().as_ref().map(|f| f.recorded.track).filter(|t| t.watching());
        let osd_off = replay.map_or_else(|| b.flags(), |r| r.flags) & bridge::FLAG_OSD_DISABLED != 0;
        match value(bridge::OPT_OSD) {
            0 if !osd_off => {
                if let Some((seq, rows)) = b.osd(&mut cells) {
                    frame.grid = Some((seq, &cells[..], rows));
                }
            }
            1 if !osd_off => {
                let (volts, speed) = replay.map_or_else(|| (b.cell_voltage(), b.speed_kmh()), |r| (r.volts, r.speed));
                frame.simple = Some(overlay::simple_text(volts, speed, alt));
            }
            _ => {}
        }
        frame.video = Some(b.video_noise());
        if let Some((seq, n, pic, roll)) = b.signal(&mut signal) {
            frame.signal = Some(overlay::Signal { seq, lines: &signal[..], count: n, picture: pic, roll });
        }
        if value(bridge::OPT_PROPS) == 0 {
            frame.props = if let Some(track) = replay {
                track.props().filter(|p| !p.wing()).map(|p| (p, track.kind()))
            } else {
                b.props().filter(|p| !p.wing()).map(|p| (p, confirmed))
            };
        }
    }
    overlay::update(game, frame);
}

/// War mode: the drone hit a vehicle or a person. The explosion goes off, the cinematic camera
/// takes the screen from the FPV camera, and the drone is gone (F2 takes off a new one).
fn detonate(game: &Game<'_>, blast: Vec3, incoming: Vec3) {
    let Some(f) = flight().take() else { return };
    war::detonate(game, blast, incoming);
    if let Some(m) = f.model {
        m.remove();
    }
    if let Some(m) = parked_model().take() {
        m.remove();
    }
    *home() = None;
    let mut released = true;
    if let Ok(b) = bridge::get() {
        released = b.detach_camera();
        b.set_pilot(None);
        b.set_view(false);
        b.despawn();
    }
    listener::set_player(None);
    if !war::cinematic() {
        camera_guard::release();
        let _ = game.stop_rendering_cameras(0);
    }
    los::destroy(f.los);
    if !released {
        zrox::log!("larp-fpv: fpvhost was still writing the camera; leaving it alive rather than destroying it under a write");
    } else if f.camera.exists() {
        f.camera.destroy();
    }
    zrox::log!("larp-fpv: war mode: the drone exploded after {}s of flight", (game.now_ms() - f.started) / 1000);
}

/// Parks the drone (fpvhost disarms it, and it comes to rest) and gives the normal camera back.
fn park(game: &Game<'_>, reason: &str) {
    if let Some(settle) = end_flight(game, reason) {
        park_drone(settle);
    }
}

fn park_drone(settle: Settle) {
    let Ok(b) = bridge::get() else { return };
    if matches!(settle, Settle::Respawn { .. }) {
        // Parking resumes gravity. Cancel an unsupported respawn instead of
        // leaving a falling drone for the next F2 to resume below the map.
        if let Some(m) = parked_model().take() {
            m.remove();
        }
        b.despawn();
        zrox::log!("larp-fpv: cancelled respawn while waiting for ground");
    } else {
        b.park();
    }
}

/// Return the camera to the player and tell the caller how the flight ended.
fn end_flight(game: &Game<'_>, reason: &str) -> Option<Settle> {
    let f = flight().take()?;
    if f.recorded.track.watching() { let _ = game.set_streaming_focus(None, 0); }
    // The prop stays where the drone rests, shown now that the FPV camera is gone.
    if let Some(mut m) = f.model {
        m.park(game);
        *parked_model() = Some(m);
    }
    let mut released = true;
    if let Ok(b) = bridge::get() {
        released = b.detach_camera();
        b.set_pilot(None);
        b.set_view(false);
    }
    listener::set_player(None);
    let blocked = camera_guard::release();
    let _ = game.stop_rendering_cameras(0);
    los::destroy(f.los);
    if !released {
        zrox::log!("larp-fpv: fpvhost was still writing the camera; leaving it alive rather than destroying it under a write");
    } else if f.camera.exists() {
        f.camera.destroy();
    }
    zrox::log!(
        "larp-fpv: camera back to the player ({reason}) after {}s; game stop calls held back {blocked}, screen re-taken {}",
        (game.now_ms() - f.started) / 1000,
        f.recoveries
    );
    Some(f.settle)
}
