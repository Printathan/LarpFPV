//! When `pad_block`'s hook must be in, and `FPVHOST_PAD_DEBUG`'s parts for test runs.
//!
//! Host tests: `rustc --edition 2021 --test mod/src/pad_block/lazy.rs`.

/// `FPVHOST_PAD_DEBUG` parts, for test runs: no hook, or the hook in from the start and never taken out (as before it
/// was lazy).
pub const NO_HOOK: u8 = 1;
pub const EAGER: u8 = 8;

/// `FPVHOST_PAD_DEBUG`'s value: comma-separated `nohook`, `eager`; Err(the first other word).
pub fn debug_flags(v: &str) -> Result<u8, &str> {
    let mut flags = 0;
    for w in v.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        flags |= match w {
            "nohook" => NO_HOOK,
            "eager" => EAGER,
            other => return Err(other),
        };
    }
    Ok(flags)
}

/// Why the hook must be in now, or None: out (pad_block.rs, the phone crash). `flying`: a flight is on, paused or
/// not; `settings`: libfpv's settings window is open.
pub fn wanted(flags: u8, flying: bool, settings: bool) -> Option<&'static str> {
    if flags & NO_HOOK != 0 {
        None
    } else if flags & EAGER != 0 {
        Some("FPVHOST_PAD_DEBUG eager")
    } else if flying {
        Some("a flight")
    } else if settings {
        Some("libfpv's settings window")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_words() {
        assert_eq!(debug_flags(""), Ok(0));
        assert_eq!(debug_flags("nohook"), Ok(NO_HOOK));
        assert_eq!(debug_flags(" nohook , eager "), Ok(NO_HOOK | EAGER));
        assert_eq!(debug_flags("eager,nohok"), Err("nohok"));
        assert_eq!(debug_flags("nopage"), Err("nopage"), "the menu page is gone");
    }

    #[test]
    fn hook_only_while_needed() {
        assert_eq!(wanted(0, false, false), None, "lazy: out at start and on foot");
        assert_eq!(wanted(0, true, false), Some("a flight"));
        assert_eq!(wanted(0, false, true), Some("libfpv's settings window"));
        assert!(wanted(EAGER, false, false).is_some());
        assert_eq!(wanted(NO_HOOK | EAGER, true, true), None);
    }
}
