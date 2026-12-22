//! One native radio per on-foot pilot. The game supplies animation and joint
//! positions. Only our two mod-owned props have their transforms written.
//! Wrist adjustments use a short-lived game animation target.
mod grip;
mod visor;
pub use visor::Headset;
mod fit;
mod pose;
use crate::{gear, model, native_quad, spin_files};
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use zrox::{Asset, DeathState, Game, Player, ScriptHandle, Vec3};
use zrox_rt::{
    engine::{self, Pool},
    layout::game as g,
    math::forward,
};

static CHOICE: AtomicU64 = AtomicU64::new(1);
static HELD: AtomicUsize = AtomicUsize::new(0);
static WORN: AtomicUsize = AtomicUsize::new(0);
static WRIST_FIT: AtomicU64 = AtomicU64::new(1);
static CUSTOM_VISOR: AtomicU64 = AtomicU64::new(1);
const VISOR: u64 = spin_files::FILES[spin_files::VISOR_INDEX].1;
fn owner(key: u64) -> &'static AtomicUsize {
    if key == VISOR {
        &WORN
    } else {
        &HELD
    }
}
pub(crate) fn is_pilot_gear(a: usize) -> bool {
    a != 0 && (HELD.load(Ordering::Relaxed) == a || WORN.load(Ordering::Relaxed) == a)
}
pub(crate) fn native_visor(me: &Player<'_>) -> bool {
    CUSTOM_VISOR.load(Ordering::Relaxed) == 1
        && me
            .model()
            .is_ok_and(|m| matches!(m.hash(), pose::JASON | pose::LUCIA))
}
const RADIO: u64 = spin_files::FILES[spin_files::BOXER_INDEX].1;
pub fn configure(module: &mut zrox::Mod) {
    WRIST_FIT.store(
        module.setting_u64("boxer_wrist_fit").unwrap_or(1),
        Ordering::Relaxed,
    );
    CUSTOM_VISOR.store(
        module.setting_u64("boxer_visor").unwrap_or(1),
        Ordering::Relaxed,
    );
    CHOICE.store(
        module.setting_u64("boxer_pose").unwrap_or(1),
        Ordering::Relaxed,
    );
}
struct Prop {
    key: u64,
    obj: usize,
    slot: u32,
    drawn: bool,
    visible: Option<bool>,
}
impl Prop {
    fn live(&self) -> bool {
        // SAFETY: a reused pool slot does not make its new object ours.
        Pool::Objects.slot_of(self.obj) == Some(self.slot)
            && unsafe { engine::model_of(self.obj) } == self.key
    }
    fn spawn(game: &Game<'_>, at: Vec3, key: u64) -> Result<Self, &'static str> {
        let obj = engine::create_object(key, at, 0.);
        if obj == 0 {
            native_quad::report_refusal("pilot gear", key, true, obj);
            return Err("factory returned null");
        }
        let slot = Pool::Objects
            .slot_of(obj)
            .ok_or("factory returned no object slot")?;
        // Check the factory's result before constructing the owning guard:
        // never leave an extra destructor for a rejected object.
        let actual = unsafe { engine::model_of(obj) };
        if actual != key {
            zrox::log!("Boxer: unexpected model {actual:#x} slot={slot}");
            unsafe { engine::delete_object(obj) };
            return Err("model mismatch");
        }
        let mut prop = Self {
            key,
            obj,
            slot,
            drawn: false,
            visible: None,
        };
        prop.prepare(game)?;
        owner(key).store(obj, Ordering::Relaxed);
        zrox::log!("Boxer: created hidden gear model={key:#x} slot={slot}");
        Ok(prop)
    }
    fn handle(&self) -> Result<ScriptHandle, &'static str> {
        if !self.live() {
            return Err("gear no longer ours");
        }
        // SAFETY: checked slot and model, on the home thread.
        let h = ScriptHandle(unsafe { engine::script_handle(self.obj) });
        if h.is_none() {
            return Err("no gear handle");
        }
        Ok(h)
    }
    fn prepare(&mut self, game: &Game<'_>) -> Step {
        if !model::prepare_prop(game, self.handle()?) {
            return Err("gear physics unavailable");
        }
        self.visible = None;
        self.show(game, false)
    }
    fn show(&mut self, game: &Game<'_>, show: bool) -> Step {
        let handle = self.handle()?;
        if self.visible == Some(show) {
            return Ok(());
        }
        let entity = game
            .entity_from_handle(handle)
            .map_err(|_| "gear handle unavailable")?;
        if entity.address() != self.obj {
            return Err("gear handle changed");
        }
        (if show {
            entity.reset_alpha()
        } else {
            entity.set_alpha(0)
        })
        .map_err(|_| "gear alpha refused")?;
        self.visible = Some(show);
        zrox::log!(
            "Boxer: visible={show} model={:#x} slot={}",
            self.key,
            self.slot
        );
        Ok(())
    }
}
impl Drop for Prop {
    fn drop(&mut self) {
        let _ = owner(self.key).compare_exchange(self.obj, 0, Ordering::Relaxed, Ordering::Relaxed);
        if self.live() {
            unsafe { engine::delete_object(self.obj) }
        }
    }
}

