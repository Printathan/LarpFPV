//! The block fpvhost.dll shares with this mod (its C twin is `FpvBridge` in fpvhost/fpvhost.c).
//! fpvhost's own thread runs libfpv and writes the drone camera into the game's camera object;
//! this mod only fills in requests and reads status. No calls cross between the two.

use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
use core::sync::atomic::{AtomicI32, AtomicI64, Ordering};

use zrox::{Error, Result, Vec3};

const MAGIC: u32 = 0x5650_4C46;
const VERSION: u32 = 17;
pub const MAX_SIGNAL_LINES: usize = 320;
pub const SIGNAL_BYTES: usize = 5;
pub const MAX_OPTIONS: usize = 22;
pub const OSD_COLS: usize = 30;
pub const OSD_CELLS: usize = 16 * OSD_COLS;
pub const MAX_PLANES: usize = 48;

/// A surface a line probe hit, valid as a disc of `radius` around `point` (fpvhost.c WorldPlane).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Plane {
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub radius: f32,
    /// 0: the map or something without physics; else an id for the moving thing that was hit.
    pub object: u32,
    /// With `object`: where that thing is and how fast it moves (game world, m and m/s), for
    /// fpvhost to move the disc along between our publishes.
    pub origin: [f32; 3],
    pub velocity: [f32; 3],
    /// With `object`: its rotation, quaternion x, y, z, w (local right, forward, up to game world,
    /// right-handed), and how fast it turns (rad/s, world axes). Identity and zero when unknown.
    pub rotation: [f32; 4],
    pub angular: [f32; 3],
}

pub const CMD_SPAWN: u32 = 1;
#[allow(dead_code)]
pub const CMD_DESPAWN: u32 = 2;
pub const CMD_FLIP: u32 = 3;
pub const CMD_PARK: u32 = 4;
pub const CMD_RESUME: u32 = 5;

pub const STATE_STARTING: i32 = 0;
pub const STATE_READY: i32 = 1;
pub const STATE_FLYING: i32 = 2;
/// The drone is parked: disarmed and silent, it falls and comes to rest, and waits for `resume`.
pub const STATE_PARKED: i32 = 3;

/// Published with the world probes. Zero duration leaves the live camera alone.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CameraStep {
    pub last_lens: [f32; 3],
    pub velocity: [f32; 3],
    pub forward: [f32; 3],
    pub fov: f32,
    pub seconds: f32,
}

#[repr(C)]
pub struct Bridge {
    magic: u32,
    version: u32,
    request: AtomicI32,
    done: AtomicI32,
    command: u32,
    spawn: [f32; 3],
    heading: f32,
    ground: f32,
    camera: AtomicI64,
    writing: AtomicI32,
    state: AtomicI32,
    writes: AtomicI32,
    position: [f32; 3],
    speed_kmh: f32,
    armed: u32,
    message: [u8; 160],
    velocity: [f32; 3],
    world_seq: AtomicI32,
    water: f32,
    has_water: u32,
    plane_count: u32,
    /// The game runs (not paused): the mod's clock (ms, low 32 bits, never 0) at its last tick;
    /// 0 while the game is paused. The host pauses the drone when it is 0 or goes stale.
    game_alive: u32,
    /// `now_us` when the planes were probed, for fpvhost to move them on from there.
    world_us: u64,
    planes: [Plane; MAX_PLANES],
    cell_voltage: f32,
    throttle: f32,
    opt_request: AtomicI32,
    opt_done: AtomicI32,
    opt_index: i32,
    opt_delta: i32,
    menu_seq: AtomicI32,
    opt_count: u32,
    opt_values: [i32; MAX_OPTIONS],
    opt_labels: [[u8; 24]; MAX_OPTIONS],
    opt_texts: [[u8; 40]; MAX_OPTIONS],
    configurator: [u8; 64],
    osd_seq: AtomicI32,
    osd_rows: u32,
    osd: [u8; OSD_CELLS],
    pilot: [f32; 3],
    pilot_valid: u32,
    flags: u32,
    video_noise: f32,
    video_seq: AtomicI32,
    video_line_count: u32,
    video_picture_lines: u32,
    video_roll: f32,
    video_lines: [u8; MAX_SIGNAL_LINES * SIGNAL_BYTES],
    /// Bit 0: libfpv's settings window is open (it has the mouse and keyboard); bit 1: F1 is its key.
    overlay_open: u32,
    /// The drone's props, motors and arms in camera space (fpvhost.c publish_props).
    props_seq: AtomicI32,
    prop_count: u32,
    prop_tan: f32,
    prop_radius: f32,
    prop_blades: u32,
    prop_ducted: u32,
    prop_axes: [f32; 9],
    prop_center: [f32; 3],
    prop_hubs: [f32; 16],
    prop_broken: u32,
    rotation: [f32; 4],
    drone_model: u32,
    /// mod -> host: 0 the drone's camera, 1 the game's own camera (F1), for libfpv's Auto hearing.
    view: u32,
    /// mod -> host: the game's mean wind (wind.rs), m/s, the way the air moves; with `wind_valid`.
    wind: [f32; 3],
    wind_valid: u32,
    /// NUL-terminated UTF-8 profile directory, immutable after host startup.
    data_dir: [u8; 260 * 3],
    camera_step: CameraStep,
    hazard_seq: AtomicI32,
    track_seq: AtomicI32,
    track: Track,
    /// mod -> host: up by 2 per shot that hits, odd while `kick` is written.
    kick_seq: AtomicI32,
    /// mod -> host: the latest hit's shove, m/s in game world axes.
    kick: [f32; 3],
}

