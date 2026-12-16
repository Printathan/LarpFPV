//! The F8 menu: the drone's options. fpvhost owns the options (it applies them to libfpv and saves
//! them); this only reads the keys, sends "next / previous value" for the highlighted row and
//! puts the rows on screen through the overlay movie.
//!
//! Keys are read from Windows (Larp keeps some keys from the game's own keyboard table), only
//! while the game window has the focus. While the menu is open, the game's D-pad, accept, phone
//! and jump controls are held back, since the arrow keys and Enter are those controls under Larp.

use alloc::format;
use alloc::string::String;

use zrox::controls::{self, Control};
use zrox::Game;

use crate::bridge::{self, Bridge, MenuRows};

const VK_F8: i32 = 0x77;
const VK_UP: i32 = 0x26;
const VK_DOWN: i32 = 0x28;
const VK_LEFT: i32 = 0x25;
const VK_RIGHT: i32 = 0x27;
const VK_RETURN: i32 = 0x0D;
const VK_BACK: i32 = 0x08;

/// What the arrow keys and Enter are bound to in the game, kept from it while the menu is open.
pub const BLOCKED: [Control; 17] = [
    Control::named("INPUT_FRONTEND_UP"),
    Control::named("INPUT_FRONTEND_DOWN"),
    Control::named("INPUT_FRONTEND_LEFT"),
    Control::named("INPUT_FRONTEND_RIGHT"),
    Control::named("INPUT_FRONTEND_ACCEPT"),
    Control::named("INPUT_FRONTEND_CANCEL"),
    Control::named("INPUT_SCRIPT_PAD_UP"),
    Control::named("INPUT_SCRIPT_PAD_DOWN"),
    Control::named("INPUT_SCRIPT_PAD_LEFT"),
    Control::named("INPUT_SCRIPT_PAD_RIGHT"),
    Control::named("INPUT_SCRIPT_RDOWN"),
    Control::named("INPUT_SCRIPT_RRIGHT"),
    Control::named("INPUT_PHONE"),
    Control::named("INPUT_JUMP"),
    Control::named("INPUT_ENTER"),
    Control::named("INPUT_CONTEXT"),
    Control::named("INPUT_FRONTEND_PAUSE"),
];

/// This build shows libfpv's own settings window on F4 instead of this menu; the rows are still
/// read for the options the overlay draws (video look, OSD style, props).
const OWN_MENU: bool = false;

/// Indexes into `Menu::held`.
const KEYS: [i32; 7] = [VK_F8, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_BACK];

pub struct Menu {
    open: bool,
    selected: usize,
    held: [bool; 7],
    repeat_at: u64,
    rows: MenuRows,
}

/// What the overlay shows of the menu: the rows (`label \t value` per line), the highlighted row
/// and the help line under it.
pub struct View {
    pub rows: String,
    pub selected: i32,
    pub footer: String,
}

impl Menu {
    pub const fn new() -> Self {
        Menu {
            open: false,
            selected: 0,
            held: [false; 7],
            repeat_at: 0,
            rows: MenuRows { values: alloc::vec::Vec::new(), labels: alloc::vec::Vec::new(), texts: alloc::vec::Vec::new() },
        }
    }

    /// The option values as the host last published them (empty before the first set).
    pub fn values(&self) -> &[i32] {
        &self.rows.values
    }

