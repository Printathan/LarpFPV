"""Geometry checks only. No installed game, private cache or physics runtime."""
import collections
import hashlib
import math
from struct import unpack_from
import unittest

from bake import encode, z
from geometry import cross, sub, unit
from whoops import MODELS, build


def decode_vertices(data):
    """Mirror the quantized stream layout to check the normals *after* baking."""
    nv, oz, ox, oy, sz, sx, sy = unpack_from('<I6f', data)
    points = []
    for word in unpack_from(f'<{nv}Q', data, 84):
        x = ox + sx * (((word >> 32) & 0xffff) << 8 | (word & 255))
        y = oy + sy * (word >> 48)
        h = oz + sz * ((word >> 8) & 0xffffff)
        points.append((x, y, h))
    normals = [z.octa_decode(q) for q in unpack_from(f'<{nv}I', data, 84 + nv*8)]
    return points, normals


class Whoops(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.parts = {key: build(key) for key in MODELS}

    def test_preset_dimensions_and_clearance(self):
        for key, arm, hub_z, radius, span in [('65', 23, 26, 15.5, 80),
                                             ('75', 28.6, 32, 22.5, 106.2)]:
            model = MODELS[key]
            body, a, b, complete = self.parts[key]
            self.assertEqual(model.hubs, [(-arm, arm, hub_z), (arm, arm, hub_z),
                                          (-arm, -arm, hub_z), (arm, -arm, hub_z)])
            self.assertEqual(min(p[2] for p in complete.positions), 0)
            self.assertAlmostEqual(max(p[0] for p in complete.positions), span/2)
            self.assertAlmostEqual(min(p[0] for p in complete.positions), -span/2)
            for rotor in a, b:
                r = max(math.hypot(x, y) for x, y, _ in rotor.positions)
                self.assertLess(r, radius)
                self.assertGreater(r, radius-.05)
            # There is a spindle through the hub. No part of the rim or
            # motor should intrude into a spinning blade's envelope.
            for center in model.hubs:
                free = [math.hypot(x, y) for x, y, h in
                        (sub(p, center) for p in body.positions)
                        if abs(h) < 1.75 and math.hypot(x, y) > .75]
                self.assertGreater(min(free), radius+.50)

    def test_static_matches_rest_pose(self):
        for key, (body, a, b, whole) in self.parts.items():
            n = len(body.positions)
            self.assertEqual(whole.positions[:n], body.positions)
            for k, part in enumerate((a, b, b, a)):
                x, y, h = MODELS[key].hubs[k]
                s = 1 if k < 2 else -1
                for i, (u, v, w) in enumerate(part.positions):
                    self.assertLess(math.dist((x+s*u, y+s*v, h+w), whole.positions[n+i]), 1e-8)
                n += len(part.positions)
            self.assertEqual(n, len(whole.positions))

    def test_closed_surfaces(self):
        for parts in self.parts.values():
            for mesh in parts[:3]:
                edges, seen = collections.Counter(), set()
                for tri in mesh.faces:
                    face = tuple(sorted(mesh.positions[i] for i in tri))
                    self.assertNotIn(face, seen)
                    seen.add(face)
                    for i, j in zip(tri, tri[1:]+tri[:1]):
                        edges[mesh.positions[i], mesh.positions[j]] += 1
                self.assertTrue(all(v == 1 and edges[j, i] == 1 for (i, j), v in edges.items()))

    def test_encoded_meshes(self):
        for key, parts in self.parts.items():
            for suffix, part in zip(('frame', 'rotor_a', 'rotor_b', 'static'), parts):
                name = f'lfpv{key}_{suffix}'
                with self.subTest(name=name):
                    self.check_encoding(name, part)

    def check_encoding(self, name, part):
        data = encode(name, part)
        points, normals = decode_vertices(data)
        nv = len(part.positions)
        self.assertEqual(len(points), nv)
        self.assertEqual(data[76:84], hashlib.blake2b(name.encode(), digest_size=8).digest())
        self.assertEqual(data[84+nv*12:84+nv*16], b'\xff'*nv*4)
        palette = {k: tuple(round(q*8192) for q in uv) for k, (_, uv) in z.ATLAS.items()}
        for i, xyz in enumerate(points):
            self.assertLess(math.dist(tuple(1000*v for v in xyz), part.positions[i]), .001)
            self.assertLess(math.dist(normals[i], part.normals[i]), .005)
            self.assertEqual(unpack_from('<hh', data, 84+nv*16+i*4), palette[part.colors[i]])
        md = 84+nv*20
        raw, nt, nr = unpack_from('<III', data, md)
        self.assertTrue(raw & 0x80000000)
        count = raw & 0x7fffffff
        self.assertLessEqual(count, 2048)
        self.assertEqual(len(part.faces), nt)
        cursor = md+12+16*count
        indices = unpack_from(f'<{nt}I', data, cursor)
        refs = unpack_from(f'<{nr}H', data, cursor+nt*4)
        self.assertEqual((len(data)-md) % 16, 0)
        first_ref = first_tri = 0
        for number in range(count):
            flags, radius, r, t, center = unpack_from('<HeHHQ', data, md+12+number*16)
            self.assertEqual(first_ref, r | ((flags >> 14) & 1) << 16)
            self.assertEqual(first_tri, t | (flags >> 15) << 16)
            size = (flags & 127)+1
            triangles = ((flags >> 7) & 127)+1
            origin = [(((center >> n) & 4095)-2048+.5)/16 for n in (0, 12, 32)]
            for index in refs[first_ref:first_ref+size]:
                self.assertLessEqual(math.dist(points[index], origin), radius)
            for j in range(first_tri, first_tri+triangles):
                word = indices[j]
                self.assertEqual(word >> 21, number)
                local = tuple((word >> shift) & 127 for shift in (0, 7, 14))
                self.assertLess(max(local), size)
                tri = tuple(refs[first_ref+k] for k in local)
                self.assertEqual(tri, part.faces[j])
                self.assertEqual(len({part.colors[i] for i in tri}), 1)
                x, y, h = (points[i] for i in tri)
                normal = unit(cross(sub(y, x), sub(h, x)))
                for i in tri:
                    self.assertGreater(sum(a*b for a, b in zip(normals[i], normal)), .05)
            first_ref += size
            first_tri += triangles
        self.assertEqual((first_ref, first_tri), (nr, nt))


if __name__ == '__main__':
    unittest.main()
