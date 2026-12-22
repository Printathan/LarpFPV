//! Assemble private drawables locally. The embedded meshes are built without game input.
//! All byte offsets below are specific to SHA-256 checked 1.0.2.1 layouts.
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use vicerpf_core::{exe::Exe, rpf::Archive};
#[path = "../../mod/src/spin_files.rs"]
pub(crate) mod manifest;
use manifest::FILES;
#[path = "fin_lights.rs"]
mod fin_lights;

// Verify complete resources before the game sees them, including on warm starts.
const DIGESTS: [&str; 64] = [
    "3d6aebde6e9e17f1113dba2e956c1ca7712060ebdb3db31fbea305bad74bcade",
    "ddff6ad9c9779f737479dfa042b87a0595629b022df516b832b73261501fed06",
    "9963efa21aab2ac65c6cfcfdd2f8b7358f650bba934df8257a7ac08feb45e9df",
    "6da8dbd4e9bbfb0769097812104f2c9bd32e323bbc9e4a2c6be7902e045cf8d5",
    "c6bb8039dce7a10a932bb4fa52382a1d1c8dc9d26637a76f6fe21a19e47ea3d9",
    "f10e0e15b180f5badcd6463c504a37ee1cf039cefa411fd9fcb7f1aa3f07ce71",
    "1dc3ebdf3a0e271b5077c0d90c853d9d96cb0ed144531a400a9f36a10bcfc063",
    "4382762c17f9d7371c06e8158200bf4670c8597e2d37b311eeaf97fa3eb21712",
    "a43ee6c1b92569080f9d2a0d844ad2356b7b1c6fba619fc12fcd606f90859498",
    "fc21a383f9d51f00f2e4e14e1d683be532828e86a7e91d6d2ae812593f3d0d30",
    "7f4faf8e95e7a207eb36c5862076ba9e432d3e97a9e6fdd3b7f1b097ff4bbed4",
    "baa2fe6f0e9e29f376e9b41ee10577658c85e5d174ba868f0c86240dd22f62a0",
    "01e4e3d0f524409b100c2040f938d40be708b5b41a86024dc04e25405571ecbc",
    "c52b7c203ac7a44eaa77a2855a5db76f06edc66f5320cecfd80d9cb5b8896373",
    "3730b48a44b4c74494dba6b07c9c17543dce0d0d06519990b11f76399db519fb",
    "8df5368c6b1af547c00b8499de6737aed497b1bc8fc245506469566042b5ccf3",
    "8705f198736d398de35ce0525beff5423bb56d5201d4408083d97035ced3160f",
    "2fdb4baaed95b22cbc6a54b69c921a5d3fd7171aa291b951f3c9ed8795e3993a",
    "f7704f8d751e04e6d315277807a0710d25377906bf5824eb39a53ad3e9978c5e",
    "fe21b8212b1ae71732d18b91a41b8f82ca4f42eff636b963716f56f85f93cfe4",
    "a995dac179d6b8eb4ed472a3ad125d7101a8a12a0ca3f92ecfa4368834165512",
    "fea4ea41dd7e87a1e7b6557fc743de3869ed31551e94576ee199bac9a39a7a23",
    "dbd7f6abdcbe9d2b3dc00a50ead9a6bdb9b4d2851d08306635fa062345f13bd8",
    "63da3ed5f8a1df0b94e1c586020b9d1403b85f32f5edc5dda0047ad69cbaeb9b",
    "71b8fac423be7f4e62be523b1a95acf7455ca42710d0e9751aaa92e039fbe15e",
    "36ee5e07a8098d06351a8b950f13fd6af2a5a7bf313f910ccd29719b71232b88",
    "48f36f8a1c4c34a960fc801f9344fb0d0180e14efefcd157c923d129e590db16",
    "e0eeb5c04ddd6da77658caaa897029d01ebb2cc18540e5ee9082d34dbffb1c95",
    "44e68ef53f8276e97f32ece59eb809c5031c40fb22cbad9e52d80f1886295723",
    "bb0a587c28b3dcb113f7848976469dd3dabceee8058becf84a5de1feeff01a5b",
    "c509662953208d9df0e53d46246e17231b1cbdc63793b2a78c478df37a83bcca",
    "2f6c4267bdfae42ed7d8f2d93b74803fbdb75d7a5fabfe6241a75925407e3c8e",
    "469bbaae79d43634ff12f4d7d478976577f6e1f3bd5fd287f861879677f12377",
    "f94655dec28136d6b45de5e0003837451f0416357d2aa633cf2e5d28946d9920",
    "2d87a0f937ded400d856fe6236138f3b3c7f6c61c7c6b0bfffa7a416deb589c5",
    "ce381241b89ed42c274253fa92215e1ca8ccce34fa6fe31b875bfe34380e63aa",
    "de0288303768a4aee579e217b4025b67e311cd1900b006b13692075c3b97fba3",
    "58dfb537128e13ad7dfe6de55dd6445f2cb40a7b55d4b3955f174cde3483a69d",
    "61583ca6d51870036e73a687c661efd702c5e0e0ef666c6b1a4bdfd81d40254b",
    "1f11aeddc1ea60dc9fe5cbcd6da6c3c8a0fc4c78548cfbf2ac1ecc774f99e361",
    "81081fe278af384e52877fd8c2594024acc096e45af917d8dae21296d4a281f7",
    "4fb33b88dc07764877f6149dbf270305344aec08c3f035509c6210500c35ba1b",
    "00ae175c43b9977f94044215ab72f3ccd46f03535c9c88d1cb671caddacde2c0",
    "30eb49fd30ea95130015bd2f69d013b86859f8ed225f49229de24562af7390fb",
    "2e2635072d7113a8acc70537a59d641059155773a1b1d3fe3aa68aeefa342f83",
    "c942bd0bec6059a26a26c25dd721462cbcef1bed3e7e03f9d3cf6f326f3551fe",
    "68328ffa89f77cafe420c96699b6d3f92d4933867e09268689ae761a5f4dfcd8",
    "09edf00c55c66b382651927d823f362ad95d530ec8fe61553a6e11c5c078c464",
    "78dee0e1ca807123035520bf47c36524e7ed046a265dd9445514bc2f6dc856e5",
    "94fd03fb7811f2798dedc752ebbbd68ac5dd32a21e2b47897012b2f696eaa6f8",
    "33eb255ee82d3b9973ed3717d3878ced70169a0945d7795991e69c4de7b328bb",
    "baa674572426db02ec45d638b5814c23d848dc2e4429b29d6c38e873b6d0d6cc",
    "b4007773ddec3cdbafaf3386f8bc756ef5c6eca21b6a2eaab24b3b7bcec44dbb",
    "1ff36c44528426706fa689aa607e02c2573cd6632414e50b6c1d6e515bbe1534",
    "7736109b9f1ed1e4e5ee7982191601db645007ebbf9e8421a418c4fa1447d824",
    "d8fa0044ead40fa2690929f61d0d3cb9ef6810c00ece63dd42dfac8491c890e3",
    "d085fac0336fc3a86df924d053dee96707b661f0a5a5a3725367dfd0bdae8628",
    "d1471456d98075f2f13693511a9b16163f655ec63a74fe7c5f7267df1d67d847",
    "b1c0f518104097122b35fb60f34b3922279e322592ea76685ee984668d256a2e",
    "9862dc0e7f0e0b6ef70160e11994be779dbcdf9d55fe8d8bbd02db3a455813cc",
    "f8e69fb701fe30edcce1c58abc73153f2204ae146d55ec39629b272fd7354188",
    "72bdd71c83b6a09b16c0e8f2fedecac92d0cdfcd9206fe55a06a109bab5991f9",
    "7207d339e8b3cfbfcbf9481b80ed69a15fc026bcfa792bb861398dee470a4d09",
    "73f136f2ec8095898d9612280b9bbd21c5cb759ac977f1b7ade93a6a274b3754",
];
fn verified(i: usize, data: &[u8]) -> bool {
    format!("{:x}", Sha256::digest(data)) == DIGESTS[i]
}
const MESHES: [(&[u8], u64); 63] = [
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
    (
        include_bytes!("../quad/lfpv65_frame.mesh"),
        0x052700222fe7b900,
    ),
    (
        include_bytes!("../quad/lfpv65_rotor_a.mesh"),
        0x5d69230f48bb7300,
    ),
    (
        include_bytes!("../quad/lfpv65_rotor_b.mesh"),
        0x2d85ba06065e7400,
    ),
    (
        include_bytes!("../quad/lfpv65_static.mesh"),
        0xbaf791b3d3b1bd00,
    ),
    (
        include_bytes!("../quad/lfpv75_frame.mesh"),
        0x677822ade71ebc00,
    ),
    (
        include_bytes!("../quad/lfpv75_rotor_a.mesh"),
        0xd850808c9fbe0100,
    ),
    (
        include_bytes!("../quad/lfpv75_rotor_b.mesh"),
        0x65cd4a142b310800,
    ),
    (
        include_bytes!("../quad/lfpv75_static.mesh"),
        0xd1fbcc5d20345d00,
    ),
    (
        include_bytes!("../quad/lfpv_boxer.mesh"),
        0xb2d770580b04c700,
    ),
    (
        include_bytes!("../quad/lfpv_visor.mesh"),
        0xe9d49105c88c2100,
    ),
    (
        include_bytes!("../quad/lfpv_chupito.mesh"),
        0x93327c30c9186000,
    ),
    (
        include_bytes!("../quad/lfpv_pusher.mesh"),
        0x35dddf54a1cffb00,
    ),
    (
        include_bytes!("../quad/lfpv_chupito_l.mesh"),
        0x1f446b763b82ee00,
    ),
    (
        include_bytes!("../quad/lfpv_chupito_r.mesh"),
        0x2f15fa126293f100,
    ),
    (
        include_bytes!("../quad/lfpv_chupito_arm_l.mesh"),
        0xd231e3061bed2200,
    ),
    (
        include_bytes!("../quad/lfpv_chupito_arm_r.mesh"),
        0x0e585e93ae295200,
    ),
    (
        include_bytes!("../quad/lfpv_chupito_rod_l.mesh"),
        0xe16aced8274abf00,
    ),
    (
        include_bytes!("../quad/lfpv_chupito_rod_r.mesh"),
        0xd66f5668ba221e00,
    ),
    (
        include_bytes!("../quad/lfpv_chupito_static.mesh"),
        0x1d6ebf6338ba3e00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito.mesh"),
        0x15408a93f8aec400,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_prop.mesh"),
        0x124df719f70ab000,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_in_l.mesh"),
        0x8e512e5646ac4300,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_in_r.mesh"),
        0xe93044d9a3897d00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_in_arm_l.mesh"),
        0x2c7aa094a5deee00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_in_arm_r.mesh"),
        0x4766c292a84ffc00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_in_rod_l.mesh"),
        0x3886f0605caef200,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_in_rod_r.mesh"),
        0x3fb0b68ab2870900,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_out_l.mesh"),
        0xfb79c28336309c00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_out_r.mesh"),
        0x77c688267424ae00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_out_arm_l.mesh"),
        0x700e414e47891f00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_out_arm_r.mesh"),
        0x00afc6edad04a800,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_out_rod_l.mesh"),
        0x7c262c58d05fe100,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_out_rod_r.mesh"),
        0xa4c5ea0051531b00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_static.mesh"),
        0x79677991d79d2300,
    ),
    (
        include_bytes!("../quad/lfpv_chupito.mesh"),
        0xbbe23eacd755c900,
    ),
    (
        include_bytes!("../quad/lfpv_chupito_static.mesh"),
        0x9a90d13c68a71d00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito.mesh"),
        0x9dd06cd7eecfaa00,
    ),
    (
        include_bytes!("../quad/lfpv_mojito_static.mesh"),
        0x8fcc7e6853d03d00,
    ),
    (
        include_bytes!("../quad/lfpv_santa_gifts.mesh"),
        0xe01933992bdf5900,
    ),
    (
        include_bytes!("../quad/lfpv_santa_head.mesh"),
        0x1523fc5e33749700,
    ),
    (
        include_bytes!("../quad/lfpv_santa_lines.mesh"),
        0x144c274751ff9800,
    ),
    (
        include_bytes!("../quad/lfpv_deer.mesh"),
        0x9c442d2b489d3d00,
    ),
    (
        include_bytes!("../quad/lfpv_deer_fore_a_upper.mesh"),
        0x197c30db0da11d00,
    ),
    (
        include_bytes!("../quad/lfpv_deer_fore_a_lower.mesh"),
        0x76278f8fd5f29c00,
    ),
    (
        include_bytes!("../quad/lfpv_deer_fore_b_upper.mesh"),
        0xb69389c35f696400,
    ),
    (
        include_bytes!("../quad/lfpv_deer_fore_b_lower.mesh"),
        0x4a146800704afb00,
    ),
    (
        include_bytes!("../quad/lfpv_deer_hind_a_upper.mesh"),
        0xc6cb544c9fb31b00,
    ),
    (
        include_bytes!("../quad/lfpv_deer_hind_a_lower.mesh"),
        0x5eee662442513c00,
    ),
    (
        include_bytes!("../quad/lfpv_deer_hind_b_upper.mesh"),
        0xbfc196a5f73ee000,
    ),
    (
        include_bytes!("../quad/lfpv_deer_hind_b_lower.mesh"),
        0xfa05238fae0ded00,
    ),
    (
        include_bytes!("../quad/lfpv_santa_trace.mesh"),
        0xfe50e2cc594d4a00,
    ),
    (
        include_bytes!("../quad/lfpv_sleigh_lights.mesh"),
        0x4af53f4862631e00,
    ),
    (
        include_bytes!("../quad/lfpv_sleigh.mesh"),
        0xa7f7ecd5d7ae9f00,
    ),
    (
        include_bytes!("../quad/lfpv_era_frame.mesh"),
        0xd03b4fe9ed9aed00,
    ),
    (
        include_bytes!("../quad/lfpv_era_a.mesh"),
        0xc90e32deb05a3600,
    ),
    (
        include_bytes!("../quad/lfpv_era_b.mesh"),
        0xf2388096fafd5d00,
    ),
    (
        include_bytes!("../quad/lfpv_era_static.mesh"),
        0x3073f40a7b41e700,
    ),
    (
        include_bytes!("../quad/lfpv_era_nano.mesh"),
        0xff27fabf132e3800,
    ),
    (
        include_bytes!("../quad/lfpv_era_n_static.mesh"),
        0xe1733518538d3500,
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

struct Sources {
    atlas: Vec<u8>,
    lights: Vec<u8>,
}

fn drawable(sources: &Sources, i: usize) -> Vec<u8> {
    let src = &sources.atlas;
    let (mesh, id) = MESHES[i];
    // The optional dark variants reuse the exact same baked geometry.
    let shell;
    let mesh = if (manifest::UNLIT_INDEX..manifest::SANTA_INDEX).contains(&i) {
        shell = fin_lights::shell_only(mesh);
        shell.as_slice()
    } else {
        mesh
    };
    let nv = get(mesh, 0);
    let md = &mesh[84 + nv as usize * 20..];
    if md.starts_with(b"LIT1") {
        return fin_lights::assemble(&sources.lights, src, mesh, id, FILES[i].0);
    }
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
    // Retain the same colour map on the lit and unlit Chupito shell.
    if i >= manifest::UNLIT_INDEX && FILES[i].0.starts_with("lfpv_chupito") {
        ptr(b, 30848 + 24, fin_lights::CHUPITO_MAP);
    }
    out
}

fn types(mut b: Vec<u8>) -> Vec<u8> {
    const BASE: usize = 0x58e80;
    const SIZE: usize = 184;
    // The checked source already has pointers to these consecutive records.
    // Expose only the private definitions, not the remaining unused records.
    const N: usize = MESHES.len();
    const _: () = assert!(N < 178 && N + 1 == FILES.len() && manifest::BOXER_INDEX.is_multiple_of(4) && N == manifest::ERA_INDEX + 6 && manifest::ERA_INDEX == manifest::SANTA_INDEX + 15);
    short(&mut b, 0x9a180, N as u16);
    short(&mut b, 0x9a182, N as u16);
    w(&mut b, 0x99830 + 2 * 16 + 4, (N * 8) as u32);
    w(&mut b, 0x99830 + 23 * 16 + 4, (N * SIZE) as u32);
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
    #[cfg(target_os = "linux")]
    {
        let root = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".cache")))
            .context("no per-user cache directory")?;
        ensure!(root.is_absolute(), "relative cache directory");
        Ok(root.join(manifest::CACHE.replace('\\', "/")))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("no local app data")?);
        ensure!(path.is_absolute(), "relative local app data");
        Ok(path.join(manifest::CACHE))
    }
}
fn resources(game: &Path) -> Result<(Sources, Vec<u8>)> {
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
    // Two slots on the same model, standard and standard_emissive. The
    // template stays local and both original geometries are replaced.
    let lights = read(
        &exe,
        &levels,
        0xf4ee36fe25d8a93f,
        0xaa380033b09cf514,
        "e9f10193fbb4f7dc86a1bd71cb7f036da847e621e83c97aa8aec9bead1eba54f",
    )?;
    let pack = types(read(
        &exe,
        &levels,
        0x8bddf1e860dfe5f1,
        0x0ffdde521aaa4ecc,
        "ceda49422fbccd678ca4696022e337711b289a04918fa6ba717969b6d4690247",
    )?);
    Ok((Sources { atlas: src, lights }, pack))
}
pub fn prepare(game: &Path, dir: &Path) -> Result<&'static str> {
    if FILES.iter().enumerate().all(|(i, &(name, _, _, size, _))| {
        let path = dir.join(name);
        fs::metadata(&path).is_ok_and(|m| m.len() == size as u64)
            && fs::read(path).is_ok_and(|v| verified(i, &v))
    }) {
        return Ok("cache hit");
    }
    let (src, pack) = resources(game)?;
    fs::create_dir_all(dir)?;
    for (i, (name, _, _, size, sum)) in FILES.into_iter().enumerate() {
        let data = if i == MESHES.len() {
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