/// One coherent snapshot for the recorded aircraft. No member participates
/// in the live world's physics, surface probes or radio state.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Track {
    pub mode: u32,
    pub flags: u32,
    pub at: [f32; 3],
    pub rotation: [f32; 4],
    pub lens: [f32; 3],
    pub speed: f32,
    pub volts: f32,
    pub altitude: f32,
    pub rate: f32,
    pub whoop: u32,
    tan: f32,
    radius: f32,
    blades: u32,
    ducted: u32,
    axes: [f32; 9],
    center: [f32; 3],
    hubs: [f32; 16],
    broken: u32,
}

impl Track {
    pub const GOGGLES: u32 = 1;
    pub const FREE: u32 = 2;

    pub fn watching(&self) -> bool {
        matches!(self.mode, Self::GOGGLES | Self::FREE)
    }

    pub fn props(&self) -> Option<Props> {
        if !(0.001..0.5).contains(&self.radius) || !(2..=6).contains(&self.blades)
            || !self.tan.is_finite()
            || !self.axes.iter().chain(&self.center).chain(&self.hubs).all(|v| v.is_finite())
        {
            return None;
        }
        Some(Props {
            tan: self.tan,
            radius: self.radius,
            blades: self.blades,
            ducted: self.ducted != 0,
            axes: self.axes,
            center: self.center,
            hubs: self.hubs,
            broken: self.broken,
        })
    }
}


/// The drone's own props as the onboard camera sees them. Camera space: x right, y up,
/// z forward, metres.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Props {
    /// tan of half the vertical field of view.
    pub tan: f32,
    pub radius: f32,
    pub blades: u32,
    pub ducted: bool,
    /// The drone's right, forward and up axes.
    pub axes: [f32; 9],
    pub center: [f32; 3],
    /// Per motor: hub x, y, z and rpm (+ turns from right toward forward).
    pub hubs: [f32; 16],
    pub broken: u32,
}

impl Props {
    pub fn five_inch_or_larger(&self) -> bool {
        !self.ducted && self.radius.is_finite() && self.radius >= 0.060
    }

    /// Live prop radius in metres. Includes 5.1-inch racers and excludes ducted whoops.
    pub fn five_inch(&self) -> bool {
        self.five_inch_or_larger() && self.radius <= 0.0675
    }

    /// Undo the camera-space transform. The flight model and the contact
    /// probes both use body axes, independently of the pilot's camera tilt.
    pub fn motor_offset(&self, i: usize) -> [f32; 3] {
        [0, 3, 6].map(|a| (0..3).map(|k| (self.hubs[4 * i + k] - self.center[k]) * self.axes[a + k]).sum())
    }
}

