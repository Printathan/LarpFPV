//! The Drone Store inside the phone: a tile on the phone's own home grid that opens the store as a page of the phone.
//!
//! The tile is on while the shop is on (shop.rs: the `shop` setting or FPVHOST_SHOP_FORCE). It borrows the phone's
//! Settings screen: our grid item carries the Settings app's id with our label and picture, so the cellphone script
//! opens the Settings screen for it itself, and our tile is told from the real Settings tile by its grid index
//! (`is_ours`). While our page is open, a detour on the game's text lookup (0x1437580D0, as VISE's TextHook does it)
//! answers the screen's labels with our words (`WORDS`, the order status under the header); nothing of the Settings
//! screen is changed for good, and the real Settings tile opens the stock screen. The tile shows the game's own
//! drone-racing picture (`ICON`) and, when focused, the name "Drone Store" under the grid (`LABEL`, written to the
//! home object the way the script's setter 0x16991 does).
//!
//! On the cellphone script's own thread, at its peek of the CELLPHONE channel, the peek detour appends our tile once
//! the script's fill of the grid has settled (`Fill`) and runs `Page` on each record the peek returns. The launch
//! record goes to the script as it is; every other selection inside our page is captured (its type zeroed, so the
//! script ignores it and no setting changes) and handed to the tick with the page's generation; records of kinds
//! other than focus and navigation are zeroed there too, without a press. Row 1 ("Shop") goes to
//! the script, which opens its list page (the ringtones); at that page's first focus the detour cuts the list to the
//! store's rows (shop.rs `phone_rows`) with our labels (two per text, so a refill redraws), and at every peek after
//! that it refills them when they change. A press there goes to shop.rs `select_row` (the store's Buy). The script
//! clears its list when it leaves the list page, so nothing is put back. The Settings object is new at each launch: a
//! notify of one of its fields after our launch gives it (`h_field`, a redirect of the field notify's call at
//! 0x1444CC9C4), and it is checked again before every write. All writes happen on the script's thread with the UI
//! lock held. B goes back from the list page to the main page, B again to the grid; putting the phone away closes the
//! page too (the tick).
//!
//! Every handler, call site and patched function is checked against 1.0.2.1 at start. A mismatch, an unreadable or
//! unwritable pointer, a class that is not the expected one, or a grid that keeps refusing our tile turns the tile off
//! for the session with one `tile off:` line naming the step; the detours then pass through, and `tile_available`
//! reports false, which gives the shop's F2 its free pass. A list page that cannot be used turns only the list off
//! (`list off:`): row 1 then orders as with `nolist` from the next launch on (in the launch it went off in, its press
//! gets a notice). A record that cannot be captured inside our page keeps the page answered until it closes and asks
//! the phone away; the tile is off after that.
//!
//! FPVHOST_PHONE_APP (scripted runs; unset: the tile follows the shop) is a comma list:
//!
//! * `notile`: no tile, even with the shop on.
//! * `nolist`: no list page: row 1 shows the store's first row and a press on it goes to `select_row`.
//! * `nofield`: no field-notify redirect, so no Settings object: the list is off (row 1 orders, as with `nolist`).
//! * `marks`: `SHOT <word>` lines for the runner's stills: `grid-ours` (focus on our tile), `page` (our page's header
//!   was asked, or HEADER_WAIT_MS passed), `press-<row>`, `list` (the list page shows our rows), `list-press-<row>`,
//!   `refilled` (the rows after a list press), `main` (back on the main page), `grid-again` (closed with the phone
//!   still out), `real-settings` (a Settings tile not ours launched).
//! * `done=<n>`: `DONE pages=<n>` once n pages have closed and the phone is away.
//!
//! Lines start with `larp-fpv: phoneapp:`. Host tests: as in shop.rs's top comment, with `mod/src/phoneapp.rs` in
//! place of `mod/src/shop.rs`.

#![cfg_attr(test, allow(dead_code))]
extern crate alloc;

pub const CELLPHONE: u32 = 0xc44a_10d7;
pub const ITEM_FOCUSED: u32 = 0x9847_50e7;
pub const ITEM_UNFOCUSED: u32 = 0xda4d_50f6;
pub const ITEM_SELECTED: u32 = 0xb841_988c;
/// The CELLPHONE reader's fourth record kind (gamemodes 0x19F580, delegate +0x188): it reads the index for the
/// navigation sound, as ITEM_FOCUSED does. Its two other kinds (0xD4E9057D, 0x29EB385C) are unnamed.
pub const NAVIGATED: u32 = 0xbb5c_7348;
pub const LAUNCH_FOCUSED_APP: u32 = 0xe15d_e0a1;
/// UiHomeScreenApp's class type; the grid item's and its wrapper's class types.
pub const HOME_TYPE: u32 = 0x910d_6a0f;
pub const ITEM_TYPE: u32 = 0x5e56_4f80;
pub const WRAPPER_TYPE: u32 = 0x3300_f2b0;
/// Size of the nursery the registration code tests against (`lea r8, [rdx+0x1fffff]` at 0x1444CCF0C).
pub const NURSERY_SIZE: usize = 0x20_0000;

/// One ring entry (24 bytes): +0 type, +4 item index, +8 hash parameter, +0x10 unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub kind: u32,
    pub index: u32,
    pub param: u32,
    pub extra: u64,
}

pub fn decode(b: &[u8; 24]) -> Entry {
    let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let mut extra = [0u8; 8];
    extra.copy_from_slice(&b[16..24]);
    Entry { kind: u32_at(0), index: u32_at(4), param: u32_at(8), extra: u64::from_le_bytes(extra) }
}

/// The name of a record parameter our log lines show.
pub fn name(h: u32) -> &'static str {
    match h {
        LAUNCH_FOCUSED_APP => "LaunchFocusedApp",
        TEMP_EXIT_SCREEN => "TEMP_EXIT_SCREEN",
        EXIT => "EXIT",
        EXIT_APP => "exit_app",
        SETTINGS => "settings",
        _ => "",
    }
}

/// The home grid's own back message parameter (B on the home grid: ITEM_SELECTED with it, index 0); inside a page,
/// one of the records that close it.
pub const TEMP_EXIT_SCREEN: u32 = 0xde4d_21cb;

/// The borrowed Settings screen: our tile carries Settings' own app id, so the script launches the Settings
/// screen for it, and the text detour answers that screen's labels with our words while our page is open. Our label
/// at +4 tells our item from the real Settings tile in the grid, its grid index tells their records apart.
pub const SETTINGS: u32 = 0xa4fe_b6f7;
/// Back inside an app, and the app's own exit: with TEMP_EXIT_SCREEN, the records that close our page.
pub const EXIT: u32 = 0x728e_4b44;
pub const EXIT_APP: u32 = 0xf3d4_d121;
/// The Settings screen's labels (sixm `screen_texts`): the header and the line under it, the two rows, the section and
/// the plug-in row. The line under the header (STATUS_LABEL) is the store's status, shop.rs `PHONE_STATUS`.
pub const HEADER: u32 = 0x0c71_08c0;
pub const STATUS_LABEL: u32 = 0x8c61_189d;
/// Row 1 ("Shop", the stock Ringtone row that opens the list page) and the first plug-in row.
pub const ROW1_LABEL: u32 = 0x2680_6143;
pub const PLUGIN_LABEL: u32 = 0x22d8_a919;
/// The header shows the player's name, not HEADER (runs E1, E2b: 0x49B643BB, "Lucia"; HEADER never asked). Ober
/// Driver overwrites these two labels as the Settings header (mod survey). Answered while our page is open.
pub const NAME_LABELS: [u32; 2] = [0x3e22_3e66, 0x49b6_43bb];
pub const WORDS: [(u32, &[u8]); 7] = [
    (HEADER, b"Drone Store\0"),
    (0xbf03_bca5, b"Order status\0"),
    (ROW1_LABEL, b"Shop\0"),
    (0x4e69_2a09, b"LarpFPV\0"),
    (PLUGIN_LABEL, b"FPV drone\0"),
    (NAME_LABELS[0], b"Drone Store\0"),
    (NAME_LABELS[1], b"Drone Store\0"),
];
/// The six Settings labels that must have the game's text before any is answered (the start check).
pub const CHECKED: [u32; 6] = [HEADER, STATUS_LABEL, WORDS[1].0, WORDS[2].0, WORDS[3].0, WORDS[4].0];
/// Row 1's text while the list is off for the session.
pub const UNAVAILABLE: &[u8] = b"Store unavailable\0";

/// The Settings data object's fields the script notifies, from the object (gamemodes 0x08BD45, `FADDR n` is +8+n):
/// +0x38, +0x40 (the player character's name label, not HEADER: run E2's "Lucia"), +0x44 STATUS_LABEL, the flags
/// +0x48..+0x56 (each written and notified only when it changes), +0x58 the plug-in label (at build), +0x68.
pub const SETTINGS_NOTIFIED: [usize; 12] = [0x38, 0x40, 0x44, 0x48, 0x4a, 0x4e, 0x50, 0x51, 0x52, 0x56, 0x58, 0x68];

/// Whether `o` holds the two constant labels the script writes into the Settings object: STATUS_LABEL at +0x44
/// (gamemodes 0x08BDF9) and the plug-in label at +0x58 (sixm's own check). Its class is the caller's to check.
pub fn settings_labels(o: usize, rd32: &impl Fn(usize) -> Option<u32>) -> bool {
    o % 8 == 0 && rd32(o + 0x44) == Some(STATUS_LABEL) && rd32(o + 0x58) == Some(PLUGIN_LABEL)
}

/// The Settings object a script notify of `field` belongs to, if any.
pub fn settings_base(field: usize, rd32: &impl Fn(usize) -> Option<u32>) -> Option<usize> {
    SETTINGS_NOTIFIED.iter().filter_map(|&off| field.checked_sub(off)).find(|&o| settings_labels(o, rd32))
}

/// Whether a grid item (its id and label) is our tile: Settings' id with our label.
pub fn our_item(id: u32, label: u32) -> bool {
    id == SETTINGS && label == LABEL
}

/// A record about our tile: Settings' id at our grid index (`our`: None while no tile of ours is known on the grid).
pub fn is_ours(e: &Entry, our: Option<u32>) -> bool {
    e.param == SETTINGS && our == Some(e.index)
}

/// The page state both threads share as one atomic: even, the grid (no page of ours); odd, our page is open. Every
/// transition adds one, so the value is also the page's generation.
pub fn open(state: u32) -> bool {
    state & 1 == 1
}

/// The tick's close (the phone was put away): the next state, if a page is open.
pub fn close(state: u32) -> Option<u32> {
    open(state).then(|| state.wrapping_add(1))
}

/// Whether a press captured in page `press` is still to act on: that page is the one open now.
pub fn press_due(press: u32, state: u32) -> bool {
    open(state) && press == state
}

/// A captured press for the tick, one atomic word: the page state it came in, whether on the list page, a bit that
/// says it is a press (so the tick takes it with one swap to 0), its row.
pub fn press_word(state: u32, list: bool, row: u32) -> u64 {
    u64::from(state) << 32 | u64::from(list) << 31 | 1 << 30 | u64::from(row & 0x3fff_ffff)
}

/// The press in a word the tick swapped out, None for 0 (no press since the last swap).
pub fn press_of(w: u64) -> Option<(u32, bool, u32)> {
    (w >> 30 & 1 == 1).then(|| ((w >> 32) as u32, w >> 31 & 1 == 1, w as u32 & 0x3fff_ffff))
}

/// Whether row 1 of the main page orders (the store's first row) instead of opening the list page: with `nolist`, or
/// with the list off since before this launch (`off_at`: the launch count when it went off). In the launch it went
/// off in, row 1 still reads "Shop" on screen, so its press only gets the notice.
pub fn row1_orders(nolist: bool, off_at: Option<u32>, launch: u32) -> bool {
    nolist || off_at.is_some_and(|a| a < launch)
}

/// Row 1's press on the Settings main page (ITEM_SELECTED, index LIST_ROW, run E1): the script opens its list page.
pub const LIST_OPEN: u32 = 0x9493_ef99;
pub const LIST_ROW: u32 = 1;
/// The list page's texts (shop.rs PHONE_ROWS, checked in the live code) and the most rows the store has.
pub const LIST_TEXTS: usize = 6;
pub const LIST_ROWS: usize = 2;
/// Our labels for the list rows: two per text (banks a and b), so every refill changes a row's label and the UI,
/// which redraws a row only when its label changes, shows it.
pub const LIST_LABELS: [[u32; LIST_TEXTS]; 2] = {
    use zrox_rt::hash::joaat;
    [
        [joaat("larpfpv_store_a0"), joaat("larpfpv_store_a1"), joaat("larpfpv_store_a2"), joaat("larpfpv_store_a3"), joaat("larpfpv_store_a4"), joaat("larpfpv_store_a5")],
        [joaat("larpfpv_store_b0"), joaat("larpfpv_store_b1"), joaat("larpfpv_store_b2"), joaat("larpfpv_store_b3"), joaat("larpfpv_store_b4"), joaat("larpfpv_store_b5")],
    ]
};

/// The text index a label of ours stands for.
pub fn list_text(label: u32) -> Option<usize> {
    LIST_LABELS.iter().find_map(|bank| bank.iter().position(|&l| l == label))
}

/// The store's rows as the tick publishes them for the detour: the count in the low byte, each row's text index in
/// the bytes above it.
pub fn pack_rows(rows: &[usize]) -> u32 {
    rows.iter().take(LIST_ROWS).enumerate().fold(rows.len().min(LIST_ROWS) as u32, |w, (i, &t)| w | (t as u32 & 0xff) << (8 * (i + 1)))
}

pub fn unpack_rows(w: u32) -> (u32, [usize; LIST_ROWS]) {
    let text = |i: u32| ((w >> (8 * (i + 1))) as usize & 0xff).min(LIST_TEXTS - 1);
    ((w & 0xff).min(LIST_ROWS as u32), [text(0), text(1)])
}

/// What the list page shows: the stock row count (our rows stay within it), how many rows of ours, in which label
/// bank, and their texts (`pack_rows`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub stock: u32,
    pub n: u32,
    pub bank: usize,
    pub rows: u32,
}

impl Shown {
    /// The first fill of a stock list of `stock` rows with `want`: None if either is empty.
    pub fn first(stock: u32, want: u32) -> Option<Shown> {
        let n = unpack_rows(want).0.min(stock);
        (n > 0).then_some(Shown { stock, n, bank: 0, rows: want })
    }

    /// The refill for `want` (the count recomputed, within the stock rows; the other bank): None when the rows are
    /// the same and no redraw is asked (`force`), or there are none.
    pub fn refill(&self, want: u32, force: bool) -> Option<Shown> {
        let n = unpack_rows(want).0.min(self.stock);
        (n > 0 && (force || want != self.rows)).then_some(Shown { n, bank: 1 - (self.bank & 1), rows: want, ..*self })
    }

    /// The label row `row` gets.
    pub fn label(&self, row: u32) -> u32 {
        LIST_LABELS[self.bank & 1][unpack_rows(self.rows).1[(row as usize).min(LIST_ROWS - 1)]]
    }
}

/// One change of the list's count, in the order the UI must hear it: the count to write, then the row told as
/// removed (from the end), or one more told as appended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resize {
    Removed(u32),
    Appended,
}

pub fn resize(from: u32, to: u32) -> impl Iterator<Item = (u32, Resize)> {
    (to..from).rev().map(move |i| (to, Resize::Removed(i))).chain((from..to).map(|i| (i + 1, Resize::Appended)))
}

