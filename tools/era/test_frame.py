"""Offline envelope, variant and native geometry checks for the ERA airframe."""
from collections import Counter
from math import dist, hypot
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import era
import frame
from bake import encode
from geometry import cross, sub, unit
from test_whoops import decode_vertices


class Frame(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.body = frame.build()
        cls.action = frame.build(action_cam=True)

    def test_compressed_x_and_skids(self):
        self.assertEqual(frame.MOTORS, ((-90, 67.5, 30), (90, 67.5, 30),
                                       (-90, -67.5, 30), (90, -67.5, 30)))
        self.assertEqual(dist(frame.MOTORS[0], frame.MOTORS[3]), 225)
        self.assertEqual(frame.ARM_TOP - frame.ARM_BOTTOM, 6)
        self.assertEqual(min(p[2] for p in self.body.positions), 0)
        for cx, cy, cz in frame.MOTORS:
            contacts = {(x, y) for x, y, z in self.body.positions
                        if z == 0 and hypot(x-cx, y-cy) < 10}
            self.assertGreaterEqual(len(contacts), 4)
            bell = [(hypot(x-cx, y-cy), z) for (x, y, z), c in
                    zip(self.body.positions, self.body.colors)
                    if c == 'olive' and x*cx > 0 and y*cy > 0]
            self.assertAlmostEqual(2*max(r for r, z in bell), 29.3)
            self.assertEqual(max(z for r, z in bell), cz-3)

    def test_blade_clearance(self):
        # Bound the whole rotating disc, including the maximum 5.2-inch
        # frame clearance. The 7 mm hub rests directly on its motor.
        radius = 25.4*5.2/2
        for hand in (-1, 1):
            blade = [z for x, y, z in era.rotor(hand).positions if hypot(x, y) > 7]
            self.assertGreater(min(blade), -3.85)
            self.assertLess(max(blade), 4)
        for hub in frame.MOTORS:
            self.assertGreater(min(dist(hub, q) for q in frame.MOTORS if q != hub), 2*radius)
            cx, cy, cz = hub
            # Clip each triangle to the blade height range. A face can
            # cross the swept region even when none of its vertices do.
            for tri in self.body.faces:
                pts = [self.body.positions[i] for i in tri]
                lo, hi = cz-3.85, cz+4
                if max(p[2] for p in pts) < lo or min(p[2] for p in pts) > hi:
                    continue
                section = [(x-cx, y-cy) for x, y, z in pts if lo <= z <= hi]
                for (x, y, z), (a, b, c) in zip(pts, pts[1:]+pts[:1]):
                    for plane in (lo, hi):
                        if min(z, c) < plane < max(z, c):
                            t = (plane-z)/(c-z)
                            section.append((x+t*(a-x)-cx, y+t*(b-y)-cy))
                if all(hypot(x, y) <= 7 for x, y in section):
                    continue
                # The section's bounding rectangle is conservative.
                nearest = [max(0, min(q), -max(q)) for q in zip(*section)]
                self.assertGreater(hypot(*nearest), radius)

    def test_only_the_cage_changes(self):
        a, b = self.body, self.action
        self.assertEqual(a.positions, b.positions)
        self.assertEqual(a.normals, b.normals)
        self.assertEqual(a.faces, b.faces)
        changed = [i for i, (u, v) in enumerate(zip(a.colors, b.colors, strict=True)) if u != v]
        self.assertEqual({(a.colors[i], b.colors[i]) for i in changed}, {('blue', 'red')})
        self.assertEqual(frame.CAMERA_MOUNT, (0, 55, 35))
        for i in changed:
            x, y, z = a.positions[i]
            self.assertTrue(abs(x) < 17 and 27 <= y <= 70 and 2 <= z <= frame.CAMERA_MOUNT[2])
        self.assertTrue(any(a.positions[i][2] == frame.CAMERA_MOUNT[2] for i in changed))

    def test_baked_surfaces(self):
        # Check the native quantised positions and octahedral normals. The
        # two frames have identical topology, including coincident seam edges.
        m = self.body
        self.assertLess(len(m.positions), 52000)
        self.assertLess(len(m.faces), 42000)
        points, normals = decode_vertices(encode('era', m, packed_uv=era.FINISHES))
        edges = Counter()
        triangles = set()
        for face in m.faces:
            self.assertEqual(len({m.colors[i] for i in face}), 1)
            self.assertEqual(len({self.action.colors[i] for i in face}), 1)
            a, b, c = (points[i] for i in face)
            triangles.add(tuple(sorted((a, b, c))))
            normal = unit(cross(sub(b, a), sub(c, a)))
            for i, j in zip(face, face[1:]+face[:1]):
                edges[points[i], points[j]] += 1
                self.assertGreater(sum(x*y for x, y in zip(normal, normals[i])), .5)
        self.assertEqual(len(triangles), len(m.faces))
        self.assertTrue(all(n == 1 and edges[b, a] == 1 for (a, b), n in edges.items()))


if __name__ == '__main__':
    unittest.main()
