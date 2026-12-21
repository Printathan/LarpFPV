"""Write only original geometry and placement metadata for the drop-in loader."""
import argparse
import hashlib
import math
from pathlib import Path
from struct import pack
import sys

from whoops import MODELS, build

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'zdr'))
import glb2zdr as z


def encode(name, mesh, *, packed_uv=None, emission=None, visibility=()):
    nv, nt = len(mesh.positions), len(mesh.faces)
    if not (0 < nv < 65536 and 0 < nt < 65536):
        raise ValueError(f'{name} exceeds native geometry limits')
    packed, points, offset, scale = z.quantise([tuple(x*.001 for x in p) for p in mesh.positions])
    # Optional extra points in metres affect visibility tests only. Keep
    # vertex quantisation and the actual render geometry unchanged.
    low, high = z.box_of([*points, *visibility] if visibility else points)
    center = [(a+b)*.5 for a, b in zip(low, high)]
    header = pack('<I6f12f', nv, *offset, *scale, *center, math.dist(low, high)*.5,
                  *low, 0, *high, 0)
    guid = hashlib.blake2b(name.encode(), digest_size=8).digest()
    positions = pack(f'<{nv}Q', *packed)
    normals = pack(f'<{nv}I', *(z.octa_encode(n) for n in mesh.normals))
    uv_lookup = {tag: pack('<hh', *(round(v*8192) for v in uv)) for tag, (_, uv) in z.ATLAS.items()}
    # Model-specific finishes must not affect the global GLB colour matcher.
    if packed_uv:
        uv_lookup.update({tag: pack('<hh', *uv) for tag, uv in packed_uv.items()})
    if emission:
        if visibility:
            raise ValueError("Separate light and body bounds do not support extra visibility points")
        indices = split_lights(name, points, mesh.faces, mesh.colors, emission)
    else:
        indices = meshlet_data(name, points, mesh.faces, visibility)
    vertices = positions + normals + b'\xff'*4*nv + b''.join(uv_lookup[tag] for tag in mesh.colors)
    return header + guid + vertices + indices


def split_lights(name, points, faces, tags, emission):
    """Keep the complete vertex order and bounds for the type and probe checks.
    Index the body and light separately so each triangle is drawn exactly once.
    """
    lit = [i for i, tag in enumerate(tags) if tag in emission]
    if not lit or len(lit) == len(points) or lit[-1] - lit[0] + 1 != len(lit):
        raise ValueError('The light vertices must form one contiguous range')
    start, end = lit[0], lit[-1]+1
    body, strip = [], []
    for face in faces:
        which = [start <= i < end for i in face]
        if all(which):
            strip.append(tuple(i-start for i in face))
        elif any(which):
            raise ValueError('A triangle crosses the emissive material boundary')
        else:
            body.append(tuple(i if i < start else i-len(lit) for i in face))
    base, leds = points[:start]+points[end:], points[start:end]
    main, light = meshlet_data(name, base, body), meshlet_data(name, leds, strip)
    def bounds(group):
        lo, hi = z.box_of(group)
        return pack('<8f', *lo, 0, *hi, 0)
    return (pack('<4sIII', b'LIT1', start, len(lit), len(main))
            + bounds(base) + bounds(leds) + main + light)


def meshlet_data(name, points, faces, visibility=()):
    nt = len(faces)
    meshlets = z.split_meshlets(faces)
    refs = bytearray()
    triangles = bytearray()
    descriptors = bytearray()
    for i, (indices, tris) in enumerate(meshlets):
        r, t = len(refs)//2, len(triangles)//4
        if i >= 2048 or max(r, t) >= (1 << 17):
            raise ValueError(f'{name} exceeds native meshlet limits')
        flags = len(indices)-1 | (len(tris)-1) << 7 | (r >> 16) << 14 | (t >> 16) << 15
        group = [points[q] for q in indices]
        group.extend(visibility)
        radius, sphere = z.cull_words(group)
        descriptors.extend(pack('<HHHHQ', flags, radius, r & 65535, t & 65535, sphere))
        triangles.extend(pack(f'<{len(tris)}I', *(a | b << 7 | c << 14 | i << 21
                                                for a, b, c in tris)))
        refs.extend(pack(f'<{len(indices)}H', *indices))
    data = pack('<III', len(meshlets) | 0x80000000, nt, len(refs)//2) + descriptors + triangles + refs
    return data + bytes(-len(data) % 16)


def generate(out):
    out.mkdir(parents=True, exist_ok=True)
    for key in MODELS:
        for kind, part in zip(('frame', 'rotor_a', 'rotor_b', 'static'), build(key)):
            name = 'lfpv' + key + '_' + kind
            data = encode(name, part)
            (out / (name + '.mesh')).write_bytes(data)
            print(name, len(part.positions), 'vertices', len(part.faces), 'triangles',
                  hashlib.sha256(data).hexdigest())


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True)
    generate(parser.parse_args().out)
