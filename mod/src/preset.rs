//! Which quad libfpv flies and what it weighs, read from libfpv's own files (its data folder,
//! shared with fpvhost): `settings.json` names the preset, `presets/quad/<preset>.json` and the
//! motor, propeller and battery files it names give the weight, added up the way libfpv does
//! (frame + 4 motors + 4 propellers + battery, with libfpv's defaults for anything missing).

use alloc::string::{String, ToString};

use zrox_rt::sys::{self, WidePath};

/// The quad flying now.
#[derive(Clone, Debug, PartialEq)]
pub struct Quad {
    /// The preset's display name ("Freestyler (5\" 6S)").
    pub name: String,
    /// All-up weight in kg.
    pub mass: f32,
}

/// Read just the file key for model selection, without walking all part files.
pub fn selected() -> Option<String> {
    value(&read(&alloc::format!(r"{}\settings.json", data_dir()?))?, "preset")
}

/// The quad libfpv would use now, or `None` if its files can't be read.
pub fn current() -> Option<Quad> {
    let dir = data_dir()?;
    let settings = read(&alloc::format!("{dir}\\settings.json"))?;
    let preset = value(&settings, "preset")?;
    let quads = alloc::format!("{dir}\\presets\\quad");
    let q = read(&alloc::format!("{quads}\\{preset}.json")).or_else(|| find_by_name(&quads, &preset))?;
    let part = |kind: &str, default: f32| -> f32 {
        value(&q, kind)
            .and_then(|name| find_by_name(&alloc::format!("{dir}\\presets\\{kind}"), &name))
            .and_then(|j| number(&j, "mass"))
            .unwrap_or(default)
    };
    // preset.cpp: quadMass = frameMass + 4 * motorMass + 4 * propMass + batMass.
    let frame = number(&q, "mass").unwrap_or(0.1);
    let mass = frame + 4.0 * part("motor", 0.019) + 4.0 * part("propeller", 0.0028) + part("battery", 0.11);
    Some(Quad { name: value(&q, "name").unwrap_or(preset), mass })
}

/// Size and write time of libfpv's settings.json: it changes when the player picks another quad.
pub fn stamp() -> Option<(u64, u64)> {
    sys::file_stamp(&WidePath::join(&[], &alloc::format!("{}\\settings.json", data_dir()?)))
}

/// libfpv's shared data folder: `LIBFPV_DATA_DIR`, else `%APPDATA%\libfpv`.
fn data_dir() -> Option<String> {
    if let Some(d) = zrox_rt::win32::env_var("LIBFPV_DATA_DIR").filter(|d| !d.trim().is_empty()) {
        return Some(d.trim().trim_end_matches(['\\', '/']).to_string());
    }
    zrox_rt::win32::env_var("APPDATA").map(|a| alloc::format!("{}\\libfpv", a.trim_end_matches(['\\', '/'])))
}

fn read(path: &str) -> Option<String> {
    let bytes = sys::read_file(&WidePath::join(&[], path), 256 * 1024)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The JSON file in `dir` whose top-level "name" is `name` (how libfpv finds a part).
fn find_by_name(dir: &str, name: &str) -> Option<String> {
    let entries = sys::list_dir(&WidePath::join(&[], dir))?;
    entries
        .iter()
        .filter(|e| !e.is_dir && e.name.to_ascii_lowercase().ends_with(".json"))
        .filter_map(|e| read(&alloc::format!("{dir}\\{}", e.name)))
        .find(|text| value(text, "name").as_deref() == Some(name))
}

fn number(json: &str, key: &str) -> Option<f32> {
    top_level(json, key).and_then(|(raw, quoted)| if quoted { None } else { raw.trim().parse().ok() })
}

/// A top-level string (or any scalar, as text) of a JSON object.
fn value(json: &str, key: &str) -> Option<String> {
    top_level(json, key).map(|(raw, quoted)| if quoted { unescape(raw) } else { raw.trim().to_string() })
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The raw text of `key`'s value in the outermost object (not in nested ones), and whether it was
/// a string. Enough for libfpv's preset files; not a general JSON parser.
fn top_level<'a>(json: &'a str, key: &str) -> Option<(&'a str, bool)> {
    let b = json.as_bytes();
    let mut depth = 0i32;
    let mut i = 0usize;
    let mut last_string: Option<(usize, usize)> = None;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let start = i + 1;
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                last_string = Some((start, i.min(b.len())));
            }
            b'{' | b'[' => {
                depth += 1;
                last_string = None;
            }
            b'}' | b']' => {
                depth -= 1;
                last_string = None;
            }
            b',' => last_string = None,
            b':' if depth == 1 => {
                if let Some((s, e)) = last_string.take() {
                    if &json[s..e] == key {
                        return scalar_after(json, i + 1);
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn scalar_after(json: &str, from: usize) -> Option<(&str, bool)> {
    let b = json.as_bytes();
    let mut i = from;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    if i >= b.len() {
        return None;
    }
    if b[i] == b'"' {
        let start = i + 1;
        let mut j = start;
        while j < b.len() && b[j] != b'"' {
            if b[j] == b'\\' {
                j += 1;
            }
            j += 1;
        }
        return Some((&json[start..j.min(b.len())], true));
    }
    if b[i] == b'{' || b[i] == b'[' {
        return None;
    }
    let mut j = i;
    while j < b.len() && !matches!(b[j], b',' | b'}' | b']' | b'\n' | b'\r') {
        j += 1;
    }
    Some((&json[i..j], false))
}