/// The menu's rows as the host published them.
#[derive(Clone, Default, PartialEq)]
pub struct MenuRows {
    pub values: alloc::vec::Vec<i32>,
    pub labels: alloc::vec::Vec<alloc::string::String>,
    pub texts: alloc::vec::Vec<alloc::string::String>,
}

/// Option rows (fpvhost.c O_*).
pub const OPT_VIDEO: usize = 1;
pub const OPT_ASPECT: usize = 2;
pub const OPT_OSD: usize = 3;
pub const OPT_TONE: usize = 12;
pub const OPT_PROPS: usize = 13;
pub const OPT_CONFIGURATOR: usize = 15;
pub const OPT_PILOT_GEAR: usize = 17;
/// War mode: the war drone only, and it explodes on vehicles and people (war.rs).
pub const OPT_WAR_MODE: usize = 18;
pub const OPT_NPC_REACTIONS: usize = 19;
/// People extras: 0 off, 1 on, 2 on with police (npc.rs).
pub const OPT_PEOPLE_EXTRAS: usize = 20;
/// People: game reactions: 0 off, 1 on (react.rs).
pub const OPT_PEOPLE_GAME: usize = 21;
/// fpv_drone_flags: the pilot's OSD disable switch is on.
pub const FLAG_OSD_DISABLED: u32 = 1 << 9;
/// fpv_drone_flags: libfpv hears the drone from the pilot (its "Hear the drone from" setting and
/// the view): the game's own sound is then heard from the character too.
pub const FLAG_HEARD_FROM_PILOT: u32 = 1 << 12;

const _: () = {
    assert!(core::mem::size_of::<Plane>() == 84);
    assert!(core::mem::offset_of!(Plane, rotation) == 56);
    assert!(core::mem::offset_of!(Plane, angular) == 72);
    assert!(core::mem::offset_of!(Bridge, camera) == 40);
    assert!(core::mem::offset_of!(Bridge, writing) == 48);
    assert!(core::mem::offset_of!(Bridge, message) == 80);
    assert!(core::mem::offset_of!(Bridge, world_seq) == 252);
    assert!(core::mem::offset_of!(Bridge, world_us) == 272);
    assert!(core::mem::offset_of!(Bridge, planes) == 280);
    assert!(core::mem::offset_of!(Bridge, opt_request) == 4320);
    assert!(core::mem::offset_of!(Bridge, opt_values) == 4344);
    assert!(core::mem::offset_of!(Bridge, opt_labels) == 4432);
    assert!(core::mem::offset_of!(Bridge, opt_texts) == 4960);
    assert!(core::mem::offset_of!(Bridge, configurator) == 5840);
    assert!(core::mem::offset_of!(Bridge, osd_seq) == 5904);
    assert!(core::mem::offset_of!(Bridge, osd) == 5912);
    assert!(core::mem::offset_of!(Bridge, pilot) == 6392);
    assert!(core::mem::offset_of!(Bridge, video_seq) == 6416);
    assert!(core::mem::offset_of!(Bridge, video_lines) == 6432);
    assert!(core::mem::offset_of!(Bridge, overlay_open) == 6432 + MAX_SIGNAL_LINES * SIGNAL_BYTES);
    assert!(core::mem::offset_of!(Bridge, props_seq) == 6432 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 4);
    assert!(core::mem::offset_of!(Bridge, prop_hubs) == 6432 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 76);
    assert!(core::mem::offset_of!(Bridge, rotation) == 6432 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 144);
    assert!(core::mem::offset_of!(Bridge, view) == 6432 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 164);
    assert!(core::mem::offset_of!(Bridge, wind) == 6432 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 168);
    assert!(core::mem::offset_of!(Bridge, data_dir) == 6432 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 184);
    assert!(core::mem::size_of::<CameraStep>() == 44);
    assert!(core::mem::offset_of!(Bridge, camera_step) == 8996);
    assert!(core::mem::offset_of!(Bridge, hazard_seq) == 9040);
    assert!(core::mem::offset_of!(Bridge, track) == 9048);
    assert!(core::mem::size_of::<Track>() == 200);
    assert!(core::mem::offset_of!(Bridge, kick_seq) == 9248);
    assert!(core::mem::offset_of!(Bridge, kick) == 9252);
    assert!(core::mem::size_of::<Bridge>() == 9264);
};

