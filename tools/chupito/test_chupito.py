"""Verify the wing in isolation. No cache, game or simulator needed."""
from collections import Counter
import math
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from chupito import HUB, NAMES, build, encode
from geometry import cross, sub, unit
from test_whoops import decode_vertices


class Chupito(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.parts = build()

    def test_rest_and_sweep(self):
        frame, prop, whole = self.parts
        x, y, z = zip(*whole.positions)
        self.assertEqual((min(x), max(x), min(z), max(z)), (-400, 400, -50, 137))
        self.assertAlmostEqual(max(y), 190, delta=.1)
        for sign in (-1, 1):
            leading = lambda span: max(y for x, y, z in frame.positions if x == sign*span)
            self.assertGreater(leading(400) - leading(47), 75)
        self.assertEqual(whole.positions[:len(frame.positions)], frame.positions)
        for i, (x, y, z) in enumerate(prop.positions, len(frame.positions)):
            self.assertLess(math.dist(whole.positions[i], (x, HUB[1]-z, HUB[2]+y)), 1e-9)
        self.assertEqual(len(whole.positions), len(frame.positions) + len(prop.positions))
        self.assertAlmostEqual(max(math.hypot(x, y) for x, y, z in prop.positions), 63.5,
                               delta=.1)
        # Leave only the spindle within the swept blade volume.
        for p in frame.positions:
            x, y, z = sub(p, HUB)
            if abs(y) < 6:
                r = math.hypot(x, z)
                self.assertTrue(r < 3 or r > 65)

    def test_native_meshes(self):
        for name, mesh in zip(NAMES, self.parts):
            with self.subTest(name=name):
                data = encode(name, mesh)
                self.assertEqual(data, (Path(__file__).resolve().parents[2] / 'loader' / 'quad'
                                        / (name + '.mesh')).read_bytes())
                points, normals = decode_vertices(data)
                for i, p in enumerate(points):
                    self.assertLess(math.dist(tuple(x*1000 for x in p), mesh.positions[i]), .005)
                    self.assertLess(math.dist(normals[i], mesh.normals[i]), .005)
                edges = Counter()
                for tri in mesh.faces:
                    a, b, c = (points[i] for i in tri)
                    normal = unit(cross(sub(b, a), sub(c, a)))
                    self.assertEqual(len({mesh.colors[i] for i in tri}), 1)
                    for i, j in zip(tri, tri[1:] + tri[:1]):
                        edges[points[i], points[j]] += 1
                        self.assertGreater(sum(u*v for u, v in zip(normal, normals[i])), .05,
                                           (tri, mesh.positions[i]))
                for (a, b), n in edges.items():
                    self.assertEqual(n, 1, (a, b))
                    self.assertEqual(n, edges[b, a], (a, b))


if __name__ == '__main__':
    unittest.main()
