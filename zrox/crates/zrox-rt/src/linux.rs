//! OS services for a native PengVIn mod. No guest import table or Windows process data.
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{MutexGuard, OnceLock};
use std::time::{Duration, UNIX_EPOCH};

pub struct Platform {
    pub dir: String,
    pub key: fn(u8) -> bool,
    pub focus: fn() -> bool,
}
pub static PLATFORM: OnceLock<Platform> = OnceLock::new();

pub fn key_down(vk: i32) -> bool {
    let Ok(key) = u8::try_from(vk) else { return false };
    PLATFORM.get().is_some_and(|p| (p.key)(key))
}
pub fn focused() -> bool {
    PLATFORM.get().is_some_and(|p| (p.focus)())
}
pub fn exe_dir() -> Vec<u16> {
    let mut dir = PLATFORM.get().map(|p| p.dir.clone()).unwrap_or_default();
    if !dir.ends_with('/') {
        dir.push('/');
    }
    dir.encode_utf16().collect()
}

pub fn abort() -> ! {
    std::process::abort()
}
pub fn sleep_ms(ms: u32) {
    std::thread::sleep(Duration::from_millis(ms.into()))
}

// The script callback is a single execution lane, even when the fiber migrates.
// Runtime::dispatch separately protects against concurrent and reentrant callbacks.
pub fn thread_id() -> u32 {
    1
}

pub fn now_us() -> u64 {
    // x86_64 Linux CLOCK_MONOTONIC. Must share the origin of the flight worker.
    unsafe extern "C" {
        fn clock_gettime(clock: i32, ts: *mut [i64; 2]) -> i32;
    }
    let mut ts = [0, 0];
    if unsafe { clock_gettime(1, &mut ts) } != 0 {
        return 0;
    }
    ts[0] as u64 * 1_000_000 + ts[1] as u64 / 1_000
}
pub fn now_ms() -> u64 {
    now_us() / 1_000
}

pub struct Mutex<T>(std::sync::Mutex<T>);
impl<T> Mutex<T> {
    pub const fn new(value: T) -> Self {
        Self(std::sync::Mutex::new(value))
    }
    pub fn lock(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(|err| err.into_inner())
    }
}

pub fn debug_string(bytes: &[u8]) {
    if std::env::var_os("LARP_FPV_DEBUG").is_some() {
        let _ = std::io::stderr().write_all(bytes.strip_suffix(&[0]).unwrap_or(bytes));
    }
}

#[derive(Clone)]
pub struct WidePath(Vec<u16>);
impl WidePath {
    pub fn units(&self) -> &[u16] {
        &self.0
    }
    pub fn with_suffix(&self, suffix: &str) -> Self {
        Self::join(&[self.units()], suffix)
    }
    pub fn join(parts: &[&[u16]], tail: &str) -> Self {
        Self(parts.iter().flat_map(|p| p.iter().copied()).chain(tail.encode_utf16()).collect())
    }
    fn path(&self) -> PathBuf {
        PathBuf::from(String::from_utf16_lossy(&self.0).replace('\\', "/"))
    }
}
pub struct File(fs::File);
impl File {
    pub fn create(path: &WidePath) -> Option<Self> {
        fs::File::create(path.path()).ok().map(Self)
    }
    pub fn write(&mut self, data: &[u8]) -> bool {
        self.0.write_all(data).is_ok()
    }
    pub fn flush(&mut self) {
        let _ = self.0.flush();
    }
}

pub fn read_file(path: &WidePath, max: usize) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    fs::File::open(path.path())
        .ok()?
        .take(max.saturating_add(1) as u64)
        .read_to_end(&mut buf)
        .ok()?;
    (buf.len() <= max).then_some(buf)
}
pub fn is_dir(path: &WidePath) -> bool {
    path.path().is_dir()
}
pub fn create_dir(path: &WidePath) -> bool {
    fs::create_dir_all(path.path()).is_ok()
}
pub fn delete_file(path: &WidePath) -> bool {
    fs::remove_file(path.path()).is_ok()
}
pub fn rename_replace(from: &WidePath, to: &WidePath) -> bool {
    fs::rename(from.path(), to.path()).is_ok()
}
pub fn write_file_atomic(path: &WidePath, data: &[u8]) -> bool {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let tmp = path.with_suffix(&format!(".{}.{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let Ok(mut f) = fs::File::create_new(tmp.path()) else {
        return false;
    };
    let ok = f.write_all(data).is_ok() && f.sync_all().is_ok();
    drop(f);
    if ok && rename_replace(&tmp, path) {
        return true;
    }
    delete_file(&tmp);
    false
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: u64,
}
fn stamp(meta: &fs::Metadata) -> Option<u64> {
    Some(meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos() as u64 / 100)
}
pub fn file_stamp(path: &WidePath) -> Option<(u64, u64)> {
    let meta = fs::metadata(path.path()).ok()?;
    Some((meta.len(), stamp(&meta)?))
}
pub fn list_dir(path: &WidePath) -> Option<Vec<DirEntry>> {
    Some(
        fs::read_dir(path.path())
            .ok()?
            .flatten()
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                Some(DirEntry {
                    name: entry.file_name().into_string().ok()?,
                    is_dir: meta.is_dir(),
                    size: meta.len(),
                    modified: stamp(&meta).unwrap_or(0),
                })
            })
            .collect(),
    )
}

// Native mods use PengVIn's event bus and process lifetime. Never claim a Windows
// Z-ROX shared page, inspect a coincidental mapping, or load PE hot-reloads.
pub fn load_library(_: &WidePath, _: Option<&[u8]>) -> Option<usize> {
    None
}
pub fn alloc_at(_: usize, _: usize) -> bool {
    false
}
pub struct Region {
    pub base: usize,
    pub size: usize,
}
impl Region {
    pub fn writable(&self) -> bool {
        false
    }
    pub fn executable(&self) -> bool {
        false
    }
}
pub fn query(_: usize) -> Option<Region> {
    None
}
pub unsafe fn srw_acquire(_: *mut usize) {
    unreachable!("Windows bus unavailable")
}
pub unsafe fn srw_release(_: *mut usize) {
    unreachable!("Windows bus unavailable")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_paths_and_atomic_saves() {
        let root = std::env::temp_dir().join(format!("lfpv-{}-{}", std::process::id(), now_us()));
        let dir = WidePath::join(&[], root.to_str().unwrap());
        assert!(create_dir(&dir));
        let file = WidePath::join(&[dir.units()], "\\settings.json");
        assert!(write_file_atomic(&file, b"one"));
        assert!(write_file_atomic(&file, b"four"));
        assert_eq!(read_file(&file, 4).unwrap(), b"four");
        assert!(read_file(&file, 3).is_none());
        assert_eq!(list_dir(&dir).unwrap()[0].name, "settings.json");
        assert!(delete_file(&file));
        fs::remove_dir(root).unwrap();
    }
}
