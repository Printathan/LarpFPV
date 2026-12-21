//! The overlay movie (movie/Osd.hx): the OSD (Betaflight's own, drawn with its font, or a
//! simple one), the props in view and the F8 menu. The game draws the movie every frame by
//! itself; this only sends it what changed, at most once per hook call.

use alloc::format;
use alloc::string::String;
use core::cell::UnsafeCell;
use core::fmt::Write;

use zrox::{Error, Game, Movie, MovieArg};

use crate::airframe::Airframe;
use crate::bridge::Props;
use crate::menu::View;

static MOVIE: &[u8] = include_bytes!("../movie/osd.gfx");

/// What should be on screen now.
pub struct Frame<'a> {
    /// The simple OSD: voltage, speed, altitude.
    pub simple: Option<(String, String, String)>,
    /// Betaflight's OSD: its sequence number, the cells (30 per row) and the rows shown.
    pub grid: Option<(i32, &'a [u8], usize)>,
    pub digital: bool,
    pub wide: bool,
    /// Props in view: where the drone's props, motors and arms are, and how fast each spins.
    pub props: Option<(Props, Airframe)>,
    /// The analog video look, with the link's noise 0..1.
    pub video: Option<f32>,
    /// The analog signal per line, from libfpv.
    pub signal: Option<Signal<'a>>,
    pub menu: Option<View>,
}

/// One analog field (bridge::Bridge::signal).
pub struct Signal<'a> {
    pub seq: i32,
    pub lines: &'a [u8],
    pub count: usize,
    pub picture: usize,
    pub roll: f32,
}

struct State {
    movie: Option<Movie>,
    shown: bool,
    simple: Option<(String, String, String)>,
    grid: Option<(i32, usize)>,
    digital: Option<(bool, bool)>,
    props: Option<PropGeometry>,
    next_props_log: u64,
    props_failed: bool,
    rpm: Option<[i32; 4]>,
    video: i32,
    signal: i32,
    menu: Option<(String, i32, String)>,
    notice_until: u64,
    notice: Option<bool>,
    logged: bool,
    grid_logs: u32,
    rpm_logs: u32,
}

struct Slot(UnsafeCell<State>);
unsafe impl Sync for Slot {}
static STATE: Slot = Slot(UnsafeCell::new(State {
    movie: None,
    shown: false,
    simple: None,
    grid: None,
    digital: None,
    props: None,
    next_props_log: 0,
    props_failed: false,
    rpm: None,
    video: -2,
    signal: -2,
    menu: None,
    notice_until: 0,
    notice: None,
    logged: false,
    grid_logs: 0,
    rpm_logs: 0,
}));

fn state() -> &'static mut State {
    // SAFETY: only used on Z-ROX's home thread.
    unsafe { &mut *STATE.0.get() }
}

/// Loads the movie (hidden) so it is ready when first needed.
pub fn load(game: &Game<'_>) {
    let s = state();
    if s.movie.is_none() {
        match game.load_movie(MOVIE) {
            Ok(m) => s.movie = Some(m),
            Err(e) => zrox::log!("larp-fpv: the overlay movie did not load: {e}"),
        }
    }
}

pub fn unsupported_los(game: &Game<'_>) {
    state().notice_until = game.now_ms().saturating_add(3200);
}

fn forget(s: &mut State) {
    s.notice = None;
    s.simple = None;
    s.grid = None;
    s.digital = None;
    s.props = None;
    s.next_props_log = 0;
    s.props_failed = false;
    s.rpm = None;
    s.video = -2;
    s.signal = -2;
    s.menu = None;
}

