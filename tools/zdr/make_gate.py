#!/usr/bin/env python3
"""make_gate.py -- write an FPV whoop-race gate as a GLB (stdlib only).

Usage: python3 -I make_gate.py out.glb [square|arch|cube]      (default square)

glTF axes (Y up), metres, origin on the ground at the centre; gates are flown through along Z.
  square  1.0 x 1.0 m opening framed by a 5 cm square tube, standing on two 40 cm feet; orange.
  arch    0.8 m wide opening, open to the ground: two 0.4 m posts on feet and a half-ring of inner radius 0.4 m
          (0.85 m clear height); yellow.
  cube    a 1.0 m cube frame (4 cm tube, blue) with a ring gate of 0.7 m inner diameter (orange) held by four
          struts in each of its four side faces, so it is flown through along Z or along X.
Every part is a box (rings are 24 straight segments), every face has its own vertices (flat normals).
COLOR_0 is an exact colour of glb2zdr's ATLAS; the material is plain white so the vertex colour is the colour.
"""
import json
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from glb2zdr import ATLAS, atlas_patch  # noqa: E402


def colour(name):
    lin = lambda s: (s / 255 / 12.92) if s <= 10 else ((s / 255 + 0.055) / 1.055) ** 2.4  # as glb2zdr.atlas_patch
    return tuple(lin(s) for s in ATLAS[name][0]) + (1.0,)


def box(lo, hi, col):
    """Axis-aligned box as (centre, three half-extent vectors, colour)."""
    c = [(a + b) / 2 for a, b in zip(lo, hi)]
    h = [(b - a) / 2 for a, b in zip(lo, hi)]
    return c, [(h[0], 0, 0), (0, h[1], 0), (0, 0, h[2])], col


def ring(centre, u, v, r, t, n, col, start=0.0, sweep=2 * math.pi):
    """n straight segments of a t x t tube whose inner faces are tangent to the circle of radius r in the u, v plane
    (polygon apothem = r: the opening stays clear). The segments reach the outer joints, so outer corners overlap."""
    w = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]  # plane normal
    half = sweep / n / 2
    out = []
    for k in range(n):
        a = start + (2 * k + 1) * half
        rad = [math.cos(a) * u[i] + math.sin(a) * v[i] for i in range(3)]
        tan = [-math.sin(a) * u[i] + math.cos(a) * v[i] for i in range(3)]
        c = [centre[i] + (r + t / 2) * rad[i] for i in range(3)]
        L = (r + t) * math.tan(half)
        out.append((c, [[t / 2 * x for x in rad], [L * x for x in tan], [t / 2 * x for x in w]], col))
    return out


def square():
    INNER, T, FOOT = 1.0, 0.05, 0.40
    o, h = colour("orange"), INNER / 2
    return [
        box((-h - T, T, -T / 2), (-h, T + INNER + 2 * T, T / 2), o),          # left post
        box((h, T, -T / 2), (h + T, T + INNER + 2 * T, T / 2), o),            # right post
        box((-h, T, -T / 2), (h, 2 * T, T / 2), o),                           # bottom bar
        box((-h, 2 * T + INNER, -T / 2), (h, INNER + 3 * T, T / 2), o),       # top bar
        box((-h - T, 0, -FOOT / 2), (-h, T, FOOT / 2), o),                    # left foot
        box((h, 0, -FOOT / 2), (h + T, T, FOOT / 2), o),                      # right foot
    ], [(2, lambda a, y, s: abs(a) < s * h and abs(y - (2 * T + h)) < s * h)]


def arch():
    R, T, POST, FOOT = 0.4, 0.05, 0.4, 0.40
    y = colour("yellow")
    top = T + POST  # centre of the half-ring
    parts = [box((-R - T, T, -T / 2), (-R, top, T / 2), y), box((R, T, -T / 2), (R + T, top, T / 2), y),
             box((-R - T, 0, -FOOT / 2), (-R, T, FOOT / 2), y), box((R, 0, -FOOT / 2), (R + T, T, FOOT / 2), y)]
    parts += ring((0, top, 0), (1, 0, 0), (0, 1, 0), R, T, 12, y, 0.0, math.pi)
    return parts, [(2, lambda a, yy, s: (abs(a) < s * R and yy < top) or math.hypot(a, yy - top) < s * R)]


def cube():
    E, T, R, RT = 1.0, 0.04, 0.35, 0.04
    b, o, h = colour("blue"), colour("orange"), E / 2
    parts = []
    for sx in (-1, 1):
        for sz in (-1, 1):  # vertical edges
            parts.append(box((min(sx * h, sx * (h - T)), 0, min(sz * h, sz * (h - T))),
                             (max(sx * h, sx * (h - T)), E, max(sz * h, sz * (h - T))), b))
    for y0 in (0, E - T):
        for s in (-1, 1):  # bars along X at z = +-, bars along Z at x = +-
            parts.append(box((-h + T, y0, min(s * h, s * (h - T))), (h - T, y0 + T, max(s * h, s * (h - T))), b))
            parts.append(box((min(s * h, s * (h - T)), y0, -h + T), (max(s * h, s * (h - T)), y0 + T, h - T), b))
    reach = (h - T) - (R + RT)  # gap from ring outside to frame inside
    for ax in (0, 2):
        for s in (-1, 1):
            c = [0.0, h, 0.0]
            c[ax] = s * (h - T / 2)  # ring in the face's tube mid-plane
            u = (0, 0, 1) if ax == 0 else (1, 0, 0)
            parts += ring(c, u, (0, 1, 0), R, RT, 24, o)
            for dirn in (u, (0, 1, 0), [-x for x in u], (0, -1, 0)):  # struts at the segment middles 0/90/180/270 deg
                sc = [c[i] + (R + RT + reach / 2) * dirn[i] for i in range(3)]
                lat = [abs(x) for x in dirn]
                n = [0, 0, 0]
                n[ax] = 1
                other = [lat[1] * n[2] - lat[2] * n[1], lat[2] * n[0] - lat[0] * n[2], lat[0] * n[1] - lat[1] * n[0]]
                parts.append((sc, [[(reach / 2 + 0.005) * x for x in lat], [RT / 2 * x for x in other],
                                   [RT / 2 * x for x in n]], o))
    inside = lambda a, y, s: math.hypot(a, y - h) < s * R
    return parts, [(2, inside), (0, inside)]  # the whole tunnel through the cube is clear both ways


