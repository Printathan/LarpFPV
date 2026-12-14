//! LarpFPV.dll: a Larp mod. Larp loads every DLL in `Larp\mods` while it starts (before the
//! game image is mapped). This one waits for the game image to appear in the process, links the
//! Z-ROX mods in `Larp\mods\LarpFPV\mods\*.dll` into it, and hooks the game the way Z-ROX's
//! injector does, but from inside the process. Nothing on disk changes and no separate tool runs.
//!
//! Based on Z-ROX's `zrox-inject` (GPL-3.0-or-later). Set `LARP_FPV_OFF=1` to skip it.

use std::ffi::c_void;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HINSTANCE, INVALID_HANDLE_VALUE, TRUE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    FlushInstructionCache, GetThreadContext, ReadProcessMemory, CONTEXT, CONTEXT_CONTROL_AMD64,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{
    DisableThreadLibraryCalls, GetModuleFileNameW, GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_FREE, MEM_IMAGE,
    MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_NOACCESS,
};
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetExitCodeThread, OpenThread, ResumeThread, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};
use zrox_layout::game::SUPPORTED;
use zrox_patch::pe::Pe;

const SECTION: &str = ".zrox";
/// Our folder inside `Larp\mods`; the Z-ROX mod images sit in its `mods` subfolder.
const FOLDER: &str = "LarpFPV";

static MODULE: AtomicUsize = AtomicUsize::new(0);
static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

macro_rules! log {
    ($($t:tt)*) => {{
        let line = format!($($t)*);
        if let Ok(mut g) = LOG.lock() {
            if let Some(f) = g.as_mut() {
                let _ = writeln!(f, "{line}");
                let _ = f.flush();
            }
        }
    }};
}

#[no_mangle]
pub extern "system" fn DllMain(module: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(module as usize, Ordering::Relaxed);
        // SAFETY: our own module handle.
        unsafe { DisableThreadLibraryCalls(module) };
        // The thread starts once the loader lock is released.
        std::thread::spawn(|| {
            if let Err(e) = run() {
                log!("LarpFPV: {e}");
            }
        });
    }
    TRUE
}

fn own_path() -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    // SAFETY: buffer of the given size; our module handle.
    let n = unsafe { GetModuleFileNameW(MODULE.load(Ordering::Relaxed) as HINSTANCE, buf.as_mut_ptr(), buf.len() as u32) };
    (n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])))
}

mod quad_cache;
fn run() -> Result<(), String> {
    let me = own_path().ok_or("cannot find our own file")?;
    let ours = me.parent().ok_or("no folder")?.join(FOLDER);
    let _ = std::fs::create_dir_all(&ours);
    if let Ok(f) = std::fs::File::create(ours.join("LarpFPV.log")) {
        *LOG.lock().unwrap() = Some(f);
    }
    log!("LarpFPV loader {} in {}", env!("CARGO_PKG_VERSION"), me.display());
    if std::env::var("LARP_FPV_OFF").is_ok_and(|v| v.trim() == "1") {
        log!("LARP_FPV_OFF=1: doing nothing");
        return Ok(());
    }

    let game = game_from_command_line().ok_or("no supported game file on the command line (game build 1.0.2.1 needed)")?;
    log!("game file: {}", game.display());

    let mods = zrox_patch::mods::scan(&ours)?;
    if mods.is_empty() {
        return Err(format!("no mods in {}", zrox_patch::mods::dir(&ours).display()));
    }
    for m in &mods {
        log!("mod: {} ({} bytes)", m.name, m.dll.len());
    }
    // fpvhost.dll runs libfpv on a thread of its own; the in-game mod reaches it through the
    // shared block whose address goes into the mod's config.
    let bridge = start_fpvhost(&ours)?;
    log!("fpvhost started, bridge at {bridge:#x}");
    // Every mod writes its log, settings and files in our folder, never in the game's. Z-ROX hands
    // over each mod's config already flattened to `section.key = value` lines with no section
    // headers, so ours go in the same form: a `[zrox]` header here would file every later line,
    // the mod's own `mod.*` settings too, under `zrox.` (and the mod would never see them).
    let dir_line = format!("zrox.dir = \"{}\"", ours.display().to_string().replace('\\', "\\\\"));
    let bridge_line = format!("mod.bridge = {bridge:#x}");
    let mods: Vec<_> = mods
        .into_iter()
        .map(|mut m| {
            m.config = format!("{dir_line}\n{bridge_line}\n{}", m.config);
            m
        })
        .collect();
    let inputs: Vec<_> = mods.iter().map(|m| m.input()).collect();
    let exe = std::fs::read(&game).map_err(|e| format!("cannot read {}: {e}", game.display()))?;

    let t0 = Instant::now();
    let base = wait_for_image(SUPPORTED.timestamp, SUPPORTED.size_of_image, Duration::from_secs(300))
        .ok_or("the game image did not appear within 5 minutes")?;
    log!("game image at {base:#x} after {} ms", t0.elapsed().as_millis());

    let first = link(&exe, &inputs, None)?;
    let at = place(base, &first)?;
    let rva = (at - base) as u32;
    let link = if rva == first.section_rva { first } else { link(&exe, &inputs, Some(rva))? };
    drop(exe);

    wait_for_code(base, &link, Duration::from_secs(120))?;
    write_section(base, &link)?;
    hook(base + link.hook_site as usize, &link)?;
    log!("linked and hooked after {} ms", t0.elapsed().as_millis());
    // Already on the loader worker thread. Never delay the initial game hook.
    match quad_cache::directory().and_then(|dir|quad_cache::prepare(&game,&dir)){
        Ok(state)=>log!("native quad models: {state}"),
        Err(e)=>log!("native quad models unavailable: {e}"),
    }
    Ok(())
}