// Both objects use the same streaming and reuse policy. Dropping a
// stream releases its request even on early return. A parked object stays
// hidden and belongs to exactly one pool slot and model.
#[derive(Default)]
struct Stream {
    next_check: u32,
    attempts: u32,
    progress: u32,
    request: u16,
    prop: Option<Prop>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        if self.request != 0 {
            engine::release_model_request(self.request);
        }
    }
}
impl Stream {
    fn park(&mut self, game: &Game<'_>) -> Option<Prop> {
        self.prop
            .take()
            .filter(|p| p.drawn && p.live())
            .and_then(|mut p| {
                p.show(game, false).ok()?;
                Some(p)
            })
    }
    fn ready(
        &mut self,
        game: &Game<'_>,
        me: &Player<'_>,
        elapsed: u32,
        key: u64,
    ) -> Result<bool, &'static str> {
        // Keep the timeout for a missing definition, drawable or animation.
        // A known model with a null object is different. In crowded interiors
        // even the stock drone can be refused for the first minute of a flight.
        if elapsed.saturating_sub(self.progress) > 10000 {
            return Err("gear streaming timeout");
        }
        if elapsed < self.next_check {
            return Ok(false);
        }
        self.next_check = elapsed + 100;
        if self.prop.as_ref().is_some_and(|p| !p.live()) {
            self.prop = None;
            zrox::log!("Boxer: stale parked object, requesting another");
        }
        if self.prop.is_none() {
            if !native_quad::model_ready(key) {
                return Ok(false);
            }
            if self.request == 0 {
                if let Some(def) = engine::lookup_model(key) {
                    self.request = engine::request_model(def.id);
                }
            }
            // Allow streaming after a save or character switch. Create away
            // from the body before playing anything on the character.
            let at = me.ahead(0.85).map_err(|_| "pilot position unavailable")? + Vec3::UP * 0.12;
            if !at.is_finite() {
                return Err("invalid gear spawn position");
            }
            self.attempts = self.attempts.saturating_add(1);
            match Prop::spawn(game, at, key) {
                Ok(p) => {
                    self.progress = elapsed;
                    self.prop = Some(p);
                }
                Err(reason) => {
                    if self.attempts <= 5 || self.attempts % 30 == 0 {
                        zrox::log!(
                            "Boxer: gear={key:#x} create #{} at {}ms failed: {reason}",
                            self.attempts,
                            elapsed
                        );
                    }
                    if reason == "factory returned null" {
                        // Retain the single request. The owner rechecks the pilot
                        // each tick, and cancels it on park or character change.
                        self.progress = elapsed;
                    } else if reason != "model mismatch" || self.attempts >= 5 {
                        return Err(reason);
                    }
                    self.next_check = elapsed.saturating_add(250 * self.attempts.min(4));
                    return Ok(false);
                }
            }
        }
        let prop = self.prop.as_mut().ok_or("no radio")?;
        // SAFETY: only our live native object. Re-apply alpha and physics
        // when the drawable arrives, as initial alpha can be discarded.
        if !prop.live() {
            return Err("gear removed during preparation");
        }
        if unsafe { engine::rd::<usize>(prop.obj + g::ENTITY_DRAWABLE) } == 0 {
            return Ok(false);
        }
        if !prop.drawn {
            prop.prepare(game)?;
            prop.drawn = true;
            zrox::log!("Boxer: drawable ready after {elapsed}ms");
        }
        Ok(true)
    }
}