/// What the peek detour does with a record (`Page::step`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Pass,
    /// The focus moved onto our tile.
    OursFocused,
    /// Our tile was launched: our page opens; the record goes to the script as it is, which opens Settings.
    Open,
    /// A Settings tile that is not ours was launched: stock words.
    Stock,
    /// A press inside our page: the type in the caller's copy is zeroed, so the script ignores and pops it.
    Capture,
    /// The captured record peeked again: zeroed again, not a new press.
    Again,
    /// Back or exit inside our page: it closes.
    Close,
    /// Row 1 on our main page, the list usable: the record goes to the script, which opens its list page.
    ListOpen,
    /// Back (any of the exits) on the list page: the script goes back to the main page and clears its list.
    ListBack,
    /// A focus on the list page: the first one fills it.
    ListFocus,
    /// A record inside our page of a kind that is neither a focus nor a selection (`Page::inside`): zeroed like a
    /// capture, but not a press.
    Drop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Other,
    Ours,
    Settings,
}

/// The peek detour's page machine: the grid (with which Settings tile has the focus), or our page open.
pub struct Page {
    /// As `open`; the caller loads it from the shared atomic before each step and publishes a change. Opening and
    /// closing add one, the list page's opening and leaving two (a new generation, still open).
    pub state: u32,
    /// Our page is on its list page.
    pub list: bool,
    /// Set by the caller before each step: row 1 may open the list page now (else its press is captured).
    pub list_ok: bool,
    focus: Focus,
    /// The last record and what was done with it: a record peeked twice is acted on once.
    last: Option<([u8; 24], Act)>,
}

impl Page {
    pub const fn new() -> Self {
        Page { state: 0, list: false, list_ok: false, focus: Focus::Other, last: None }
    }

    /// One CELLPHONE record the peek returned (`our`: our tile's grid index, None when nothing may be ours).
    pub fn step(&mut self, b: &[u8; 24], our: Option<u32>) -> Act {
        if !open(self.state) {
            self.list = false; // closed by the tick (phone away) since the last step
        }
        if let Some((last, act)) = self.last {
            if last == *b {
                return if matches!(act, Act::Capture | Act::Again | Act::Drop) { Act::Again } else { Act::Pass };
            }
        }
        let e = decode(b);
        let act = if open(self.state) { self.inside(&e) } else { self.grid(&e, our) };
        self.state = self.state.wrapping_add(match act {
            Act::Open | Act::Close => 1,
            Act::ListOpen | Act::ListBack => 2,
            _ => 0,
        });
        match act {
            Act::ListOpen => self.list = true,
            Act::ListBack | Act::Close => self.list = false,
            _ => {}
        }
        self.last = Some((*b, act));
        act
    }

    fn inside(&self, e: &Entry) -> Act {
        match (e.kind, e.param) {
            // Any exit on the list page counts as back: wrongly back on the grid loses one captured press there, wrongly
            // closed would let the main page's presses reach the real settings.
            (ITEM_SELECTED, EXIT | TEMP_EXIT_SCREEN | EXIT_APP) if self.list => Act::ListBack,
            (ITEM_SELECTED, EXIT | TEMP_EXIT_SCREEN | EXIT_APP) => Act::Close,
            (ITEM_SELECTED, LIST_OPEN) if !self.list && e.index == LIST_ROW && self.list_ok => Act::ListOpen,
            (ITEM_SELECTED, _) => Act::Capture,
            (ITEM_FOCUSED, _) if self.list => Act::ListFocus,
            // The script's other delegates may act on a Settings row (none seen in runs E1, E2b); NAVIGATED is its
            // navigation (it plays the navigation sound).
            (ITEM_FOCUSED | ITEM_UNFOCUSED | NAVIGATED, _) => Act::Pass,
            _ => Act::Drop,
        }
    }

    fn grid(&mut self, e: &Entry, our: Option<u32>) -> Act {
        let ours = is_ours(e, our);
        match e.kind {
            ITEM_FOCUSED => {
                let was = core::mem::replace(&mut self.focus, if ours { Focus::Ours } else if e.param == SETTINGS { Focus::Settings } else { Focus::Other });
                if ours && was != Focus::Ours { Act::OursFocused } else { Act::Pass }
            }
            ITEM_UNFOCUSED if e.param == SETTINGS && ours == (self.focus == Focus::Ours) => {
                self.focus = Focus::Other;
                Act::Pass
            }
            ITEM_SELECTED => match (e.param, self.focus) {
                (LAUNCH_FOCUSED_APP, Focus::Ours) if our.is_some() => Act::Open,
                (LAUNCH_FOCUSED_APP, Focus::Ours | Focus::Settings) => Act::Stock,
                (SETTINGS, _) if ours => Act::Open,
                (SETTINGS, _) => Act::Stock,
                _ => Act::Pass,
            },
            _ => Act::Pass,
        }
    }
}

pub fn in_nursery(addr: usize, start: usize) -> bool {
    start != 0 && addr >= start && addr - start < NURSERY_SIZE
}


/// The grid header is sane: 0 < count <= room <= MAX_GRID, count <= length <= MAX_GRID.
pub fn grid_ok(count: u32, length: u32, room: u32) -> bool {
    count > 0 && count <= room && room <= MAX_GRID && count <= length && length <= MAX_GRID
}
pub const MAX_GRID: u32 = 64;

/// The grid element to clone: the last one with a stock icon whose wrapper class has no constructor or value-type
/// flags (`& 0x405C`, VISE's mask; the run's wrappers had 0xC0002). Elements: (wrapper class flags, icon key).
pub fn pick_template(items: &[(u32, u64)]) -> Option<usize> {
    items.iter().rposition(|&(flags, icon)| flags & 0x405c == 0 && icon != 0)
}

/// Stage D: our text label (answered by the text-lookup detour) and its text, the same in every language; the tile's
/// picture, the game's own drone-racing contact picture `CONTACT_DRONE_RACING` (128x128 in data/ttdb/ui/ttdb_ui.ttpf,
/// key = MurmurHash3 x64 low half of the lower-cased name, like the stock `APP_ICON_*`).
pub const LABEL: u32 = zrox_rt::hash::joaat("larpfpv_ct_drone_store");
pub const NAME: &[u8] = b"Drone Store\0";
pub const ICON: u64 = 0xda7a_628a_a3eb_7ace;

/// When to write our name: the peek after the one that returned the focus of our tile (the script's focus handler,
/// which hides the name of an id it does not know, runs in between), once per focus entry, and only while the grid it
/// was focused in stands (same append count, no clear since).
#[derive(Default)]
pub struct Name {
    pending: Option<u32>,
}

impl Name {
    /// At each CELLPHONE peek, before the entry it returns: whether to write the name now.
    pub fn due(&mut self, appends: u32, cleared: bool) -> bool {
        self.pending.take().is_some_and(|a| a == appends && !cleared)
    }

    /// The entry this peek returned (`ours`: it is about our tile; `appends`: the home grid's append count now).
    pub fn entry(&mut self, e: &Entry, ours: bool, appends: u32) {
        match e.kind {
            ITEM_FOCUSED => self.pending = ours.then_some(appends),
            ITEM_UNFOCUSED if ours => self.pending = None,
            _ => {}
        }
    }
}

/// The item's field bytes from +8: the object is 0x20 bytes with its 8-byte class pointer (run phoneB's items lie
/// 0x20 apart).
pub const FIELDS: usize = 0x18;

/// `new` allocates `u16 [class + 0x70] + 8` bytes, 8-aligned (0x145369255). The instance sizes (class + 0x70) the
/// append was verified against: the item's exactly FIELDS (the bytes it reads and writes from +8); the wrapper's at
/// least 0xC (item reference +8..+0x10, 32-bit word +0x10..+0x14) and at most 0x10 (run phoneB's wrappers lie 0x18
/// apart, which every size 0xC..=0x10 gives, so the run does not single one out).
pub fn sizes_ok(item: u16, wrapper: u16) -> bool {
    item == FIELDS as u16 && (0x0c..=0x10).contains(&wrapper)
}

/// Fills in a row whose append was refused for a lasting reason before the store counts as unreachable.
pub const REFUSALS_OFF: u32 = 3;

/// Lasting refusals in a row (a wrong class, no usable template, the size gate, a full grid: `Stop::Skip`). A fill
/// with our tile on the grid (landed, or already there) starts the count again; a retry, a clear, a stale fill or a
/// young home are not fed in and leave it as it is.
#[derive(Default)]
pub struct Refusals(u32);

impl Refusals {
    /// One more refused fill: whether that makes REFUSALS_OFF in a row.
    pub fn refused(&mut self) -> bool {
        self.0 += 1;
        self.0 >= REFUSALS_OFF
    }

    pub fn on_grid(&mut self) {
        self.0 = 0;
    }
}

/// Our item's field bytes: the template's with Settings' id, our label at +4 and our picture at +8, no badge,
/// enabled, no pulse.
pub fn our_fields(template: [u8; FIELDS]) -> [u8; FIELDS] {
    let mut f = template;
    f[..4].copy_from_slice(&SETTINGS.to_le_bytes());
    f[4..8].copy_from_slice(&LABEL.to_le_bytes());
    f[8..0x10].copy_from_slice(&ICON.to_le_bytes());
    (f[0x10], f[0x11], f[0x12]) = (0, 1, 0);
    f
}

/// The game's reference-store barrier, as the array store does it (0x143DFDC18..0x143DFDC67): a value in the 2 MB
/// young region stored into a slot within 16 MB of the card base marks the slot's 512-byte card. The card index.
pub fn card(slot: usize, value: usize, young: usize, base: usize) -> Option<usize> {
    let young_value = value >= young && value - young <= NURSERY_SIZE - 1;
    (young_value && slot >= base && slot - base < 0x100_0000).then(|| (slot - base) >> 9)
}

/// Ticks the appended count must stay still before the fill counts as over, and the most a fill may be old.
pub const SETTLE_TICKS: u32 = 2;
pub const STALE_TICKS: u32 = 30;

/// What to do at a CELLPHONE peek.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    Append,
    /// The last append is more than STALE_TICKS old: its home address is too old to use.
    Missed,
    /// The grid was cleared after the fill's last append: nothing to add to.
    Cleared,
}

/// When the grid's fill is over: no append to the home grid for SETTLE_TICKS mod ticks since the last one (the fill
/// is one script call: register, clear, the tiles' appends, the header text), so the script's own fill is complete.
/// Ages count from `last`, the tick the appended detour recorded with the home address. A fill is acted on until
/// `done` (an append that must wait for a later peek leaves it pending); one older than STALE_TICKS, or followed by
/// a clear, is dropped.
#[derive(Default)]
pub struct Fill {
    appends: u32,
    handled: u32,
    noted: u32,
}

impl Fill {
    /// `appends`: the home grid's append count; `last`: the tick of the last one; `cleared`: a clear of the home grid
    /// came after it.
    pub fn step(&mut self, appends: u32, last: u32, cleared: bool, tick: u32) -> Step {
        self.appends = appends;
        if appends == self.handled {
            return Step::Wait;
        }
        let age = tick.wrapping_sub(last);
        let drop = if cleared {
            Step::Cleared
        } else if age > STALE_TICKS {
            Step::Missed
        } else {
            return if age < SETTLE_TICKS { Step::Wait } else { Step::Append };
        };
        self.handled = appends;
        drop
    }

    /// The current fill is dealt with (landed, skipped or off).
    pub fn done(&mut self) {
        self.handled = self.appends;
    }

    /// True once per fill: whether to log that its append has to wait.
    pub fn first_retry(&mut self) -> bool {
        let first = self.noted != self.appends;
        self.noted = self.appends;
        first
    }
}

/// Ticks between two `our tile focused` (or `selected`) lines: the focus event can repeat on every binding update.
pub const LOG_GAP: u32 = 60;

/// Whether a rate-limited line may go out at `tick` (`last`: when the previous one did).
pub fn due(last: &mut Option<u32>, tick: u32) -> bool {
    if last.is_some_and(|t| tick.wrapping_sub(t) < LOG_GAP) {
        return false;
    }
    *last = Some(tick);
    true
}
#[cfg(not(test))]
pub use live::{configure, tick, tile_available};

