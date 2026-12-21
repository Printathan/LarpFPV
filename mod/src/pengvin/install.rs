//! Keep game input read-only. PengVIn owns a writable mod data folder, while
//! reconstructed drawables live only under the user's XDG cache.
use super::*;
use std::{env, fs, path::PathBuf};
use zrox_rt::layout::{game::SUPPORTED, CONFIG_SIZE};

const EXE: &str = "game_scarlett_master.exe";
static CACHE_DIR: OnceLock<String> = OnceLock::new();
pub fn cache_dir() -> Option<&'static str> {
    CACHE_DIR.get().map(String::as_str)
}

fn installed_game() -> Result<PathBuf> {
    if let Some(root) = env::var_os("LARP_FPV_GAME_DIR") {
        let path = PathBuf::from(root).join(EXE);
        ensure!(
            path.is_absolute() && path.is_file(),
            "check LARP_FPV_GAME_DIR"
        );
        return Ok(path);
    }

    // A child launched with --handoff-fd need not have the game on its command line.
    // Prefer the file it actually opened (including a read-only NTFS mount).
    if let Ok(fds) = fs::read_dir("/proc/self/fd") {
        for f in fds.flatten() {
            if let Ok(path) = fs::read_link(f.path()) {
                if path.file_name().is_some_and(|n| n == EXE) && path.is_file() {
                    return Ok(path);
                }
            }
        }
    }
    let cfg = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
    if let Some(root) = cfg {
        if let Ok(text) = fs::read_to_string(root.join("PengVIn/config.toml")) {
            let config: toml::Table = text.parse().context("PengVIn config")?;
            if let Some(game) = config.get("game").and_then(toml::Value::as_str) {
                let path = PathBuf::from(game).join(EXE);
                if path.is_absolute() && path.is_file() {
                    return Ok(path);
                }
            }
        }
    }
    let exe = env::current_dir()?.join(EXE);
    ensure!(
        exe.is_file(),
        "set LARP_FPV_GAME_DIR to the game folder containing {EXE}"
    );
    Ok(exe)
}

fn check_title(base: usize, size: u32, timestamp: u32) -> Result<bool> {
    // This exact triple is the documented PengVIn load_offline runtime.
    if (base, size, timestamp) == (0, 0, 0) {
        return Ok(false);
    }
    ensure!(
        base != 0
            && base.checked_add(size as usize).is_some()
            && size == SUPPORTED.size_of_image
            && timestamp == SUPPORTED.timestamp,
        "requires {} (got timestamp {timestamp:#x}, size {size:#x})",
        SUPPORTED.name
    );
    Ok(true)
}

fn settings(text: &str) -> Result<String> {
    let mut config = String::new();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        config.push_str(line);
        config.push('\n');
    }
    ensure!(
        !config.contains('\0') && config.len() < CONFIG_SIZE,
        "invalid or oversized larp_fpv.toml"
    );
    Ok(config)
}

pub(super) fn link(api: Host, data: &Path) -> Result<Option<&'static Link>> {
    let local = data.join("larp_fpv.toml");
    if !local.exists() {
        use std::io::Write;
        let defaults = include_str!("../../larp_fpv.toml");
        let (_, body) = defaults
            .split_once("[mod]")
            .context("missing [mod] defaults")?;
        // Only new Linux profiles get these hints. Keep user edits intact.
        let body = body
            .replace("F4", "Ctrl+4")
            .replace("hold F3", "hold Ctrl+3")
            .replace("Hold F3", "Hold Ctrl+3")
            .replace("tap F1", "tap Ctrl+1")
            .replace("Hold F1", "Hold Ctrl+1");
        let mut file = fs::File::create_new(&local)?;
        writeln!(
            file,
            "# LarpFPV for PengVIn. Restart after editing.\n[mod]{body}"
        )?;
    }
    let config = settings(&fs::read_to_string(local)?)?;
    if !check_title(
        api.title_base(),
        api.title_image_size(),
        api.title_timestamp(),
    )? {
        api.log(
            LogLevel::Info,
            "Offline loader test, no title access or game hooks",
        );
        return Ok(None);
    }

    let exe = installed_game()?;
    // Same unmodified build checks as the Windows loader, before any game call.
    // Verify the original file because PengVIn can already have its own hooks.
    zrox_patch::check_game(&fs::read(&exe)?, &SUPPORTED)
        .map_err(|e| anyhow!("unsupported game file: {}", e.0))?;
    let mut mz = [0; 2];
    ensure!(
        api.memory().read(api.title_base(), &mut mz) && mz == *b"MZ",
        "missing title image"
    );
    let dir = crate::quad_cache::directory()?;
    match crate::quad_cache::prepare(&exe, &dir) {
        Ok(status) => {
            let name = dir.to_str().context("expected UTF-8 cache path")?;
            ensure!(!name.contains('\\'), "backslash in Linux cache path");
            CACHE_DIR
                .set(name.into())
                .map_err(|_| anyhow!("cache already initialized"))?;
            api.log(LogLevel::Info, &format!("Native models {status}"));
        }
        Err(err) => api.log(
            LogLevel::Warn,
            &format!("No private models, fallback active: {err:#}"),
        ),
    }
    let mut link = Box::new(Link::unlinked());
    link.game_base = api.title_base() as u64;
    link.game_timestamp = api.title_timestamp();
    link.config[..config.len()].copy_from_slice(config.as_bytes());
    link.linked = 1;
    Ok(Some(Box::leak(link)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguish_offline_from_wrong_title() {
        assert!(!check_title(0, 0, 0).unwrap());
        assert!(check_title(0, SUPPORTED.size_of_image, SUPPORTED.timestamp).is_err());
        assert!(check_title(1, 0, SUPPORTED.timestamp).is_err());
        assert!(check_title(usize::MAX, SUPPORTED.size_of_image, SUPPORTED.timestamp).is_err());
        assert!(check_title(1, SUPPORTED.size_of_image, SUPPORTED.timestamp + 1).is_err());
        assert!(check_title(0x140000000, SUPPORTED.size_of_image, SUPPORTED.timestamp).unwrap());
    }
    #[test]
    fn defaults_fit_the_shared_config() {
        let compact = settings(include_str!("../../larp_fpv.toml")).unwrap();
        let (cfg, problems) = zrox_rt::config::Config::parse(&compact);
        assert!(problems.is_empty());
        assert_eq!(cfg.get("mod.boxer_pose"), Some("1"));
        assert_eq!(cfg.get("mod.fpv_reflections"), Some("true"));
        assert!(settings(&"x".repeat(CONFIG_SIZE)).is_err());
    }
}