struct Session {
    ped: ScriptHandle,
    addr: usize,
    model: u64,
    clip: pose::Clip,
    since: u32,
    stream: Stream,
    hands: grip::Hands,
    started: Option<u32>,
    first_start: u32,
    last_seen: u32,
    report: u32,
    samples: u16,
    reads: u16,
}
type Step = Result<(), &'static str>;
impl Session {
    fn begin(
        game: &Game<'_>,
        me: &Player<'_>,
        ped: ScriptHandle,
        now: u32,
    ) -> Result<Self, &'static str> {
        let model = me.model().map_err(|_| "model unavailable")?.hash();
        let choice = CHOICE.load(Ordering::Relaxed);
        let Some(clip) = pose::choose(model, choice) else {
            zrox::log!("Boxer: no mapping for pilot={model:#x} pose={choice}");
            return Err("unsupported character or hold");
        };
        if !pose::supported(game) {
            return Err("command table mismatch");
        }
        for tag in [pose::LEFT, pose::RIGHT] {
            if !gear::bone_index(game, ped, tag).is_some_and(|v| v >= 0) {
                return Err("hand joint missing");
            }
        }
        let dict = Asset::anim_dict_hash(clip.dict);
        if !game.asset_exists(dict) || game.request_asset(dict).is_err() {
            return Err("hold unavailable");
        }
        zrox::log!(
            "Boxer: pilot={model:#x} pose={choice} dictionary={:#x}",
            clip.dict
        );
        Ok(Self {
            ped,
            addr: me.address(),
            model,
            clip,
            since: now,
            stream: Stream::default(),
            hands: grip::Hands::resolve(game, ped, model, choice),
            started: None,
            first_start: now,
            last_seen: now,
            report: 0,
            samples: 0,
            reads: 0,
        })
    }
    fn end(mut self, game: &Game<'_>) -> Option<Prop> {
        let parked = self.stream.park(game);
        if self.started.is_some()
            && game.ped_from_handle(self.ped).is_some_and(|p| {
                p.address() == self.addr && p.model().is_ok_and(|m| m.hash() == self.model)
            })
        {
            self.clip.stop(game, self.ped);
        }
        game.release_asset(Asset::anim_dict_hash(self.clip.dict));
        zrox::log!(
            "Boxer: released hold, paired samples={}/{}, parked={}",
            self.samples,
            self.reads,
            parked.is_some()
        );
        parked
    }
    fn update(&mut self, game: &Game<'_>, me: &Player<'_>, now: u32) -> Step {
        let elapsed = now.wrapping_sub(self.since);
        if self.started.is_none() {
            if !self.stream.ready(game, me, elapsed, RADIO)?
                || game.is_asset_loaded(Asset::anim_dict_hash(self.clip.dict)) != Ok(true)
            {
                return Ok(());
            }
            if self.clip.playing(game, self.ped) {
                return Err("pilot already using this clip");
            }
            if !self.clip.start(game, self.ped) {
                return Err("hold submission refused");
            }
            self.started = Some(now);
            self.first_start = now;
            self.last_seen = now;
            zrox::log!("Boxer: requested hold after {elapsed} ms");
            return Ok(());
        }
        if !self.stream.prop.as_ref().is_some_and(Prop::live) {
            return Err("lost radio ownership");
        }
        let hold_age = now.wrapping_sub(self.started.unwrap_or(now));
        let p = me.position().map_err(|_| "lost pilot position")?;
        let f = forward(me.heading().map_err(|_| "lost pilot heading")?);
        let [left, right] = pose::hands(game, self.ped).ok_or("lost joint command")?;
        let grip = fit::measure(p, f, left, right);
        self.reads = self.reads.saturating_add(1);
        let report = elapsed >= self.report;
        if report {
            self.report = elapsed + if self.reads < 170 { 300 } else { 5000 };
            let playing = self.clip.playing(game, self.ped);
            let phase = self.clip.phase(game, self.ped).unwrap_or(-1.);
            let delta = right - left;
            let local = left + delta * 0.5 - p;
            let side = Vec3::new(f.y, -f.x, 0.);
            zrox::log!("Boxer: playing={playing} age={hold_age}ms phase={phase:.6} span={:.0}mm delta/grip={:.0}mm centre R/F/U={:.0}/{:.0}/{:.0}mm usable={} aligned={}",
                delta.length()*1000.,(delta.length()-fit::SPAN)*500.,local.dot(side)*1000.,local.dot(f)*1000.,local.z*1000.,
                grip.is_some(),grip.is_some_and(|g|g.aligned));
        }
        let prop = self.stream.prop.as_mut().ok_or("no prop")?;
        if !prop.live() {
            return Err("lost radio ownership");
        }
        // Do not show the radio between the pilot's open, lowered hands.
        let Some(grip) = grip.filter(|g| fit::presentable(g, p, f, prop.visible == Some(true)))
        else {
            if now.wrapping_sub(self.last_seen) > 180 {
                prop.show(game, false)?
            }
            if now.wrapping_sub(self.last_seen) > 6500 {
                return Err("no usable paired hand positions");
            }
            return Ok(());
        };
        self.last_seen = now;
        self.samples = self.samples.saturating_add(1);
        if hold_age > 730 && !self.clip.playing(game, self.ped) {
            return Err("hold interrupted");
        }
        let grip = self.hands.fit(
            game,
            self.ped,
            p,
            f,
            grip,
            now.wrapping_sub(self.first_start),
            report,
        );
        // SAFETY: this session still owns the live radio, with a finite measured pose.
        unsafe { model::place_prop(prop.obj, grip.at, grip.basis) }
        prop.show(game, true)?;
        self.hands.drive(game, self.ped, prop)?;
        // Renew just before a finite hold ends, never repeatedly force a
        // task which the game or another mod has interrupted.
        if hold_age >= pose::LENGTH_MS - 350 {
            if !self.clip.playing(game, self.ped) || !self.clip.start(game, self.ped) {
                return Err("hold interrupted");
            }
            self.started = Some(now);
        }
        Ok(())
    }
}

