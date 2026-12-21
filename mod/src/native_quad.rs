//! Private quad add-ons only. No replacement of the stock drone or other resources.
use zrox_rt::{engine::rd, sys};
type Status = Result<u32, &'static str>;
#[repr(C)]
struct Key {
    kind: u32,
    pad: u32,
    hash: u64,
}

unsafe fn stream(addon: Option<(*const u8, u64, u32, bool)>) -> Status {
    let base = zrox::hooks::game_base();
    if base == 0 || rd::<u16>(base) != 0x5a4d {
        return Err("image missing");
    }
    let pe = rd::<u32>(base + 0x3c) as usize;
    if pe > 0xf00
        || rd::<u32>(base + pe) != 0x4550
        || rd::<u32>(base + pe + 8) != 0x6af783d4
        || rd::<u32>(base + pe + 0x50) != 0x0b06d000
    {
        return Err("image mismatch");
    }
    macro_rules! method {
        ($addr:expr, ($($ty:ty),*) -> $out:ty) => {{
            let addr:usize=$addr;
            if !(base+0x1000..base+0xb06d000).contains(&addr) {return Err("unexpected stream method");}
            core::mem::transmute::<usize,unsafe extern "win64" fn($($ty),*) -> $out>(addr)
        }}
    }

    let (ty, h64, h32, handle) = if let Some((path, key, j, metadata)) = addon {
        let raw = rd::<usize>(base + 0x07bc7fc0);
        let vt = base + 0x0631cdd0;
        if raw == 0 || rd::<usize>(raw) != vt {
            return Err("raw streamer unavailable");
        }

        let handle = method!(rd(vt+0x2a8),(usize,*const u8)->u16)(raw, path) as u32;
        if handle == 0xffff {
            return Err("file not accepted");
        }
        let ty = method!(rd(vt+0x2c0),(usize,u32)->u32)(raw, handle);
        let h32 = method!(rd(vt+0x2b0),(usize,u32)->u32)(raw, handle);
        let h64 = method!(rd(vt+0x2b8),(usize,u32)->u64)(raw, handle);
        let resource = method!(rd(vt+0x308),(usize,u32)->u8)(raw, handle);

        if resource != 1 || ty != if metadata { 74 } else { 2 } || (key, j) != (h64, h32) {
            return Err("asset identity mismatch");
        }
        (ty, h64, h32, handle)
    } else {
        // Read-only lookup of the stock type pack (1.0.2.1 .ztyp module).
        (74, 0x0ffdde521aaa4eccu64, 0xed73826cu32, 0)
    };
    let module = method!(base+0x055aec90,(u32)->usize)(ty);
    if module == 0 {
        return Err("no streaming module");
    }
    let table = rd::<usize>(module);
    if !(base..base + 0xb06cf00).contains(&table) {
        return Err("unexpected module table");
    }
    let wide = method!(rd(table+0xc8),(usize)->u8)(module) != 0;

    let key = Key {
        kind: if wide { 4 } else { 3 },
        pad: 0,
        hash: if wide { h64 } else { h32 as u64 },
    };
    let mut local = 0x3fffffu32;
    method!(rd(table+0x10),(usize,*mut u32,*const Key)->())(module, &mut local, &key);
    // Z-ROX AssetStore::object uses the low 22 bits of the slot ID.
    let slot = local & 0x3fffff;
    let start = rd::<u32>(module + 8);

    if addon.is_some() {
        // VISE's add-on path, only for the private names with no stock slot.
        if slot != 0x3fffff {
            return Err("spin asset name taken");
        }
        let mut id = u32::MAX;
        method!(base+0x0258e220,(*mut u32,u32)->*mut u32)(&mut id, handle);
        if id == u32::MAX {
            return Err("spin registration refused");
        }
        return Ok(id);
    }
    if slot == 0x3fffff {
        return Err("stock drone slot missing");
    }
    let mut index = u32::MAX;
    method!(base+0x04d9edb0,(u32,*mut u32,u32)->*mut u32)(start, &mut index, slot);
    if index == u32::MAX {
        return Err("invalid index");
    }

    Ok(index)
}
// Game-thread only. Retain the stock definition while the mod can spawn or park the entity.
use core::sync::atomic::{AtomicU32, Ordering};
use zrox_rt::engine;
static TYPES: AtomicU32 = AtomicU32::new(u32::MAX);
const UNAVAILABLE: u32 = u32::MAX - 1;

/// Creation can fail even for known definitions. Count occupied slots only
/// on a failure, at most once per five seconds across drone and pilot props.
pub fn report_refusal(source: &str, hash: u64, known: bool, obj: usize) {
    use core::sync::atomic::AtomicU64;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = sys::now_us();
    if now < NEXT.load(Ordering::Relaxed) { return; }
    NEXT.store(now + 5_000_000, Ordering::Relaxed);
    let pool = engine::Pool::Objects;
    zrox::log!("larp-fpv: {source} creation refused, model={hash:#x}, lookup={known}, object={obj:#x}, objects={}/{}",
        pool.count(), pool.capacity());
}

