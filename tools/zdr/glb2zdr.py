#!/usr/bin/env python3
"""glb2zdr.py -- turn a GLB into a loose GTA VI drawable (.zdr, RSC8) of any size, on a stock donor drawable.

Usage (stdlib only):
  python3 -I glb2zdr.py model.glb [--donor donor.body] --out <stem>.zdr [--scale S]
                        [--rotate rx,ry,rz] [--check] [--name stem]

--donor   the stock drawable: a loose RSC8 file, or the headerless body `vicerpf cat` gives for
          mint_skateboards_dsp_01a (86672 bytes; other headerless donors need the RSC8 form).
          Default: $ZDR_DONOR. README.md says how to extract it from your own game. Only donors whose shader 2
          samples the skateboard deck atlas are accepted, because the colours are UV points on that atlas (see ATLAS).
Colour    each vertex's GLB colour (material baseColorFactor times COLOR_0) picks the nearest flat patch of the
          donor's diffuse atlas (10 patches: dark, red, teal, light teal, wood, orange, yellow, blue, lavender,
          white); the vertex gets that patch's UV, and the colour stream keeps the stock 0xFFFFFFFF. GLB UVs and
          textures are ignored (the donor has no texture of ours to map them onto).
--scale   uniform scale after the axis change (glTF Y up -> game Z up: (x, y, z) -> (x, -z, y)).
--rotate  degrees about the game X, then Y, then Z axis, applied after --scale.
--check   re-read the written file and check it (pointers, counts, triangles, positions against the GLB,
          bounds, culling spheres), and run the identity test (the donor's own LOD0 written back through
          this writer must decode to the same triangles and positions). Exits non-zero on any failure.
--name    stem for the model name embedded at drawable +0xA8 ("<stem>.#dr", lowercased); must fit the donor's
          slot (32 bytes for mint_skateboards_dsp_01a: stems up to 27 characters). The game names the streamed
          asset after the FILE stem; keep the two equal.

What is kept from the donor: the whole virtual block (drawable header, shader group, materials, texture
references, the vertex declaration formats) and the vertex-data header of the geometry that uses shader 2.
What is generated: one geometry in LOD 0 holding the whole mesh (vertex streams, meshlets, culling words),
bounds, and a new physical block. LODs 1-3 and the donor's other geometries are dropped the way stock
single-LOD drawables look (203 of 394 .zdr in am_shop_fixings.rpf have one LOD with one geometry;
194 of them with the same header and model words as written here). The virtual
block keeps its size: every object the new geometry needs already exists in the donor and has a fixed size,
and the per-geometry lists only shrink.

Borrowed code: the Buf reader, octa_decode/octa_encode and the position and triangle word decoding in
read_geometry are adapted from vise-skate's tools/gen/gen_skateboard_zdr.py (github.com/xdyujx/vise-skate, MIT,
Copyright (c) 2026 xdyujx); its notice is in LICENSE.third-party. The rest of this file is GPL-3.0.

Format facts used (sources: the vise-skate generator, forge9/vicerpf/SixNG readers, disassembly of the
loose-file loader, and a survey of the 394 stock .zdr in am_shop_fixings.rpf):
  * File: "RSC8", u32 0x1F00 | ver, u32 vflags = V | 0xB, u32 pflags = P | 0x1, then V + P bytes.
    ver = (vflags & 0xF) << 4 | (pflags & 0xF) = 0xB1. Pointers: 0x50000000 + virtual offset,
    0x60000000 + physical offset. The loader maps each block as a 64 KiB-multiple part plus a remainder; the
    page map (root +0x08: u8 +8 system count, u8 +9 graphics count) must equal those counts, so P is padded
    to a 64 KiB multiple once it passes 64 KiB (count 1, the donor's page map has slots for 1 + 1).
  * Drawable: +0x20 sphere, +0x30/+0x40 AABB, +0x50 four LOD lists, +0x70 four LOD distances, +0x80 four
    render-bucket masks, +0xB0 five per-geometry lists {ptr, u16 count, u16 cap}: 0 = 16 bytes per geometry
    (one f32, kept from the donor geometry), 1 = per LOD model range, 2 = per LOD geometry range,
    3 = per geometry (i, i+1), 4 = 80-byte box per geometry (local min, local max, 3 rotation rows).
  * Model: +0x08 geometries, +0x10/+0x12/+0x16/+0x36 u16 geometry count, +0x35 u8 2 * count, +0x18 bounds
    (one 32-byte record when count == 1), +0x20 u16 shader per geometry.
  * Geometry +0x30 u64 content id: 56 bits, low byte 0; equal in all 49 groups of stock geometries that share
    one (same vertex and meshlet bytes), distinct otherwise (1688 values over 1761 geometries); written new here.
  * Geometry +0x08 vertex buffer (+0x08 u32 dwords, +0x18 data, +0x40 declaration: 52 u32 stream offsets,
    u8 sizes +0xD0, u8 formats +0x104, u32 +0x138 = vertices << 10 | flags), +0x40 meshlet descriptor
    (+0x00 buffer (+0x08 u32 dwords, +0x18 data), +0x08 u16 meshlets, +0x0A u16 triangles, +0x0C u32
    refs << 8 | triangles >> 16).
  * Vertex data: 0x80-byte header (dword k = (stream offset / 2) << 8 | format; +0x60 f32x3 offsets,
    +0x6C axis order 1, +0x70 f32x3 scales), positions u64 (24/24/16-bit lanes A = z, B = x, C = y), octahedral
    normals u32 (bit 31 set), colour RGBA8, UV0 2 x s16 (8192 = 1.0); structure of arrays.
  * Meshlet data: u32 meshlets | 0x80000000 (u16 refs), u32 triangles, u32 refs, 16-byte descriptors
    {u16 (refs-1) | (tris-1) << 7 | first ref bit 16 << 14 | first tri bit 16 << 15, u16 fp16 radius,
    u16 first ref, u16 first tri, u64 sphere: bits 0-11 / 12-23 / 32-43 = 0x800 + cell, centre =
    (cell + 0.5) / 16 m per axis, bits 44-63 = normal cone, 0 = none}, then u32 triangles (three 7-bit
    local indices, meshlet number from bit 21), then u16 refs; the buffer is padded to 16 bytes.
    The sphere rule holds for 1295 of 1295 stock meshlets (radius >= farthest vertex from that centre).
Format limits: at most 2048 meshlets (11-bit meshlet number), first ref/tri below 2^17, 2^22 vertices.
"""
import argparse
import hashlib
import json
import math
import os
import struct
import sys