    /// Reads the keys, acts on them and returns what to show (`None` while closed).
    pub fn tick(&mut self, game: &Game<'_>, b: Option<&Bridge>, focused: bool) -> Option<View> {
        if let Some(rows) = b.and_then(|b| b.menu_rows()) {
            self.rows = rows;
        }
        if !OWN_MENU {
            return None; // F4 opens libfpv's own window (fpvhost ui.c)
        }
        let now = game.now_ms();
        let mut pressed = [false; 7];
        for (i, &vk) in KEYS.iter().enumerate() {
            let down = focused && zrox_rt::win32::async_key_down(vk);
            if down && !self.held[i] {
                pressed[i] = true;
                self.repeat_at = now + 400;
            } else if down && (1..=4).contains(&i) && now >= self.repeat_at {
                pressed[i] = true; // held arrows repeat
                self.repeat_at = now + 120;
            }
            self.held[i] = down;
        }
        if pressed[0] {
            self.open = !self.open;
            zrox::log!("larp-fpv: menu {}", if self.open { "opened (F8)" } else { "closed (F8)" });
        } else if self.open && pressed[6] {
            self.open = false;
        }
        if !self.open {
            return None;
        }
        for c in BLOCKED {
            controls::disable_with_related(game, c);
        }
        let n = self.rows.labels.len();
        if n == 0 {
            return Some(View {
                rows: String::from("LarpFPV is starting\t..."),
                selected: -1,
                footer: String::from("libfpv is still starting. F8 closes."),
            });
        }
        self.selected = self.selected.min(n - 1);
        if pressed[1] {
            self.selected = (self.selected + n - 1) % n;
        }
        if pressed[2] {
            self.selected = (self.selected + 1) % n;
        }
        let delta = if pressed[3] {
            Some(-1)
        } else if pressed[4] {
            Some(1)
        } else if pressed[5] {
            Some(0)
        } else {
            None
        };
        if let (Some(d), Some(b)) = (delta, b) {
            if b.options_idle() {
                b.change_option(self.selected, d);
            }
        }
        let mut rows = String::new();
        for i in 0..n {
            if i > 0 {
                rows.push('\n');
            }
            rows.push_str(&format!("{}\t{}", clean(&self.rows.labels[i]), clean(&self.rows.texts[i])));
        }
        Some(View { rows, selected: self.selected as i32, footer: String::from(help(self.selected)) })
    }
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn help(row: usize) -> &'static str {
    match row {
        0 => "The quad: frame, motors, props, battery and camera. Changes right away.",
        1 => "Analog: scan lines and snow that grows with distance, like a 5.8 GHz analog feed. Digital: a clean picture, like DJI, HDZero or Walksnail.",
        bridge::OPT_ASPECT => "The camera's picture: 4:3 with black bars at the sides, or 16:9 across the whole screen. The OSD follows it.",
        bridge::OPT_OSD => "Betaflight: the OSD you lay out in Betaflight Configurator's OSD tab. Simple: voltage, speed and altitude only.",
        4 => "Camera uptilt. Preset: the angle the chosen quad comes with.",
        5 => "Vertical field of view of the FPV camera. Preset: the quad's own.",
        6 => "Written into Betaflight's rate profile (Actual rates). Keep: leaves what you set in Configurator.",
        7 => "Betaflight's throttle expo. Keep: leaves what you set in Configurator.",
        8 => "Drone: the sound from the drone, as its camera hears it. Character: from where your character stands.",
        9..=11 => "Left and Right change it in steps of 10%.",
        bridge::OPT_TONE => "Soft: takes the sharp edge off the high whine of the motors. Natural: the motor sound as the simulator makes it.",
        bridge::OPT_PROPS => "The drone's own props where the camera really sees them: their tips at a normal field of view, motors and arms too at a wide one.",
        14 =>"Analog video only: far away or behind walls the picture breaks up into snow, torn lines and rolling, like a real 5.8 GHz feed. Off: always a clean analog picture.",
        bridge::OPT_CONFIGURATOR => {
            "Enter opens the Betaflight app in your browser, already connecting to this drone (only one app tab at a time: two tabs undo each other's saves). Lay out the OSD, set rates and more there, and press Save. Set Rates and Throttle expo here to Keep so they don't overwrite yours. While the app is connected the drone won't arm (Betaflight can't save while armed); your sticks and switches still show in the app."
        }
        bridge::OPT_PEOPLE_EXTRAS => "Adds to NPC reactions and does nothing while they are Off. Some people cower, put their hands up or film the drone instead, each person always the same way. On, police: three people hit, made to step away, cowering, with their hands up, startled or run off within a minute bring wanted level 1.",
        bridge::OPT_PEOPLE_GAME => "Adds to NPC reactions and does nothing while they are Off. People react with the game's own reactions: they look at the drone curiously, startle at a fast pass and get angry once back on their feet after a knock-over.",
        _ => "",
    }
}
