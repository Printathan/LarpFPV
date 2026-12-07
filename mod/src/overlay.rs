//! The overlay movie (movie/Osd.hx): the OSD (Betaflight's own, drawn with its font, or a
//! simple one), the props in view and the F8 menu. The game draws the movie every frame by
//! itself; this only sends it what changed, at most once per hook call.

use alloc::format;
use alloc::string::String;
use core::cell::UnsafeCell;
use core::fmt::Write;

use zrox::{Error, Game, Movie, MovieArg};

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
    /// Props in view, with the throttle 0..1.
    pub props: Option<f32>,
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
    props: i32,
    video: i32,
    signal: i32,
    menu: Option<(String, i32, String)>,
    logged: bool,
    grid_logs: u32,
}

struct Slot(UnsafeCell<State>);
unsafe impl Sync for Slot {}
static STATE: Slot = Slot(UnsafeCell::new(State {
    movie: None,
    shown: false,
    simple: None,
    grid: None,
    digital: None,
    props: -2,
    video: -2,
    signal: -2,
    menu: None,
    logged: false,
    grid_logs: 0,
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

fn forget(s: &mut State) {
    s.simple = None;
    s.grid = None;
    s.digital = None;
    s.props = -2;
    s.video = -2;
    s.signal = -2;
    s.menu = None;
}

pub fn update(game: &Game<'_>, f: Frame<'_>) {
    let s = state();
    let Some(movie) = s.movie.as_mut() else { return };
    let visible = f.simple.is_some() || f.grid.is_some() || f.props.is_some() || f.video.is_some() || f.menu.is_some();
    if !visible {
        if s.shown {
            let _ = movie.call(game, "root.fpv_osd", &[MovieArg::Bool(false), MovieArg::Str(""), MovieArg::Str(""), MovieArg::Str("")]);
            let _ = movie.call(game, "root.fpv_grid", &[MovieArg::Bool(false), MovieArg::Int(16), MovieArg::Str("")]);
            let _ = movie.call(game, "root.fpv_props", &[MovieArg::Bool(false), MovieArg::Num(0.0)]);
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

    if s.digital != Some((f.digital, f.wide)) {
        let r = movie.call(game, "root.fpv_style", &[MovieArg::Bool(f.digital), MovieArg::Bool(f.wide)]);
        if !s.logged {
            zrox::log!("larp-fpv: overlay shown, the movie's stage: {r:?}");
            s.logged = true;
        }
        s.digital = Some((f.digital, f.wide));
    }

    if f.simple != s.simple {
        let (on, t) = match &f.simple {
            Some(t) => (true, t.clone()),
            None => (false, (String::new(), String::new(), String::new())),
        };
        let _ = movie.call(game, "root.fpv_osd", &[MovieArg::Bool(on), MovieArg::Str(&t.0), MovieArg::Str(&t.1), MovieArg::Str(&t.2)]);
        s.simple = f.simple;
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
            }
            None => {
                let _ = movie.call(game, "root.fpv_grid", &[MovieArg::Bool(false), MovieArg::Int(16), MovieArg::Str("")]);
            }
        }
        s.grid = grid_key;
    }

    // Props: off, or the blur's strength in tenths of throttle.
    let p = match f.props {
        Some(t) => (t.clamp(0.0, 1.0) * 10.0) as i32,
        None => -1,
    };
    if p != s.props {
        let _ = movie.call(game, "root.fpv_props", &[MovieArg::Bool(p >= 0), MovieArg::Num(p.max(0) as f64 / 10.0)]);
        s.props = p;
    }

    let v = match f.video {
        Some(n) => (n.clamp(0.0, 1.0) * 20.0) as i32,
        None => -1,
    };
    if v != s.video {
        let _ = movie.call(game, "root.fpv_video", &[MovieArg::Bool(v >= 0), MovieArg::Num(v.max(0) as f64 / 20.0)]);
        s.video = v;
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

/// The simple OSD's three texts.
pub fn simple_text(cell_voltage: f32, speed_kmh: f32, altitude: f32) -> (String, String, String) {
    (format!("{:.2}V", cell_voltage), format!("{:.0} KM/H", speed_kmh.max(0.0)), format!("{:.0} M", altitude))
}