SHAPES = {"square": square, "arch": arch, "cube": cube}


def mesh(parts):
    pos, nrm, col, idx = [], [], [], []
    for c, axes, rgba in parts:
        A = [list(a) for a in axes]
        if sum(A[0][i] * (A[1][(i + 1) % 3] * A[2][(i + 2) % 3] - A[1][(i + 2) % 3] * A[2][(i + 1) % 3])
               for i in range(3)) < 0:
            A[2] = [-x for x in A[2]]  # right-handed, so the corner order below is counter-clockwise outside
        for ax in range(3):
            U, V = A[(ax + 1) % 3], A[(ax + 2) % 3]
            ln = math.sqrt(sum(x * x for x in A[ax]))
            for s in (-1, 1):
                quad = [[c[i] + s * A[ax][i] + a * U[i] + b * V[i] for i in range(3)]
                        for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
                if s < 0:
                    quad.reverse()
                base = len(pos)
                pos += quad
                nrm += [[s * x / ln for x in A[ax]]] * 4
                col += [rgba] * 4
                idx += [base, base + 1, base + 2, base, base + 2, base + 3]
    return pos, nrm, col, idx


def glb(name, pos, nrm, col, idx):
    nv = len(pos)
    assert nv < 65536
    blobs = [b"".join(struct.pack("<3f", *p) for p in pos),
             b"".join(struct.pack("<3f", *n) for n in nrm),
             b"".join(struct.pack("<4f", *c) for c in col),
             struct.pack("<%dH" % len(idx), *idx)]
    views, binc = [], b""
    for i, blob in enumerate(blobs):
        views.append({"buffer": 0, "byteOffset": len(binc), "byteLength": len(blob),
                      "target": 34963 if i == 3 else 34962})
        binc += blob + bytes(-len(blob) % 4)
    js = {
        "asset": {"version": "2.0", "generator": "make_gate.py"},
        "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"name": name, "mesh": 0}],
        "materials": [{"name": "gate", "pbrMetallicRoughness": {"baseColorFactor": [1, 1, 1, 1]}}],
        "meshes": [{"name": name, "primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "COLOR_0": 2},
                                                  "indices": 3, "material": 0}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": nv, "type": "VEC3",
             "min": [min(p[k] for p in pos) for k in range(3)], "max": [max(p[k] for p in pos) for k in range(3)]},
            {"bufferView": 1, "componentType": 5126, "count": nv, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5126, "count": nv, "type": "VEC4"},
            {"bufferView": 3, "componentType": 5123, "count": len(idx), "type": "SCALAR"}],
        "bufferViews": views, "buffers": [{"byteLength": len(binc)}],
    }
    j = json.dumps(js, separators=(",", ":")).encode()
    j += b" " * (-len(j) % 4)
    body = struct.pack("<II", len(j), 0x4E4F534A) + j + struct.pack("<II", len(binc), 0x004E4942) + binc
    return struct.pack("<4sII", b"glTF", 2, 12 + len(body)) + body


def self_check(path, parts, tunnels):
    """Read the file back with glb2zdr's own reader: counts, ground, centring, opening clear and tight, colours,
    outward winding."""
    from glb2zdr import read_glb
    pos, nrm, col, tris = read_glb(path)
    assert len(pos) == 24 * len(parts) and len(tris) == 12 * len(parts), (len(pos), len(tris))
    assert abs(min(p[1] for p in pos)) < 1e-6, "origin on the ground"
    for k in (0, 2):
        assert abs(min(p[k] for p in pos) + max(p[k] for p in pos)) < 1e-6, "centred"
    for along, inside in tunnels:  # nothing in the opening along the whole flight line; opening within 5 % of size
        lat = 2 - along
        assert not any(inside(p[lat], p[1], 1 - 1e-6) for p in pos), "opening blocked"
        assert any(inside(p[lat], p[1], 1.05) for p in pos), "opening larger than meant"
    want = {atlas_patch(c) for _, _, c in parts}
    assert {atlas_patch(c) for c in col} == want, "colour"
    for a, b, c in tris:  # face normal (right-handed, CCW) agrees with the stored normal
        e1 = [pos[b][k] - pos[a][k] for k in range(3)]
        e2 = [pos[c][k] - pos[a][k] for k in range(3)]
        fn = (e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0])
        assert sum(fn[k] * nrm[a][k] for k in range(3)) > 0, "winding"
    return len(pos), len(tris), sorted(want)


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3) or (len(sys.argv) == 3 and sys.argv[2] not in SHAPES):
        sys.exit(__doc__.split("\n\n")[1])
    shape = sys.argv[2] if len(sys.argv) == 3 else "square"
    parts, tunnels = SHAPES[shape]()
    with open(sys.argv[1], "wb") as f:
        f.write(glb("fpv_gate_" + shape, *mesh(parts)))
    nv, nt, cols = self_check(sys.argv[1], parts, tunnels)
    print(f"wrote {sys.argv[1]}: {shape}, {nv} vertices, {nt} triangles, colours {cols}; self-check OK")