static mut BRIDGE: usize = 0;

/// Remembers the bridge address the loader put in our config.
pub fn set(address: u64) {
    // SAFETY: written once while the mod registers, before any reader runs.
    unsafe { BRIDGE = address as usize };
}

pub fn get() -> Result<&'static Bridge> {
    // SAFETY: set once during registration.
    let at = unsafe { BRIDGE };
    if at == 0 {
        return Err(Error::Refused("fpvhost is not running (no bridge in the config)"));
    }
    // SAFETY: the loader got this address from fpvhost, which keeps the block for the process'
    // life. Fields the host writes are only read through atomics or volatile reads.
    // Check the common header before borrowing the full block. Older hosts have a shorter tail.
    let b = at as *const Bridge;
    if unsafe { read_volatile(addr_of!((*b).magic)) } != MAGIC || unsafe { read_volatile(addr_of!((*b).version)) } != VERSION {
        return Err(Error::Refused("fpvhost.dll is a different version than this mod"));
    }
    Ok(unsafe { &*b })
}

impl Bridge {
    pub fn data_dir(&self) -> Option<&str> {
        let dir = core::ffi::CStr::from_bytes_until_nul(&self.data_dir).ok()?.to_str().ok()?;
        (!dir.is_empty()).then_some(dir)
    }

    fn raw(&self) -> *mut Bridge {
        self as *const Bridge as *mut Bridge
    }

    pub fn state(&self) -> i32 {
        self.state.load(Ordering::Acquire)
    }

    /// Whether the host has handled every request so far.
    pub fn idle(&self) -> bool {
        self.done.load(Ordering::Acquire) == self.request.load(Ordering::Acquire)
    }

    pub fn spawn(&self, at: Vec3, heading: f32, ground: f32) {
        let p = self.raw();
        // SAFETY: the host reads these only after `request` changes (SeqCst below).
        unsafe {
            write_volatile(addr_of_mut!((*p).spawn), [at.x, at.y, at.z]);
            write_volatile(addr_of_mut!((*p).heading), heading);
            write_volatile(addr_of_mut!((*p).ground), ground);
            write_volatile(addr_of_mut!((*p).command), CMD_SPAWN);
        }
        self.request.fetch_add(1, Ordering::SeqCst);
    }

    /// Tells the host whether the game is running (each tick) or paused.
    pub fn set_game_running(&self, running: bool) {
        let v = if running { (zrox_rt::sys::now_ms() as u32) | 1 } else { 0 };
        // SAFETY: a plain u32 the host only reads.
        unsafe { write_volatile(addr_of_mut!((*self.raw()).game_alive), v) };
    }

    pub fn flip(&self) {
        // SAFETY: as in `spawn`.
        unsafe { write_volatile(addr_of_mut!((*self.raw()).command), CMD_FLIP) };
        self.request.fetch_add(1, Ordering::SeqCst);
    }

    fn command(&self, command: u32) {
        // SAFETY: as in `spawn`.
        unsafe { write_volatile(addr_of_mut!((*self.raw()).command), command) };
        self.request.fetch_add(1, Ordering::SeqCst);
    }

    /// Disarms the drone on idle sticks and silences it; it falls to rest and waits for `resume`.
    pub fn park(&self) {
        self.command(CMD_PARK);
    }

    /// Flies the parked drone on from where it rests.
    pub fn resume(&self) {
        self.command(CMD_RESUME);
    }

    #[allow(dead_code)]
    pub fn despawn(&self) {
        // SAFETY: as in `spawn`.
        unsafe { write_volatile(addr_of_mut!((*self.raw()).command), CMD_DESPAWN) };
        self.request.fetch_add(1, Ordering::SeqCst);
    }

    /// Lets the host write the drone camera into this camera object.
    pub fn attach_camera(&self, object: usize) {
        self.camera.store(object as i64, Ordering::SeqCst);
    }