/// Loads `fpvhost.dll` (and `libfpv.dll` beside it) from our folder and starts it.
fn start_fpvhost(ours: &Path) -> Result<usize, String> {
    let dll = ours.join("fpvhost.dll");
    let wide: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: NUL-terminated path; the altered search path finds libfpv.dll next to it.
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if module.is_null() {
        let err = unsafe { windows_sys::Win32::Foundation::GetLastError() };
        return Err(format!("could not load {} (error {err})", dll.display()));
    }
    // SAFETY: a module we loaded; the export's signature is fpvhost.c's.
    let start = unsafe { GetProcAddress(module, c"fpvhost_start".as_ptr().cast()) }.ok_or("fpvhost.dll has no fpvhost_start")?;
    let start: unsafe extern "C" fn(*const u16) -> usize = unsafe { std::mem::transmute(start) };
    let folder: Vec<u16> = ours.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: NUL-terminated folder path.
    let bridge = unsafe { start(folder.as_ptr()) };
    (bridge != 0).then_some(bridge).ok_or_else(|| "fpvhost did not start".into())
}

struct Link {
    image_base: u64,
    size_of_image: u32,
    section_rva: u32,
    section: Vec<u8>,
    relocs: Vec<u32>,
    hook_site: u32,
    hook_old: Vec<u8>,
    hook_new: Vec<u8>,
}

fn link(exe: &[u8], inputs: &[zrox_patch::ModInput<'_>], section_rva: Option<u32>) -> Result<Link, String> {
    let (out, report) = zrox_patch::patch_mods_at(exe, inputs, &SUPPORTED, section_rva).map_err(|e| e.0)?;
    let pe = Pe::parse(exe).map_err(|e| e.0)?;
    let out_pe = Pe::parse(&out).map_err(|e| e.0)?;
    let sec = out_pe.sections.iter().find(|s| s.name() == SECTION).ok_or("the linked file has no .zrox section")?;
    let raw = out
        .get(sec.raw_offset as usize..(sec.raw_offset + sec.raw_size) as usize)
        .ok_or("the .zrox section runs past the file")?;
    let mut section = raw.to_vec();
    section.resize(sec.virtual_size.max(sec.raw_size) as usize, 0);
    let hook_len = report.trampoline.map_or(5, |t| (t.relocated as usize).max(5));
    let hook_old = pe.bytes(exe, report.hook_site, hook_len).map_err(|e| e.0)?.to_vec();
    let hook_new = out_pe.bytes(&out, report.hook_site, hook_len).map_err(|e| e.0)?.to_vec();
    log!("linked {} mod(s): {} bytes, hook at rva {:#x}", report.mods.len(), section.len(), report.hook_site);
    Ok(Link {
        image_base: pe.image_base,
        size_of_image: pe.size_of_image,
        section_rva: sec.virtual_address,
        section,
        relocs: report.new_relocs,
        hook_site: report.hook_site,
        hook_old,
        hook_new,
    })
}

/// Reads our own memory without faulting on pages that are not there.
fn read(at: usize, len: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; len];
    let mut got = 0usize;
    // SAFETY: `buf` holds `len` bytes; ReadProcessMemory fails instead of faulting.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const c_void, buf.as_mut_ptr().cast(), len, &mut got) };
    (ok != 0 && got == len).then_some(buf)
}

