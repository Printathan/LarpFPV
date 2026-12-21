"""Offline fit, orientation and native packing checks for the ERA camera."""
from collections import Counter
from math import cos, dist, hypot, radians, sin
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import frame
import nano
from bake import encode
from geometry import cross, sub, unit
from test_whoops import decode_vertices


class Nano(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.mesh = nano.build(frame.CAMERA_MOUNT)

    def test_camera_dimensions_and_lens_axis(self):
        lengths = tuple(max(v)-min(v) for v in zip(*nano.camera().positions))
        self.assertLess(dist(lengths, (57.3, 28, 29.5)), 1e-6)
        # The front plane of the bezel is normal to the optical axis.
        axis = (0, cos(radians(20)), sin(radians(20)))
        extent = [sum(a*b for a, b in zip(v, axis)) for v in self.mesh.positions]
        front = max(extent)
        rim = [i for i, value in enumerate(extent) if front-value < .001]
        self.assertLess(max(self.mesh.positions[i][0] for i in rim), 0)
        self.assertTrue(any(dist(self.mesh.normals[i], axis) < 1e-6 for i in rim))

    def test_fit_on_deck_and_clearance(self):
        points = self.mesh.positions
        cx, cy, deck = frame.CAMERA_MOUNT
        self.assertEqual(min(z for x, y, z in points), deck)
        base = [(x, y) for x, y, z in points if z == deck]
        self.assertTrue(all(abs(x-cx) <= 15 and abs(y-cy) <= 12 for x, y in base))
        self.assertGreaterEqual(min(y for x, y, z in points), 29)
        for u, v, w in frame.MOTORS:
            self.assertFalse(any(z <= w+5 and hypot(x-u, y-v) <= 63.5 for x, y, z in points))

    def test_red_cradle(self):
        # The centre strap is separate from the printed lips and tray.
        tray, foot = nano.saddle(), nano.foot()
        self.assertEqual({tag for (x, _, _), tag in zip(tray.positions, tray.colors)
                          if abs(x) > 8}, {'red'})
        self.assertEqual({tag for (_, _, z), tag in zip(foot.positions, foot.colors)
                          if z == 0 or z > 4}, {'red'})
        self.assertTrue({'lavender', 'grey', 'black'} <= set(foot.colors))

    def test_native_surfaces(self):
        m = self.mesh
        self.assertLess(len(m.positions), 9000)
        data = encode('nano', m, packed_uv={'black': (1340, 6428), 'grey': (3175, 2767)})
        points, normals = decode_vertices(data)
        edges = Counter()
        for face in m.faces:
            self.assertEqual(len({m.colors[i] for i in face}), 1)
            a, b, c = (points[i] for i in face)
            normal = unit(cross(sub(b, a), sub(c, a)))
            for i, j in zip(face, face[1:]+face[:1]):
                edges[points[i], points[j]] += 1
                self.assertGreater(sum(a*b for a, b in zip(normal, normals[i])), .5)
        self.assertTrue(all(n == 1 and edges[b, a] == 1 for (a, b), n in edges.items()))


if __name__ == '__main__':
    unittest.main()