    /// Stops the host writing the camera object, and waits for a write in progress to finish.
    /// True once no write is in progress: the game may then destroy the camera. False if the host
    /// was still inside a write when the wait gave up (its thread stalled): the camera must then
    /// be left alive, since the host may still write it.
    #[must_use]
    pub fn detach_camera(&self) -> bool {
        self.camera.store(0, Ordering::SeqCst);
        let mut spins = 0u32;
        while self.writing.load(Ordering::SeqCst) != 0 {
            if spins >= 50_000_000 {
                return false;
            }
            core::hint::spin_loop();
            spins += 1;
        }
        true
    }

    pub fn writes(&self) -> i32 {
        self.writes.load(Ordering::Relaxed)
    }

    pub fn hazards(&self) -> i32 {
        self.hazard_seq.load(Ordering::Acquire)
    }

    /// Keep the preceding snapshot if a concurrent publication wins every retry.
    pub fn track(&self) -> Option<Track> {
        for _ in 0..8 {
            let seq = self.track_seq.load(Ordering::Acquire);
            if seq & 1 != 0 { continue; }
            // SAFETY: repr(C), all bit patterns valid, bracketed by the host sequence.
            let track = unsafe { read_volatile(addr_of!(self.track)) };
            core::sync::atomic::fence(Ordering::Acquire);
            if self.track_seq.load(Ordering::Relaxed) == seq { return Some(track); }
        }
        None
    }

    pub fn position(&self) -> Vec3 {
        // SAFETY: plain floats the host updates; a torn read only mixes two recent positions.
        let p = unsafe { read_volatile(addr_of!(self.position)) };
        Vec3::new(p[0], p[1], p[2])
    }

    /// The drone's attitude, quaternion (x, y, z, w); a torn read is a few ms stale, not wrong.
    pub fn rotation(&self) -> [f32; 4] {
        unsafe { read_volatile(addr_of!(self.rotation)) }
    }

    /// larpfpv.ini drone_model: 0 none, 1 the game's drone prop where the drone flies.
    pub fn drone_model(&self) -> u32 {
        unsafe { read_volatile(addr_of!(self.drone_model)) }
    }

    pub fn velocity(&self) -> Vec3 {
        let v = unsafe { read_volatile(addr_of!(self.velocity)) };
        Vec3::new(v[0], v[1], v[2])
    }

    /// Publishes the surfaces around the drone. The host copies a set only when `world_seq` is
    /// even and unchanged across its copy.
    pub fn publish_world(&self, planes: &[Plane], water: Option<f32>, step: Option<CameraStep>) {
        let p = self.raw();
        let n = planes.len().min(MAX_PLANES);
        self.world_seq.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the host ignores the block while world_seq is odd.
        unsafe {
            for (i, plane) in planes[..n].iter().enumerate() {
                write_volatile(addr_of_mut!((*p).planes[i]), *plane);
            }
            write_volatile(addr_of_mut!((*p).plane_count), n as u32);
            // Stamped with when the probes started (the poses' moment), not now: the probes take a
            // few milliseconds, and a late stamp put moving things behind where they were, by
            // more the faster they went (a drone on a bus that pulls away hops back).
            let now = zrox_rt::sys::now_us();
            let probed = crate::world::probed_us();
            let stamp = if probed != 0 && probed <= now && now - probed < 100_000 { probed } else { now };
            write_volatile(addr_of_mut!((*p).world_us), stamp);
            write_volatile(addr_of_mut!((*p).camera_step), step.unwrap_or_default());
            write_volatile(addr_of_mut!((*p).water), water.unwrap_or(0.0));
            write_volatile(addr_of_mut!((*p).has_water), water.is_some() as u32);
        }
        self.world_seq.fetch_add(1, Ordering::SeqCst);
    }

    /// Shoves the drone by `dv` (a shot that hits); returns the hit's number. The host counts
    /// every hit, and applies the latest kick only when `kick_seq` is even and unchanged across its copy.
    pub fn kick(&self, dv: Vec3) -> i32 {
        self.kick_seq.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the host ignores `kick` while kick_seq is odd.
        unsafe { write_volatile(addr_of_mut!((*self.raw()).kick), [dv.x, dv.y, dv.z]) };
        self.kick_seq.fetch_add(1, Ordering::SeqCst).wrapping_add(1) / 2
    }