pub fn update(game: &Game<'_>, f: Frame<'_>) {
    let s = state();
    let Some(movie) = s.movie.as_mut() else { return };
    let now = game.now_ms();
    let notice = now < s.notice_until;
    let visible = notice || f.simple.is_some() || f.grid.is_some() || f.props.is_some() || f.video.is_some() || f.menu.is_some();
    if !visible {
        if s.shown {
            let _ = movie.call(game, "root.fpv_osd", &[MovieArg::Bool(false), MovieArg::Str(""), MovieArg::Str(""), MovieArg::Str("")]);
            let _ = movie.call(game, "root.fpv_grid", &[MovieArg::Bool(false), MovieArg::Int(16), MovieArg::Str("")]);
            let _ = movie.call(game, "root.fpv_props", &[MovieArg::Bool(false), MovieArg::Str("")]);
            let _ = movie.call(game, "root.fpv_video", &[MovieArg::Bool(false), MovieArg::Num(0.0)]);
            let _ = movie.call(game, "root.fpv_signal", &[MovieArg::Int(0), MovieArg::Int(0), MovieArg::Num(0.0), MovieArg::Str("")]);
            let _ = movie.call(game, "root.fpv_menu", &[MovieArg::Bool(false), MovieArg::Str(""), MovieArg::Int(-1), MovieArg::Str("")]);
            movie.hide(game);
            s.shown = false;
        }
        return;
    }
    if !s.shown {
        match movie.show(game) {
            Ok(()) => {
                s.shown = true;
                forget(s);
            }
            Err(Error::NotReady) => return,
            Err(e) => {
                zrox::log!("larp-fpv: the overlay could not be shown: {e}");
                return;
            }
        }
    }
    let Some(movie) = s.movie.as_mut() else { return };

    if s.notice!=Some(notice) && movie.call(game, "root.fpv_notice", &[MovieArg::Bool(notice)]).is_ok(){
        s.notice=Some(notice);
    }
    if s.digital != Some((f.digital, f.wide)) {
        let r = movie.call(game, "root.fpv_style", &[MovieArg::Bool(f.digital), MovieArg::Bool(f.wide)]);
        if !s.logged || r.is_err() {
            zrox::log!("larp-fpv: overlay shown, the movie's stage: {r:?}");
            s.logged = r.is_ok();
        }
        // a call the movie couldn't take yet (it starts a frame after it is shown) is sent again
        if r.is_ok() {
            s.digital = Some((f.digital, f.wide));
        }
    }

    if f.simple != s.simple {
        let (on, t) = match &f.simple {
            Some(t) => (true, t.clone()),
            None => (false, (String::new(), String::new(), String::new())),
        };
        if movie.call(game, "root.fpv_osd", &[MovieArg::Bool(on), MovieArg::Str(&t.0), MovieArg::Str(&t.1), MovieArg::Str(&t.2)]).is_ok() {
            s.simple = f.simple;
        }
    }

    let grid_key = f.grid.map(|(seq, _, rows)| (seq, rows));
    if grid_key != s.grid {
        match f.grid {
            Some((_, cells, rows)) => {
                let mut hex = String::with_capacity(cells.len() * 2);
                for c in cells {
                    let _ = write!(hex, "{c:02x}");
                }
                let r = movie.call(game, "root.fpv_grid", &[MovieArg::Bool(true), MovieArg::Int(rows as i32), MovieArg::Str(&hex)]);
                if s.grid_logs < 3 || s.grid_logs % 500 == 0 {
                    zrox::log!("larp-fpv: Betaflight OSD sent ({rows} rows): {r:?}");
                }
                s.grid_logs += 1;
                if r.is_ok() {
                    s.grid = grid_key;
                }
            }
            None => {
                if movie.call(game, "root.fpv_grid", &[MovieArg::Bool(false), MovieArg::Int(16), MovieArg::Str("")]).is_ok() {
                    s.grid = grid_key;
                }
            }
        }
    }

    // Props: where they are (rarely changes: the frame is rigid), and each one's rpm, which the
    // movie turns into spinning blades by itself every frame.
    let geometry = f.props.map(|(p, kind)| PropGeometry::new(p, kind));
    if !same_geometry(s.props.as_ref(), geometry.as_ref()) {
        let text = geometry.as_ref().map(props_text);
        let r = movie.call(game, "root.fpv_props", &[MovieArg::Bool(text.is_some()), MovieArg::Str(text.as_deref().unwrap_or(""))]);
        // Logging flushes a file on the game thread. Always report the first error and recovery.
        if now >= s.next_props_log || r.is_err() != s.props_failed {
            zrox::log!("larp-fpv: props sent ({}): {r:?}", text.as_deref().unwrap_or("off"));
            s.next_props_log = now.saturating_add(5000);
        }
        s.props_failed = r.is_err();
        if r.is_ok() {
            s.props = geometry;
            s.rpm = None;
        }
    }
    if let Some((p, _)) = &f.props {
        // in steps of 20 rpm, so a hovering quad doesn't call the movie every tick for nothing
        let rpm = [0, 1, 2, 3].map(|m| (p.hubs[m * 4 + 3] / 20.0) as i32);
        if s.rpm != Some(rpm) {
            let text = format!("rpm:{},{},{},{}", rpm[0] * 20, rpm[1] * 20, rpm[2] * 20, rpm[3] * 20);
            let res = movie.call(game, "root.fpv_props", &[MovieArg::Bool(true), MovieArg::Str(&text)]);
            if s.rpm_logs < 5 || res.is_err() && s.rpm_logs % 200 == 0 {
                zrox::log!("larp-fpv: prop rpm {rpm:?} x20: {res:?}");
            }
            s.rpm_logs += 1;
            if res.is_ok() {
                s.rpm = Some(rpm);
            }
        }
    }

    let v = match f.video {
        Some(n) => (n.clamp(0.0, 1.0) * 20.0) as i32,
        None => -1,
    };
    if v != s.video {
        if movie.call(game, "root.fpv_video", &[MovieArg::Bool(v >= 0), MovieArg::Num(v.max(0) as f64 / 20.0)]).is_ok() {
            s.video = v;
        }
    }

    // The analog field, whenever a new one came (the movie keeps drawing the last).
    let sig = f.signal.as_ref().map(|g| g.seq).unwrap_or(-1);
    if sig != s.signal {
        match &f.signal {
            Some(g) => {
                let mut hex = String::with_capacity(g.lines.len() * 2);
                for c in g.lines {
                    let _ = write!(hex, "{c:02x}");
                }
                let _ = movie.call(game, "root.fpv_signal", &[MovieArg::Int(g.count as i32), MovieArg::Int(g.picture as i32), MovieArg::Num(g.roll as f64), MovieArg::Str(&hex)]);
            }
            None => {
                let _ = movie.call(game, "root.fpv_signal", &[MovieArg::Int(0), MovieArg::Int(0), MovieArg::Num(0.0), MovieArg::Str("")]);
            }
        }
        s.signal = sig;
    }

    let menu_key = f.menu.map(|m| (m.rows, m.selected, m.footer));
    if menu_key != s.menu {
        match &menu_key {
            Some((rows, sel, footer)) => {
                let _ = movie.call(game, "root.fpv_menu", &[MovieArg::Bool(true), MovieArg::Str(rows), MovieArg::Int(*sel), MovieArg::Str(footer)]);
            }
            None => {
                let _ = movie.call(game, "root.fpv_menu", &[MovieArg::Bool(false), MovieArg::Str(""), MovieArg::Int(-1), MovieArg::Str("")]);
            }
        }
        s.menu = menu_key;
    }
}

