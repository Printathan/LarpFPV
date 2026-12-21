"""Offline checks for the articulated deer and their paired native meshes."""
from math import dist, hypot
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reindeer as deer
import sleigh
from geometry import cross, mul, sub, unit
from test_whoops import decode_vertices


def inside(m, p):
    """Signed ray intersections along an oblique direction through a joint.

    Adjacent parts intentionally overlap around each fixed rotation centre.
    Summing oriented crossings also works where several closed volumes overlap.
    """
    ray = (.73, .33, .51)

    def dot(a, b):
        return sum(x*y for x, y in zip(a, b))

    winding = 0
    for tri in m.faces:
        a, b, c = (m.positions[i] for i in tri)
        r, u, v = sub(p, a), sub(b, a), sub(c, a)
        h = cross(ray, v)
        det = dot(u, h)
        if abs(det) < 1.e-10:
            continue
        alpha = dot(r, h)/det
        if not 0 <= alpha <= 1:
            continue
        q = cross(r, u)
        beta = dot(ray, q)/det
        if 0 <= beta <= 1-alpha and dot(v, q)/det > 0:
            winding += 1 if det < 0 else -1
    return winding > 0


class Deer(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.body = deer.body()

    def test_full_size_harness_and_head(self):
        self.assertLess(len(self.body.positions), 24000)
        self.assertLess(len(self.body.faces), 28000)
        xs, ys, zs = zip(*self.body.positions)
        self.assertTrue(1900 < max(zs) < 1930)
        self.assertTrue(2000 < max(ys)-min(ys) < 2100)
        self.assertTrue(840 < max(xs)-min(xs) < 1000)
        self.assertGreater(sleigh.HALF_TRACK, max(xs))
        self.assertGreater(min(b-a for a, b in zip(sleigh.ROW_Y, sleigh.ROW_Y[1:])),
                           max(ys)-min(ys))
        for s in (-1, 1):
            x, y, z = deer.trace(s)
            self.assertEqual((0, y, z), sleigh.PIVOT)
            self.assertGreater(s*x, 240)
            self.assertGreater(deer.rein(s)[1], y)
            for anchor, radius in ((deer.rein(s), 20), (deer.trace(s), 36)):
                # The eyelets lie in the YZ plane. Check the four quadrants.
                for dy, dz in [(radius, 0), (-radius, 0), (0, radius), (0, -radius)]:
                    p = anchor[0], anchor[1]+dy, anchor[2]+dz
                    self.assertLess(min(dist(q, p) for q in self.body.positions), 12)

    def test_rotations_have_overlap_and_hooves_plant(self):
        for front in (True, False):
            for side in (-1, 1):
                upper = deer.leg(front, side, False)
                lower = deer.leg(front, side, True)
                hip, knee, hoof = deer.joints(front, side)
                self.assertLess(max(len(m.positions) for m in (lower, upper)), 1800)
                self.assertTrue(inside(self.body, hip))
                self.assertTrue(inside(upper, hip))
                self.assertTrue(inside(upper, knee))
                self.assertTrue(inside(lower, knee))
                self.assertEqual(min(p[2] for p in lower.positions), 0)
                sole = [p for p in lower.positions if p[2] == 0]
                centroid = [sum(x)/len(x) for x in zip(*sole)]
                self.assertLess(dist(centroid, hoof), 1.e-6)
                self.assertGreater(sum(p[0] > hoof[0] for p in sole), 6)
                self.assertGreater(sum(p[0] < hoof[0] for p in sole), 6)

    def test_paired_meshes_survive_native_packing(self):
        parts = [sleigh.pair()]
        for front in (True, False):
            for group in (1, -1):
                parts.extend(sleigh.paired_leg(front, group, lower) for lower in (False, True))
        names = [name for name in sleigh.NAMES if name.startswith('lfpv_deer')]
        for name, mesh in zip(names, parts, strict=True):
            with self.subTest(name=name):
                points, normals = decode_vertices(sleigh.bake(name, mesh))
                points = [mul(p, 1000) for p in points]
                self.assertEqual(len(points), len(mesh.positions))
                self.assertLess(max(map(dist, points, mesh.positions)), .05)
                self.assertLess(max(abs(hypot(*n)-1) for n in normals), 1.e-5)
                for tri in mesh.faces:
                    self.assertEqual(len({mesh.colors[i] for i in tri}), 1)
                    a, b, c = (points[i] for i in tri)
                    n = unit(cross(sub(b, a), sub(c, a)))
                    for i in tri:
                        self.assertGreater(sum(x*y for x, y in zip(n, normals[i])), .1)


if __name__ == '__main__':
    unittest.main()