#[cfg(not(test))]
mod live {
    use super::*;
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::cell::UnsafeCell;
    use core::ffi::c_void;
    use core::ptr::read_volatile;
    use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::{AcqRel, Acquire, Relaxed, Release}};

    use zrox::{hooks, log, Game};
    use zrox_rt::layout::game::{LOCK_ENTER, LOCK_LEAVE, SUPPORTED};
    use zrox_rt::link::game_addr;

    /// _GET_MOBILE_PHONE_STATE_FOR_PED and _IS_PED_MOBILE_PHONE_ACTIVE: shop.rs's phone watch (`shop::phone_out`), which
    /// closes our page when the phone is put away, needs both (as in shop.rs `game_side`).
    const PHONE_STATE: (u64, usize) = (0xa056_7ffc_02a3_0d36, 0x04c1_35f0); // Ped -> int
    const PHONE_ACTIVE: (u64, usize) = (0x7030_af24_5d52_aa90, 0x04c1_8200); // Ped -> BOOL
    /// `new(out, class)`, the script heap's object allocator, and the array store (with its reference barrier).
    const NEW: (u32, &[u8]) = (0x007c_d470, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d, 0x5c, 0x24, 0x28, 0x48, 0x89, 0xce, 0x48, 0x89, 0xd7]);
    const ARRAY_STORE: (u32, &[u8]) = (0x03df_dbb0, &[0x4c, 0x8b, 0x49, 0x20, 0x48, 0x89, 0xc8, 0x45, 0x8b, 0x51, 0x6c, 0x41, 0xf6, 0xc2, 0x1c, 0x74, 0x50]);
    /// The array store's barrier for a reference element: the young start (0x14ABCE178), the card base (0x14ABCE1E8),
    /// the 16 MB window and the card table (0x14ABCE1F8).
    const BARRIER: (u32, &[u8]) = (0x03df_dc18, &[
        0x48, 0x8b, 0x15, 0x59, 0x05, 0xdd, 0x06, 0x4c, 0x8d, 0x8a, 0xff, 0xff, 0x1f, 0x00, 0x4c, 0x39, 0xc2, 0x0f, 0x96, 0xc2, 0x4d, 0x39, 0xc1,
        0x41, 0x0f, 0x93, 0xc0, 0x41, 0x20, 0xd0, 0x41, 0x80, 0xf8, 0x01, 0x75, 0x67, 0x48, 0x8d, 0x44, 0xc8, 0x28, 0x48, 0x2b, 0x05, 0xa0, 0x05,
        0xdd, 0x06, 0x0f, 0x92, 0xc1, 0x48, 0x3d, 0x00, 0x00, 0x00, 0x01, 0x0f, 0x93, 0xc2, 0x08, 0xca, 0x75, 0x4b, 0x48, 0x8b, 0x0d, 0x99, 0x05,
        0xdd, 0x06, 0x48, 0xc1, 0xe8, 0x09, 0xc6, 0x04, 0x01, 0x01,
    ]);
    const NURSERY_START: u32 = 0x0abc_e178;
    const CARD_BASE: u32 = 0x0abc_e1e8;
    const CARDS: u32 = 0x0abc_e1f8;
    /// _EVENTS_UI_NOTIFY_ARRAY_APPENDED and _EVENTS_UI_NOTIFY_FIELD_CHANGED: (hash, handler RVA).
    const NOTIFY_APPENDED: (u64, usize) = (0xbda2_d65c_b47b_15be, 0x044c_c7c0);
    const NOTIFY_FIELD: (u64, usize) = (0x635b_9dbe_c306_df1d, 0x044c_c9a0);
    /// The text lock: both callers of the text lookup (0x140B85CFB, 0x140C3F5D9: `lea r14, [lock]`, then LOCK_ENTER)
    /// hold it around it, so the lookup's detour goes in under it, with no thread inside.
    const TEXT_LOCK_SITES: [(u32, [u8; 7]); 2] = [
        (0x00b8_5cfb, [0x4c, 0x8d, 0x35, 0xb6, 0xe7, 0xfb, 0x09]),
        (0x00c3_f5d9, [0x4c, 0x8d, 0x35, 0xd8, 0x4e, 0xf0, 0x09]),
    ];
    const TEXT_LOCK: u32 = 0x0ab4_44b8;
    /// The table id VISE's TextHook reports for a label it answers (`text_any_table`).
    const TEXT_ANY_TABLE: u64 = 0xffff_fffe_a5b6_7fd4;
    /// The table-handle setter `(handle*, new, 0)` the lookup calls on its found path (0x14375829E): releases the old
    /// handle, stores the new one, and takes no reference when the new one is the default handle at DEFAULT_TABLE
    /// (which the text system's init sets to TEXT_ANY_TABLE through this same setter, 0x14375E101).
    const TABLE_SET: (u32, &[u8]) = (0x009b_30d0, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40, 0x4c, 0x8b, 0x39, 0x48, 0x89, 0xd6, 0x48, 0x89, 0xcf]);
    const DEFAULT_TABLE: u32 = 0x0ab4_44d8;
    /// PAD::SET_CONTROL_VALUE_NEXT_FRAME (control, action, value) -> BOOL with the menu's cancel, as Ober Driver puts
    /// the phone away. Only for a page whose presses can no longer be captured.
    const CANCEL: (u64, usize) = (0x045c_4fa1_175d_a798, 0x04bd_5e70);
    const MENU_CANCEL: u32 = zrox_rt::hash::joaat("input_game_menu_cancel");
    const CANCELS: u32 = 10;
    /// The Settings data object's class type, its list's (at +0x90), the list storage's and the list item's (sixm
    /// `game_home.rs`); the object is told by its labels (`settings_labels`), the item keeps its label at +0x10.
    const SETTINGS_TYPE: u32 = 0x4503_d726;
    const LIST_TYPE: u32 = 0x847b_8fc4;
    const STORAGE_TYPE: u32 = 0xe4bf_15e8;
    const LIST_ITEM_TYPE: u32 = 0x4b8d_3a8d;
    const SETTINGS_LIST: usize = 0x90;
    const ITEM_LABEL: usize = 0x10;
    /// The field notify's handler from its entry through its call of the notify implementation: the UI lock
    /// (`lea rdi, [0x14AAD44E0]; call 0x140004B40`) is taken before the call, and rcx is the field address
    /// (`mov rax, [rsi]; mov rcx, [rax]`). The call at FIELD_CALL (`E8 47 B5 04 FD`) is redirected to `h_field`.
    const FIELD_HANDLER: (u32, &[u8]) = (0x044c_c9a0, &[
        0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xce, 0x78, 0x28, 0x48, 0x8d, 0x3d, 0x2a, 0x7b, 0x60, 0x06,
        0x48, 0x89, 0xf9, 0xe8, 0x82, 0x81, 0xb3, 0xfb, 0x48, 0x8b, 0x06, 0x48, 0x8b, 0x08, 0xe8, 0x47, 0xb5, 0x04, 0xfd,
    ]);
    const FIELD_CALL: u32 = 0x044c_c9c4;
    /// The field notify implementation `(field)` (sixm checks the same bytes).
    const FIELD_IMPL: (u32, &[u8]) = (0x0151_7f10, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xce, 0xe8]);
    /// The list's removed notify `(field, index)` (sixm `NOTIFY_REMOVED`), called with the UI lock held.
    const REMOVED: (u32, &[u8]) = (0x05e5_26e0, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x68, 0x89, 0xd6, 0x48, 0x8d, 0x54, 0x24, 0x28, 0x48, 0xc7, 0x02, 0x00, 0x00, 0x00, 0x00]);
    const _: () = assert!(LIST_TEXTS == crate::shop::PHONE_ROWS.len());
    /// Settings-object lines per page, and how long the page mark waits for the header's lookup.
    const FIELD_LINES_MAX: u32 = 4;
    const HEADER_WAIT_MS: u64 = 3000;
    const NO_INDEX: u32 = u32::MAX;

    struct Hook {
        name: &'static str,
        rva: u32,
        bytes: &'static [u8],
        f: *const c_void,
        orig: &'static AtomicUsize,
    }
    static ORIG: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];

    /// The tile and the page are on: the one flag both the tick and the detours follow (set by `configure`, confirmed
    /// by `start`, cleared for the session by an unsafe state). BUSY: a detour is in the tile's code (also keeps our
    /// own append and notifies out of our detours); TICK counts mod ticks for `Fill`.
    static TILE: AtomicBool = AtomicBool::new(false);
    /// TILE is final for the session: `configure` left it off, or `start` has run (before that TILE is only the wish).
    static DECIDED: AtomicBool = AtomicBool::new(false);
    static BUSY: AtomicBool = AtomicBool::new(false);
    static TICK: AtomicU32 = AtomicU32::new(0);
    /// Stage D: the name under the grid and our label (its text detour is in and no check failed).
    static NAME_ON: AtomicBool = AtomicBool::new(false);
    /// The class instance sizes were logged (once per session, when the gate first passes).
    static SIZES_SAID: AtomicBool = AtomicBool::new(false);
    static APPENDS: AtomicU32 = AtomicU32::new(0);
    /// The home grid's last event: the tick of its last append, and whether a clear came after it (`Fill`).
    static APPEND_TICK: AtomicU32 = AtomicU32::new(0);
    static CLEARED: AtomicBool = AtomicBool::new(false);
    static GRID_HOME: AtomicUsize = AtomicUsize::new(0);

    /// PAGE: the page state (`open`), shared by the peek detour, the text detour and the tick. OUR_INDEX: our tile's
    /// grid index, NO_INDEX from a change of the grid until our tile is on it again.
    static PAGE: AtomicU32 = AtomicU32::new(0);
    static OUR_INDEX: AtomicU32 = AtomicU32::new(NO_INDEX);
    /// The six Settings labels are the game's (checked with the phone out): only then are they answered.
    static WORDS_ON: AtomicBool = AtomicBool::new(false);
    /// A failure while the page was open: nothing is ours any more, the phone is asked away, the tile goes off at
    /// the page's close (`cleanup`).
    static FAILED: AtomicBool = AtomicBool::new(false);
    /// The last captured press for the tick (`press_word`, 0: none) and its parameter. The parameter is stored first
    /// but may be a later press's when two come within nanoseconds; only row 1's LIST_OPEN check and logs read it.
    static PRESS: AtomicU64 = AtomicU64::new(0);
    static PRESS_PARAM: AtomicU32 = AtomicU32::new(0);
    static LAUNCHES: AtomicU32 = AtomicU32::new(0);
    static CLOSES: AtomicU32 = AtomicU32::new(0);
    /// The status line's entry (shop.rs `phone_status`), set by the tick.
    static STATUS: AtomicUsize = AtomicUsize::new(0);
    /// The page state whose header was first answered (the `page` mark).
    static HEADER_AT: AtomicU32 = AtomicU32::new(0);
    /// For the tick's marks: the focus moved onto our tile; a Settings tile not ours was launched.
    static MARK_OURS: AtomicBool = AtomicBool::new(false);
    static MARK_STOCK: AtomicBool = AtomicBool::new(false);
    /// The list page: NOLIST (`nolist`, D3: the order on main-page row 1); LIST_OFF, the list cannot be used this
    /// session (a start check, or a failure on it).
    static NOLIST: AtomicBool = AtomicBool::new(false);
    static LIST_OFF: AtomicBool = AtomicBool::new(false);
    /// LAUNCHES when the list went off (`row1_orders`); NO_INDEX until then.
    static LIST_OFF_AT: AtomicU32 = AtomicU32::new(NO_INDEX);
    /// The Settings object a field notify showed in this page (forgotten at each launch: the screen builds a new one),
    /// checked again before any use. FIELD_LINES: its log lines left in this page.
    static SETTINGS_AT: AtomicUsize = AtomicUsize::new(0);
    static FIELD_LINES: AtomicU32 = AtomicU32::new(FIELD_LINES_MAX);
    /// The store's rows for the list (`pack_rows`, the tick publishes); REFILL: redraw them after a press.
    static ROWS_WANT: AtomicU32 = AtomicU32::new(0);
    static REFILL: AtomicBool = AtomicBool::new(false);
    /// For the tick: the page state our rows were filled in (NO_INDEX: none shown), fills, refills, backs to the main
    /// page, a list failure to tell the player.
    static LIST_SHOWN: AtomicU32 = AtomicU32::new(NO_INDEX);
    static LIST_FILLS: AtomicU32 = AtomicU32::new(0);
    static REFILLS: AtomicU32 = AtomicU32::new(0);
    static LIST_BACKS: AtomicU32 = AtomicU32::new(0);
    static LIST_NOTICE: AtomicBool = AtomicBool::new(false);

    /// The tick's own state: `marks` (SHOT lines for the runner), `done=<n>`, whether the six Settings labels were
    /// decided, and what the tick last saw of the page, the closes and the list.
    struct State {
        started: bool,
        marks: bool,
        done_pages: Option<u32>,
        done_said: bool,
        words: Option<bool>,
        page_seen: u32,
        page_since: u64,
        page_marked: bool,
        closes: u32,
        cancels: u32,
        list_fills: u32,
        list_backs: u32,
        /// After a list press: the REFILLS count whose arrival is marked `refilled`.
        refill_at: Option<u32>,
    }

    struct Slot(UnsafeCell<Option<State>>);
    unsafe impl Sync for Slot {}
    static STATE: Slot = Slot(UnsafeCell::new(None));

    fn state() -> &'static mut Option<State> {
        // SAFETY: home thread only.
        unsafe { &mut *STATE.0.get() }
    }

    fn readable(addr: usize, len: usize) -> bool {
        addr != 0 && zrox_rt::sys::query(addr).is_some_and(|r| r.readable() && addr + len <= r.base + r.size)
    }

    fn rd<T: Copy>(addr: usize) -> Option<T> {
        // SAFETY: the OS reports the whole range readable.
        readable(addr, core::mem::size_of::<T>()).then(|| unsafe { read_volatile(addr as *const T) })
    }

    fn code_is(rva: u32, bytes: &[u8]) -> bool {
        // SAFETY: inside the mapped game image (the patcher only links this mod into 1.0.2.1).
        (0..bytes.len()).all(|i| unsafe { read_volatile((game_addr(rva) + i) as *const u8) } == bytes[i])
    }

    /// The class type of the object at `obj` (class pointer at +0, type at class+0x18).
    fn class_type(obj: usize) -> Option<u32> {
        rd::<usize>(obj).and_then(|c| rd::<u32>(c + 0x18))
    }

    /// Reads FPVHOST_PHONE_APP once while the mod registers (after shop::configure): inert with the shop off.
    pub fn configure() {
        let v = zrox_rt::win32::env_var("FPVHOST_PHONE_APP").unwrap_or_default();
        let words: Vec<&str> = v.split(',').map(str::trim).filter(|w| !matches!(*w, "" | "0")).collect();
        let has = |w: &str| words.contains(&w);
        let tile = crate::shop::active() && !has("notile");
        DECIDED.store(!tile, Relaxed);
        if !tile {
            return;
        }
        log!("larp-fpv: phoneapp: on ({}): the Drone Store tile borrows the Settings screen", v.trim());
        TILE.store(true, Relaxed);
        NOLIST.store(has("nolist"), Relaxed);
        if has("nofield") && !has("nolist") {
            list_off("nofield: no field-notify redirect, so no Settings object");
        }
        *state() = Some(State {
            started: false,
            marks: has("marks"),
            done_pages: words.iter().filter_map(|w| w.strip_prefix("done=")).find_map(|n| n.parse::<u32>().ok()),
            done_said: false,
            words: None,
            page_seen: 0,
            page_since: 0,
            page_marked: false,
            closes: 0,
            cancels: 0,
            list_fills: 0,
            list_backs: 0,
            refill_at: None,
        });
    }

    /// Whether the Drone Store tile works this session: None until `start` has run (the first ticks), then true only
    /// with its checks passed and its detours in, false from configure (no tile) or any session-off on.
    pub fn tile_available() -> Option<bool> {
        DECIDED.load(Relaxed).then(|| TILE.load(Relaxed))
    }

    /// One mod tick (lib.rs).
    pub fn tick(game: &Game<'_>) {
        let Some(s) = state().as_mut() else { return };
        TICK.fetch_add(1, Relaxed);
        if !s.started {
            s.started = true;
            start(game);
            DECIDED.store(true, Relaxed);
        }
        page_tick(game, s);
    }

    /// The first tick: the checks and the detours.
    fn start(game: &Game<'_>) {
        TILE.store(false, Relaxed); // on again only once its detours are in
        let missing = [
            (!crate::peds::checked(game, NOTIFY_APPENDED), "NOTIFY_ARRAY_APPENDED handler"),
            (!crate::peds::checked(game, NOTIFY_FIELD), "NOTIFY_FIELD_CHANGED handler"),
            (!code_is(NEW.0, NEW.1), "new() bytes"),
            (!code_is(ARRAY_STORE.0, ARRAY_STORE.1), "array store bytes"),
            (!code_is(BARRIER.0, BARRIER.1), "array store barrier bytes"),
            // Without them a page is never closed by the phone going away.
            (!(crate::peds::checked(game, PHONE_STATE) && crate::peds::checked(game, PHONE_ACTIVE)), "phone state handlers"),
            (!crate::peds::checked(game, CANCEL), "SET_CONTROL_VALUE_NEXT_FRAME handler"),
            (!TEXT_LOCK_SITES.iter().all(|(rva, b)| code_is(*rva, b)), "text lock sites"),
            (!code_is(TABLE_SET.0, TABLE_SET.1), "table handle setter"),
        ];
        if let Some((_, what)) = missing.iter().find(|m| m.0) {
            log!("larp-fpv: phoneapp: tile off: {what} not as on 1.0.2.1");
            return;
        }
        // Our labels must be no labels of the game's (else it would read our texts there too); before the detour.
        if let Some(t) = game.text(LABEL) {
            log!("larp-fpv: phoneapp: tile off: label {LABEL:#010x} is the game's ({t:?})");
            return;
        }
        // The list labels too, list or not: the text detour answers them at all times.
        if let Some(l) = LIST_LABELS.iter().flatten().copied().find(|&l| game.text(l).is_some()) {
            log!("larp-fpv: phoneapp: tile off: our list label {l:#010x} is the game's ({:?})", game.text(l));
            return;
        }
        game.command_count(); // build Z-ROX's command index while the text handler's bytes are still the game's
        // The text handler can also run outside the script lock: a small residual race, as camera_guard accepts.
        if !zrox_rt::engine::script_locked(|| install_hooks(&[0, 1, 2])) {
            log!("larp-fpv: phoneapp: tile off: its detours are not in");
            return;
        }
        // The list page needs the Settings object, which the field redirect finds (decision D2, option 2).
        if !NOLIST.load(Relaxed) && !LIST_OFF.load(Relaxed) {
            // The script lock is the UI lock the handler takes before the call: no thread is inside it meanwhile.
            match zrox_rt::engine::script_locked(install_field) {
                Ok(()) => log!("larp-fpv: phoneapp: field redirect installed at {FIELD_CALL:#x} (call of {:#x})", FIELD_IMPL.0),
                Err(e) => list_off(&alloc::format!("the field redirect at {FIELD_CALL:#x} is not in ({e})")),
            }
        }
        if !NOLIST.load(Relaxed) && !code_is(REMOVED.0, REMOVED.1) {
            list_off("the list's removed-notify bytes at 0x145E526E0 are not as on 1.0.2.1");
        }
        // SAFETY: the game's own recursive lock functions (patcher-verified sites) on the lock checked above.
        let enter: extern "C" fn(usize) = unsafe { core::mem::transmute(game_addr(LOCK_ENTER.rva)) };
        let leave: extern "C" fn(usize) = unsafe { core::mem::transmute(game_addr(LOCK_LEAVE.rva)) };
        enter(game_addr(TEXT_LOCK));
        let name = install_hooks(&[3]);
        leave(game_addr(TEXT_LOCK));
        if !name {
            log!("larp-fpv: phoneapp: tile off: the text detour is not in");
            return;
        }
        NAME_ON.store(true, Relaxed);
        TILE.store(true, Relaxed);
        log!("larp-fpv: phoneapp: tile on: label {LABEL:#010x} reads {:?}; picture {ICON:#018x}", game.text(LABEL));
    }
    // --- Route A: the borrowed Settings screen ------------------------------------------------------------------

    fn our_index() -> Option<u32> {
        let i = OUR_INDEX.load(Relaxed);
        (i != NO_INDEX).then_some(i)
    }

    /// The one cleanup of a page, run by whoever moved PAGE from open to closed (the peek detour on back or exit,
    /// the tick on phone-away). The words are the game's again from that store on; nothing else was changed.
    fn cleanup(why: &str) {
        CLOSES.fetch_add(1, Release);
        log!("larp-fpv: phoneapp: page closed: {why}; the Settings labels are the game's again");
        if FAILED.load(Relaxed) && TILE.swap(false, Relaxed) {
            log!("larp-fpv: phoneapp: tile off: after the failure above; the detours pass through for the rest of the session");
        }
    }

    /// The list page cannot be used this session: row 1 is consumed with a notice in this launch, and orders (the
    /// store's first row, as with `nolist`) from the next launch on (the page itself stays).
    fn list_off(why: &str) {
        if !LIST_OFF.swap(true, Relaxed) {
            LIST_OFF_AT.store(LAUNCHES.load(Relaxed), Relaxed);
            log!("larp-fpv: phoneapp: list off: {why}; row 1 orders from the next launch on, as with nolist");
        }
    }

    fn row1_orders_now() -> bool {
        let at = LIST_OFF_AT.load(Relaxed);
        row1_orders(NOLIST.load(Relaxed), (at != NO_INDEX).then_some(at), LAUNCHES.load(Relaxed))
    }

    /// A failure in page mode. With the page open, it stays answered (and its presses captured where they can be)
    /// until it closes; nothing is ours any more and the tick asks the phone away; `cleanup` then switches the tile off.
    fn tile_off(why: &str) {
        if open(PAGE.load(Acquire)) {
            FAILED.store(true, Relaxed);
            log!("larp-fpv: phoneapp: {why}: the page stays until it closes (the phone is asked away), then the tile is off");
        } else {
            TILE.store(false, Relaxed);
            log!("larp-fpv: phoneapp: tile off: {why}; the detours pass through for the rest of the session");
        }
    }

    fn mark(s: &State, word: &str) {
        if s.marks {
            log!("larp-fpv: phoneapp: SHOT {word}");
        }
    }

    /// The page in the tick: the label check, the status line and the list's rows, the close on phone-away, the
    /// captured presses, marks, `done=`, and the phone asked away after a failure.
    fn page_tick(game: &Game<'_>, s: &mut State) {
        let now = game.now_ms();
        // The shop's watch, as of its previous tick (shop::tick runs after this one).
        let out = crate::shop::phone_out();
        if s.words.is_none() && TILE.load(Relaxed) {
            words_check(game, s, out == Some(true));
        }
        let state = PAGE.load(Acquire);
        if let (Some(false), Some(next)) = (out, close(state)) {
            if PAGE.compare_exchange(state, next, AcqRel, Acquire).is_ok() {
                cleanup("phone put away");
            }
        }
        let state = PAGE.load(Acquire);
        if state != s.page_seen {
            log!("larp-fpv: phoneapp: page {} -> {state} ({})", s.page_seen, if open(state) { "open" } else { "closed" });
            // The list page's opening and leaving are new generations of the same launch: one `page` mark per launch.
            if open(state) && !open(s.page_seen) {
                (s.page_since, s.page_marked) = (now, false);
            }
            s.page_seen = state;
            s.refill_at = None;
        }
        if let Some((from, list, row)) = press_of(PRESS.swap(0, Acquire)) {
            press(game, s, from, list, row, PRESS_PARAM.load(Relaxed), state);
        }
        publish_rows(game);
        if LIST_NOTICE.swap(false, Relaxed) {
            crate::shop::notice(game, "Drone Shop: the store list is not available this session. Press B to go back.");
        }
        let fills = LIST_FILLS.load(Acquire);
        if fills != s.list_fills {
            s.list_fills = fills;
            mark(s, "list");
        }
        if s.refill_at.is_some_and(|n| REFILLS.load(Acquire).wrapping_sub(n) < u32::MAX / 2) {
            s.refill_at = None;
            mark(s, "refilled");
        }
        let backs = LIST_BACKS.load(Acquire);
        if backs != s.list_backs {
            s.list_backs = backs;
            s.refill_at = None;
            mark(s, "main");
        }
        if MARK_OURS.swap(false, Relaxed) {
            mark(s, "grid-ours");
        }
        if MARK_STOCK.swap(false, Relaxed) {
            mark(s, "real-settings");
        }
        if open(state) && !s.page_marked {
            let asked = HEADER_AT.load(Relaxed) == state;
            if asked || now >= s.page_since + HEADER_WAIT_MS {
                s.page_marked = true;
                if !asked {
                    log!("larp-fpv: phoneapp: page {state}: the header was not asked within {HEADER_WAIT_MS} ms of the launch");
                }
                mark(s, "page");
            }
        }
        let closes = CLOSES.load(Acquire);
        if closes != s.closes {
            s.closes = closes;
            if out == Some(true) {
                mark(s, "grid-again");
            }
        }
        if let Some(n) = s.done_pages {
            if !s.done_said && closes >= n && out == Some(false) && !open(state) {
                s.done_said = true;
                log!("larp-fpv: phoneapp: DONE pages={n}");
            }
        }
        if FAILED.load(Relaxed) && open(state) && s.cancels < CANCELS {
            s.cancels += 1;
            ask_phone_away(game, s.cancels);
        }
    }

    /// The store's state for the page: the line under the header and the list's rows (the detour refills when they
    /// change). The entries are static, so this may change while a page shows them.
    fn publish_rows(game: &Game<'_>) {
        let st = crate::shop::state_now(game);
        STATUS.store(crate::shop::phone_status(st), Relaxed);
        ROWS_WANT.store(st.map_or(0, |st| pack_rows(crate::shop::phone_rows(st))), Relaxed);
    }

    /// A captured press of page `from` (on its list page or not), as the tick sees it with page `state` open now.
    fn press(game: &Game<'_>, s: &mut State, from: u32, list: bool, row: u32, param: u32, state: u32) {
        if !press_due(from, state) {
            log!("larp-fpv: phoneapp: row {row} press of page {from} dropped: page {state} now");
            return;
        }
        if list {
            mark(s, &alloc::format!("list-press-{row}"));
            if LIST_SHOWN.load(Relaxed) != from {
                log!("larp-fpv: phoneapp: row {row} pressed on the stock list page (param {param:#010x}): captured only, our rows are not on it");
                return;
            }
            log!("larp-fpv: phoneapp: row {row} pressed on List (param {param:#010x}): the store's row {row}");
            if let Some(why) = crate::shop::select_row(game, row as usize) {
                crate::shop::notice(game, &alloc::format!("Drone Shop: {why}"));
            }
            publish_rows(game);
            s.refill_at = Some(REFILLS.load(Acquire).wrapping_add(1));
            REFILL.store(true, Release);
            return;
        }
        mark(s, &alloc::format!("press-{row}"));
        match (row, param) {
            (LIST_ROW, LIST_OPEN) if row1_orders_now() => {
                log!("larp-fpv: phoneapp: row {row} pressed on Main (param {param:#010x}): nolist or list off, the store's row 0");
                if let Some(why) = crate::shop::select_row(game, 0) {
                    crate::shop::notice(game, &alloc::format!("Drone Shop: {why}"));
                }
            }
            (LIST_ROW, LIST_OPEN) => {
                log!("larp-fpv: phoneapp: row {row} pressed on Main (param {param:#010x}): the list cannot open (see the `kept from the script` line), consumed with a notice");
                crate::shop::notice(game, "Drone Shop: the store list is not available right now.");
            }
            _ => log!("larp-fpv: phoneapp: row {row} pressed on Main (param {param:#010x}): logged only"),
        }
    }

    /// The six Settings labels must be the game's (the phone UI's text may load only with the phone): decided as
    /// soon as all read, or with the phone out. Read through the text detour while it answers none of them.
    fn words_check(game: &Game<'_>, s: &mut State, phone_out: bool) {
        match CHECKED.iter().copied().find(|&l| game.text(l).is_none()) {
            None => {
                s.words = Some(true);
                WORDS_ON.store(true, Relaxed);
                log!("larp-fpv: phoneapp: page words on: the six Settings labels are the game's (header {:?}, line {:?})", game.text(HEADER), game.text(STATUS_LABEL));
            }
            Some(l) if phone_out => {
                s.words = Some(false);
                tile_off(&alloc::format!("Settings label {l:#010x} has no text of the game's with the phone out"));
            }
            Some(_) => {}
        }
    }

    /// Asks the phone away (the menu's cancel) after a failure in the page; `n`: the how-many-th time.
    fn ask_phone_away(game: &Game<'_>, n: u32) {
        if !crate::peds::checked(game, CANCEL) {
            return;
        }
        let mut a = zrox::commands::Args::new();
        a.i32(0).u32(MENU_CANCEL).f32(1.0);
        // SAFETY: (int control, Hash action, float value) -> BOOL; checked handler.
        let r = unsafe { game.call_by_hash(CANCEL.0, &a, 1) }.map(|r| r.bool());
        if n == 1 || n == CANCELS {
            log!("larp-fpv: phoneapp: phone asked away (menu cancel #{n}, {r:?}){}", if n == CANCELS { "; no more: the page closes when the phone is put away" } else { "" });
        }
    }

    // --- The detours -----------------------------------------------------------------------------------------------

    type Raw = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

    unsafe fn original(i: usize, a: usize, b: usize, c: usize, d: usize) -> usize {
        let f: Raw = core::mem::transmute(ORIG[i].load(Acquire));
        f(a, b, c, d)
    }

    /// Queue peek implementation (mgr, channel, out) -> bool in al.
    unsafe extern "system" fn h_peek(a: usize, b: usize, c: usize, d: usize) -> usize {
        let r = original(0, a, b, c, d);
        if b as u32 != CELLPHONE {
            return r;
        }
        // An open page keeps its records handled after a tile-off, until it closes.
        if (TILE.load(Relaxed) || open(PAGE.load(Relaxed))) && !BUSY.swap(true, Acquire) {
            tile_peek(r as u8 != 0, c);
            BUSY.store(false, Release);
        }
        r
    }

    /// The home object's field base if `field` is its grid (`home + 0x28`). Unreadable owners are other objects.
    fn grid_home(field: usize) -> Option<usize> {
        let home = field.checked_sub(0x28)?;
        (class_type(home.checked_sub(8)?) == Some(HOME_TYPE)).then_some(home)
    }

    /// `grid_home` without the OS query for the known home's own field (these detours see every array notify of the
    /// game); the address alone is trusted only to be recorded: `append` class-checks home before using it.
    fn home_of(field: usize) -> Option<usize> {
        let known = GRID_HOME.load(Relaxed);
        if known != 0 && field == known + 0x28 {
            return Some(known);
        }
        grid_home(field)
    }

    /// ARRAY_APPENDED implementation (field address).
    unsafe extern "system" fn h_app(a: usize, b: usize, c: usize, d: usize) -> usize {
        if TILE.load(Relaxed) && !BUSY.load(Relaxed) {
            if let Some(home) = home_of(a) {
                GRID_HOME.store(home, Relaxed);
                OUR_INDEX.store(NO_INDEX, Relaxed);
                APPEND_TICK.store(TICK.load(Relaxed), Relaxed);
                CLEARED.store(false, Relaxed);
                APPENDS.fetch_add(1, Release);
            }
        }
        original(1, a, b, c, d)
    }

    /// ARRAY_CLEARED implementation (field address).
    unsafe extern "system" fn h_clr(a: usize, b: usize, c: usize, d: usize) -> usize {
        if TILE.load(Relaxed) && !BUSY.load(Relaxed) {
            if let Some(home) = home_of(a) {
                GRID_HOME.store(home, Relaxed);
                OUR_INDEX.store(NO_INDEX, Relaxed);
                CLEARED.store(true, Relaxed);

            }
        }
        original(2, a, b, c, d)
    }

    // --- Stage D: our name's text --------------------------------------------------------------------------------

    /// A text entry as the game's text lookup returns it: a table whose slot 1 `(entry, int, record)` puts the text's
    /// address at record + 0x18 (0x14375D2B3 reads it from there), as VISE's TextHook answers.
    /// Every entry and its text are statics: the game may keep a pointer to either.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct TextEntry {
        vtable: &'static [unsafe extern "system" fn(usize, i32, usize) -> bool; 6],
        text: *const u8,
    }
    unsafe impl Sync for TextEntry {}
    unsafe extern "system" fn entry_text(entry: usize, _: i32, record: usize) -> bool {
        if record == 0 {
            return false;
        }
        core::ptr::write_volatile((record + 0x18) as *mut *const u8, text_of(entry));
        true
    }

    /// The text of the entry the call is made on: matched against our statics, never read through the argument
    /// (NAME if it is none of them).
    fn text_of(entry: usize) -> *const u8 {
        let ours = [&ENTRY, &UNAVAILABLE_ENTRY].into_iter().chain(&WORD_ENTRIES).chain(&STATUS_ENTRIES).chain(&ROW_ENTRIES).find(|e| *e as *const TextEntry as usize == entry);
        ours.map_or(NAME.as_ptr(), |e| e.text)
    }
    unsafe extern "system" fn entry_other(_: usize, _: i32, _: usize) -> bool {
        false
    }
    static ENTRY_TABLE: [unsafe extern "system" fn(usize, i32, usize) -> bool; 6] = [entry_other, entry_text, entry_other, entry_other, entry_other, entry_other];
    static ENTRY: TextEntry = TextEntry { vtable: &ENTRY_TABLE, text: NAME.as_ptr() };
    const fn entry(text: &'static [u8]) -> TextEntry {
        TextEntry { vtable: &ENTRY_TABLE, text: text.as_ptr() }
    }
    static WORD_ENTRIES: [TextEntry; WORDS.len()] = [entry(WORDS[0].1), entry(WORDS[1].1), entry(WORDS[2].1), entry(WORDS[3].1), entry(WORDS[4].1), entry(WORDS[5].1), entry(WORDS[6].1)];
    static STATUS_ENTRIES: [TextEntry; crate::shop::PHONE_STATUS.len()] = {
        let t = crate::shop::PHONE_STATUS;
        [entry(t[0]), entry(t[1]), entry(t[2]), entry(t[3]), entry(t[4]), entry(t[5])]
    };
    static ROW_ENTRIES: [TextEntry; LIST_TEXTS] = {
        let t = crate::shop::PHONE_ROWS;
        [entry(t[0]), entry(t[1]), entry(t[2]), entry(t[3]), entry(t[4]), entry(t[5])]
    };
    static UNAVAILABLE_ENTRY: TextEntry = entry(UNAVAILABLE);

    /// Our answer for a label: the list rows' at all times (a row the game still holds reads ours); the Settings
    /// labels only while the page is open and they were checked.
    fn page_words(label: u32) -> Option<&'static TextEntry> {
        if let Some(t) = list_text(label) {
            return ROW_ENTRIES.get(t);
        }
        if !(open(PAGE.load(Relaxed)) && WORDS_ON.load(Relaxed)) {
            return None;
        }
        match label {
            STATUS_LABEL => STATUS_ENTRIES.get(STATUS.load(Relaxed)),
            ROW1_LABEL if row1_orders_now() => ROW_ENTRIES.get(unpack_rows(ROWS_WANT.load(Relaxed)).1[0]),
            ROW1_LABEL if LIST_OFF.load(Relaxed) => Some(&UNAVAILABLE_ENTRY),
            _ => WORDS.iter().position(|w| w.0 == label).map(|i| &WORD_ENTRIES[i]),
        }
    }

    /// The game's text lookup (table*, label, exact, table_found*) -> entry: ours for LABEL and, while our page is
    /// open, for the Settings screen's labels; the game's otherwise.
    unsafe extern "system" fn h_lookup(a: usize, b: usize, c: usize, d: usize) -> usize {
        let label = b as u32;
        let ours = if label == LABEL && NAME_ON.load(Relaxed) { Some(&ENTRY) } else { page_words(label) };
        // Only while the default handle is ours: else the setter would take a reference on table index 0xFFFFFFFE.
        if let Some(ours) = ours.filter(|_| rd::<u64>(game_addr(DEFAULT_TABLE)) == Some(TEXT_ANY_TABLE)) {
            if label == HEADER || NAME_LABELS.contains(&label) {
                HEADER_AT.store(PAGE.load(Relaxed), Relaxed);
            }
            if a != 0 {
                core::ptr::write_volatile(a as *mut u64, TEXT_ANY_TABLE); // raw, as the original (0x143758257)
            }
            if d != 0 {
                // `d` may hold a counted handle: the game's setter releases it (the text lock it takes is held).
                let set: extern "C" fn(usize, u64, u32) = core::mem::transmute(game_addr(TABLE_SET.0));
                set(d, TEXT_ANY_TABLE, 0);
            }
            return ours as *const TextEntry as usize;
        }
        original(3, a, b, c, d)
    }

    /// The name under the grid, as the script's setter 0x16991 does it for an app it knows: +0x90 shown, notify;
    /// +0x44 and +0x48 (narration) the label, notify +0x48 then +0x44. On the cellphone script's thread, BUSY held.
    fn write_name() -> Result<(), &'static str> {
        let home = GRID_HOME.load(Relaxed);
        if home.checked_sub(8).and_then(class_type) != Some(HOME_TYPE) {
            return Err("home class check");
        }
        write(home + 0x90, 1u8)?;
        notify(NOTIFY_FIELD, home + 0x90);
        write(home + 0x44, LABEL)?;
        write(home + 0x48, LABEL)?;
        notify(NOTIFY_FIELD, home + 0x48);
        notify(NOTIFY_FIELD, home + 0x44);
        Ok(())
    }

    // --- The tile and the page, on the cellphone script's thread ------------------------------------------------

    /// The peek detour's own state: touched only under BUSY.
    struct HookState {
        fill: Fill,
        name: Name,
        refusals: Refusals,
        page: Page,
        focus_log: Option<u32>,
        /// Our rows on the Settings list page.
        list: Option<Saved>,
    }
    /// A list page filled in page state `gen`, and what shows. Nothing is put back on leaving it: the script clears
    /// the list when it leaves its list page and builds it anew on each entry, on a Settings object new at each
    /// launch (run E2b).
    #[derive(Clone, Copy)]
    struct Saved {
        gen: u32,
        shown: Shown,
    }
    struct HookSlot(UnsafeCell<HookState>);
    unsafe impl Sync for HookSlot {}
    static HOOK: HookSlot = HookSlot(UnsafeCell::new(HookState {
        fill: Fill { appends: 0, handled: 0, noted: 0 },
        name: Name { pending: None },
        refusals: Refusals(0),
        page: Page::new(),
        focus_log: None,
        list: None,
    }));

    /// Called by the peek detour for the CELLPHONE channel, BUSY held: the returned record for the page, the list's
    /// refill, then the append.
    unsafe fn tile_peek(got: bool, out: usize) {
        let h = &mut *HOOK.0.get();
        let tick = TICK.load(Relaxed);
        // The script handled the previous entry since the last peek: if it was our focus, the name is ours to set.
        if h.name.due(APPENDS.load(Acquire), CLEARED.load(Relaxed)) && NAME_ON.load(Relaxed) {
            if let Err(why) = write_name() {
                NAME_ON.store(false, Relaxed);
                log!("larp-fpv: phoneapp: name off: {why} failed; the tile stays, without a name");
            }
        }
        if got && out != 0 {
            // The peek just wrote these 24 bytes.
            let b = read_volatile(out as *const [u8; 24]);
            let e = decode(&b);
            h.name.entry(&e, is_ours(&e, our_index()), APPENDS.load(Acquire));
            page_peek(h, &b, &e, out, tick);
        }
        // At every peek, a record or not: the list page sends nothing while the player only looks at it, and a press
        // is popped before the tick has bought, so the rows after a purchase must not wait for the next input.
        if h.page.list && !FAILED.load(Relaxed) {
            list_refill(h, PAGE.load(Acquire));
        }
        // A tile-off leaves an open page its records (above), but adds no tile.
        if !TILE.load(Relaxed) || FAILED.load(Relaxed) {
            return;
        }
        let appends = APPENDS.load(Acquire);
        match h.fill.step(appends, APPEND_TICK.load(Relaxed), CLEARED.load(Relaxed), tick) {
            Step::Wait => {}
            Step::Missed => log!("larp-fpv: phoneapp: tile: no append within {STALE_TICKS} ticks of the fill's last one; not added this time"),
            Step::Cleared => log!("larp-fpv: phoneapp: tile: the grid was cleared after its fill; not added this time"),
            Step::Append => match append() {
                Ok(added) => {
                    h.fill.done();
                    match added {
                        Added::Landed(count) => {
                            h.refusals.on_grid();
                            OUR_INDEX.store(count, Relaxed);
                            log!("larp-fpv: phoneapp: tile landed, count {count} -> {}", count + 1);
                        }
                        Added::There(i) => {
                            OUR_INDEX.store(i, Relaxed);
                            h.refusals.on_grid();
                        }
                        Added::Young => {}
                    }
                }
                Err(Stop::Retry(why)) => {
                    if h.fill.first_retry() {
                        log!("larp-fpv: phoneapp: tile: retry: {why}; trying again at the next peek");
                    }
                }
                Err(Stop::Skip(why)) => {
                    h.fill.done();
                    log!("larp-fpv: phoneapp: tile: skipped: {why}; not added for this fill");
                    if h.refusals.refused() {
                        TILE.store(false, Relaxed);
                        log!("larp-fpv: phoneapp: tile off: refused on {REFUSALS_OFF} fills in a row, the store cannot be reached; the detours pass through for the rest of the session");
                    }
                }
                Err(Stop::Off(why)) => {
                    h.fill.done();
                    TILE.store(false, Relaxed);
                    log!("larp-fpv: phoneapp: tile off: {why} failed; the detours pass through for the rest of the session");
                }
            },
        }
    }

    /// The page at a CELLPHONE record, BUSY held: the page machine, and what its verdict asks of this record.
    unsafe fn page_peek(h: &mut HookState, b: &[u8; 24], e: &Entry, out: usize, tick: u32) {
        let before = PAGE.load(Acquire);
        h.page.state = before;
        // Nothing is ours before the labels are checked, or after a failure.
        let usable = TILE.load(Relaxed) && WORDS_ON.load(Relaxed) && !FAILED.load(Relaxed);
        // Row 1 opens the list page only with its object found and checked now (else it is consumed).
        h.page.list_ok = open(before)
            && !h.page.list
            && (e.kind, e.param) == (ITEM_SELECTED, LIST_OPEN)
            && !NOLIST.load(Relaxed)
            && !LIST_OFF.load(Relaxed)
            && !FAILED.load(Relaxed)
            && settings_now().and_then(settings_list).is_some();
        let mut act = h.page.step(b, our_index().filter(|_| usable));
        if h.page.state != before {
            if let Err(now) = PAGE.compare_exchange(before, h.page.state, AcqRel, Acquire) {
                // The tick closed the page in between (the phone was put away) and cleaned up.
                h.page.state = now;
                h.page.list = false;
                if matches!(act, Act::Open | Act::Close | Act::ListOpen | Act::ListBack) {
                    act = Act::Pass;
                }
            }
        }
        let state = h.page.state;
        match act {
            Act::Pass => {}
            // Checked before any launch, so a page never opens whose presses could not be captured.
            Act::OursFocused if !writable(out, 24) => tile_off("the peek's record is not writable at our tile's focus"),
            Act::OursFocused => {
                MARK_OURS.store(true, Relaxed);
                if due(&mut h.focus_log, tick) {
                    log!("larp-fpv: phoneapp: our tile focused (index {})", e.index);
                }
            }
            Act::Open => {
                // The screen builds a new Settings object at each launch (run E2b): the notify of one of its fields
                // after this gives it.
                h.list = None;
                SETTINGS_AT.store(0, Relaxed);
                FIELD_LINES.store(FIELD_LINES_MAX, Relaxed);
                let n = LAUNCHES.fetch_add(1, Relaxed) + 1;
                log!("larp-fpv: phoneapp: our tile launched ({}, index {}): page {state} open (launch {n}), the record goes to the script as it is", name(e.param), e.index);
            }
            Act::Stock => {
                MARK_STOCK.store(true, Relaxed);
                log!("larp-fpv: phoneapp: a Settings tile that is not ours launched ({}, index {}): stock words", name(e.param), e.index);
            }
            Act::Capture | Act::Again | Act::Drop if writable(out, 24) => {
                // SAFETY: the OS reports [out, out + 24) writable; only the type changes.
                core::ptr::write_volatile(out as *mut u32, 0);
                if act == Act::Drop {
                    log!("larp-fpv: phoneapp: page {state}: record {:#010x} (index {}, param {:#010x}) zeroed: not a focus or a selection", e.kind, e.index, e.param);
                }
                if act == Act::Capture && !h.page.list && (e.kind, e.param, e.index) == (ITEM_SELECTED, LIST_OPEN, LIST_ROW) && !row1_orders_now() {
                    let why = if LIST_OFF.load(Relaxed) {
                        "the list is off"
                    } else if FAILED.load(Relaxed) {
                        "a capture failed in this page"
                    } else if SETTINGS_AT.load(Relaxed) == 0 {
                        "no Settings object seen in a field notify yet"
                    } else if settings_now().is_none() {
                        "the Settings object last seen no longer checks out (it moved or is gone)"
                    } else {
                        "the Settings list at +0x90 is not as expected, or young"
                    };
                    log!("larp-fpv: phoneapp: page {state}: row 1 kept from the script (no stock list page): {why}; SETTINGS_AT {:#x}", SETTINGS_AT.load(Relaxed));
                }
                if act == Act::Capture {
                    PRESS_PARAM.store(e.param, Relaxed);
                    PRESS.store(press_word(state, h.page.list, e.index), Release);
                    log!("larp-fpv: phoneapp: page {state}: {} row {} press captured (param {:#010x}), the script ignores it", if h.page.list { "list" } else { "main" }, e.index, e.param);
                }
            }
            Act::Capture | Act::Again | Act::Drop => {
                FAILED.store(true, Relaxed);
                log!("larp-fpv: phoneapp: page {state}: row {} record NOT captured (the record is not writable): it reaches the Settings screen; the phone is asked away, the tile goes off when the page closes", e.index);
            }
            Act::Close => {
                h.list = None;
                cleanup(name(e.param));
            }
            Act::ListOpen => log!("larp-fpv: phoneapp: page {state}: row {} opens the list page (the record goes to the script as it is)", e.index),
            Act::ListBack => {
                log!("larp-fpv: phoneapp: page {state}: back from the list page ({})", name(e.param));
                h.list = None;
                LIST_BACKS.fetch_add(1, Release);
            }
            Act::ListFocus if h.list.is_none() && !LIST_OFF.load(Relaxed) => match list_fill(h, state) {
                Ok(sh) => {
                    LIST_SHOWN.store(state, Relaxed);
                    LIST_FILLS.fetch_add(1, Release);
                    log!("larp-fpv: phoneapp: page {state}: list page filled: {} rows of ours (bank {}) in place of {} stock rows", sh.n, sh.bank, sh.stock);
                }
                Err(why) => {
                    list_off(&alloc::format!("page {state}: the list page could not be filled ({why}); its stock rows stay, their presses captured"));
                    LIST_NOTICE.store(true, Relaxed);
                }
            },
            Act::ListFocus => {}
        }
    }

    // --- The Settings object and its list page (script thread, UI lock held) -----------------------------------

    fn install_field() -> Result<(), String> {
        if !code_is(FIELD_HANDLER.0, FIELD_HANDLER.1) {
            return Err(String::from("the NOTIFY_FIELD_CHANGED handler through its call is not as on 1.0.2.1"));
        }
        if !code_is(FIELD_IMPL.0, FIELD_IMPL.1) {
            return Err(String::from("the field notify implementation's bytes are not as on 1.0.2.1"));
        }
        let site = zrox_rt::hooks::CallSite { call_rva: FIELD_CALL, original_rva: FIELD_IMPL.0, replacement: h_field as *const c_void };
        // SAFETY: game build 1.0.2.1; the SDK checks the site is still `call FIELD_IMPL`; h_field has its signature.
        match unsafe { hooks::redirect_with_tail_jumps(hooks::game_base(), SUPPORTED.size_of_image as usize, &[site], &[]) }? {
            zrox_rt::hooks::HookStatus::Installed => Ok(()),
            zrox_rt::hooks::HookStatus::AlreadyPatched => Err(String::from("the call is already redirected by someone else")),
        }
    }

    /// The field notify implementation `(field)`, from its call in the NOTIFY_FIELD_CHANGED handler (UI lock held):
    /// the script's notify as it was; then, while a page of ours is open, the Settings object a notify of one of its
    /// fields gives. Only the address is kept; every use checks the object again.
    unsafe extern "system" fn h_field(a: usize, b: usize, c: usize, d: usize) -> usize {
        let f: Raw = core::mem::transmute(game_addr(FIELD_IMPL.0));
        let r = f(a, b, c, d);
        // BUSY: our own notifies (from the peek detour) pass straight through.
        if open(PAGE.load(Relaxed)) && !BUSY.swap(true, Acquire) {
            if let Some(o) = settings_at(a) {
                if SETTINGS_AT.swap(o, Relaxed) != o && FIELD_LINES.fetch_update(Relaxed, Relaxed, |n| n.checked_sub(1)).is_ok() {
                    let young = rd::<usize>(game_addr(NURSERY_START)).map(|y| in_nursery(o, y));
                    log!("larp-fpv: phoneapp: page {}: Settings object at {o:#x} (young {young:?}), from a notify of +{:#x}", PAGE.load(Relaxed), a - o);
                }
            }
            BUSY.store(false, Release);
        }
        r
    }

    /// The Settings object a notify of `field` belongs to (`settings_base`: its labels, one OS query), class-checked.
    fn settings_at(field: usize) -> Option<usize> {
        let r = zrox_rt::sys::query(field).filter(|r| r.readable())?;
        let end = r.base + r.size;
        // SAFETY: only inside the region the OS reports readable (`settings_labels` asks aligned words only).
        let rd32 = |x: usize| (x >= r.base && x + 4 <= end).then(|| unsafe { read_volatile(x as *const u32) });
        settings_base(field, &rd32).filter(|&o| class_type(o) == Some(SETTINGS_TYPE))
    }

    fn settings_ok(o: usize) -> bool {
        class_type(o) == Some(SETTINGS_TYPE) && settings_labels(o, &|x| rd::<u32>(x))
    }

    /// This page's Settings object, checked again now (it may have moved since its notify).
    fn settings_now() -> Option<usize> {
        Some(SETTINGS_AT.load(Relaxed)).filter(|&o| o != 0 && settings_ok(o))
    }

    /// The Settings list page's list (+0x90), checked: (list field, list, storage, count, changes, storage length).
    struct SList {
        field: usize,
        list: usize,
        storage: usize,
        count: u32,
        changes: u32,
        length: u32,
    }

    /// The list, its storage and its items must be out of the nursery: a notify between our writes might move a young
    /// one (as `append` refuses a young home). None (not usable now) if the nursery's start cannot be read.
    fn old(addr: usize) -> bool {
        rd::<usize>(game_addr(NURSERY_START)).is_some_and(|y| !in_nursery(addr, y))
    }

    fn settings_list(obj: usize) -> Option<SList> {
        let field = obj + SETTINGS_LIST;
        let list = rd::<usize>(field).filter(|&l| class_type(l) == Some(LIST_TYPE) && old(l))?;
        let storage = rd::<usize>(list + 8).filter(|&s| class_type(s) == Some(STORAGE_TYPE) && old(s))?;
        let l = SList { field, list, storage, count: rd(list + 0x10)?, changes: rd(list + 0x14)?, length: rd(storage + 8)? };
        (l.count <= l.length && l.length <= MAX_GRID && writable(list + 0x10, 8)).then_some(l)
    }

    /// The list item at `i` (inside the storage's length, the count or past it), class-checked, its label writable.
    fn list_item(l: &SList, i: u32) -> Option<usize> {
        if i >= l.length {
            return None;
        }
        let w = rd::<usize>(l.storage + 0x28 + 8 * i as usize).filter(|&w| class_type(w) == Some(WRAPPER_TYPE))?;
        rd::<usize>(w + 8).filter(|&it| class_type(it) == Some(LIST_ITEM_TYPE) && old(it) && writable(it + ITEM_LABEL, 4))
    }

    /// The count from `from` to `to`, told to the UI step by step (`resize`), every row involved checked first.
    fn list_resize(l: &SList, from: u32, to: u32) -> Result<(), &'static str> {
        if !(0..from.max(to)).all(|i| list_item(l, i).is_some()) {
            return Err("a list row is not an item, or young");
        }
        let mut changes = l.changes;
        for (count, step) in resize(from, to) {
            changes = changes.wrapping_add(1);
            write(l.list + 0x10, count)?;
            write(l.list + 0x14, changes)?;
            match step {
                // SAFETY: bytes checked at start; (field, index); the UI lock is held (peek detour or field redirect).
                Resize::Removed(i) => unsafe { core::mem::transmute::<usize, extern "C" fn(usize, u32)>(game_addr(REMOVED.0))(l.field, i) },
                Resize::Appended => notify(NOTIFY_APPENDED, l.field),
            }
        }
        Ok(())
    }

    /// Our rows' labels as `shown` says, each notified.
    fn list_labels(l: &SList, shown: &Shown) -> Result<(), &'static str> {
        for r in 0..shown.n {
            let it = list_item(l, r).ok_or("a list row is not an item, or young")?;
            write(it + ITEM_LABEL, shown.label(r))?;
            notify(NOTIFY_FIELD, it + ITEM_LABEL);
        }
        Ok(())
    }

    /// At the list page's first focus: the count cut to the store's rows (notified first), then our labels.
    fn list_fill(h: &mut HookState, state: u32) -> Result<Shown, &'static str> {
        let obj = settings_now().ok_or("no checked Settings object in this page")?;
        let l = settings_list(obj).ok_or("the Settings list at +0x90 is not as expected, or young")?;
        let shown = Shown::first(l.count, ROWS_WANT.load(Relaxed)).ok_or("no store rows, or no stock rows")?;
        list_resize(&l, l.count, shown.n)?;
        list_labels(&l, &shown)?;
        // Only once all is written: a failed fill must leave nothing for `list_refill` to retry at every peek.
        h.list = Some(Saved { gen: state, shown });
        Ok(shown)
    }

    /// At each peek on the list page we filled: the store's rows again when they changed or a press asked (REFILL), in
    /// the other label bank; only on the list as we left it (our count and labels). A failure forgets the list: no
    /// retry at the next peek, and its presses are captured only.
    fn list_refill(h: &mut HookState, state: u32) {
        let Some(saved) = h.list.as_mut().filter(|s| s.gen == state) else { return };
        let force = REFILL.swap(false, Relaxed);
        let Some(next) = saved.shown.refill(ROWS_WANT.load(Relaxed), force) else { return };
        let was = saved.shown;
        let r = (|| {
            let l = settings_now().and_then(settings_list).ok_or("no checked Settings object or list, or a young one")?;
            if l.count != was.n || !(0..was.n).all(|r| list_item(&l, r).and_then(|it| rd::<u32>(it + ITEM_LABEL)) == Some(was.label(r))) {
                return Err("the list is not as we left it");
            }
            list_resize(&l, was.n, next.n)?;
            list_labels(&l, &next)
        })();
        match r {
            Ok(()) => {
                saved.shown = next;
                REFILLS.fetch_add(1, Release);
                log!("larp-fpv: phoneapp: page {state}: list refilled: {} -> {} rows (bank {}){}", was.n, next.n, next.bank, if force { ", after a press" } else { "" });
            }
            Err(why) => {
                h.list = None;
                LIST_SHOWN.store(NO_INDEX, Relaxed);
                list_off(&alloc::format!("page {state}: the list could not be refilled ({why})"));
                LIST_NOTICE.store(true, Relaxed);
            }
        }
    }

    /// How an append ended without a Stop: ours landed (count before), ours is already there, or home is young.
    enum Added {
        Landed(u32),
        There(u32),
        Young,
    }

    /// Why the append did not land.
    enum Stop {
        /// Nothing to do now (no write); the same fill is tried again at a later peek.
        Retry(&'static str),
        /// A lasting refusal: our knowledge of the grid does not fit this fill (no write); the next fill tries again,
        /// and REFUSALS_OFF of them in a row switch the tile off (`Refusals`).
        Skip(&'static str),
        /// Unsafe: the tile is off for the session.
        Off(&'static str),
    }

    impl From<&'static str> for Stop {
        fn from(why: &'static str) -> Self {
            Stop::Off(why)
        }
    }

    /// The grid as read from home: (list, storage, count, changes, length, room), checked.
    struct Grid {
        list: usize,
        storage: usize,
        count: u32,
        changes: u32,
        length: u32,
        room: u32,
    }

    /// The grid, checked. A header that is not append-ready (count 0 between the script's clear and its appends, or
    /// out of bounds) is a Retry; anything unreadable or a home of another class is Off.
    fn grid(home: usize) -> Result<Grid, Stop> {
        if home.checked_sub(8).and_then(class_type) != Some(HOME_TYPE) {
            return Err(Stop::Off("home class check"));
        }
        let list = rd::<usize>(home + 0x28).ok_or("grid list read")?;
        let storage = rd::<usize>(list + 8).ok_or("grid storage read")?;
        let (Some(count), Some(changes), Some(length), Some(room)) = (rd::<u32>(list + 0x10), rd::<u32>(list + 0x14), rd::<u32>(storage + 8), rd::<u32>(storage + 0xc)) else {
            return Err(Stop::Off("grid header read"));
        };
        if !grid_ok(count, length, room) {
            return Err(Stop::Retry("grid header not append-ready (count 0 or out of bounds)"));
        }
        if !readable(storage + 0x28, room as usize * 8) {
            return Err(Stop::Off("grid storage read"));
        }
        Ok(Grid { list, storage, count, changes, length, room })
    }

    /// The grid again after a call that may allocate: anything but the same count, append-ready, is unsafe now.
    fn grid_again(home: usize, count: u32, step: &'static str) -> Result<Grid, Stop> {
        match grid(home) {
            Ok(g) if g.count == count => Ok(g),
            Ok(_) | Err(Stop::Retry(_)) => Err(Stop::Off(step)),
            Err(e) => Err(e),
        }
    }

    /// The wrapper at grid index `i` and its item, both class-checked: (wrapper, wrapper class, item). A class that is
    /// not the expected one is a Skip (our knowledge of the grid is wrong), an unreadable pointer Off.
    fn element(g: &Grid, i: u32) -> Result<(usize, usize, usize), Stop> {
        let w = rd::<usize>(g.storage + 0x28 + 8 * i as usize).ok_or("grid element read")?;
        let wclass = rd::<usize>(w).ok_or("wrapper read")?;
        if rd::<u32>(wclass + 0x18).ok_or("wrapper class read")? != WRAPPER_TYPE {
            return Err(Stop::Skip("wrapper class check failed"));
        }
        let item = rd::<usize>(w + 8).ok_or("wrapper item read")?;
        if class_type(item).ok_or("item class read")? != ITEM_TYPE {
            return Err(Stop::Skip("item class check failed"));
        }
        if !readable(item + 8, FIELDS) {
            return Err(Stop::Off("item fields read"));
        }
        Ok((w, wclass, item))
    }

    fn writable(addr: usize, len: usize) -> bool {
        zrox_rt::sys::query(addr).is_some_and(|r| r.writable() && addr + len <= r.base + r.size)
    }

    fn write<T: Copy>(addr: usize, v: T) -> Result<(), &'static str> {
        if !writable(addr, core::mem::size_of::<T>()) {
            return Err("write range check");
        }
        // SAFETY: the OS reports the range writable; every caller class-checked the object first.
        unsafe { core::ptr::write_volatile(addr as *mut T, v) };
        Ok(())
    }

    /// `new(&out, class)`: a fresh object of `class` on the script heap of the running script.
    fn new(class: usize) -> Result<usize, &'static str> {
        let mut out = 0usize;
        // SAFETY: bytes checked at start; (void** out, class*), as the script VM calls it.
        let f: extern "C" fn(*mut usize, usize) = unsafe { core::mem::transmute(game_addr(NEW.0)) };
        f(&mut out, class);
        if out == 0 { Err("allocation") } else { Ok(out) }
    }

    fn notify(handler: (u64, usize), field: usize) {
        let mut a = zrox::commands::Args::new();
        a.u64(field as u64);
        // SAFETY: checked handler (hash and RVA) at start; it takes the field's address, as the script passes it.
        unsafe { zrox_rt::command::invoke(game_addr(handler.1 as u32), &a, 0) };
    }

    /// The append (notes section 3): Added, or a Stop as above. Nothing is committed before the count write; the
    /// parked wrapper past the count is harmless.
    fn append() -> Result<Added, Stop> {
        let home = GRID_HOME.load(Relaxed);
        let young = rd::<usize>(game_addr(NURSERY_START)).ok_or("young start read")?;
        if in_nursery(home, young) {
            log!("larp-fpv: phoneapp: tile: home {home:#x} is young (it may move): not added this time");
            return Ok(Added::Young);
        }
        let g = grid(home)?;
        let mut items = Vec::new();
        for i in 0..g.count {
            let (_, wclass, item) = element(&g, i)?;
            if our_item(rd::<u32>(item + 8).unwrap_or(0), rd::<u32>(item + 0xc).unwrap_or(0)) {
                log!("larp-fpv: phoneapp: tile already in the grid at {i} (count {})", g.count);
                return Ok(Added::There(i));
            }
            items.push((rd::<u32>(wclass + 0x6c).ok_or("wrapper flags read")?, rd::<u64>(item + 0x10).ok_or("item icon read")?));
        }
        if g.count >= g.room {
            return Err(Stop::Skip("grid full"));
        }
        let t = pick_template(&items).ok_or(Stop::Skip("no usable template"))? as u32;
        let (_, wclass, titem) = element(&g, t)?;
        let iclass = rd::<usize>(titem).ok_or("item class read")?;
        let (isz, wsz) = (rd::<u16>(iclass + 0x70).ok_or("item class size read")?, rd::<u16>(wclass + 0x70).ok_or("wrapper class size read")?);
        if !sizes_ok(isz, wsz) {
            log!("larp-fpv: phoneapp: tile: refused: instance sizes item {isz:#x} wrapper {wsz:#x} are not the layout this code writes (item 0x18, wrapper 0xc..=0x10)");
            return Err(Stop::Skip("instance size gate"));
        }
        if !SIZES_SAID.swap(true, Relaxed) {
            log!("larp-fpv: phoneapp: tile: instance sizes item {isz:#x} wrapper {wsz:#x} (the gate passed)");
        }
        let count = g.count;

        // The wrapper first, parked past the count (invisible) with the game's own store and barrier.
        let w = new(wclass)?;
        // `new` does not clear the payload (bump allocator 0x144F67640, no constructor for this class: flags byte
        // +0x6D has no 0x40), so the item reference is null before the collector can see the wrapper in the array.
        if rd::<usize>(w) != Some(wclass) {
            return Err(Stop::Off("new wrapper class check"));
        }
        write(w + 8, 0usize)?;
        let g = grid_again(home, count, "grid count after the wrapper's allocation")?;
        // The store's reference path (element type flags `& 0x1c == 0`) is the one that stores a pointer.
        let kind = rd::<usize>(g.storage + 0x20).and_then(|t| rd::<u32>(t + 0x6c)).ok_or("grid element type read")?;
        if kind & 0x1c != 0 {
            return Err(Stop::Off("grid element type check"));
        }
        // SAFETY: bytes checked at start; (array, index, value), index < room checked by `grid`.
        let store: extern "C" fn(usize, u32, usize) = unsafe { core::mem::transmute(game_addr(ARRAY_STORE.0)) };
        store(g.storage, count, w);
        write(g.storage + 8, g.length.max(count + 1))?; // the collector scans up to the length

        let item = new(iclass)?;
        let g = grid_again(home, count, "grid count after the item's allocation")?;
        let live = rd::<usize>(g.storage + 0x28 + 8 * count as usize).ok_or("parked wrapper read")?;
        if rd::<usize>(live) != Some(wclass) || class_type(item) != Some(ITEM_TYPE) {
            return Err(Stop::Off("parked wrapper or new item class check"));
        }
        // After the store a changed template means the grid changed under us: off, never skip.
        let (tw, _, titem) = element(&g, t).map_err(|_| Stop::Off("template after the allocations"))?; // the template again: the allocations may have moved it
        let fields = rd::<[u8; FIELDS]>(titem + 8).ok_or("template fields read")?;
        let word = rd::<u32>(tw + 0x10).ok_or("template word read")?;
        write(item + 8, our_fields(fields))?;
        write(live + 8, item)?;
        // Re-read here, after both allocations: a collection in them may have moved the young region.
        let (young, base, cards) = (
            rd::<usize>(game_addr(NURSERY_START)).ok_or("young start read")?,
            rd::<usize>(game_addr(CARD_BASE)).ok_or("card base read")?,
            rd::<usize>(game_addr(CARDS)).ok_or("card table read")?,
        );
        if let Some(c) = card(live + 8, item, young, base) {
            write(cards + c, 1u8)?;
        }
        write(live + 0x10, word)?;

        // Nothing above allocates; the count and our element once more before the count is committed.
        let g = grid_again(home, count, "grid count before the commit")?;
        if !matches!(element(&g, count), Ok((wr, _, it)) if wr == live && it == item && rd::<u32>(it + 8) == Some(SETTINGS)) {
            return Err(Stop::Off("our element check before the count"));
        }
        write(g.storage + 8, g.length.max(count + 1))?;
        write(g.list + 0x10, count + 1)?;
        write(g.list + 0x14, g.changes.wrapping_add(1))?;
        notify(NOTIFY_APPENDED, home + 0x28);
        Ok(Added::Landed(count))
    }

    /// Installs the detours `which` of the list; true if all of them went in.
    fn install_hooks(which: &[usize]) -> bool {
        let list = [
            Hook { name: "peek", rva: 0x0403_5e90, bytes: &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8d, 0x71, 0x08, 0x49, 0x89, 0xce], f: h_peek as *const c_void, orig: &ORIG[0] },
            Hook { name: "appended", rva: 0x044d_1310, bytes: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x60, 0x48, 0x8d, 0x54, 0x24, 0x20, 0x48, 0xc7, 0x02, 0x00, 0x00, 0x00, 0x00], f: h_app as *const c_void, orig: &ORIG[1] },
            Hook { name: "cleared", rva: 0x05a7_4bb0, bytes: &[0x56, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d, 0x54, 0x24, 0x20, 0x48, 0xc7, 0x02, 0x00, 0x00, 0x00, 0x00], f: h_clr as *const c_void, orig: &ORIG[2] },
            Hook { name: "text_lookup", rva: 0x0375_80d0, bytes: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x78], f: h_lookup as *const c_void, orig: &ORIG[3] },
        ];
        for h in which.iter().map(|&i| &list[i]) {
            // SAFETY: detour_prologue checks the bytes; each list is whole position-independent instructions.
            let r = unsafe { hooks::detour_prologue(hooks::game_base(), SUPPORTED.size_of_image as usize, h.rva, h.bytes, h.f, Some(h.orig)) };
            match r {
                Ok(Some(_)) => log!("larp-fpv: phoneapp: hook {} installed at {:#x}", h.name, h.rva),
                Ok(None) => {
                    log!("larp-fpv: phoneapp: hook {} at {:#x} already redirected by someone else; the hooks stay pass-through", h.name, h.rva);
                    return false;
                }
                Err(e) => {
                    log!("larp-fpv: phoneapp: hook {} at {:#x} failed ({e}); the hooks stay pass-through", h.name, h.rva);
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_24_byte_entry() {
        let mut b = [0u8; 24];
        b[..4].copy_from_slice(&ITEM_FOCUSED.to_le_bytes());
        b[4..8].copy_from_slice(&14u32.to_le_bytes());
        b[8..12].copy_from_slice(&0xa4fe_b6f7u32.to_le_bytes());
        b[16..24].copy_from_slice(&0x1122_3344_5566_7788u64.to_le_bytes());
        assert_eq!(decode(&b), Entry { kind: ITEM_FOCUSED, index: 14, param: 0xa4fe_b6f7, extra: 0x1122_3344_5566_7788 });
    }

    #[test]
    fn nursery_window() {
        assert!(in_nursery(0x1000, 0x1000));
        assert!(in_nursery(0x1000 + NURSERY_SIZE - 1, 0x1000));
        assert!(!in_nursery(0x1000 + NURSERY_SIZE, 0x1000));
        assert!(!in_nursery(0xfff, 0x1000));
        assert!(!in_nursery(0x1000, 0));
    }

    #[test]
    fn names_the_known_hashes() {
        assert_eq!(name(LAUNCH_FOCUSED_APP), "LaunchFocusedApp");
        assert_eq!(name(0xde4d_21cb), "TEMP_EXIT_SCREEN");
        assert_eq!(name(0), "");
    }

    #[test]
    fn grid_bounds() {
        assert!(grid_ok(12, 16, 16)); // runs phoneA/phoneB
        assert!(grid_ok(12, 12, 16));
        assert!(!grid_ok(0, 16, 16));
        assert!(!grid_ok(17, 16, 16));
        assert!(!grid_ok(12, 11, 16));
        assert!(!grid_ok(12, 16, 65));
        assert!(!grid_ok(12, 65, 64));
    }

    #[test]
    fn template_is_the_last_stock_icon() {
        let wrapper = 0xc_0002; // every wrapper's class flags in the runs
        assert_eq!(pick_template(&[(wrapper, 1), (wrapper, 2), (wrapper, 0)]), Some(1));
        assert_eq!(pick_template(&[(wrapper, 1), (0x4000 | wrapper, 2)]), Some(0), "a constructor flag");
        assert_eq!(pick_template(&[(0x10, 1)]), None, "a value-type flag");
        assert_eq!(pick_template(&[]), None);
    }

    #[test]
    fn our_fields_keep_label_and_icon() {
        let mut t = [0xaau8; FIELDS];
        t[0x10..0x13].copy_from_slice(&[1, 0, 1]);
        let f = our_fields(t);
        assert_eq!(f.len() + 8, 0x20, "the item object is 0x20 bytes with its header");
        assert_eq!(&f[..4], &SETTINGS.to_le_bytes(), "Settings' id");
        assert_eq!(&f[4..8], &LABEL.to_le_bytes());
        assert_eq!(&f[8..0x10], &ICON.to_le_bytes());
        assert_eq!(&f[0x10..0x13], &[0, 1, 0]);
        assert_eq!(&f[0x13..], &t[0x13..]);
    }

    #[test]
    fn our_item_in_the_grid() {
        assert!(our_item(SETTINGS, LABEL));
        assert!(!our_item(SETTINGS, 0x1234_5678), "the real Settings tile");
        assert!(!our_item(0x1234_5678, LABEL), "another id with our label");
    }

    fn rec(kind: u32, index: u32, param: u32) -> [u8; 24] {
        let mut b = [0u8; 24];
        b[..4].copy_from_slice(&kind.to_le_bytes());
        b[4..8].copy_from_slice(&index.to_le_bytes());
        b[8..12].copy_from_slice(&param.to_le_bytes());
        b
    }

    /// Our tile at grid index 12 (run phoneB's count was 12), the real Settings at 11. Each record differs in its
    /// extra word, as a fresh record would (a record peeked twice is the same 24 bytes).
    fn fresh(kind: u32, index: u32, param: u32, n: u8) -> [u8; 24] {
        let mut b = rec(kind, index, param);
        b[16] = n;
        b
    }

    #[test]
    fn page_opens_from_our_tile_only() {
        let mut p = Page::new();
        let our = Some(12);
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 0, 0xde4c_1007, 1), our), Act::Pass, "the first tile on opening");
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 11, SETTINGS, 2), our), Act::Pass, "the real Settings");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 3), our), Act::Stock);
        assert!(!open(p.state));
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 4), our), Act::OursFocused);
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 5), our), Act::Pass, "a repeated focus is no new focus");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 6), our), Act::Open);
        assert!(open(p.state));
        assert_eq!(p.state, 1, "the first page");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, EXIT, 7), our), Act::Close);
        assert_eq!(p.state, 2);
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 12, SETTINGS, 8), our), Act::Open, "a selection carrying our index");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, EXIT, 9), our), Act::Close);
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 11, SETTINGS, 10), our), Act::Stock, "the real Settings' own selection");
        assert_eq!(p.state, 4);
    }

    #[test]
    fn unfocus_of_the_other_settings_tile_keeps_ours() {
        let mut p = Page::new();
        let our = Some(12);
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 1), our), Act::OursFocused);
        assert_eq!(p.step(&fresh(ITEM_UNFOCUSED, 11, SETTINGS, 2), our), Act::Pass);
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 3), our), Act::Open);
        let mut p = Page::new();
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 1), our), Act::OursFocused);
        assert_eq!(p.step(&fresh(ITEM_UNFOCUSED, 12, SETTINGS, 2), our), Act::Pass);
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 3), our), Act::Pass, "nothing focused");
        assert!(!open(p.state));
    }

    #[test]
    fn back_and_both_exits_close_the_page() {
        for exit in [EXIT, TEMP_EXIT_SCREEN, EXIT_APP] {
            let mut p = Page::new();
            p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 1), Some(12));
            assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 2), Some(12)), Act::Open);
            assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, exit, 3), Some(12)), Act::Close, "{exit:#x}");
            assert!(!open(p.state));
            assert_eq!(p.step(&fresh(ITEM_SELECTED, 3, 0, 4), Some(12)), Act::Pass, "on the grid nothing is captured");
        }
    }

    #[test]
    fn every_other_press_in_the_page_is_captured() {
        let mut p = Page::new();
        p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 1), Some(12));
        p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 2), Some(12));
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 1, 0, 3), Some(12)), Act::Pass, "row focus passes");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, 0, 4), Some(12)), Act::Capture);
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 1, 0, 5), Some(12)), Act::Capture);
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 6), Some(12)), Act::Capture, "any select inside");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 2, SETTINGS, 7), Some(12)), Act::Capture);
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, 0, 8), None), Act::Capture, "captured with nothing ours too");
        assert!(open(p.state));
    }

    #[test]
    fn no_index_means_nothing_is_ours() {
        let mut p = Page::new();
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 1), None), Act::Pass);
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 2), None), Act::Stock, "a Settings launch with stock words");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 12, SETTINGS, 3), None), Act::Stock);
        assert!(!open(p.state));
        let e = Entry { kind: ITEM_FOCUSED, index: 12, param: SETTINGS, extra: 0 };
        assert!(!is_ours(&e, None));
        assert!(is_ours(&e, Some(12)));
        assert!(!is_ours(&e, Some(11)));
        assert!(!is_ours(&Entry { param: 0x1234_5678, ..e }, Some(12)), "only Settings' id");
    }

    #[test]
    fn phone_away_closes_from_the_tick() {
        let mut p = Page::new();
        p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 1), Some(12));
        p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 2), Some(12));
        let next = close(p.state).expect("open");
        assert_eq!(next, 2);
        assert_eq!(close(next), None, "closed once");
        p.state = next; // the detour loads the shared state before its next step
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 1, 0, 3), Some(12)), Act::Pass, "no capture after the close");
        assert_eq!(close(u32::MAX), Some(0), "the generation wraps to a closed state");
        assert!(open(u32::MAX));
    }

    #[test]
    fn the_same_record_peeked_twice_counts_once() {
        let mut p = Page::new();
        let focus = fresh(ITEM_FOCUSED, 12, SETTINGS, 1);
        let launch = fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 2);
        p.step(&focus, Some(12));
        assert_eq!(p.step(&launch, Some(12)), Act::Open);
        assert_eq!(p.step(&launch, Some(12)), Act::Pass, "not taken as a press inside the page");
        assert_eq!(p.state, 1);
        let press = fresh(ITEM_SELECTED, 1, 0, 3);
        assert_eq!(p.step(&press, Some(12)), Act::Capture);
        assert_eq!(p.step(&press, Some(12)), Act::Again, "zeroed again, no second press");
        assert_eq!(p.step(&press, Some(12)), Act::Again);
        let back = fresh(ITEM_SELECTED, 0, EXIT, 4);
        assert_eq!(p.step(&back, Some(12)), Act::Close);
        assert_eq!(p.step(&back, Some(12)), Act::Pass, "closed once");
        assert_eq!(p.state, 2);
    }

    #[test]
    fn a_press_pending_over_a_close_is_dropped() {
        let mut p = Page::new();
        p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 1), Some(12));
        p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 2), Some(12));
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, 0, 3), Some(12)), Act::Capture);
        let press = p.state;
        assert!(press_due(press, p.state), "the tick acts on it while the page stands");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, EXIT, 4), Some(12)), Act::Close);
        assert!(!press_due(press, p.state), "the page closed before the tick saw the press");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 5), Some(12)), Act::Open);
        assert!(!press_due(press, p.state), "another page: the generation differs");
        assert!(!press_due(2, 2), "a closed state is never due");
    }

    #[test]
    fn a_failed_capture_keeps_the_page_until_it_closes() {
        // The caller found the record unwritable: from then on it passes None (nothing ours), as FAILED says.
        let mut p = Page::new();
        p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 1), Some(12));
        p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 2), Some(12));
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, 0, 3), Some(12)), Act::Capture);
        assert!(open(p.state), "still open: its labels stay ours");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 1, 0, 4), None), Act::Capture, "later presses are still captured where they can be");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, EXIT, 5), None), Act::Close);
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 12, SETTINGS, 6), None), Act::Pass);
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 7), None), Act::Stock, "our tile opens no page of ours again");
        assert!(!open(p.state));
    }

    #[test]
    fn page_words_are_c_strings() {
        for (label, text) in WORDS {
            assert_eq!(text.last(), Some(&0), "{label:#x}");
            assert!(text[..text.len() - 1].iter().all(|b| (0x20..0x7f).contains(b)), "{label:#x}");
            assert_ne!(label, STATUS_LABEL);
        }
        assert_eq!(WORDS[0], (HEADER, b"Drone Store\0".as_slice()));
        assert_eq!(&CHECKED[..2], &[HEADER, STATUS_LABEL]);
        assert_eq!(&CHECKED[2..], &WORDS[1..5].iter().map(|w| w.0).collect::<alloc::vec::Vec<_>>()[..], "the Settings screen's own labels");
        assert!(NAME_LABELS.iter().all(|l| WORDS.iter().any(|w| w == &(*l, b"Drone Store\0".as_slice()))), "the header reads Drone Store");
        assert_eq!((WORDS[2].0, WORDS[4].0), (ROW1_LABEL, PLUGIN_LABEL));
        assert!(!CHECKED.contains(&LABEL));
        assert_eq!(UNAVAILABLE.last(), Some(&0));
    }

    /// The Settings object as run E2 had it: the player's name label at +0x40 (not HEADER), both constant labels.
    fn settings_mem(o: usize) -> impl Fn(usize) -> Option<u32> {
        move |x| match x.checked_sub(o) {
            Some(0x40) => Some(0x49b6_43bb),
            Some(0x44) => Some(STATUS_LABEL),
            Some(0x58) => Some(PLUGIN_LABEL),
            Some(0..0x100) => Some(0),
            _ => None,
        }
    }

    #[test]
    fn the_settings_object_from_a_notify_of_any_of_its_fields() {
        let o = 0x1_2da4_1a60;
        let mem = settings_mem(o);
        for off in SETTINGS_NOTIFIED {
            assert_eq!(settings_base(o + off, &mem), Some(o), "+{off:#x}");
        }
        // E2's miss: HEADER is not at +0x40 in this save, and nothing asks it to be.
        assert!(settings_labels(o, &mem));
        // Other fields of the object, unaligned bases and other objects are not it.
        assert_eq!(settings_base(o + 0x90, &mem), None);
        assert!(!settings_labels(o + 4, &settings_mem(o + 4)));
        let no_plugin = |x: usize| if x == o + 0x58 { Some(0) } else { mem(x) };
        assert_eq!(settings_base(o + 0x44, &no_plugin), None);
        let no_status = |x: usize| if x == o + 0x44 { Some(HEADER) } else { mem(x) };
        assert_eq!(settings_base(o + 0x40, &no_status), None);
        assert_eq!(settings_base(0x10, &mem), None);
    }

    /// Our page open from our tile at 14 (run E1's grid), on its main page.
    fn opened() -> Page {
        let mut p = Page::new();
        p.step(&fresh(ITEM_FOCUSED, 14, SETTINGS, 101), Some(14));
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LAUNCH_FOCUSED_APP, 102), Some(14)), Act::Open);
        p
    }

    #[test]
    fn the_list_page_opens_from_row_1_and_goes_back() {
        let mut p = opened();
        assert_eq!(p.state, 1);
        p.list_ok = true;
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, 0xe4985cc2, 1), Some(14)), Act::Capture, "row 0 (run E1's param) stays captured");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, LIST_OPEN, 2), Some(14)), Act::Capture, "the list param on another row");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 1, LIST_OPEN, 3), Some(14)), Act::ListOpen, "row 1 goes to the script");
        assert!(open(p.state) && p.list);
        assert_eq!(p.state, 3, "a new generation, still open");
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 0, 0, 4), Some(14)), Act::ListFocus);
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 0, 0, 4), Some(14)), Act::Pass, "the same focus peeked twice");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, 0x1234, 5), Some(14)), Act::Capture, "a list press");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 1, LIST_OPEN, 6), Some(14)), Act::Capture, "row 1 on the list is a list row");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 1, EXIT, 7), Some(14)), Act::ListBack);
        assert!(open(p.state) && !p.list);
        assert_eq!(p.state, 5);
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 1, 0, 8), Some(14)), Act::Pass, "main page focus");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 1, EXIT, 9), Some(14)), Act::Close, "B again: the grid");
        assert!(!open(p.state));
    }

    #[test]
    fn every_exit_on_the_list_goes_back_to_the_main_page() {
        for exit in [EXIT, TEMP_EXIT_SCREEN, EXIT_APP] {
            let mut p = opened();
            p.list_ok = true;
            p.step(&fresh(ITEM_SELECTED, 1, LIST_OPEN, 1), Some(14));
            assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, exit, 2), Some(14)), Act::ListBack, "{exit:#x}");
            assert!(open(p.state));
        }
    }

    #[test]
    fn row_1_without_a_usable_list_is_captured() {
        let mut p = opened();
        p.list_ok = false;
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 1, LIST_OPEN, 1), Some(14)), Act::Capture, "consumed (notice, or D3's order)");
        assert!(!p.list);
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 0, 0, 2), Some(14)), Act::Pass, "no list focus on the main page");
    }

    #[test]
    fn phone_away_on_the_list_page_closes_it() {
        let mut p = opened();
        p.list_ok = true;
        p.step(&fresh(ITEM_SELECTED, 1, LIST_OPEN, 1), Some(14));
        p.state = close(p.state).expect("open on the list page");
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, 0, 2), Some(14)), Act::Pass, "nothing captured after the close");
        assert!(!p.list, "the list sub-state goes with the page");
    }

    #[test]
    fn a_list_press_after_back_is_dropped() {
        let mut p = opened();
        p.list_ok = true;
        p.step(&fresh(ITEM_SELECTED, 1, LIST_OPEN, 1), Some(14));
        assert_eq!(p.step(&fresh(ITEM_SELECTED, 0, 7, 2), Some(14)), Act::Capture);
        let w = press_word(p.state, p.list, 0);
        assert_eq!(press_of(w), Some((3, true, 0)));
        assert!(press_due(3, p.state), "due while the list page stands");
        p.step(&fresh(ITEM_SELECTED, 0, EXIT, 3), Some(14));
        assert!(!press_due(3, p.state), "back on the main page: another generation");
        p.step(&fresh(ITEM_SELECTED, 1, LIST_OPEN, 4), Some(14));
        assert!(!press_due(3, p.state), "the list page again: another generation still");
        assert_eq!(press_of(press_word(u32::MAX, false, 5)), Some((u32::MAX, false, 5)));
        assert_eq!(press_of(press_word(8, true, 0xc000_0001)), Some((8, true, 1)), "the row stays out of the flag bits");
        assert_eq!(press_of(press_word(0, false, 0)), Some((0, false, 0)), "a press in state 0, row 0 is still one");
        assert_eq!(press_of(0), None, "swapped out: no press until the next one");
    }

    #[test]
    fn other_record_kinds_inside_the_page_are_zeroed_not_pressed() {
        let mut p = opened();
        let toggle = fresh(0xd4e9_057d, 2, 0, 1);
        assert_eq!(p.step(&toggle, Some(14)), Act::Drop);
        assert_eq!(p.step(&toggle, Some(14)), Act::Again, "peeked twice: zeroed again");
        assert_eq!(p.step(&fresh(NAVIGATED, 2, 0, 2), Some(14)), Act::Pass, "navigation goes to the script");
        assert_eq!(p.step(&fresh(ITEM_UNFOCUSED, 2, 0, 3), Some(14)), Act::Pass);
        assert_eq!(p.step(&fresh(ITEM_FOCUSED, 1, 0, 4), Some(14)), Act::Pass);
        let mut grid = Page::new();
        assert_eq!(grid.step(&fresh(0xd4e9_057d, 2, 0, 5), Some(14)), Act::Pass, "nothing of ours on the grid");
    }

    #[test]
    fn row1_orders_with_nolist_or_from_the_launch_after_list_off() {
        assert!(!row1_orders(false, None, 1), "the list works: row 1 opens it");
        assert!(row1_orders(true, None, 1));
        assert!(row1_orders(false, Some(0), 1), "off at start: the first launch orders");
        assert!(!row1_orders(false, Some(3), 3), "off in this launch: row 1 still reads Shop, notice only");
        assert!(row1_orders(false, Some(3), 4), "the next launch reads the order");
    }

    #[test]
    fn rows_pack_and_clamp() {
        assert_eq!(unpack_rows(pack_rows(&[0])), (1, [0, 0]));
        assert_eq!(unpack_rows(pack_rows(&[3, 5])), (2, [3, 5]));
        assert_eq!(unpack_rows(pack_rows(&[])), (0, [0, 0]));
        assert_eq!(unpack_rows(pack_rows(&[1, 2, 4])).0, LIST_ROWS as u32, "at most LIST_ROWS");
        assert_eq!(unpack_rows(0xff_ff_ff_ff), (LIST_ROWS as u32, [LIST_TEXTS - 1; 2]), "never past the texts");
    }

    #[test]
    fn list_labels_are_ours_and_distinct() {
        let all: alloc::vec::Vec<u32> = LIST_LABELS.iter().flatten().copied().collect();
        for (i, l) in all.iter().enumerate() {
            assert!(!all[..i].contains(l));
            assert!(*l != LABEL && *l != SETTINGS && !CHECKED.contains(l) && !NAME_LABELS.contains(l));
            assert_eq!(list_text(*l), Some(i % LIST_TEXTS), "both banks name the same texts");
        }
        assert_eq!(LIST_LABELS[0][0], zrox_rt::hash::joaat("larpfpv_store_a0"));
        assert_eq!(list_text(LABEL), None);
    }

    #[test]
    fn list_fill_cuts_to_the_store_rows() {
        let one = pack_rows(&[0]);
        let s = Shown::first(11, one).expect("11 ringtones, one store row");
        assert_eq!((s.n, s.bank, s.stock), (1, 0, 11));
        let steps: alloc::vec::Vec<_> = resize(11, 1).collect();
        assert_eq!(steps.len(), 10);
        assert_eq!(steps[0], (1, Resize::Removed(10)), "removed from the end, the count written first");
        assert_eq!(steps[9], (1, Resize::Removed(1)));
        assert_eq!(s.label(0), LIST_LABELS[0][0]);
        assert_eq!(Shown::first(0, one), None, "no stock rows");
        assert_eq!(Shown::first(11, 0), None, "no store rows");
        assert_eq!(resize(3, 3).count(), 0);
    }

    #[test]
    fn refill_with_a_changed_row_count() {
        let s = Shown::first(11, pack_rows(&[2])).unwrap();
        assert_eq!(s.refill(pack_rows(&[2]), false), None, "nothing changed, no press");
        let r = s.refill(pack_rows(&[2]), true).expect("a press redraws");
        assert_eq!((r.n, r.bank), (1, 1));
        assert_ne!(r.label(0), s.label(0), "the other bank: the row redraws with the same text");
        assert_eq!(list_text(r.label(0)), list_text(s.label(0)));
        // Delivered: the parcel row comes; then picked up: it goes.
        let d = r.refill(pack_rows(&[3, 5]), false).expect("the state changed");
        assert_eq!((d.n, d.bank), (2, 0));
        assert_eq!(resize(r.n, d.n).collect::<alloc::vec::Vec<_>>(), [(2, Resize::Appended)], "grown by one, notified");
        assert_eq!((list_text(d.label(0)), list_text(d.label(1))), (Some(3), Some(5)));
        let o = d.refill(pack_rows(&[4]), false).unwrap();
        assert_eq!(o.n, 1);
        assert_eq!(resize(d.n, o.n).collect::<alloc::vec::Vec<_>>(), [(1, Resize::Removed(1))]);
        assert_eq!(o.stock, 11, "the stock count stays the bound");
        // A stock list shorter than the store's rows: within it.
        let short = Shown::first(1, pack_rows(&[3, 5])).unwrap();
        assert_eq!(short.n, 1);
        assert_eq!(short.refill(pack_rows(&[3, 5]), true).unwrap().n, 1);
        assert_eq!(d.refill(0, true), None, "no rows (the record not loaded): left as it is");
    }

    #[test]
    fn stage_d_constants() {
        assert_eq!(LABEL, zrox_rt::hash::joaat("LARPFPV_CT_DRONE_STORE"));
        assert_ne!(LABEL, SETTINGS);

        assert_eq!(NAME.last(), Some(&0), "a C string");
        assert_eq!(&NAME[..NAME.len() - 1], b"Drone Store");
        assert!(NAME[..NAME.len() - 1].iter().all(|b| (0x20..0x7f).contains(b)));
        assert_eq!(ICON, 0xda7a_628a_a3eb_7ace, "CONTACT_DRONE_RACING");
    }

    #[test]
    fn name_after_our_focus_once() {
        let e = |kind, param| Entry { kind, index: 12, param, extra: 0 };
        let mut n = Name::default();
        assert!(!n.due(12, false), "nothing focused yet");
        n.entry(&e(ITEM_FOCUSED, SETTINGS), true, 12);
        assert!(n.due(12, false), "the next peek writes");
        assert!(!n.due(12, false), "once per focus entry");
        n.entry(&e(ITEM_FOCUSED, SETTINGS), true, 12);
        n.entry(&e(ITEM_FOCUSED, 0xa4fe_b6f7), false, 12);
        assert!(!n.due(12, false), "focus moved on before the write");
        n.entry(&e(ITEM_FOCUSED, SETTINGS), true, 12);
        n.entry(&e(ITEM_UNFOCUSED, SETTINGS), true, 12);
        assert!(!n.due(12, false), "unfocused");
        n.entry(&e(ITEM_FOCUSED, SETTINGS), true, 12);
        n.entry(&e(ITEM_UNFOCUSED, 0xa4fe_b6f7), false, 12);
        assert!(n.due(12, false), "another tile's unfocus leaves ours pending");
        n.entry(&e(ITEM_FOCUSED, SETTINGS), true, 12);
        assert!(!n.due(12, true), "a clear came");
        n.entry(&e(ITEM_FOCUSED, SETTINGS), true, 12);
        assert!(!n.due(24, false), "another fill since");
        n.entry(&e(ITEM_FOCUSED, SETTINGS), true, 24);
        n.entry(&e(ITEM_SELECTED, LAUNCH_FOCUSED_APP), false, 24);
        assert!(n.due(24, false), "other entries leave it pending");
    }

    #[test]
    fn size_gate() {
        assert!(sizes_ok(0x18, 0x0c));
        assert!(sizes_ok(0x18, 0x10));
        assert!(!sizes_ok(0x13, 0x10), "the append reads and writes 0x18 field bytes: only that instance");
        assert!(!sizes_ok(0x17, 0x10));
        assert!(!sizes_ok(0x12, 0x10));
        assert!(!sizes_ok(0x19, 0x10), "an item object past 0x20 bytes: another layout");
        assert!(!sizes_ok(0x20, 0x10));
        assert!(!sizes_ok(0x18, 0x0b), "the wrapper's word not inside");
        assert!(!sizes_ok(0x18, 0x11), "a wrapper object past 0x18 bytes");
        assert!(!sizes_ok(0, 0));
    }

    #[test]
    fn lasting_refusals_in_a_row() {
        let mut r = Refusals::default();
        assert!(!r.refused());
        assert!(!r.refused());
        r.on_grid();
        assert!(!r.refused(), "our tile on the grid starts the count again");
        assert!(!r.refused());
        assert!(r.refused(), "REFUSALS_OFF in a row");
        assert_eq!(REFUSALS_OFF, 3);
    }

    #[test]
    fn rate_limited_lines() {
        let mut last = None;
        assert!(due(&mut last, 5), "the first line goes out");
        assert!(!due(&mut last, 5 + LOG_GAP - 1));
        assert!(due(&mut last, 5 + LOG_GAP));
        let mut last = Some(u32::MAX - 1);
        assert!(!due(&mut last, 3), "across the wrap");
        assert!(due(&mut last, LOG_GAP));
    }

    #[test]
    fn barrier_as_the_array_store() {
        let (young, base) = (0x12_fd40_0000, 0x13_0000_0000);
        assert_eq!(card(base + 0x1234, young, young, base), Some(0x1234 >> 9));
        assert_eq!(card(base + 0x1234, young + NURSERY_SIZE - 1, young, base), Some(9));
        assert_eq!(card(base + 0x1234, young + NURSERY_SIZE, young, base), None, "an old value");
        assert_eq!(card(base + 0x1234, young - 1, young, base), None);
        assert_eq!(card(base - 8, young, young, base), None, "a slot below the card base");
        assert_eq!(card(base + 0x100_0000, young, young, base), None, "a slot past 16 MB");
    }

    #[test]
    fn fill_settles_once_per_fill() {
        let mut f = Fill::default();
        assert_eq!(f.step(0, 0, false, 1), Step::Wait, "nothing appended yet");
        assert_eq!(f.step(0, 0, false, 9), Step::Wait);
        assert_eq!(f.step(5, 10, false, 10), Step::Wait, "appends coming in");
        assert_eq!(f.step(12, 10, false, 10), Step::Wait);
        assert_eq!(f.step(12, 10, false, 11), Step::Wait, "one tick still");
        assert_eq!(f.step(12, 10, false, 12), Step::Append);
        f.done();
        assert_eq!(f.step(12, 10, false, 13), Step::Wait, "each fill once");
        assert_eq!(f.step(24, 50, false, 50), Step::Wait, "the next open");
        assert_eq!(f.step(24, 50, false, 51 + STALE_TICKS), Step::Missed, "no peek while it was fresh");
        assert_eq!(f.step(24, 50, false, 90), Step::Wait);
        assert_eq!(f.step(36, u32::MAX, false, u32::MAX), Step::Wait);
        assert_eq!(f.step(36, u32::MAX, false, 1), Step::Append, "the tick counter wraps");
    }

    #[test]
    fn fill_age_counts_from_the_last_append() {
        // The first peek after the fill comes late: the age is the append's, not the peek's.
        let mut f = Fill::default();
        assert_eq!(f.step(12, 10, false, 11 + STALE_TICKS), Step::Missed, "first peek past STALE_TICKS");
        assert_eq!(f.step(12, 10, false, 12 + STALE_TICKS), Step::Wait, "dropped once");
        let mut f = Fill::default();
        assert_eq!(f.step(12, 10, false, 10 + STALE_TICKS), Step::Append, "first peek exactly at STALE_TICKS");
        let mut f = Fill::default();
        assert_eq!(f.step(12, 10, false, 11), Step::Wait, "first peek inside SETTLE_TICKS");
        assert_eq!(f.step(12, 10, false, 10 + SETTLE_TICKS), Step::Append);
    }

    #[test]
    fn a_clear_after_the_fill_cancels_it() {
        let mut f = Fill::default();
        assert_eq!(f.step(12, 10, false, 11), Step::Wait);
        assert_eq!(f.step(12, 10, true, 12), Step::Cleared, "cleared between fill and peek");
        assert_eq!(f.step(12, 10, false, 13), Step::Wait, "that fill stays dropped");
        assert_eq!(f.step(24, 20, false, 22), Step::Append, "the next fill (its appends reset the clear)");
        let mut f = Fill::default();
        assert_eq!(f.step(12, 10, true, 50), Step::Cleared, "a clear wins over staleness");
    }

    #[test]
    fn fill_stays_pending_until_done() {
        let mut f = Fill::default();
        assert_eq!(f.step(12, 10, false, 12), Step::Append);
        assert!(f.first_retry(), "one retry line per fill");
        assert_eq!(f.step(12, 10, false, 13), Step::Append, "not ready yet: tried again");
        assert!(!f.first_retry());
        assert_eq!(f.step(12, 10, false, 11 + STALE_TICKS), Step::Missed, "retries end at STALE_TICKS");
        assert_eq!(f.step(24, 50, false, 52), Step::Append);
        assert!(f.first_retry(), "the next fill logs again");
        f.done();
        assert_eq!(f.step(24, 50, false, 53), Step::Wait);
    }
}