fn query(at: usize) -> Option<MEMORY_BASIC_INFORMATION> {
    // SAFETY: a plain out struct.
    let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let n = unsafe { VirtualQuery(at as *const c_void, &mut m, size_of::<MEMORY_BASIC_INFORMATION>()) };
    (n != 0).then_some(m)
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map_or(0, |s| u32::from_le_bytes(s.try_into().unwrap()))
}

/// Whether the region at `base` starts with this build's PE headers.
fn has_headers(base: usize, timestamp: u32, size_of_image: u32) -> bool {
    let Some(h) = read(base, 0x400) else { return false };
    let nt = u32_at(&h, 0x3C) as usize;
    h.starts_with(b"MZ")
        && h.get(nt..nt + 4) == Some(b"PE\0\0".as_slice())
        && u32_at(&h, nt + 8) == timestamp
        && u32_at(&h, nt + 24 + 56) == size_of_image
}

/// The game image: a region starting with this build's PE headers. A mapped image (`MEM_IMAGE`, what
/// Larp and Vodka make with `LoadLibraryExW`) wins over any other match: the process also holds plain
/// copies of the game file in its heaps (our own read of the exe, and other mods', such as
/// Menyoo-dx12's), which carry the same headers but not the game's code at its addresses, and are
/// freed and reused soon after. Returns the base and whether it is a mapped image.
fn find_image(timestamp: u32, size_of_image: u32) -> Option<(usize, bool)> {
    let mut at = 0usize;
    let mut copy = None;
    while let Some(m) = query(at) {
        let base = m.BaseAddress as usize;
        let readable = m.State == MEM_COMMIT && m.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0 && m.Protect != 0;
        if readable && m.AllocationBase as usize == base && m.RegionSize >= 0x1000 && has_headers(base, timestamp, size_of_image) {
            if m.Type == MEM_IMAGE {
                return Some((base, true));
            }
            copy.get_or_insert(base);
        }
        let next = base.wrapping_add(m.RegionSize);
        if next <= at {
            break;
        }
        at = next;
    }
    copy.map(|b| (b, false))
}