V0, P0 = 0x50000000, 0x60000000
KEEP_SHADER = 2               # grip + deck graphics atlas; its LOD masks are 0x01 (bucket 0)
# Colour comes from the diffuse texture, not the vertex colour: the proven x10 whoop carried its material colours
# in the colour stream and rendered plain grey (stock vertices all hold 0xFFFFFFFF; the standard shader reads blue
# as a tint-palette index and this donor's palette slot is unbound). So each vertex gets the UV of the flat patch
# of shader 2's diffuse atlas (ttpf key 0x5747FBDB049B3DD4, ttdb_interiors_0_3.ttpf texture 1770, 1024x1024 BC1
# sRGB) whose colour is nearest to its GLB colour. Patch colours are sRGB at mip 0;
# each patch is flat within 2 levels of that colour down to mip 4.
ATLAS_KEY = 0x5747FBDB049B3DD4
ATLAS = {  # name: (sRGB, UV)
    "dark": ((60, 59, 60), (0.3481, 0.5981)), "red": ((200, 31, 36), (0.6372, 0.5356)),
    "teal": ((27, 146, 148), (0.6333, 0.6411)), "light_teal": ((98, 177, 165), (0.8364, 0.7349)),
    "wood": ((151, 114, 87), (0.7388, 0.0747)), "orange": ((214, 132, 30), (0.6919, 0.8247)),
    "yellow": ((220, 179, 5), (0.6841, 0.3403)), "blue": ((101, 128, 192), (0.2935, 0.5435)),
    "lavender": ((173, 182, 208), (0.2935, 0.4575)), "white": ((219, 219, 219), (0.5630, 0.5317)),
}
STOCK_COLOUR = (255, 255, 255, 255)
LOD_DIST_NONE = 9998.0       # what single-LOD stock drawables carry in all four LOD distances
BUCKET_MASK_LOD0 = 0x0000FF01  # stock single-geometry bucket-0 mask word
AXES, BITS = (2, 0, 1), (24, 24, 16)  # axis order 1: lanes A, B, C hold z, x, y
DONOR_BODY_LEN, DONOR_VIRT = 86672, 31312  # mint_skateboards_dsp_01a, headerless `vicerpf cat` form


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def fp16_up(x):
    """Smallest fp16 value >= x (radius words must enclose)."""
    h = struct.unpack("<H", struct.pack("<e", x))[0]
    while struct.unpack("<e", struct.pack("<H", h))[0] < x:
        h += 1
    return h


def fp16(h):
    return struct.unpack("<e", struct.pack("<H", h))[0]


def lab(rgb):
    """CIE L*a*b* (D65) of a linear RGB triple."""
    x, y, z = (sum(m * c for m, c in zip(row, rgb)) / w for row, w in zip(
        ((0.4124, 0.3576, 0.1805), (0.2126, 0.7152, 0.0722), (0.0193, 0.1192, 0.9505)), (0.9505, 1.0, 1.089)))
    f = [t ** (1 / 3) if t > 0.008856 else 7.787 * t + 16 / 116 for t in (x, y, z)]
    return 116 * f[1] - 16, 500 * (f[0] - f[1]), 200 * (f[1] - f[2])


def atlas_patch(rgba):
    """Name of the atlas patch nearest (CIE76) to a linear RGBA colour."""
    lin = lambda s: (s / 255 / 12.92) if s <= 10 else ((s / 255 + 0.055) / 1.055) ** 2.4
    want = lab(rgba[:3])
    return min(ATLAS, key=lambda k: math.dist(want, lab([lin(s) for s in ATLAS[k][0]])))


# ----------------------------------------------------------------------------------------------------------
# GLB
# ----------------------------------------------------------------------------------------------------------

