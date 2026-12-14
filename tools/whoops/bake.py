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


def encode(name, mesh):
    nv, nt = len(mesh.positions), len(mesh.faces)
    if not (0 < nv < 65536 and 0 < nt < 65536):
        raise ValueError(f'{name} exceeds native geometry limits')
    packed, points, offset, scale = z.quantise([tuple(x*.001 for x in p) for p in mesh.positions])
    low, high = z.box_of(points)
    center = [(a+b)*.5 for a, b in zip(low, high)]
    header = pack('<I6f12f', nv, *offset, *scale, *center, math.dist(low, high)*.5,
                  *low, 0, *high, 0)
    guid = hashlib.blake2b(name.encode(), digest_size=8).digest()
    positions = pack(f'<{nv}Q', *packed)
    normals = pack(f'<{nv}I', *(z.octa_encode(n) for n in mesh.normals))
    uv_lookup = {tag: pack('<hh', *(round(v*8192) for v in uv)) for tag, (_, uv) in z.ATLAS.items()}
    vertices = positions + normals + b'\xff'*4*nv + b''.join(uv_lookup[tag] for tag in mesh.colors)

    meshlets = z.split_meshlets(mesh.faces)
    refs = bytearray()
    triangles = bytearray()
    descriptors = bytearray()
    for i, (indices, faces) in enumerate(meshlets):
        r, t = len(refs)//2, len(triangles)//4
        if i >= 2048 or max(r, t) >= (1 << 17):
            raise ValueError(f'{name} exceeds native meshlet limits')
        flags = len(indices)-1 | (len(faces)-1) << 7 | (r >> 16) << 14 | (t >> 16) << 15
        radius, sphere = z.cull_words([points[q] for q in indices])
        descriptors.extend(pack('<HHHHQ', flags, radius, r & 65535, t & 65535, sphere))
        triangles.extend(pack(f'<{len(faces)}I', *(a | b << 7 | c << 14 | i << 21
                                                 for a, b, c in faces)))
        refs.extend(pack(f'<{len(indices)}H', *indices))
    data = pack('<III', len(meshlets) | 0x80000000, nt, len(refs)//2) + descriptors + triangles + refs
    return header + guid + vertices + data + bytes(-len(data) % 16)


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