pub fn request_types() {
    if TYPES.load(Ordering::Relaxed) != u32::MAX {
        return;
    }
    TYPES.store(UNAVAILABLE, Ordering::Relaxed);
    match unsafe { stream(None) } {
        Ok(id) if id < UNAVAILABLE => {
            let loaded = engine::streaming_object_loaded(id);
            zrox::log!("native quad: requesting stock types index={id} loaded={loaded}");
            engine::request_streaming_object(id);
            TYPES.store(id, Ordering::Relaxed);
        }
        Err(e) => zrox::log!("native quad: stock types lookup failed ({e})"),
        _ => {}
    }
}

pub fn report_types() {
    let id = TYPES.load(Ordering::Relaxed);
    if id < UNAVAILABLE {
        let loaded = engine::streaming_object_loaded(id);
        zrox::log!("native quad: stock types index={id} loaded={loaded}");
    }
}

static SPIN: AtomicU32 = AtomicU32::new(u32::MAX);
fn spin_register() -> Status {
    #[cfg(target_os = "linux")]
    let dir = crate::pengvin::cache_dir().ok_or("no verified Linux cache")?;
    #[cfg(not(target_os = "linux"))]
    let dir = {
        let root = zrox_rt::win32::env_var("LOCALAPPDATA").ok_or("no local app data")?;
        if root.as_bytes().get(1..3) != Some(b":\\") {
            return Err("expected local absolute path");
        }
        alloc::format!(r"{}\{}", root, crate::spin_files::CACHE)
    };
    let mut paths = alloc::vec::Vec::new();
    for (name, key, j, size, sum) in crate::spin_files::FILES {
        let mut path = alloc::format!("{}{}{}", dir, if cfg!(target_os = "linux") { "/" } else { "\\" }, name);
        if path.len() >= 250 || path.contains('\0') {
            return Err("bad spin path");
        }
        let wide: alloc::vec::Vec<u16> = path.encode_utf16().collect();
        let bytes = sys::read_file(&sys::WidePath::join(&[&wide], ""), size + 1)
            .ok_or("missing spin asset")?;
        if bytes.len() != size || crate::spin_files::checksum(&bytes) != sum {
            return Err("spin asset checksum mismatch");
        }
        path.push('\0');

        paths.push((path, name, key, j));
    }
    // Check every file before making any registration permanent.
    let mut pack = u32::MAX;
    for (path, name, key, j) in paths {
        pack = unsafe {
            stream(Some((
                path.leak().as_ptr(),
                key,
                j,
                name.ends_with(".ztyp"),
            )))
        }?;
        zrox::log!("native spin: registered {name} index={pack}");
    }
    Ok(pack)
}

// Shared by the drone assemblies and pilot gear, including stock-frame flights.
fn request_pack() -> Option<u32> {
    let mut id = SPIN.load(Ordering::Relaxed);
    if id == u32::MAX {
        SPIN.store(UNAVAILABLE, Ordering::Relaxed);
        match spin_register() {
            Ok(i) if i < UNAVAILABLE => {
                id = i;
                engine::request_streaming_object(id);
                SPIN.store(id, Ordering::Relaxed);
            }
            Err("missing spin asset") => {
                SPIN.store(u32::MAX, Ordering::Relaxed);
                return None;
            }
            Err(e) => {
                zrox::log!("native spin: static fallback ({e})");
                return None;
            }
            _ => return None,
        }
    }
    if id >= UNAVAILABLE {
        return None;
    }
    Some(id)
}

pub fn model_ready(key: u64) -> bool {
    request_pack().is_some_and(engine::streaming_object_loaded)
        && engine::lookup_model(key).is_some()
}

use crate::airframe::Airframe;

impl Airframe {
    // Frame, moving parts, then complete static fallback. Quad groups have two
    // blade hands. Wings have a pusher and one or two sets of paired linkages.
    pub fn meshes(self) -> Option<core::ops::Range<usize>> {
        use crate::spin_files::{CHUPITO_INDEX, MOJITO_INDEX, SANTA_INDEX, ERA_INDEX};
        Some(match self {
            Self::Stock => return None,
            Self::Five => 0..4,
            Self::Era => ERA_INDEX..ERA_INDEX + 4,
            Self::EraNano => ERA_INDEX..ERA_INDEX + 6,
            Self::Air65 => 4..8,
            Self::Meteor75 => 8..12,
            Self::Chupito => CHUPITO_INDEX..MOJITO_INDEX,
            Self::MojitoGT => MOJITO_INDEX..MOJITO_INDEX + 15,
            Self::Sleigh => SANTA_INDEX..ERA_INDEX,
        })
    }
}

pub fn spin_ready(kind: Airframe, report: bool) -> bool {
    let Some(files) = kind.meshes() else { return false; };
    let Some(id) = request_pack() else { return false; };
    let loaded = engine::streaming_object_loaded(id);
    let ready = loaded
        && crate::spin_files::FILES[files]
            .iter()
            .all(|f| engine::lookup_model(f.1).is_some());
    if report {
        zrox::log!("native spin: {kind:?} pack loaded={loaded} definitions ready={ready}");
    }
    ready
}

pub fn release_types() {
    let spin = SPIN.swap(u32::MAX, Ordering::Relaxed);
    if spin < UNAVAILABLE {
        engine::release_streaming_object(spin);
    }
    let id = TYPES.swap(u32::MAX, Ordering::Relaxed);
    if id < UNAVAILABLE {
        engine::release_streaming_object(id);
    }
}
