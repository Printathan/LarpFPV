//! FPV spots: good places to fly, as named markers on the game's map.
//!
//! The spots live in `spots.txt` in the LarpFPV folder (`Larp\mods\LarpFPV\`, next to
//! `larpfpv.ini`), one per line: `x y z name`, where the name may have spaces. Lines starting with
//! `#` are comments. The file can be edited while the game runs; it is read again within a few
//! seconds of a change.
//!
//! In game, holding F3 while no drone is flying saves a spot where the character stands, or, on
//! the pause map, at the map waypoint. Holding F3 within `REMOVE_WITHIN_M` of a spot removes it
//! instead. The game drops every blip when a save loads, so the markers are checked every second
//! and put back when missing.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::UnsafeCell;

use zrox::{Blip, BlipType, Game, Mod, Vec3};
use zrox_rt::sys;

/// Holding F3 this close to a spot (metres, on the map plane) removes it.
const REMOVE_WITHIN_M: f32 = 25.0;
/// How often the markers and the file are checked.
const CHECK_MS: u64 = 1000;
/// A blip counts as ours if it is still this close to its spot (the game reuses blip ids after a
/// save loads, so an id alone doesn't prove it).
const OURS_WITHIN_M: f32 = 1.0;
const FILE: &str = "spots.txt";
const HEADER: &str = "# LarpFPV spots: good places to fly FPV. They show on the game's map.\n\
# One spot per line: x y z name (the name may have spaces). Lines starting with # are ignored.\n\
# In game, hold F3 (not while flying) to save a spot where you stand, or on the pause map to\n\
# save the map waypoint. Hold F3 near a spot to remove it. Edits here show within a few seconds.\n";

struct Spot {
    at: Vec3,
    name: String,
    blip: Option<Blip>,
}

/// One line of the file: a spot, or anything else (comments, blank lines, lines that don't
/// parse), kept as it was so a save doesn't lose it.
enum Line {
    Spot(Spot),
    Other(String),
}

struct State {
    on: bool,
    kind: BlipType,
    style: Option<BlipType>,
    lines: Vec<Line>,
    /// `(size, write time)` of the file as last read or written.
    stamp: Option<(u64, u64)>,
    next_check: u64,
    /// The game refused a blip: said once per refusal streak, not every second.
    refused: bool,
    /// spots.txt changed but could not be read whole: said once, retried every check.
    unreadable: bool,
    /// The icon (sprite hash) our markers get. `None` until it is known: from larp_fpv.toml, or
    /// copied from one of the game's own markers of the same type.
    sprite: Option<u32>,
    /// Look for the icon on the game's own markers of our type (no spots_sprite in the toml).
    sprite_auto: bool,
    next_sprite_scan: u64,
    sprite_none_logged: bool,
}

struct Slot(UnsafeCell<Option<State>>);
unsafe impl Sync for Slot {}
static STATE: Slot = Slot(UnsafeCell::new(None));

fn state() -> Option<&'static mut State> {
    // SAFETY: home thread only, like the flight.
    unsafe { (*STATE.0.get()).as_mut() }
}

fn path() -> sys::WidePath {
    sys::WidePath::join(&[&sys::exe_dir()], FILE)
}

/// Reads `[mod] spots`, `spots_blip` and `spots_style` from larp_fpv.toml.
pub fn configure(module: &mut Mod) {
    let on = module.setting_bool("spots").unwrap_or(true);
    let name = |module: &Mod, key: &str| {
        module.setting(key).map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty())
    };
    let kind = name(module, "spots_blip").map(|s| blip_type(&s)).unwrap_or(DRONE_RACE);
    let style = name(module, "spots_style").filter(|s| !s.eq_ignore_ascii_case("none")).map(|s| blip_type(&s));
    let sprite_setting = name(module, "spots_sprite");
    let sprite_auto = sprite_setting.as_deref().is_none_or(|s| s.eq_ignore_ascii_case("auto"));
    let sprite = sprite_setting
        .filter(|s| !s.eq_ignore_ascii_case("auto") && !s.eq_ignore_ascii_case("none"))
        .map(|s| blip_type(&s).0);
    // SAFETY: register runs once, before any tick.
    unsafe {
        *STATE.0.get() = Some(State {
            on,
            kind,
            style,
            lines: Vec::new(),
            stamp: None,
            next_check: 0,
            refused: false,
            unreadable: false,
            sprite,
            sprite_auto,
            next_sprite_scan: 0,
            sprite_none_logged: false,
        })
    };
    if !on {
        zrox::log!("larp-fpv: map spots off ([mod] spots = false)");
    }
}

