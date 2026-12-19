//! Native two-material wing frame. The ordinary and emissive triangles share
//! one transform, LOD and visibility state. No separate object or light task.
//! Offsets refer only to the checked lobby stair-light layout in quad_cache.
use super::{get, ptr, put, short, w};
use sha2::{Digest, Sha256};

pub(super) const CHUPITO_MAP: u64 = 0x52956634be9ecaf0;
const V: usize = 5488;
const HEADER: usize = 128;
const BODY_VD: usize = V;
const LIGHT_VD: usize = 25440;

struct Geometry {
    geo: usize,
    decl: usize,
    descriptor: usize,
    indices: usize,
}

const SHELL: Geometry = Geometry {
    geo: 4416,
    decl: 2784,
    descriptor: 5040,
    indices: 3744,
};
const STRIP: Geometry = Geometry {
    geo: 4576,
    decl: 3104,
    descriptor: 5104,
    indices: 3840,
};

fn bounds(b: &mut [u8], index: usize, aabb: &[u8]) {
    // The model stores the union first, then one box per geometry. Its
    // fourth lane repeats X. The local culling boxes use zero instead.
    let dst = 3648 + 32 * index;
    put(b, dst, aabb);
    for k in [0, 16] {
        put(b, dst + k + 12, &aabb[k..k + 4]);
    }
    if index != 0 {
        let local = 224 + 80 * (index - 1);
        put(b, local, aabb);
        b[local + 32..local + 80].fill(0);
        for k in 0..3 {
            w(b, local + 32 + 20 * k, 1f32.to_bits());
        }
    }
}

fn stream(b: &mut [u8], vd: usize, decl: usize, slot: usize, lane: usize, off: usize) {
    // The vertex declaration uses bytes. The packed header uses halfwords.
    w(b, decl + 4 * slot, off as u32);
    let tag = b[vd + lane * 4] as u32;
    w(b, vd + lane * 4, ((off as u32 / 2) << 8) | tag);
}

fn geometry(
    b: &mut [u8],
    layout: Geometry,
    vd: usize,
    count: usize,
    size: usize,
    md: usize,
    meshlets: &[u8],
    id: u64,
    mesh: &[u8],
) {
    let Geometry {
        geo,
        decl,
        descriptor,
        indices,
    } = layout;
    let vb = geo + 80;
    let flags = get(b, decl + 312) & 1023;
    w(b, decl + 312, (count as u32) << 10 | flags);
    w(b, vb + 8, (size / 4) as u32);
    ptr(b, vb + 24, 0x60000000 + (vd - V) as u64);
    put(b, vd + 96, &mesh[4..16]);
    w(b, vd + 108, 1); // shared Z, X, Y quantisation basis
    put(b, vd + 112, &mesh[16..28]);
    ptr(b, geo + 48, id);
    ptr(b, indices + 24, 0x60000000 + (md - V) as u64);
    w(b, indices + 8, (meshlets.len() / 4) as u32);
    short(b, descriptor + 8, get(meshlets, 0) as u16);
    short(b, descriptor + 10, get(meshlets, 4) as u16);
    w(b, descriptor + 12, get(meshlets, 8) << 8);
    put(b, md, meshlets);
}

/// The fins are continuous underneath the diffusers. Reuse their original
/// vertices and meshlets with just the normal surface when the LEDs are off.
/// Keep the same quantisation basis and conservative bounds for either state.
pub(super) fn shell_only(mesh: &[u8]) -> Vec<u8> {
    let n = get(mesh, 0) as usize;
    let (v, split) = mesh[84..].split_at(20 * n);
    assert!(split.starts_with(b"LIT1"));
    let first = get(split, 4) as usize;
    let lit = get(split, 8) as usize;
    let end = first + lit;
    let mut out = mesh[..84].to_vec();
    w(&mut out, 0, (n - lit) as u32);
    for (offset, width) in [(0, 8), (8, 4), (12, 4), (16, 4)] {
        let stream = &v[n * offset..n * (offset + width)];
        out.extend_from_slice(&stream[..first * width]);
        out.extend_from_slice(&stream[end * width..]);
    }
    out.extend_from_slice(&split[80..80 + get(split, 12) as usize]);
    out
}