def read_glb(path):
    """Triangles of the default scene in glTF axes, node transforms applied.
    Returns positions, normals, RGBA colours (material baseColorFactor times COLOR_0) per vertex and index triples."""
    data = open(path, "rb").read()
    if data[:4] != b"glTF":
        raise ValueError(f"{path}: not a GLB")
    js, binc, o = None, b"", 12
    while o < len(data):
        n, kind = struct.unpack_from("<II", data, o)
        if kind == 0x4E4F534A:
            js = json.loads(data[o + 8:o + 8 + n])
        elif kind == 0x004E4942:
            binc = data[o + 8:o + 8 + n]
        o += 8 + n
    comp = {5121: "B", 5123: "H", 5125: "I", 5126: "f"}
    width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}

    def acc(i):
        a = js["accessors"][i]
        if "sparse" in a:
            raise ValueError("sparse accessors are not handled")
        bv = js["bufferViews"][a["bufferView"]]
        if bv.get("buffer", 0) != 0:
            raise ValueError("only the GLB's own buffer is handled")
        fmt, k = comp[a["componentType"]], width[a["type"]]
        size = struct.calcsize("<" + fmt * k)
        stride = bv.get("byteStride") or size
        base = bv.get("byteOffset", 0) + a.get("byteOffset", 0)
        return [struct.unpack_from("<" + fmt * k, binc, base + stride * i) for i in range(a["count"])]

    def local(node):
        if "matrix" in node:
            m = node["matrix"]
            return [[m[c * 4 + r] for c in range(4)] for r in range(4)]  # column-major in glTF
        tx, ty, tz = node.get("translation", (0, 0, 0))
        qx, qy, qz, qw = node.get("rotation", (0, 0, 0, 1))
        sx, sy, sz = node.get("scale", (1, 1, 1))
        r = [[1 - 2 * (qy * qy + qz * qz), 2 * (qx * qy - qz * qw), 2 * (qx * qz + qy * qw)],
             [2 * (qx * qy + qz * qw), 1 - 2 * (qx * qx + qz * qz), 2 * (qy * qz - qx * qw)],
             [2 * (qx * qz - qy * qw), 2 * (qy * qz + qx * qw), 1 - 2 * (qx * qx + qy * qy)]]
        return [[r[i][0] * sx, r[i][1] * sy, r[i][2] * sz, (tx, ty, tz)[i]] for i in range(3)] + [[0, 0, 0, 1]]

    def mul(a, b):
        return [[sum(a[i][k] * b[k][j] for k in range(4)) for j in range(4)] for i in range(4)]

    pos, nrm, col, tris = [], [], [], []
    mats = js.get("materials", [])

    def visit(ni, parent):
        node = js["nodes"][ni]
        m = mul(parent, local(node))
        if "mesh" in node:
            a = [row[:3] for row in m[:3]]
            cof = [[a[(i + 1) % 3][(j + 1) % 3] * a[(i + 2) % 3][(j + 2) % 3] -
                    a[(i + 1) % 3][(j + 2) % 3] * a[(i + 2) % 3][(j + 1) % 3] for j in range(3)] for i in range(3)]
            det = sum(a[0][j] * cof[0][j] for j in range(3))
            for prim in js["meshes"][node["mesh"]]["primitives"]:
                if prim.get("mode", 4) != 4:
                    raise ValueError("only triangle lists are handled")
                at = prim["attributes"]
                p = acc(at["POSITION"])
                idx = [i[0] for i in acc(prim["indices"])] if "indices" in prim else list(range(len(p)))
                t = [tuple(idx[k:k + 3]) for k in range(0, len(idx) - 2, 3)]
                if det < 0:  # mirrored node: keep the front side outward
                    t = [(x, z, y) for x, y, z in t]
                if "NORMAL" in at:
                    n = acc(at["NORMAL"])
                else:  # area-weighted vertex normals
                    n = [[0.0, 0.0, 0.0] for _ in p]
                    for x, y, z in t:
                        e1 = [p[y][k] - p[x][k] for k in range(3)]
                        e2 = [p[z][k] - p[x][k] for k in range(3)]
                        c = (e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0])
                        for v in (x, y, z):
                            n[v] = [n[v][k] + c[k] for k in range(3)]
                mi = prim.get("material")
                rgba = tuple(mats[mi].get("pbrMetallicRoughness", {}).get("baseColorFactor", (1, 1, 1, 1))
                             if mi is not None else (1, 1, 1, 1))
                vc = [rgba] * len(p)
                if "COLOR_0" in at:  # float, or normalized unsigned byte/short; VEC3 means alpha 1
                    a0 = js["accessors"][at["COLOR_0"]]
                    div = {5126: 1, 5121: 255, 5123: 65535}[a0["componentType"]]
                    vc = [tuple(f * (c[k] / div if k < len(c) else 1) for k, f in enumerate(rgba))
                          for c in acc(at["COLOR_0"])]
                base = len(pos)
                s = 1 if det >= 0 else -1
                for v, nv, c in zip(p, n, vc):
                    pos.append(tuple(sum(m[i][k] * v[k] for k in range(3)) + m[i][3] for i in range(3)))
                    w = [s * sum(cof[i][k] * nv[k] for k in range(3)) for i in range(3)]
                    ln = math.sqrt(sum(c * c for c in w)) or 1.0
                    nrm.append(tuple(c / ln for c in w))
                    col.append(c)
                tris.extend((x + base, y + base, z + base) for x, y, z in t)
        for c in node.get("children", []):
            visit(c, m)

    ident = [[float(i == j) for j in range(4)] for i in range(4)]
    for ni in js["scenes"][js.get("scene", 0)]["nodes"]:
        visit(ni, ident)
    return pos, nrm, col, tris


def to_game(pos, nrm, scale, rot_deg):
    """glTF (Y up, -Z forward) -> game model space (Z up, +Y forward), then scale, then rotate X, Y, Z."""
    rx, ry, rz = (math.radians(a) for a in rot_deg)
    cx, sx, cy, sy, cz, sz = math.cos(rx), math.sin(rx), math.cos(ry), math.sin(ry), math.cos(rz), math.sin(rz)
    X = [[1, 0, 0], [0, cx, -sx], [0, sx, cx]]
    Y = [[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]]
    Z = [[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]]
    m3 = lambda a, b: [[sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)] for i in range(3)]
    R = m3(Z, m3(Y, X))
    ap = lambda v: tuple(sum(R[i][k] * v[k] for k in range(3)) for i in range(3))
    return ([ap((x * scale, -z * scale, y * scale)) for x, y, z in pos],
            [ap((x, -z, y)) for x, y, z in nrm])


# ----------------------------------------------------------------------------------------------------------
# reading a drawable (the reference generator's reader, generalised to any counts)
# ----------------------------------------------------------------------------------------------------------

class Buf:
    def __init__(self, data, virt):
        self.d, self.virt = bytearray(data), virt

    def u8(self, o): return self.d[o]
    def u16(self, o): return struct.unpack_from("<H", self.d, o)[0]
    def u32(self, o): return struct.unpack_from("<I", self.d, o)[0]
    def u64(self, o): return struct.unpack_from("<Q", self.d, o)[0]
    def f32(self, o): return struct.unpack_from("<f", self.d, o)[0]
    def w8(self, o, v): self.d[o] = v
    def w16(self, o, v): struct.pack_into("<H", self.d, o, v)
    def w32(self, o, v): struct.pack_into("<I", self.d, o, v)
    def w64(self, o, v): struct.pack_into("<Q", self.d, o, v)
    def wf32(self, o, *v): struct.pack_into("<%df" % len(v), self.d, o, *v)

    def v(self, o):
        p = self.u64(o)
        if not V0 <= p < V0 + self.virt:
            raise ValueError(f"pointer at 0x{o:x} = 0x{p:x} is not a virtual-block pointer")
        return p - V0

    def p(self, o):
        p = self.u64(o)
        if not P0 <= p < P0 + len(self.d) - self.virt:
            raise ValueError(f"pointer at 0x{o:x} = 0x{p:x} is not a physical-block pointer")
        return self.virt + p - P0


def octa_decode(w):
    x = (w & 1023) / 1023 * 2 - 1
    y = ((w >> 10) & 1023) / 1023 * 2 - 1
    z = 1 - abs(x) - abs(y)
    t = max(-z, 0.0)
    x += -t if x >= 0 else t
    y += -t if y >= 0 else t
    n = math.sqrt(x * x + y * y + z * z) or 1.0
    return (x / n, y / n, z / n)