/// The game's drone race marker type (read from a live one on the map, game build 1.0.2.1): spots
/// with it show on the map (not listed in its legend). The type is shared with other activities; the
/// drone icon comes from the sprite (see `adopt_sprite`).
const DRONE_RACE: BlipType = BlipType(0xBC12_FBED);

/// A blip type from larp_fpv.toml: a `BLIP_STYLE_...` name, or a hash as `0x...`.
fn blip_type(s: &str) -> BlipType {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).map(|h| u32::from_str_radix(h, 16)) {
        Some(Ok(h)) => BlipType(h),
        _ => BlipType::named(s),
    }
}

fn parse(text: &str) -> Vec<Line> {
    text.lines()
        .map(|raw| {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                return Line::Other(raw.to_string());
            }
            // Three numbers (commas between them are fine), then the rest of the line is the name.
            let mut rest = line;
            let mut num = || {
                let t = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
                let end = t.find(|c: char| c.is_whitespace() || c == ',').unwrap_or(t.len());
                rest = &t[end..];
                t[..end].parse::<f32>().ok().filter(|v| v.is_finite())
            };
            match (num(), num(), num()) {
                (Some(x), Some(y), Some(z)) => {
                    let name = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',').trim();
                    let name = if name.is_empty() { "FPV spot" } else { name };
                    Line::Spot(Spot { at: Vec3::new(x, y, z), name: name.to_string(), blip: None })
                }
                _ => {
                    zrox::log!("larp-fpv: spots.txt: not a spot, kept as is: {line}");
                    Line::Other(raw.to_string())
                }
            }
        })
        .collect()
}

fn render(lines: &[Line]) -> String {
    let mut out = String::new();
    if lines.is_empty() {
        #[cfg(target_os = "linux")]
        out.push_str(&HEADER.replace("F3", "Ctrl+3"));
        #[cfg(not(target_os = "linux"))]
        out.push_str(HEADER);
    }
    for l in lines {
        match l {
            Line::Spot(s) => out.push_str(&format!("{:.1} {:.1} {:.1} {}", s.at.x, s.at.y, s.at.z, s.name)),
            Line::Other(t) => out.push_str(t),
        }
        out.push('\n');
    }
    out
}

fn spots(st: &mut State) -> impl Iterator<Item = &mut Spot> {
    st.lines.iter_mut().filter_map(|l| match l {
        Line::Spot(s) => Some(s),
        Line::Other(_) => None,
    })
}

/// Whether `blip` is still the one we put at `at`.
fn ours(game: &Game<'_>, blip: Blip, at: Vec3) -> bool {
    game.blip_info(blip)
        .ok()
        .filter(|i| !i.removing)
        .and_then(|i| i.position)
        .is_some_and(|p| p.distance(at) <= OURS_WITHIN_M)
}

fn take_down(game: &Game<'_>, s: &mut Spot) {
    if let Some(b) = s.blip.take() {
        if ours(game, b, s.at) {
            let _ = game.remove_blip(b);
        }
    }
}

fn put_up(game: &Game<'_>, kind: BlipType, style: Option<BlipType>, sprite: Option<u32>, s: &mut Spot) -> zrox::Result<()> {
    let b = game.add_blip(kind, s.at)?;
    s.blip = Some(b);
    if let Some(st) = style {
        let _ = game.set_blip_style(b, st, true);
    }
    if let Some(h) = sprite {
        set_sprite(b, h);
    }
    game.set_blip_name(b, &s.name)
}

// --- The marker's icon ------------------------------------------------------------------------------
// A blip keeps its icon (sprite hash) apart from its type: a 16-byte override object at
// CBlip+0x128 (vtable SPRITE_VTABLE_RVA, the hash at +8), set by what MAP::SET_BLIP_SPRITE runs.
// A marker made with only the drone race type has none and shows as a plain dot. (Game build
// 1.0.2.1; layout from VISE's notes, checked against the code.)