pub(super) fn assemble(src: &[u8], atlas: &[u8], mesh: &[u8], id: u64, file: &str) -> Vec<u8> {
    // The embedded LIT1 data is made by tools/whoops/bake.py. Positions and
    // normals are baked once, with two separately indexed meshlet lists.
    let n = get(mesh, 0) as usize;
    let v = &mesh[84..84 + 20 * n];
    let split = &mesh[84 + v.len()..];
    let first = get(split, 4) as usize;
    let lit = get(split, 8) as usize;
    let end = first + lit;
    let shell = n - lit;
    let (base_md, led_md) = split[80..].split_at(get(split, 12) as usize);
    let base_size = HEADER + shell * 20;
    let led_size = HEADER + lit * 24;
    let bm = V + base_size.next_multiple_of(16);
    let lv = bm + base_md.len();
    let lm = lv + led_size.next_multiple_of(16);
    let phys = (lm + led_md.len() - V).next_multiple_of(65536);
    let mut out = vec![0; 16 + V + phys];
    put(&mut out, 0, b"RSC8");
    w(&mut out, 4, 0x1fb1);
    w(&mut out, 8, V as u32 | 11);
    w(&mut out, 12, phys as u32 | 1);
    let b = &mut out[16..];
    put(b, 0, &src[..V]);
    let name = file.replace(".zdr", ".#dr");
    b[4992..5040].fill(0);
    put(b, 4992, name.as_bytes());

    // The two standard shaders have identical parameter tables, defaults
    // and texture layouts. Retain the existing wing's surface bindings.
    for slot in 0..4 {
        let from = 30848 + 32 * slot;
        let to = 5232 + 32 * slot;
        put(b, to, &atlas[from..from + 16]);
        // Preserve the pointer local to the destination record.
        put(b, to + 24, &atlas[from + 24..from + 32]);
    }
    if file.starts_with("lfpv_chupito") {
        ptr(b, 5256, CHUPITO_MAP);
    }
    // Same colour map, distinct sampler objects for the two materials.
    b.copy_within(5232..5248, 5360);
    b.copy_within(5256..5264, 5384);

    put(b, 32, &mesh[28..76]);
    bounds(b, 0, &mesh[44..76]);
    bounds(b, 1, &split[16..48]);
    bounds(b, 2, &split[48..80]);
    // One local box per material replaces the donor's two groups of eleven.
    short(b, 3608, 2);
    short(b, 3610, 2);
    w(b, 5464, 1 << 16);
    w(b, 5468, 2 << 16 | 1);
    b[384..1984].fill(0);

    put(b, V, &src[BODY_VD..BODY_VD + HEADER]);
    for (slot, lane, offset, width) in [(0, 0, 0, 8), (4, 2, 8, 4), (24, 1, 12, 4), (28, 3, 16, 4)]
    {
        let src = &v[n * offset..n * (offset + width)];
        let dst = HEADER + shell * offset;
        stream(b, V, SHELL.decl, slot, lane, dst);
        put(b, V + dst, &src[..first * width]);
        put(b, V + dst + first * width, &src[end * width..]);
    }
    geometry(b, SHELL, V, shell, base_size, bm, base_md, id, mesh);

    // The emissive material uses two colours and two UVs, with no normals.
    // Use neutral vertex tint, the wing's swatches in UV0 and the original
    // light's constant UV1. Keep the stock emissive parameter block.
    put(b, lv, &src[LIGHT_VD..LIGHT_VD + HEADER]);
    for (slot, lane, offset) in [
        (0, 0, 0),
        (24, 1, 8),
        (25, 11, 12),
        (28, 3, 16),
        (29, 4, 20),
    ] {
        stream(b, lv, STRIP.decl, slot, lane, HEADER + offset * lit);
    }
    let start = lv + HEADER;
    put(b, start, &v[first * 8..end * 8]);
    b[start + 8 * lit..start + 16 * lit].fill(255);
    put(
        b,
        start + lit * 16,
        &v[n * 16 + first * 4..n * 16 + end * 4],
    );
    for uv in b[start + lit * 20..start + lit * 24].chunks_exact_mut(4) {
        uv.copy_from_slice(&src[LIGHT_VD + 1248..LIGHT_VD + 1252]);
    }
    let digest = Sha256::new()
        .chain_update(b"fin")
        .chain_update(mesh)
        .finalize();
    let strip_id = u64::from_le_bytes(digest[..8].try_into().unwrap()) & !255;
    geometry(b, STRIP, lv, lit, led_size, lm, led_md, strip_id, mesh);
    out
}