def octa_encode(n):
    x, y, z = n
    s = (abs(x) + abs(y) + abs(z)) or 1.0
    x, y, z = x / s, y / s, z / s
    if z < 0:
        x, y = (1 - abs(y)) * (1 if x >= 0 else -1), (1 - abs(x)) * (1 if y >= 0 else -1)
    q = lambda c: max(0, min(1023, int(round((c + 1) / 2 * 1023))))
    return q(x) | q(y) << 10 | 1 << 31


def read_geometry(b, G):
    """Decode one geometry object at virtual offset G; raises on anything inconsistent."""
    g = {"G": G}
    g["vb"] = vb = b.v(G + 8)
    g["vd"] = vd = b.p(vb + 0x18)
    g["vbytes"] = b.u32(vb + 8) * b.u16(vb + 0xC)
    g["decl"] = decl = b.v(vb + 0x40)
    st = {s: (b.u32(decl + 4 * s), b.u8(decl + 0xD0 + s), b.u8(decl + 0x104 + s)) for s in range(52)
          if b.u8(decl + 0xD0 + s)}
    if {s: f[1:] for s, f in st.items()} != {0: (8, 0x10), 4: (4, 0x29), 24: (4, 0x1C), 28: (4, 0x26)}:
        raise ValueError(f"geometry 0x{G:x}: streams {st} (expected positions, normals, colour, UV0)")
    g["nv"] = nv = b.u32(decl + 0x138) >> 10
    offs = [st[s][0] for s in (0, 4, 24, 28)]
    if offs != [0x80, 0x80 + 8 * nv, 0x80 + 12 * nv, 0x80 + 16 * nv] or g["vbytes"] != 0x80 + 20 * nv:
        raise ValueError(f"geometry 0x{G:x}: stream offsets {offs} / {g['vbytes']} bytes for {nv} vertices")
    for k in range(23):  # vertex-data header descriptors must name the same offsets
        w = b.u32(vd + 4 * k)
        if w and (w >> 8) * 2 not in offs:
            raise ValueError(f"geometry 0x{G:x}: header descriptor {k} = 0x{w:x} names no stream")
    if b.u32(vd + 0x6C) != 1:
        raise ValueError(f"geometry 0x{G:x}: axis order {b.u32(vd + 0x6C)} (only 1 handled)")
    g["off"] = [b.f32(vd + 0x60 + 4 * k) for k in range(3)]
    g["scl"] = [b.f32(vd + 0x70 + 4 * k) for k in range(3)]
    g["pos"], g["nword"], g["col"], g["uv"] = [], [], [], []
    for i in range(nv):
        q = b.u64(vd + 0x80 + 8 * i)
        f = (q >> 8) & 0xFFFFFF, ((q >> 32) & 0xFFFF) << 8 | (q & 0xFF), q >> 48
        a, bb, c = (f[k] * g["scl"][k] + g["off"][k] for k in range(3))
        g["pos"].append((bb, c, a))
        g["nword"].append(b.u32(vd + offs[1] + 4 * i))
        g["col"].append(b.u32(vd + offs[2] + 4 * i))
        u, v = struct.unpack_from("<hh", b.d, vd + offs[3] + 4 * i)
        g["uv"].append((u / 8192, v / 8192))
    # meshlets
    g["mo"] = mo = b.v(G + 0x40)
    g["mb"] = mb = b.v(mo)
    g["md"] = md = b.p(mb + 0x18)
    g["mbytes"] = b.u32(mb + 8) * b.u16(mb + 0xC)
    w0 = b.u32(md)
    g["mcount"], g["ntri"], g["nref"] = w0 & 0xFFFF, b.u32(md + 4), b.u32(md + 8)
    rsz = 2 if w0 & 0x80000000 else 4
    if (b.u16(mo + 8), b.u16(mo + 0xA) | (b.u32(mo + 0xC) & 0x7F) << 16, b.u32(mo + 0xC) >> 8) != \
            (g["mcount"], g["ntri"], g["nref"]):
        raise ValueError(f"geometry 0x{G:x}: meshlet descriptor counts disagree with the buffer header")
    tri_at = md + 12 + 16 * g["mcount"]
    ref_at = tri_at + 4 * g["ntri"]
    if ref_at + rsz * g["nref"] > md + g["mbytes"] or md + g["mbytes"] > len(b.d):
        raise ValueError(f"geometry 0x{G:x}: meshlet data past its buffer")
    ms = []
    for k in range(g["mcount"]):
        o = md + 12 + 16 * k
        a = b.u16(o)
        ms.append({"desc": o, "a": a, "b": b.u16(o + 2), "w": b.u64(o + 8),
                   "fr": b.u16(o + 4) | ((a >> 14) & 1) << 16, "ft": b.u16(o + 6) | ((a >> 15) & 1) << 16})
    g["tris"] = []
    for k, m in enumerate(ms):
        fr2 = ms[k + 1]["fr"] if k + 1 < len(ms) else g["nref"]
        ft2 = ms[k + 1]["ft"] if k + 1 < len(ms) else g["ntri"]
        if not (0 < fr2 - m["fr"] <= 128 and 0 < ft2 - m["ft"] <= 128):
            raise ValueError(f"geometry 0x{G:x} meshlet {k}: ranges {m['fr']}..{fr2}, {m['ft']}..{ft2}")
        if m["a"] & 0x3FFF != (fr2 - m["fr"] - 1) | (ft2 - m["ft"] - 1) << 7:
            raise ValueError(f"geometry 0x{G:x} meshlet {k}: count word 0x{m['a']:04x} disagrees")
        fmt = "<H" if rsz == 2 else "<I"
        m["refs"] = [struct.unpack_from(fmt, b.d, ref_at + rsz * r)[0] for r in range(m["fr"], fr2)]
        if any(r >= nv for r in m["refs"]):
            raise ValueError(f"geometry 0x{G:x} meshlet {k}: vertex reference past {nv}")
        m["tris"] = []
        for t in range(m["ft"], ft2):
            w = b.u32(tri_at + 4 * t)
            loc = (w & 127, (w >> 7) & 127, (w >> 14) & 127)
            if (w >> 21) != k or max(loc) >= len(m["refs"]):
                raise ValueError(f"geometry 0x{G:x} meshlet {k}: bad triangle word 0x{w:08x}")
            m["tris"].append(loc)
            g["tris"].append(tuple(m["refs"][x] for x in loc))
    if ms and ms[0]["fr"] | ms[0]["ft"]:
        raise ValueError(f"geometry 0x{G:x}: first meshlet does not start at 0")
    g["meshlets"] = ms
    return g


