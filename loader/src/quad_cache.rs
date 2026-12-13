//! Assemble private drawables locally. The embedded meshes are built without game input.
//! All byte offsets below are specific to the two SHA-256 checked 1.0.2.1 layouts.
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use vicerpf_core::{exe::Exe, rpf::Archive};
#[path = "../../mod/src/spin_files.rs"]
mod manifest;
use manifest::FILES;

// Verify complete resources before the game sees them, including on warm starts.
const DIGESTS: [&str; 5] = [
    "3d6aebde6e9e17f1113dba2e956c1ca7712060ebdb3db31fbea305bad74bcade",
    "ddff6ad9c9779f737479dfa042b87a0595629b022df516b832b73261501fed06",
    "9963efa21aab2ac65c6cfcfdd2f8b7358f650bba934df8257a7ac08feb45e9df",
    "6da8dbd4e9bbfb0769097812104f2c9bd32e323bbc9e4a2c6be7902e045cf8d5",
    "527bde05015682151549e1d0f4bd160e4369031e2ba4938087362dbc176f669c",
];
fn verified(i: usize, data: &[u8]) -> bool {
    format!("{:x}", Sha256::digest(data)) == DIGESTS[i]
}
const MESHES: [(&[u8], u64); 4] = [
    (
        include_bytes!("../quad/lfpv5_frame.mesh"),
        0x0a925b05dfdc4900,
    ),
    (
        include_bytes!("../quad/lfpv5_rotor_a.mesh"),
        0x816f99096880d400,
    ),
    (
        include_bytes!("../quad/lfpv5_rotor_b.mesh"),
        0xd3f1f4a184839600,
    ),
    (
        include_bytes!("../quad/lfpv5_static.mesh"),
        0x43ca5df411b04400,
    ),
];