/// Waits for the mapped game image. A match that is not a mapped image is only taken if no mapped
/// image appears within a minute of first seeing it (a translator that maps the game by hand).
fn wait_for_image(timestamp: u32, size_of_image: u32, limit: Duration) -> Option<usize> {
    let until = Instant::now() + limit;
    let mut copy_since: Option<(usize, Instant)> = None;
    loop {
        match find_image(timestamp, size_of_image) {
            Some((b, true)) => return Some(b),
            Some((b, false)) => {
                let (seen, since) = *copy_since.get_or_insert_with(|| {
                    log!("a copy of the game file at {b:#x} is not a mapped image; waiting for the mapped one");
                    (b, Instant::now())
                });
                if seen == b && since.elapsed() > Duration::from_secs(60) {
                    log!("no mapped game image appeared; using the copy at {b:#x}");
                    return Some(b);
                }
                if seen != b {
                    copy_since = Some((b, Instant::now()));
                }
            }
            None => {}
        }
        if Instant::now() > until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Waits until Larp has put the game's code in place at the hook site.
fn wait_for_code(base: usize, link: &Link, limit: Duration) -> Result<(), String> {
    let site = base + link.hook_site as usize;
    let until = Instant::now() + limit;
    loop {
        if read(site, link.hook_old.len()).is_some_and(|b| b == link.hook_old) {
            return Ok(());
        }
        if !has_headers(base, SUPPORTED.timestamp, SUPPORTED.size_of_image) {
            return Err(format!(
                "the game image at {base:#x} went away before its code was in place (it was a copy, not the game); nothing was changed"
            ));
        }
        if Instant::now() > until {
            let now = read(site, link.hook_old.len());
            return Err(format!(
                "the game's code at the hook is not what build 1.0.2.1 has (found {now:02x?}); nothing was changed"
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The first free stretch past the game image that holds the section, within reach of 32-bit jumps.
fn place(base: usize, link: &Link) -> Result<usize, String> {
    const GRAIN: usize = 0x1_0000;
    let size = link.section.len();
    let mut at = (base + link.section_rva as usize).next_multiple_of(GRAIN);
    let limit = base + 0x6000_0000;
    while at + size < limit {
        let Some(m) = query(at) else { break };
        let end = m.BaseAddress as usize + m.RegionSize;
        if m.State == MEM_FREE && end >= at + size {
            // Reserve it at once: Larp is still allocating while it starts the game.
            // SAFETY: reserving free address space.
            let got = unsafe { VirtualAlloc(at as *const c_void, size, MEM_RESERVE, PAGE_EXECUTE_READWRITE) };
            if got as usize == at {
                return Ok(at);
            }
            log!("{at:#x} was taken while placing; looking further");
            at += GRAIN;
            continue;
        }
        at = end.next_multiple_of(GRAIN);
    }
    Err("no free memory near the game for the mod; nothing was changed".into())
}

fn write_section(base: usize, link: &Link) -> Result<(), String> {
    let at = base + link.section_rva as usize;
    let mut section = link.section.clone();
    let delta = (base as u64).wrapping_sub(link.image_base);
    for &r in &link.relocs {
        let o = (r - link.section_rva) as usize;
        let v = u64::from_le_bytes(section[o..o + 8].try_into().unwrap());
        section[o..o + 8].copy_from_slice(&v.wrapping_add(delta).to_le_bytes());
    }
    let _ = link.size_of_image;
    // SAFETY: committing the region `place` reserved at exactly `at`.
    let got = unsafe { VirtualAlloc(at as *const c_void, section.len(), MEM_COMMIT, PAGE_EXECUTE_READWRITE) };
    if got as usize != at {
        let err = unsafe { windows_sys::Win32::Foundation::GetLastError() };
        return Err(format!("could not commit memory at {at:#x} (error {err}); nothing was changed"));
    }
    // SAFETY: the region we just committed, `section.len()` bytes.
    unsafe { std::ptr::copy_nonoverlapping(section.as_ptr(), at as *mut u8, section.len()) };
    log!("mod section written at {at:#x} ({} bytes, {} pointers rebased)", section.len(), link.relocs.len());
    Ok(())
}

/// Writes the hook with every other thread paused and none of them inside the bytes it changes.
/// Nothing is allocated while threads are paused (one of them may hold the heap lock). An attempt
/// that can't account for every thread (list, open, pause, read where it is) writes nothing and is
/// retried; after 10 s the game is left as it was.
fn hook(site: usize, link: &Link) -> Result<(), String> {
    let len = link.hook_new.len();
    let until = Instant::now() + Duration::from_secs(10);
    // LARP_FPV_TEST_HOOK_FAIL=N: the first N attempts count as failed (tests the retry and the
    // give-up; a large N leaves the game unhooked).
    let mut fail_tests = std::env::var("LARP_FPV_TEST_HOOK_FAIL").ok().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
    let mut attempts = 0u32;
    loop {
        attempts += 1;
        let mut threads: Vec<HANDLE> = Vec::with_capacity(4096);
        let mut failed = open_threads(&mut threads).err();
        let mut paused: Vec<HANDLE> = Vec::with_capacity(threads.len());
        if failed.is_none() && fail_tests > 0 {
            fail_tests -= 1;
            failed = Some("LARP_FPV_TEST_HOOK_FAIL");
        }
        if failed.is_none() {
            for &t in &threads {
                // SAFETY: a thread handle we opened.
                if unsafe { SuspendThread(t) } != u32::MAX {
                    paused.push(t); // within the capacity reserved above: no allocation
                } else if !exited(t) {
                    failed = Some("could not pause a game thread");
                    break;
                }
            }
        }
        let mut inside = false;
        if failed.is_none() {
            for &t in &paused {
                match rip(t) {
                    Some(r) if r > site && r < site + len => {
                        inside = true;
                        break;
                    }
                    Some(_) => {}
                    None if exited(t) => {}
                    None => {
                        failed = Some("could not read where a game thread is");
                        break;
                    }
                }
            }
        }
        let mut written = false;
        if failed.is_none() && !inside {
            let mut old = 0u32;
            // SAFETY: the game's own code page; protection restored after.
            unsafe {
                if VirtualProtect(site as *const c_void, len, PAGE_EXECUTE_READWRITE, &mut old) != 0 {
                    std::ptr::copy_nonoverlapping(link.hook_new.as_ptr(), site as *mut u8, len);
                    let mut tmp = 0u32;
                    VirtualProtect(site as *const c_void, len, old, &mut tmp);
                    FlushInstructionCache(GetCurrentProcess(), site as *const c_void, len);
                    written = true;
                }
            }
        }
        // SAFETY: only the threads this attempt paused are resumed; every handle opened is closed.
        unsafe {
            for &t in &paused {
                ResumeThread(t);
            }
            for &t in &threads {
                CloseHandle(t);
            }
        }
        if failed.is_none() && !inside {
            if !written {
                return Err("could not make the game's code writable for the hook; nothing was changed".into());
            }
            log!("hook written at {site:#x} ({} threads paused, attempt {attempts})", paused.len());
            return Ok(());
        }
        let why = failed.unwrap_or("a game thread was inside the hooked code");
        if Instant::now() > until {
            return Err(format!("{why} for 10 s ({attempts} attempts); nothing was changed"));
        }
        if attempts == 1 {
            log!("hook: {why}; trying again");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Whether the thread has ended (so it can't be paused, and can't be running the hooked code).
fn exited(thread: HANDLE) -> bool {
    const STILL_ACTIVE: u32 = 259;
    let mut code = 0u32;
    // SAFETY: a thread handle we opened, with THREAD_QUERY_INFORMATION.
    unsafe { GetExitCodeThread(thread, &mut code) != 0 && code != STILL_ACTIVE }
}

/// Opens every other thread of this process. Err if one could be missing: no snapshot, a live
/// thread that would not open, or more threads than `out` holds.
fn open_threads(out: &mut Vec<HANDLE>) -> Result<(), &'static str> {
    const ERROR_INVALID_PARAMETER: u32 = 87; // OpenThread on a thread that has ended
    // SAFETY: snapshot walk with a sized entry.
    unsafe {
        let pid = GetCurrentProcessId();
        let me = GetCurrentThreadId();
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err("could not list the game's threads");
        }
        let mut result = Ok(());
        let mut e: THREADENTRY32 = std::mem::zeroed();
        e.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut ok = Thread32First(snap, &mut e);
        if ok == 0 {
            result = Err("could not list the game's threads");
        }
        while ok != 0 {
            if e.th32OwnerProcessID == pid && e.th32ThreadID != me {
                if out.len() == out.capacity() {
                    result = Err("more game threads than the loader can pause");
                    break;
                }
                let t = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, e.th32ThreadID);
                if !t.is_null() {
                    out.push(t);
                } else if windows_sys::Win32::Foundation::GetLastError() != ERROR_INVALID_PARAMETER {
                    result = Err("could not open a game thread");
                    break;
                }
            }
            ok = Thread32Next(snap, &mut e);
        }
        CloseHandle(snap);
        result
    }
}

fn rip(thread: HANDLE) -> Option<usize> {
    // SAFETY: CONTEXT must be 16-byte aligned; asking for the control registers only.
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    let mut c: Aligned = unsafe { std::mem::zeroed() };
    c.0.ContextFlags = CONTEXT_CONTROL_AMD64;
    (unsafe { GetThreadContext(thread, &mut c.0) } != 0).then_some(c.0.Rip as usize)
}

/// The supported game file named on Larp's command line (`larp.exe run "<game.exe>" ...`).
fn game_from_command_line() -> Option<PathBuf> {
    // SAFETY: the process' own command line, NUL-terminated.
    let line = unsafe {
        let p = GetCommandLineW();
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    };
    let mut args = Vec::new();
    let (mut cur, mut quoted) = (String::new(), false);
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args.into_iter()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) && p.is_absolute())
        .find(|p: &PathBuf| zrox_patch::find::validate_game(Path::new(p)).is_ok())
}