def parse(b):
    """All geometries of all LODs, in the drawable's flat order (LOD, model, geometry)."""
    out = []
    for lod in range(4):
        if b.u64(0x50 + 8 * lod) == 0:
            continue
        L = b.v(0x50 + 8 * lod)
        for mi in range(b.u16(L + 8)):
            m = b.v(b.v(L) + 8 * mi)
            ga, sa, gn = b.v(m + 8), b.v(m + 0x20), b.u16(m + 0x10)
            for gi in range(gn):
                g = read_geometry(b, b.v(ga + 8 * gi))
                g.update(lod=lod, model=m, index=gi, shader=b.u16(sa + 2 * gi), flat=len(out))
                out.append(g)
    return out


def load_donor(path):
    d = open(path, "rb").read()
    if d[:4] == b"RSC8":
        vf, pf = struct.unpack_from("<II", d, 8)
        V, P = vf & 0x7FFFFFF0, pf & 0xFFFFFFF0
        if len(d) != 16 + V + P:
            raise ValueError(f"{path}: {len(d)} bytes, the RSC8 header says {16 + V + P}")
        return d[16:], V, vf & 0xF, pf & 0xF
    if len(d) == DONOR_BODY_LEN:
        # shortcut: a headerless body does not say where its virtual block ends; only this donor's split is known
        return d, DONOR_VIRT, 0xB, 0x1
    raise ValueError(f"{path}: not an RSC8 file and not the {DONOR_BODY_LEN}-byte mint_skateboards_dsp_01a body")


# ----------------------------------------------------------------------------------------------------------
# writing
# ----------------------------------------------------------------------------------------------------------

def quantise(pos):
    """Per-lane offset/scale and the u64 words; returns words, decoded positions, offsets, scales."""
    off, scl = [], []
    for ax, nb in zip(AXES, BITS):
        lo, hi = min(p[ax] for p in pos), max(p[ax] for p in pos)
        off.append(f32(lo))
        scl.append(f32((hi - lo) / ((1 << nb) - 1) * (1 + 1e-6)) or f32(1e-9))
    words, dec = [], []
    for p in pos:
        f = [max(0, min((1 << nb) - 1, int(round((p[ax] - off[k]) / scl[k]))))
             for k, (ax, nb) in enumerate(zip(AXES, BITS))]
        A, B, C = f
        words.append((A << 8) | ((B >> 8) << 32) | (B & 0xFF) | (C << 48))
        a, bb, c = (f[k] * scl[k] + off[k] for k in range(3))
        dec.append((bb, c, a))
    return words, dec, off, scl


def split_meshlets(tris):
    """Greedy split in triangle order: at most 128 distinct vertices and 128 triangles per meshlet."""
    out, refs, local, cur = [], [], {}, []
    for t in tris:
        new = len({v for v in t if v not in local})
        if cur and (len(refs) + new > 128 or len(cur) == 128):
            out.append((refs, cur))
            refs, local, cur = [], {}, []
        for v in t:
            if v not in local:
                local[v] = len(refs)
                refs.append(v)
        cur.append(tuple(local[v] for v in t))
    if cur:
        out.append((refs, cur))
    return out


def cull_words(pts):
    """Meshlet sphere: centre cell (1/16 m grid) of the vertex box centre, fp16 radius rounded up."""
    lo = [min(p[k] for p in pts) for k in range(3)]
    hi = [max(p[k] for p in pts) for k in range(3)]
    cell = [math.floor((lo[k] + hi[k]) / 2 * 16) for k in range(3)]
    if any(not -2048 <= c < 2048 for c in cell):
        raise ValueError("meshlet centre more than 128 m from the model origin")
    ctr = [(c + 0.5) / 16 for c in cell]
    alt = [(c + 1) / 16 for c in cell]  # another reader takes the same field as (field - 2047) / 16
    rad = max(max(math.dist(p, ctr), math.dist(p, alt)) for p in pts)  # enclose under either reading
    w = (cell[0] + 0x800) | (cell[1] + 0x800) << 12 | (cell[2] + 0x800) << 32  # cone bits 44-63 = 0: no cone
    return fp16_up(rad * (1 + 1e-6) + 1e-7), w


def box_of(pts):
    return [min(p[k] for p in pts) for k in range(3)], [max(p[k] for p in pts) for k in range(3)]


def pad(n, a):
    return (n + a - 1) // a * a


def name_room(b):
    """Offset of the embedded "<stem>.#dr" string (drawable +0xA8) and the bytes up to the next pointed-to object."""
    at = b.v(0xA8)
    nxt = min(x - V0 for x in (b.u64(o) for o in range(0, b.virt, 8)) if V0 + at < x < V0 + b.virt)
    return at, nxt - at


def diffuse_key(b):
    """ttpf key of the diffusetex (0xC8E8C282) bound to shader KEEP_SHADER."""
    sg = b.v(0x10)
    if b.u16(sg + 0x18) <= KEEP_SHADER:
        return None
    s = b.v(b.v(sg + 0x10) + 8 * KEEP_SHADER)
    texs, params = b.v(s + 0x10), b.v(s + 0x20)
    for k in range(b.u8(params + 1)):
        if b.u32(params + 8 + 8 * k) == 0xC8E8C282:
            return b.u64(b.v(b.v(texs + 8 * (b.u32(params + 12 + 8 * k) >> 2)) + 0x30) + 8)
    return None