/// `void Blip_SetSprite(CBlip*, u32 spriteHash, bool labelFromSprite)`: queued like the name until
/// the blip manager has taken the blip up.
/// Drone race markers the game shows (x, y), read off the map in game: the icon is copied from the
/// game's marker at one of them.
const RACE_STARTS: [[f32; 2]; 2] = [[-293.0, 3651.2], [-278.9, 3735.6]];
const SET_SPRITE_RVA: u32 = 0x00C1_BA00;
const SET_SPRITE_BYTES: [u8; 21] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x85, 0xd2, 0x0f, 0x84, 0xbd, 0x00, 0x00, 0x00, 0x8a, 0x81, 0x4b, 0x01, 0x00, 0x00,
];
const SPRITE_VTABLE_RVA: u32 = 0x0631_61F0;
const BLIP_SPRITE: usize = 0x128;
const BLIP_TYPE: usize = 0x88;
const BLIP_PROVIDER: usize = 0xB0;
const POINT_POS: usize = 16;

fn set_sprite_ok() -> bool {
    let at = zrox_rt::link::game_addr(SET_SPRITE_RVA);
    // SAFETY: inside the game's code section.
    SET_SPRITE_BYTES.iter().enumerate().all(|(i, &b)| unsafe { zrox_rt::engine::rd::<u8>(at + i) } == b)
}

fn set_sprite(blip: Blip, hash: u32) -> bool {
    let b = zrox_rt::engine::gameui::blip_from_id(blip.id());
    if b == 0 || !set_sprite_ok() {
        return false;
    }
    // SAFETY: the game's own function, checked by its first bytes, on a live blip it returned.
    let f: extern "win64" fn(usize, u32, u8) = unsafe { core::mem::transmute(zrox_rt::link::game_addr(SET_SPRITE_RVA)) };
    f(b, hash, 0);
    true
}

/// The icon set on a live blip, if it has one.
fn sprite_of(b: usize) -> Option<u32> {
    use zrox_rt::engine::{plausible, rd};
    // SAFETY: a live blip the game returned; the override is checked by its vtable.
    unsafe {
        let o = rd::<usize>(b + BLIP_SPRITE);
        (plausible(o) && rd::<usize>(o) == zrox_rt::link::game_addr(SPRITE_VTABLE_RVA))
            .then(|| rd::<u32>(o + 8))
            .filter(|&h| h != 0)
    }
}

/// Looks through the game's live blips for one of `kind` that isn't ours and has an icon.
/// Returns (icon, its blip id, where it is).
fn find_sprite(kind: BlipType, ours: &[u32], seen: &mut u32) -> Option<(u32, u32, [f32; 3])> {
    use zrox_rt::engine::{gameui as ui, plausible, rd};
    use zrox_rt::layout::game as g;
    // SAFETY: the blip pool (pinned read site): +0 slots, +0xC capacity, +0x28 per-slot flags with
    // the generation in the top byte; a blip id is index << 8 | generation & 0x7f. Every id is
    // checked through the game's own lookup before it is read.
    let (cap, flags) = unsafe {
        let pool = rd::<usize>(zrox_rt::link::game_addr(g::BLIP_POOL));
        if !plausible(pool) {
            return None;
        }
        (rd::<u32>(pool + 12), rd::<usize>(pool + 0x28))
    };
    if !plausible(flags) || cap > 100_000 {
        return None;
    }
    let point_vt = zrox_rt::link::game_addr(g::BLIP_POINT_VTABLE);
    for i in 0..cap {
        // SAFETY: inside the flags array of `cap` entries.
        let f = unsafe { rd::<u32>(flags + 4 * i as usize) };
        let id = (i << 8) | ((f >> 24) & 0x7f);
        if ours.contains(&id) {
            continue;
        }
        let b = ui::blip_from_id(id);
        if b == 0 {
            continue;
        }
        // SAFETY: a live blip.
        if unsafe { rd::<u32>(b + BLIP_TYPE) } != kind.0 {
            continue;
        }
        *seen += 1;
        // Only a marker on a fixed point near a known drone race start: the same type also marks
        // other activities (a tow yard's icon came along first time).
        // SAFETY: the blip's position provider, read only if it is a point provider.
        let at = unsafe {
            let p = rd::<usize>(b + BLIP_PROVIDER);
            if !(plausible(p) && rd::<usize>(p) == point_vt) {
                continue;
            }
            let v = rd::<[f32; 4]>(p + POINT_POS);
            [v[0], v[1], v[2]]
        };
        if !RACE_STARTS.iter().any(|r| libm::hypotf(at[0] - r[0], at[1] - r[1]) <= 10.0) {
            continue;
        }
        if let Some(h) = sprite_of(b) {
            return Some((h, id, at));
        }
    }
    None
}