// Compare the geometry as the movie sees it, including the preset-specific guard adjustment.
// The original sample still supplies RPM, physics and the game camera.
struct PropGeometry {
    p: Props,
    kind: Airframe,
    guards: Option<[f32; 4]>,
}

impl PropGeometry {
    fn new(mut p: Props, kind: Airframe) -> Self {
        let guards = kind.fpv_guards(&mut p);
        Self { p, kind, guards }
    }
}

fn same_geometry(sent: Option<&PropGeometry>, next: Option<&PropGeometry>) -> bool {
    let (Some(a), Some(b)) = (sent, next) else {
        return sent.is_none() && next.is_none();
    };
    if a.kind != b.kind || a.guards != b.guards {
        return false;
    }
    // World-space subtraction in f32 makes a rigid frame fluctuate by about 0.1 mm.
    // Compare with the last successful send so real changes accumulate. Skip the RPM slots.
    let (a, b) = (&a.p, &b.p);
    let close = |x: f32, y: f32| (x - y).abs() <= 0.000_101;
    a.tan == b.tan && a.radius == b.radius && a.blades == b.blades
        && a.ducted == b.ducted && a.broken == b.broken
        && (0..9).all(|i| (a.axes[i] - b.axes[i]).abs() <= 0.000_01)
        && (0..3).all(|i| close(a.center[i], b.center[i]))
        && (0..16).all(|i| i % 4 == 3 || close(a.hubs[i], b.hubs[i]))
}

/// The props' geometry for the movie: tan, radius, blades, ducted, broken bits, then the drone's
/// right, forward and up axes, centre, hubs and an optional native guard section.
fn props_text(geometry: &PropGeometry) -> String {
    let p = &geometry.p;
    let mut t = format!("{:.5},{:.4},{},{},{}", p.tan, p.radius, p.blades, p.ducted as i32, p.broken & 0xf);
    for v in p.axes {
        let _ = write!(t, ",{v:.4}");
    }
    for v in p.center {
        let _ = write!(t, ",{v:.4}");
    }
    for m in 0..4 {
        for k in 0..3 {
            let _ = write!(t, ",{:.4}", p.hubs[m * 4 + k]);
        }
    }
    if let Some(section) = geometry.guards {
        for v in section {
            let _ = write!(t, ",{v:.5}");
        }
    }
    t
}

/// The simple OSD's three texts.
pub fn simple_text(cell_voltage: f32, speed_kmh: f32, altitude: f32) -> (String, String, String) {
    (format!("{:.2}V", cell_voltage), format!("{:.0} KM/H", speed_kmh.max(0.0)), format!("{:.0} M", altitude))
}