    pub fn cell_voltage(&self) -> f32 {
        unsafe { read_volatile(addr_of!(self.cell_voltage)) }
    }

    #[allow(dead_code)]
    pub fn throttle(&self) -> f32 {
        unsafe { read_volatile(addr_of!(self.throttle)) }
    }

    pub fn speed_kmh(&self) -> f32 {
        unsafe { read_volatile(addr_of!(self.speed_kmh)) }
    }

    pub fn armed(&self) -> bool {
        unsafe { read_volatile(addr_of!(self.armed)) != 0 }
    }

    pub fn options_idle(&self) -> bool {
        self.opt_done.load(Ordering::Acquire) == self.opt_request.load(Ordering::Acquire)
    }

    /// Asks the host to change option index by delta (0: the row's action).
    pub fn change_option(&self, index: usize, delta: i32) {
        let p = self.raw();
        // SAFETY: the host reads these only after opt_request changes.
        unsafe {
            write_volatile(addr_of_mut!((*p).opt_index), index as i32);
            write_volatile(addr_of_mut!((*p).opt_delta), delta);
        }
        self.opt_request.fetch_add(1, Ordering::SeqCst);
    }

    /// The menu rows, if a whole set could be read.
    pub fn menu_rows(&self) -> Option<MenuRows> {
        let s1 = self.menu_seq.load(Ordering::Acquire);
        if s1 & 1 != 0 || s1 == 0 {
            return None;
        }
        // SAFETY: plain data the host rewrites only while menu_seq is odd; checked below.
        let (count, values, labels, texts) = unsafe {
            (
                read_volatile(addr_of!(self.opt_count)) as usize,
                read_volatile(addr_of!(self.opt_values)),
                read_volatile(addr_of!(self.opt_labels)),
                read_volatile(addr_of!(self.opt_texts)),
            )
        };
        if self.menu_seq.load(Ordering::Acquire) != s1 {
            return None;
        }
        let n = count.min(MAX_OPTIONS);
        Some(MenuRows {
            values: values[..n].to_vec(),
            labels: labels[..n].iter().map(|l| text(l)).collect(),
            texts: texts[..n].iter().map(|l| text(l)).collect(),
        })
    }

    /// Betaflight's OSD characters and the rows it shows, with the sequence they came with.
    pub fn osd(&self, out: &mut [u8; OSD_CELLS]) -> Option<(i32, usize)> {
        // The host's write takes well under a microsecond: a few tries always find a whole set.
        (0..8).find_map(|_| self.osd_once(out))
    }

    fn osd_once(&self, out: &mut [u8; OSD_CELLS]) -> Option<(i32, usize)> {
        let s1 = self.osd_seq.load(Ordering::Acquire);
        if s1 & 1 != 0 || s1 == 0 {
            return None;
        }
        // SAFETY: as in menu_rows.
        let (cells, rows) = unsafe { (read_volatile(addr_of!(self.osd)), read_volatile(addr_of!(self.osd_rows))) };
        if self.osd_seq.load(Ordering::Acquire) != s1 {
            return None;
        }
        *out = cells;
        Some((s1, (rows as usize).clamp(1, 16)))
    }

    pub fn set_pilot(&self, feet: Option<Vec3>) {
        let p = self.raw();
        // SAFETY: plain floats; a torn read only mixes two recent positions.
        unsafe {
            if let Some(f) = feet {
                write_volatile(addr_of_mut!((*p).pilot), [f.x, f.y, f.z]);
            }
            write_volatile(addr_of_mut!((*p).pilot_valid), feet.is_some() as u32);
        }
    }

    /// The wind the drone flies in (m/s, the way the air moves; x east, y north). None: still air.
    pub fn set_wind(&self, wind: Option<[f32; 2]>) {
        let p = self.raw();
        // SAFETY: plain floats; a torn read only mixes two means a tick apart.
        unsafe {
            if let Some([x, y]) = wind {
                write_volatile(addr_of_mut!((*p).wind), [x, y, 0.0]);
            }
            write_volatile(addr_of_mut!((*p).wind_valid), wind.is_some() as u32);
        }
    }