/// Once the map is up, copies the icon of one of the game's own markers of our type onto ours.
fn adopt_sprite(game: &Game<'_>, st: &mut State, now: u64) {
    if st.sprite.is_some() || !st.sprite_auto || now < st.next_sprite_scan {
        return;
    }
    st.next_sprite_scan = now + 5000;
    if !set_sprite_ok() {
        zrox::log!("larp-fpv: spot icons: the game's set-icon code isn't what build 1.0.2.1 has; plain markers");
        st.sprite_auto = false;
        return;
    }
    let mine: Vec<u32> = spots(st).filter_map(|s| s.blip.map(|b| b.id())).collect();
    let mut seen = 0;
    let Some((h, id, at)) = find_sprite(st.kind, &mine, &mut seen) else {
        if seen > 0 && !st.sprite_none_logged {
            st.sprite_none_logged = true;
            zrox::log!("larp-fpv: spot icons: {seen} of the game's markers have our type, none at a known drone race with its own icon");
        }
        return;
    };
    zrox::log!(
        "larp-fpv: spot icons: {h:#010x}, copied from the game's marker {id:#x} at ({:.1}, {:.1}, {:.1}) (set spots_sprite = \"{h:#010x}\" to pin it)",
        at[0],
        at[1],
        at[2]
    );
    st.sprite = Some(h);
    let mut n = 0;
    for s in spots(st) {
        if let Some(b) = s.blip {
            if set_sprite(b, h) {
                n += 1;
            }
            // The icon may bring its own label: keep the spot's name.
            let _ = game.set_blip_name(b, &s.name);
        }
    }
    zrox::log!("larp-fpv: spot icons: set on {n} marker(s)");
}

fn save(st: &mut State) -> bool {
    let p = path();
    let ok = sys::write_file_atomic(&p, render(&st.lines).as_bytes());
    st.stamp = sys::file_stamp(&p);
    if !ok {
        zrox::log!("larp-fpv: spots.txt could not be written");
    }
    ok
}

/// The most spots.txt we read; a bigger file is left alone (and never overwritten).
const MAX_BYTES: usize = 1 << 20;

/// Takes in spots.txt if it changed since we last read or wrote it. False while it changed but
/// can't be read whole (locked, mid-write, too big): the spots we have are kept, the file is left
/// alone, and the next check tries again.
fn reload(game: &Game<'_>, st: &mut State) -> bool {
    let p = path();
    let stamp = sys::file_stamp(&p);
    if stamp == st.stamp {
        return true;
    }
    // Gone: no spots. There: only all of it, never a part read before an error.
    let text = match stamp {
        None => Some(String::new()),
        Some((size, _)) => sys::read_file(&p, MAX_BYTES)
            .filter(|b| b.len() as u64 == size)
            .map(|b| String::from_utf8_lossy(&b).into_owned()),
    };
    let Some(text) = text else {
        if !st.unreadable {
            st.unreadable = true;
            let size = stamp.map_or(0, |s| s.0);
            zrox::log!(
                "larp-fpv: spots.txt changed but could not be read whole ({size} bytes{}); keeping the spots we have, trying again",
                if size > MAX_BYTES as u64 { ", over 1 MiB" } else { "" }
            );
        }
        return false;
    };
    st.unreadable = false;
    let old = core::mem::take(&mut st.lines);
    for l in old {
        if let Line::Spot(mut s) = l {
            take_down(game, &mut s);
        }
    }
    st.lines = parse(&text);
    st.stamp = stamp;
    let n = spots(st).count();
    zrox::log!("larp-fpv: spots.txt read: {n} spot(s)");
    true
}