pub struct Kit {
    active: Option<Session>,
    parked: Option<Prop>,
    blocked: bool,
    stationary: fit::Stationary,
    waiting: bool,
}
impl Kit {
    pub const fn new() -> Self {
        Self {
            active: None,
            parked: None,
            blocked: false,
            stationary: fit::Stationary::new(),
            waiting: false,
        }
    }
    pub fn end(&mut self, game: &Game<'_>) {
        if let Some(s) = self.active.take() {
            self.parked = s.end(game);
        }
        self.blocked = false;
        self.stationary = fit::Stationary::new();
        self.waiting = false;
    }
    pub fn unload(&mut self, game: &Game<'_>) {
        self.end(game);
        self.parked = None;
    }
    pub fn tick(&mut self, game: &Game<'_>, me: &Player<'_>, want: bool, paused: bool) {
        if !want {
            self.end(game);
            return;
        }
        if paused || self.blocked || CHOICE.load(Ordering::Relaxed) == 0 {
            return;
        }
        let Ok(ped) = me.handle() else {
            self.end(game);
            return;
        };
        let now = zrox::commands::game_timer(game);
        let reason = if ped.is_none() || !matches!(me.death_state(), Ok(DeathState::Alive)) {
            Some("pilot not ready")
        } else if !matches!(me.vehicle(), Ok(None)) {
            Some("in vehicle")
        } else if crate::peds::is_ragdoll(game, ped) != Some(false) {
            Some("pilot falling")
        } else if !self
            .stationary
            .sample(now, me.position().ok(), self.active.is_some())
        {
            Some(if self.active.is_some() {
                "pilot displaced"
            } else {
                "waiting for stationary pilot"
            })
        } else if game.cutscene_active() {
            Some("cutscene")
        } else {
            None
        };
        if let Some(reason) = reason {
            if self.active.is_some() {
                zrox::log!("Boxer: ending hold ({reason})");
                self.end(game);
                self.blocked = true;
            } else if !self.waiting {
                zrox::log!("Boxer: {reason}");
                self.waiting = true;
            }
            return;
        }
        if self.active.as_ref().is_some_and(|s| {
            s.ped != ped || s.addr != me.address() || !me.model().is_ok_and(|m| m.hash() == s.model)
        }) {
            self.end(game);
            return;
        }
        let outcome = match self.active.as_mut() {
            Some(s) => s.update(game, me, now),
            None => Session::begin(game, me, ped, now).map(|mut s| {
                if let Some(prop) = self.parked.take().filter(|p| p.live()) {
                    zrox::log!("Boxer: reusing parked radio slot={}", prop.slot);
                    s.stream.prop = Some(prop);
                }
                self.active = Some(s);
            }),
        };
        if let Err(reason) = outcome {
            self.unload(game);
            self.blocked = true;
            zrox::log!("Boxer: skipped until next flight ({reason})");
        }
    }
}