    /// The analog signal of the last field (fpvhost.c publish_signal): its sequence, the lines
    /// (picture first), how many are picture, and the roll. None while there is none.
    pub fn signal(&self, out: &mut alloc::vec::Vec<u8>) -> Option<(i32, usize, usize, f32)> {
        for _ in 0..8 {
            let s1 = self.video_seq.load(Ordering::Acquire);
            if s1 & 1 != 0 {
                continue;
            }
            // SAFETY: as in menu_rows.
            let (n, pic, roll) = unsafe {
                (
                    read_volatile(addr_of!(self.video_line_count)) as usize,
                    read_volatile(addr_of!(self.video_picture_lines)) as usize,
                    read_volatile(addr_of!(self.video_roll)),
                )
            };
            let n = n.min(MAX_SIGNAL_LINES);
            out.clear();
            let base = addr_of!(self.video_lines) as *const u8;
            for i in 0..n * SIGNAL_BYTES {
                out.push(unsafe { read_volatile(base.add(i)) });
            }
            if self.video_seq.load(Ordering::Acquire) != s1 {
                continue;
            }
            return if n == 0 { None } else { Some((s1, n, pic.min(n), roll)) };
        }
        None
    }

    /// Frame geometry for the reflection prop and optional in-view blades.
    pub fn props(&self) -> Option<Props> {
        for _ in 0..8 {
            let s1 = self.props_seq.load(Ordering::Acquire);
            if s1 & 1 != 0 {
                continue;
            }
            // SAFETY: as in menu_rows.
            let (count, p) = unsafe {
                (
                    read_volatile(addr_of!(self.prop_count)),
                    Props {
                        tan: read_volatile(addr_of!(self.prop_tan)),
                        radius: read_volatile(addr_of!(self.prop_radius)),
                        blades: read_volatile(addr_of!(self.prop_blades)),
                        ducted: read_volatile(addr_of!(self.prop_ducted)) != 0,
                        axes: read_volatile(addr_of!(self.prop_axes)),
                        center: read_volatile(addr_of!(self.prop_center)),
                        hubs: read_volatile(addr_of!(self.prop_hubs)),
                        broken: read_volatile(addr_of!(self.prop_broken)),
                    },
                )
            };
            if self.props_seq.load(Ordering::Acquire) != s1 {
                continue;
            }
            return if count == 4 { Some(p) } else { None };
        }
        None
    }

    pub fn video_noise(&self) -> f32 {
        unsafe { read_volatile(addr_of!(self.video_noise)) }
    }

    /// Whether libfpv's settings window is open (fpvhost ui.c).
    pub fn overlay_open(&self) -> bool {
        unsafe { read_volatile(addr_of!(self.overlay_open)) & 1 != 0 }
    }

    /// Whether the player picked F1 as libfpv's settings key: it then opens the window, not the outside view.
    pub fn f1_is_settings_key(&self) -> bool {
        unsafe { read_volatile(addr_of!(self.overlay_open)) & 2 != 0 }
    }

    /// Tells fpvhost which view shows: the game's own camera (F1) or the drone's.
    pub fn set_view(&self, outside: bool) {
        // SAFETY: a plain u32 the host only reads.
        unsafe { write_volatile(addr_of_mut!((*self.raw()).view), outside as u32) }
    }

    pub fn flags(&self) -> u32 {
        unsafe { read_volatile(addr_of!(self.flags)) }
    }

    /// The host's last status line.
    pub fn message(&self) -> alloc::string::String {
        let m = unsafe { read_volatile(addr_of!(self.message)) };
        let n = m.iter().position(|&c| c == 0).unwrap_or(m.len());
        alloc::string::String::from_utf8_lossy(&m[..n]).into_owned()
    }
}

fn text(bytes: &[u8]) -> alloc::string::String {
    let n = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
    alloc::string::String::from_utf8_lossy(&bytes[..n]).into_owned()
}