def build(donor, V, vlow, plow, pos, nrm, rgba, tris, log=print, name=None):
    """The new resource (RSC8 header + virtual + physical) for this mesh on the donor drawable.
    name: stem for the embedded "<stem>.#dr" string (None keeps the donor's)."""
    nv = len(pos)
    if not 3 <= nv < 1 << 22 or not tris:
        raise ValueError(f"{nv} vertices, {len(tris)} triangles: out of range")
    if any(not 0 <= v < nv for t in tris for v in t):
        raise ValueError("a triangle indexes past the vertex list")
    b = Buf(donor[:V], V)
    key = diffuse_key(b)
    if key != ATLAS_KEY:
        raise ValueError(f"donor shader {KEEP_SHADER} samples texture {key and hex(key)}, not the atlas the colour "
                         f"patches were measured on ({ATLAS_KEY:#x}); colours would be wrong")
    geoms = parse(Buf(donor, V))
    keep = next(g for g in geoms if g.get("lod") == 0 and g["shader"] == KEEP_SHADER)
    words, dec, off, scl = quantise(pos)

    # vertex data: donor header with new offsets, then the four streams
    s4, s24, s28 = 0x80 + 8 * nv, 0x80 + 12 * nv, 0x80 + 16 * nv
    old = {0x80: 0x80, 0x80 + 8 * keep["nv"]: s4, 0x80 + 12 * keep["nv"]: s24, 0x80 + 16 * keep["nv"]: s28}
    vd = bytearray(donor[keep["vd"]:keep["vd"] + 0x80]) + bytearray(20 * nv)
    for k in range(23):
        w = struct.unpack_from("<I", vd, 4 * k)[0]
        if w:
            struct.pack_into("<I", vd, 4 * k, (old[(w >> 8) * 2] // 2) << 8 | (w & 0xFF))
    struct.pack_into("<3f", vd, 0x60, *off)
    struct.pack_into("<3f", vd, 0x70, *scl)
    patch ={c: atlas_patch(c) for c in set(rgba)}
    used = {}
    for c, k in patch.items():
        used.setdefault(k, []).append(tuple(round(x, 3) for x in c))
    for i in range(nv):
        k = patch[rgba[i]]
        struct.pack_into("<Q", vd, 0x80 + 8 * i, words[i])
        struct.pack_into("<I", vd, s4 + 4 * i, octa_encode(nrm[i]))
        struct.pack_into("<4B", vd, s24 + 4 * i, *STOCK_COLOUR)
        struct.pack_into("<hh", vd, s28 + 4 * i, *(int(round(c * 8192)) for c in ATLAS[k][1]))

    # meshlets
    ms = split_meshlets(tris)
    nref, ntri = sum(len(r) for r, _ in ms), len(tris)
    if len(ms) > 2048:
        raise ValueError(f"{len(ms)} meshlets: the triangle word holds an 11-bit meshlet number (max 2048)")
    wide = nv > 0x10000
    md = bytearray(struct.pack("<III", len(ms) | (0 if wide else 0x80000000), ntri, nref))
    descs, trw, refw, fr, ft = bytearray(), bytearray(), bytearray(), 0, 0
    for k, (refs, ts) in enumerate(ms):
        if fr >= 1 << 17 or ft >= 1 << 17:
            raise ValueError("first ref/triangle past 2^17: the meshlet record cannot hold it")
        rad, cw = cull_words([dec[r] for r in refs])
        a = (len(refs) - 1) | (len(ts) - 1) << 7 | (fr >> 16) << 14 | (ft >> 16) << 15
        descs += struct.pack("<HHHHQ", a, rad, fr & 0xFFFF, ft & 0xFFFF, cw)
        trw += b"".join(struct.pack("<I", t[0] | t[1] << 7 | t[2] << 14 | k << 21) for t in ts)
        refw += struct.pack(("<%dI" if wide else "<%dH") % len(refs), *refs)
        fr, ft = fr + len(refs), ft + len(ts)
    md += descs + trw + refw
    md += bytes(pad(len(md), 16) - len(md))

    # physical block: vertex data, meshlet data; past 64 KiB, padded to a 64 KiB multiple (one map block)
    md_at = pad(len(vd), 16)
    phys = vd + bytes(md_at - len(vd)) + md
    P = pad(len(phys), 16)
    if P > 0x10000:
        P = pad(P, 0x10000)
    phys += bytes(P - len(phys))

    # virtual block edits
    vb, decl, mo, mb = keep["vb"], keep["decl"], keep["mo"], keep["mb"]
    b.w32(vb + 8, len(vd) // b.u16(vb + 0xC))
    b.w64(vb + 0x18, P0)
    for s, o in ((4, s4), (24, s24), (28, s28)):
        b.w32(decl + 4 * s, o)
    b.w32(decl + 0x138, nv << 10 | (b.u32(decl + 0x138) & 0x3FF))
    b.w32(mb + 8, len(md) // b.u16(mb + 0xC))
    b.w64(mb + 0x18, P0 + md_at)
    b.w16(mo + 8, len(ms))
    b.w16(mo + 0xA, ntri & 0xFFFF)
    b.w32(mo + 0xC, nref << 8 | (ntri >> 16) & 0x7F)
    # +0x30: 56-bit content hash, low byte 0; stock geometries with equal vertex and meshlet data share it, so a
    # donor copy would tell the game this mesh equals the donor's. shortcut: blake2b, not the game's (unknown) hash
    b.w64(keep["G"] + 0x30, int.from_bytes(hashlib.blake2b(bytes(vd) + bytes(md), digest_size=7).digest(), "little") << 8)
    if name is not None:
        s = name.lower().encode("ascii") + b".#dr"
        at, room = name_room(b)
        if len(s) >= room:
            raise ValueError(f"--name {name}: '{s.decode()}' needs {len(s) + 1} bytes, the donor's slot has {room}")
        b.d[at:at + room] = s + bytes(room - len(s))
    for g in geoms:  # the dropped geometries' buffers are gone: no pointer may point past the new block
        if g is not keep:
            b.w64(g["vb"] + 0x18, 0)
            b.w64(g["mb"] + 0x18, 0)

    lo, hi = box_of(dec)
    m = keep["model"]
    old_n = b.u16(m + 0x10)
    for o in (0x10, 0x12, 0x16, 0x36):
        b.w16(m + o, 1)
    b.w8(m + 0x35, 2)
    ga, sa, ba = b.v(m + 8), b.v(m + 0x20), b.v(m + 0x18)
    for i in range(old_n):
        b.w64(ga + 8 * i, V0 + keep["G"] if i == 0 else 0)
        b.w16(sa + 2 * i, KEEP_SHADER if i == 0 else 0)
    for i in range(old_n + (old_n > 1)):
        b.wf32(ba + 32 * i, *((lo + [lo[0]] + hi + [hi[0]]) if i == 0 else [0.0] * 8))
    L0 = b.v(0x50)
    if b.u16(L0 + 8) != 1 or b.v(b.v(L0)) != m:
        raise ValueError("donor LOD 0 must hold exactly the model of the kept geometry")
    for lod in (1, 2, 3):
        b.w64(0x50 + 8 * lod, 0)
    b.wf32(0x70, *[LOD_DIST_NONE] * 4)
    for lod in range(4):
        b.w32(0x80 + 4 * lod, BUCKET_MASK_LOD0 if lod == 0 else 0)
    centre = [(lo[k] + hi[k]) / 2 for k in range(3)]
    b.wf32(0x20, *centre, math.dist(lo, hi) / 2)
    b.wf32(0x30, *lo, 0.0)
    b.wf32(0x40, *hi, 0.0)
    # per-geometry lists at +0xB0
    rb = b.v(0xB0)
    lst = [b.v(rb + 16 * k) for k in range(5)]
    keep16 = bytes(b.d[lst[0] + 16 * keep["flat"]:lst[0] + 16 * keep["flat"] + 16])
    # shortcut: list 0's f32 is copied from the donor geometry (meaning unknown; looks size/texel related)
    b.d[lst[0]:lst[0] + 16] = keep16
    for k in (1, 2, 3):
        b.w32(lst[k], 0 | 1 << 16)  # (0, 1)
    b.wf32(lst[4], *lo, 0.0, *hi, 0.0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0)  # local box = model box, no rotation
    for k, n in enumerate((4, 1, 1, 1, 1)):
        b.w16(rb + 16 * k + 8, n)
        b.w16(rb + 16 * k + 10, n)
    # page map counts follow the map the loader builds from the block sizes
    pm = b.v(8)
    want = ((V & 0x7FFF0000 != 0) + (V & 0xFFF0 != 0), (P >= 0x10000) + (P & 0xFFF0 != 0))
    if sum(want) > b.u8(pm + 8) + b.u8(pm + 9):
        raise ValueError(f"page map has {b.u8(pm + 8)}+{b.u8(pm + 9)} slots, the blocks need {want}")
    b.w8(pm + 8, want[0])
    b.w8(pm + 9, want[1])

    vflags, pflags = V | vlow, P | plow
    head = struct.pack("<4sIII", b"RSC8", 0x1F00 | vlow << 4 | plow, vflags, pflags)
    log(f"mesh: {nv} vertices, {ntri} triangles, {len(ms)} meshlets, {nref} vertex refs; "
        f"box {[round(x, 4) for x in lo]}..{[round(x, 4) for x in hi]}")
    log(f"blocks: virtual {V} (kept), physical {P} (vertex data {len(vd)}, meshlet data {len(md)} at {md_at})")
    for k, cs in used.items():
        log(f"colour: {k} {ATLAS[k][0]} at uv {ATLAS[k][1]} <- linear {sorted(cs)}")
    return head + bytes(b.d) + bytes(phys)


# ----------------------------------------------------------------------------------------------------------
# checks
# ----------------------------------------------------------------------------------------------------------

def check(data, donor, donor_v, pos=None, tris=None, log=print, rgba=None):
    """Re-read a written file and check everything the writer promises. Raises AssertionError on failure."""
    assert data[:4] == b"RSC8", "magic"
    w4, vf, pf = struct.unpack_from("<III", data, 4)
    V, P = vf & 0x7FFFFFF0, pf & 0xFFFFFFF0
    ver = (vf & 0xF) << 4 | (pf & 0xF)
    assert ver == 0xB1 and w4 == 0x1F00 | ver and not vf >> 31, f"header words 0x{w4:x} 0x{vf:x} 0x{pf:x}"
    assert len(data) == 16 + V + P, f"file is {len(data)} bytes, header says {16 + V + P}"
    b = Buf(data[16:], V)
    assert V == donor_v, "virtual block size changed"
    nptr = 0
    for o in range(0, V, 8):
        # every slot that held a pointer in the donor, or that the writer changed to a pointer-like value,
        # must be 0 or inside its block (unchanged constants such as floats are not pointers)
        x, x0 = b.u64(o), struct.unpack_from("<Q", donor, o)[0]
        was = x0 >> 32 == 0 and (V0 <= x0 < V0 + V or P0 <= x0 < P0 + len(donor) - V)
        if (was or x != x0) and x >> 32 == 0 and x >> 28 in (5, 6):
            base, size = (V0, V) if x >> 28 == 5 else (P0, P)
            assert x < base + size, f"pointer 0x{x:x} at 0x{o:x} past its block"
            nptr += 1
    pm = b.v(8)
    assert (b.u8(pm + 8), b.u8(pm + 9)) == ((V & 0x7FFF0000 != 0) + (V & 0xFFF0 != 0),
                                            (P >= 0x10000) + (P & 0xFFF0 != 0)), "page map counts"
    geoms = parse(b)
    assert [b.u64(0x50 + 8 * k) == 0 for k in range(4)] == [False, True, True, True], "LOD pointers"
    assert len(geoms) == 1, f"{len(geoms)} geometries"
    g = geoms[0]
    m = g["model"]
    assert [b.u16(m + o) for o in (0x10, 0x12, 0x16, 0x36)] == [1] * 4 and b.u8(m + 0x35) == 2, "model counts"
    rb = b.v(0xB0)
    assert [(b.u16(rb + 16 * k + 8), b.u16(rb + 16 * k + 10)) for k in range(5)] == \
        [(4, 4)] + [(1, 1)] * 4, "per-geometry list counts"
    assert all(b.u32(b.v(rb + 16 * k)) == 1 << 16 for k in (1, 2, 3)), "per-LOD/geometry ranges"
    assert g["vd"] + g["vbytes"] <= g["md"] and g["md"] + g["mbytes"] <= len(b.d), "buffer overlap/range"
    assert g["mbytes"] == pad(12 + 16 * g["mcount"] + 4 * g["ntri"] + (2 if g["nv"] <= 0x10000 else 4) * g["nref"], 16)
    nv = g["nv"]
    assert sum(len(x["refs"]) for x in g["meshlets"]) == g["nref"] and len(g["tris"]) == g["ntri"]
    # culling spheres enclose their meshlets
    for k, x in enumerate(g["meshlets"]):
        w = x["w"]
        ctr = [((((w >> s) & 0xFFF) - 0x800) + 0.5) / 16 for s in (0, 12, 32)]
        far = max(max(math.dist(g["pos"][r], ctr), math.dist(g["pos"][r], [c + 1 / 32 for c in ctr])) for r in x["refs"])
        assert w >> 44 == 0 and far <= fp16(x["b"]), f"meshlet {k}: sphere r {fp16(x['b'])} < {far}"
    # bounds: model record, header box and sphere, list-4 box all equal the decoded vertex box
    lo, hi = box_of(g["pos"])
    want = [f32(c) for c in lo + [lo[0]] + hi + [hi[0]]]
    got = list(struct.unpack_from("<8f", b.d, b.v(m + 0x18)))
    assert got == want, f"model bounds {got} != {want}"
    assert list(struct.unpack_from("<3f", b.d, 0x30)) == want[:3] and \
        list(struct.unpack_from("<3f", b.d, 0x40)) == want[4:7], "drawable AABB"
    assert all(abs(b.f32(0x20 + 4 * k) - (lo[k] + hi[k]) / 2) < 1e-6 for k in range(3)) and \
        abs(b.f32(0x2C) - math.dist(lo, hi) / 2) < 1e-6, "drawable sphere"
    assert list(struct.unpack_from("<8f", b.d, b.v(rb + 64))) == want[:3] + [0.0] + want[4:7] + [0.0], "list-4 box"
    uvs = {k: tuple(round(c * 8192) / 8192 for c in p[1]) for k, p in ATLAS.items()}
    assert set(g["col"]) == {0xFFFFFFFF} and set(g["uv"]) <= set(uvs.values()), "colour stream / atlas UVs"
    if rgba is not None:
        assert all(uv == uvs[atlas_patch(c)] for uv, c in zip(g["uv"], rgba)), "UV is not the patch of its colour"
    nm = b.d[b.v(0xA8):b.v(0xA8) + 64].split(b"\0")[0]
    assert nm.endswith(b".#dr") and nm.isascii() and b.u64(g["G"] + 0x30) & 0xFF == 0, "name string / geometry id"
    res = {"name": b.d[b.v(0xA8):].split(b"\0")[0].decode(), "geometry_id": f"0x{b.u64(g['G'] + 0x30):016x}",
           "vertices": nv, "triangles": g["ntri"], "meshlets": g["mcount"], "refs": g["nref"], "pointers": nptr,
           "virtual": V, "physical": P}
    if pos is not None:
        assert nv == len(pos) and g["tris"] == [tuple(t) for t in tris], "vertices/triangles differ from the input"
        step = [g["scl"][AXES.index(a)] for a in range(3)]
        err = [max(abs(q[a] - p[a]) for p, q in zip(pos, g["pos"])) for a in range(3)]
        tol = [step[a] / 2 + 1e-7 * (1 + max(abs(p[a]) for p in pos)) for a in range(3)]
        assert all(e <= t for e, t in zip(err, tol)), f"position error {err} > half step {tol}"
        res["max_error_m"] = [float(f"{e:.3g}") for e in err]
        res["half_step_m"] = [float(f"{s / 2:.3g}") for s in step]
    log(f"check: OK {res}")
    return g


def identity_test(donor, V, vlow, plow, log=print):
    """Write the donor's own LOD0 (all geometries merged) through build() and decode it again."""
    src = [g for g in parse(Buf(donor, V)) if g["lod"] == 0]
    pos, nrm, col, tris = [], [], [], []
    for g in src:
        base = len(pos)
        pos += g["pos"]
        nrm += [octa_decode(w) for w in g["nword"]]
        col += [(1, 1, 1, 1)] * g["nv"]
        tris += [tuple(v + base for v in t) for t in g["tris"]]
    out = build(donor, V, vlow, plow, pos, nrm, col, tris, log=lambda s: None)
    g = check(out, donor, V, pos, tris, log=lambda s: None)
    assert g["tris"] == tris, "identity: triangles differ"
    err = max(math.dist(p, q) for p, q in zip(pos, g["pos"]))
    log(f"identity: donor LOD0 ({len(src)} geometries, {len(pos)} vertices, {len(tris)} triangles) written back "
        f"as {g['mcount']} meshlets decodes to the same triangles; position error {err:.3g} m")


# ----------------------------------------------------------------------------------------------------------

def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("glb")
    ap.add_argument("--donor", default=os.environ.get("ZDR_DONOR"), help="default: $ZDR_DONOR")
    ap.add_argument("--out", required=True)
    ap.add_argument("--scale", type=float, default=1.0)
    ap.add_argument("--rotate", default="0,0,0", help="degrees about game X,Y,Z")
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--name", help="stem written into the embedded model name (\"<stem>.#dr\"); default: the donor's")
    a = ap.parse_args()
    if not a.donor:
        sys.exit("no donor: pass --donor or set ZDR_DONOR (README.md, step 2)")
    donor, V, vlow, plow = load_donor(a.donor)
    if (vlow << 4 | plow) != 0xB1:
        sys.exit(f"{a.donor}: resource version 0x{vlow << 4 | plow:02x}, a .zdr drawable has 0xB1")
    pos, nrm, col, tris = read_glb(a.glb)
    pos, nrm = to_game(pos, nrm, a.scale, [float(x) for x in a.rotate.split(",")])
    out = build(donor, V, vlow, plow, pos, nrm, col, tris, name=a.name)
    if a.check:
        check(out, donor, V, pos, tris, rgba=col)
        identity_test(donor, V, vlow, plow)
    with open(a.out, "wb") as f:
        f.write(out)
    print(f"wrote {a.out} ({len(out)} bytes)")


if __name__ == "__main__":
    main()