/// Called every tick: keeps the markers on the map in step with spots.txt.
pub fn tick(game: &Game<'_>) {
    let Some(st) = state() else { return };
    if !st.on {
        return;
    }
    let now = game.now_ms();
    if now < st.next_check {
        return;
    }
    st.next_check = now + CHECK_MS;
    reload(game, st);
    let (kind, style, sprite) = (st.kind, st.style, st.sprite);
    let (mut added, mut refused) = (0u32, None);
    for s in spots(st) {
        if s.blip.is_some_and(|b| ours(game, b, s.at)) {
            continue;
        }
        s.blip = None;
        match put_up(game, kind, style, sprite, s) {
            Ok(()) => added += 1,
            Err(e) => {
                refused = Some(e);
                break;
            }
        }
    }
    if added > 0 {
        zrox::log!("larp-fpv: {added} spot marker(s) put on the map");
        for s in spots(st).filter(|s| s.blip.is_some()) {
            zrox::log!("larp-fpv: spot \"{}\" at ({:.1}, {:.1}, {:.1})", s.name, s.at.x, s.at.y, s.at.z);
        }
    }
    if refused.is_none() {
        adopt_sprite(game, st, now);
    }
    match refused {
        // Before the map is up (loading) every blip is refused; that is not worth a line.
        Some(zrox::Error::NotInGame) => {}
        Some(e) if !st.refused => {
            zrox::log!("larp-fpv: the game refused a spot marker: {e}");
            st.refused = true;
        }
        Some(_) => {}
        None => st.refused = false,
    }
}

/// Hold F3 while no drone flies: saves a spot (where the character stands, or at the map waypoint
/// while paused), or removes the spot that is that close.
pub fn toggle(game: &Game<'_>, paused: bool) {
    let Some(st) = state() else { return };
    if !st.on {
        let _ = game.notify("LarpFPV map spots are off (larp_fpv.toml: spots = false)");
        return;
    }
    let from_waypoint = if paused { game.waypoint() } else { None };
    let at = match from_waypoint {
        Some((x, y)) => {
            let z = zrox_rt::engine::terrain_height(x, y).unwrap_or(0.0);
            Vec3::new(x, y, z)
        }
        None => match game.player().and_then(|p| p.position()) {
            Ok(p) => p,
            Err(e) => {
                zrox::log!("larp-fpv: spot: no character position: {e}");
                return;
            }
        },
    };
    // An edit made since the last check (up to a second ago) comes in first, so the save below
    // keeps it; a file we can't read whole is not overwritten.
    if !reload(game, st) {
        let _ = game.notify("LarpFPV could not read spots.txt, so it was not changed (see zrox.log)");
        return;
    }
    let flat = |a: Vec3, b: Vec3| libm::hypotf(a.x - b.x, a.y - b.y);
    let near = st.lines.iter().position(|l| matches!(l, Line::Spot(s) if flat(s.at, at) <= REMOVE_WITHIN_M));
    let msg = if let Some(i) = near {
        let Line::Spot(mut s) = st.lines.remove(i) else { return };
        take_down(game, &mut s);
        zrox::log!("larp-fpv: spot \"{}\" removed", s.name);
        format!("FPV spot removed: {}", s.name)
    } else {
        let n = spots(st)
            .filter_map(|s| s.name.strip_prefix("FPV spot ").and_then(|t| t.parse::<u32>().ok()))
            .max()
            .unwrap_or(0)
            + 1;
        let mut s = Spot { at, name: format!("FPV spot {n}"), blip: None };
        let shown = put_up(game, st.kind, st.style, st.sprite, &mut s).is_ok();
        zrox::log!(
            "larp-fpv: spot \"{}\" saved at ({:.1}, {:.1}, {:.1}){}{}",
            s.name,
            at.x,
            at.y,
            at.z,
            if from_waypoint.is_some() { " from the map waypoint" } else { "" },
            if shown { "" } else { "; the game refused its marker for now" }
        );
        let text = format!("FPV spot saved: {}", s.name);
        st.lines.push(Line::Spot(s));
        text
    };
    if !save(st) {
        let _ = game.notify("LarpFPV could not write spots.txt (see zrox.log)");
        return;
    }
    let _ = game.notify(&msg);
}

/// Takes every marker of ours off the map (the mod is unloading).
pub fn unload(game: &Game<'_>) {
    if let Some(st) = state() {
        for s in spots(st) {
            take_down(game, s);
        }
    }
}