fn get(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn put(b: &mut [u8], o: usize, x: &[u8]) {
    b[o..o + x.len()].copy_from_slice(x)
}
fn w(b: &mut [u8], o: usize, x: u32) {
    put(b, o, &x.to_le_bytes())
}
fn short(b: &mut [u8], o: usize, x: u16) {
    put(b, o, &x.to_le_bytes())
}
fn ptr(b: &mut [u8], o: usize, x: u64) {
    put(b, o, &x.to_le_bytes())
}

fn drawable(src: &[u8], i: usize) -> Vec<u8> {
    let (mesh, id) = MESHES[i];
    let nv = get(mesh, 0);
    let md = &mesh[84 + nv as usize * 20..];
    let vd = 128 + nv * 20;
    let at = vd.next_multiple_of(16);
    let phys = (at + md.len() as u32).next_multiple_of(65536);
    let mut out = Vec::with_capacity(16 + 31312 + phys as usize);
    for x in [u32::from_le_bytes(*b"RSC8"), 0x1fb1, 31312 | 11, phys | 1] {
        out.extend(x.to_le_bytes());
    }
    out.extend(&src[..31312 + 128]);
    out.extend(&mesh[84..84 + nv as usize * 20]);
    out.resize(16 + 31312 + at as usize, 0);
    out.extend(md);
    out.resize(16 + 31312 + phys as usize, 0);
    let b = &mut out[16..];
    // Rebase packed position, normal, colour and UV streams; keep the player's shader.
    for (slot, lane, stride) in [(4, 2, 8), (24, 1, 12), (28, 3, 16)] {
        let offset = 128 + stride * nv;
        let o = 31312 + 4 * lane;
        let tag = b[o];
        w(b, o, (offset / 2) << 8 | tag as u32);
        w(b, 13392 + 4 * slot, offset);
    }
    put(b, 31312 + 96, &mesh[4..16]);
    w(b, 31312 + 108, 1);
    put(b, 31312 + 112, &mesh[16..28]);
    let flags = get(b, 13392 + 312) & 1023;
    w(b, 13392 + 312, nv << 10 | flags);
    w(b, 25712 + 8, vd / 4);
    ptr(b, 25712 + 24, 0x60000000);
    w(b, 22880 + 8, md.len() as u32 / 4);
    ptr(b, 22880 + 24, 0x60000000 + at as u64);
    short(b, 29456 + 8, get(md, 0) as u16);
    short(b, 29456 + 10, get(md, 4) as u16);
    w(b, 29456 + 12, get(md, 8) << 8);
    ptr(b, 25632 + 48, id);
    let name = FILES[i].0.replace(".zdr", ".#dr");
    b[30512..30544].fill(0);
    put(b, 30512, name.as_bytes());
    // Only the first LOD and the atlas geometry remain.
    for j in 0..14 {
        if j != 2 {
            ptr(b, 25416 + 160 * j, 0);
            ptr(b, 22712 + 96 * j, 0);
        }
    }
    for o in [16, 18, 22, 54] {
        short(b, 28720 + o, 1);
    }
    b[28720 + 53] = 2;
    b[30448..30480].fill(0);
    ptr(b, 30448, 0x50000000 + 25632);
    b[31120..31128].fill(0);
    short(b, 31120, 2);
    b[22000..22160].fill(0);
    for k in 0..2 {
        let o = 44 + 16 * k;
        put(b, 22000 + 16 * k, &mesh[o..o + 12]);
        put(b, 22012 + 16 * k, &mesh[o..o + 4]);
    }
    b[88..112].fill(0);
    for k in 0..4 {
        w(b, 112 + 4 * k, 9998f32.to_bits());
        w(b, 128 + 4 * k, if k == 0 { 65281 } else { 0 });
    }
    put(b, 32, &mesh[28..76]);
    b.copy_within(21632..21648, 21600);
    for o in [31248, 31264, 28976] {
        w(b, o, 65536);
    }
    put(b, 224, &mesh[44..76]);
    b[256..304].fill(0);
    for o in [256, 276, 296] {
        w(b, o, 1f32.to_bits());
    }
    for (k, n) in [4, 1, 1, 1, 1].into_iter().enumerate() {
        short(b, 22576 + 16 * k + 8, n);
        short(b, 22576 + 16 * k + 10, n);
    }
    put(b, 30384 + 8, &[1, 1]);
    out
}

fn types(mut b: Vec<u8>) -> Vec<u8> {
    const BASE: usize = 0x58e80;
    const SIZE: usize = 184;
    short(&mut b, 0x9a180, 4);
    short(&mut b, 0x9a182, 4);
    w(&mut b, 0x99830 + 2 * 16 + 4, 32);
    w(&mut b, 0x99830 + 23 * 16 + 4, 4 * SIZE as u32);
    for (i, (mesh, _)) in MESHES.iter().enumerate() {
        let dst = BASE + i * SIZE;
        b.copy_within(BASE + 178 * SIZE..BASE + 179 * SIZE, dst);
        let r = &mut b[dst..dst + SIZE];
        for o in [8, 32] {
            ptr(r, o, FILES[i].1);
        }
        for o in [116, 120, 128, 136] {
            w(r, o, FILES[i].2);
        }
        for o in [160, 168] {
            put(r, o, &mesh[76..84]);
        }
        put(r, 64, &mesh[44..56]);
        put(r, 76, &mesh[60..72]);
        put(r, 88, &mesh[28..44]);
    }
    let mut out = b"RSC8".to_vec();
    for n in [0x1f03, b.len() as u32, 3] {
        out.extend(n.to_le_bytes());
    }
    out.extend(b);
    out
}

fn read(exe: &Exe, levels: &Archive, group: u64, key: u64, hash: &str) -> Result<Vec<u8>> {
    let item = levels
        .entries
        .iter()
        .find(|e| e.name == group)
        .context("archive unavailable")?;
    let nested = levels.nested(exe, item, "quad")?;
    let data = nested.read(
        exe,
        nested
            .entries
            .iter()
            .find(|e| e.name == key)
            .context("resource unavailable")?,
    )?;
    ensure!(
        format!("{:x}", Sha256::digest(&data)) == hash,
        "unsupported local resource {key:x} ({} bytes, {:x})",
        data.len(),
        Sha256::digest(&data)
    );
    Ok(data)
}
pub fn directory() -> Result<PathBuf> {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("no local app data")?);
    ensure!(path.is_absolute(), "relative local app data");
    Ok(path.join(manifest::CACHE))
}
pub fn prepare(game: &Path, dir: &Path) -> Result<&'static str> {
    if FILES.iter().enumerate().all(|(i, &(name, _, _, size, _))| {
        let path = dir.join(name);
        fs::metadata(&path).is_ok_and(|m| m.len() == size as u64)
            && fs::read(path).is_ok_and(|v| verified(i, &v))
    }) {
        return Ok("cache hit");
    }
    let exe = Exe::load(game)?;
    let levels = Archive::open(
        &exe,
        &game
            .parent()
            .context("no game directory")?
            .join("levels.rpf"),
    )?;
    let src = read(
        &exe,
        &levels,
        0x5807f0ba659bbdfd,
        0x6effd188be34a35c,
        "9b9e3ff00bc4bd12ae6af8b561f2aafd074581d5622725cdbf689756ae9e995b",
    )?;
    let pack = types(read(
        &exe,
        &levels,
        0x8bddf1e860dfe5f1,
        0x0ffdde521aaa4ecc,
        "ceda49422fbccd678ca4696022e337711b289a04918fa6ba717969b6d4690247",
    )?);
    fs::create_dir_all(dir)?;
    for (i, (name, _, _, size, sum)) in FILES.into_iter().enumerate() {
        let data = if i == 4 {
            pack.clone()
        } else {
            drawable(&src, i)
        };
        let actual = manifest::checksum(&data);
        ensure!(
            size == data.len() && sum == actual && verified(i, &data),
            "unexpected {name} {} {actual:#x}",
            data.len()
        );
        let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
        fs::write(&tmp, data)?;
        fs::rename(tmp, dir.join(name))?;
    }
    Ok("generated")
}
