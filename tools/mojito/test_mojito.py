"""Exercise the GT geometry in isolation from the game and user cache."""
from collections import Counter
import math
from pathlib import Path
from struct import unpack_from
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mojito import (BLACK, FINISH_UV, FOAM, PLASTIC, HUB, LENS, LEVER, NAMES, LIGHTS,
                    PANELS, PUSHER_AXES, build, dimensions,
                    encode, foil, hinge, linkage_delta, span_edges)
from geometry import Mesh, add, cross, mul, sub, unit
from test_chupito import check_lights, surface
from test_whoops import decode_vertices


class MojitoGT(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.parts = build()

    def test_scale_and_profile(self):
        body = self.parts[0]
        self.assertEqual(len(self.parts), 15)
        self.assertEqual(len(NAMES), 15)
        lo = tuple(min(p[i] for p in body.positions) for i in range(3))
        hi = tuple(max(p[i] for p in body.positions) for i in range(3))
        self.assertEqual((lo[0], hi[0]), (-650, 650))
        self.assertEqual(hi[1], 400)
        self.assertEqual(lo[2], -69)
        self.assertAlmostEqual(hi[2], 180.63, delta=.03)
        self.assertEqual(max(p[2] for p,c in zip(body.positions, body.colors) if c == FOAM), 178)
        for x, y in [(110, 17), (220, 26), (330, 33), (440, 36), (550, 29),
                     (625, -9), (650, -102)]:
            self.assertAlmostEqual(span_edges(x)[0], y, delta=1)
        for x, y in [(280, -253), (490, -171)]:
            self.assertAlmostEqual(span_edges(x)[1], y, delta=1)
        self.assertLess(max(span_edges(x)[0] for x in range(103, 650)), 37)
        self.assertLess(abs(HUB[1]), 500)

    def test_open_nose_and_flush_bays(self):
        body = self.parts[0]
        self.assertAlmostEqual(surface(body, 0, LENS[2], front=True), LENS[1])
        for x, z in [(-15, 2), (15, 2), (0, -8)]:
            self.assertAlmostEqual(surface(body, x, z, front=True), 328)
        for y in (0, 130, 180, 220):
            self.assertAlmostEqual(surface(body, 0, y), dimensions(y)[1], delta=.1)
        for y in (-173, 21, 32, 274):
            self.assertLess(surface(body, 0, y), dimensions(y)[1]-.9)

    def test_static_matches_neutral(self):
        frame, prop, *panels, static = self.parts
        self.assertEqual(len(panels), 12)
        check = Mesh()
        for group, (_, _, at, length, _) in enumerate(PANELS):
            for i in range(6):
                origin = hinge((-1 if i % 2 == 0 else 1)*at)
                position = add(origin, [(0, 0, 0), linkage_delta(length), LEVER][i//2])
                check.instance(panels[group*6+i], position)
        check.instance(frame)
        check.instance(prop, HUB, PUSHER_AXES)
        self.assertEqual(check.positions, static.positions)
        self.assertEqual(check.faces, static.faces)
        self.assertEqual(check.normals, static.normals)
        self.assertEqual(check.colors, static.colors)

    def test_finishes(self):
        frame, prop, *panels, static = self.parts
        self.assertEqual(set(frame.colors), {FOAM, BLACK, 'orange', 'amber_core'})
        for tag in ('orange', 'amber_core'):
            lit = [p for p, color in zip(frame.positions, frame.colors) if color == tag]
            self.assertGreater(max(p[2] for p in lit), 179)
            self.assertTrue(-51 < min(p[2] for p in lit) < -49)
            self.assertGreater(min(p[1] for p in lit), HUB[1]+45)
            self.assertLess(max(abs(p[0]) for p in lit), 1.9)
            self.assertEqual(len(lit), static.colors.count(tag))
        self.assertEqual(set(prop.colors), {BLACK})
        self.assertNotEqual(FINISH_UV[FOAM], FINISH_UV[PLASTIC])
        for i, part in enumerate(panels):
            if i % 6 < 2:
                # The horn and fitting on each moving panel retain their finish.
                self.assertEqual(set(part.colors), {PLASTIC, BLACK})
                self.assertGreater(part.colors.count(PLASTIC), 100)
            else:
                self.assertTrue(set(part.colors).isdisjoint(FINISH_UV))
        self.assertEqual(static.colors.count(PLASTIC),
                         sum(p.colors.count(PLASTIC) for p in panels))
        self.assertEqual(static.colors.count(FOAM), frame.colors.count(FOAM))

    def test_pusher_and_hub(self):
        frame, prop = self.parts[:2]
        tip = max(math.hypot(x, y) for x, y, _ in prop.positions)
        self.assertLess(tip, 101.6)
        self.assertGreater(tip, 101.4)
        self.assertEqual(sum(abs(x) > 100 and y > 0 for x, y, _ in prop.positions),
                         sum(abs(x) > 100 and y < 0 for x, y, _ in prop.positions))
        for x, y, z in frame.positions:
            if abs(y-HUB[1]) < 9:
                self.assertLess(math.hypot(x, z-HUB[2]), 4)

    def test_hinge_and_linkage_sweep(self):
        for group, (lo, hi, at, length, throw) in enumerate(PANELS):
            self.assertAlmostEqual(math.hypot(*linkage_delta(length)), length)
            for side in [-1, 1]:
                pivot = hinge(at*side)
                axis = unit(sub(hinge(hi*side), hinge(lo*side)))
                forward = unit(cross((0, 0, 1), axis))
                up = cross(axis, forward)
                dot = lambda u, v: sum(a*b for a, b in zip(u, v))
                blade = self.parts[2+group*6+(side == 1)]
                rod = self.parts[6+group*6+(side == 1)]
                # Silver wire is separate from the two dark eye fittings.
                self.assertEqual(set(rod.colors), {'dark', 'white'})
                # Both eye bores are centered on pins, along the axis.
                for center in [(0, 0, 0), linkage_delta(length)]:
                    offset = add(center, mul(axis, 2.45))
                    near = [p for p in rod.positions if math.dist(p, offset) < 1.6]
                    self.assertGreater(len(near), 8)
                    midpoint = tuple(sum(c)/len(c) for c in zip(*near))
                    self.assertLess(math.dist(midpoint, offset), 1e-5)
                # The local origin of the control surface is the horn pivot.
                # Test the closest panel corners for lateral clearance.
                for deg in range(-throw, throw+1):
                    c, s = math.cos(math.radians(deg)), math.sin(math.radians(deg))
                    def rotate(p):
                        u, v, w = (dot(p, d) for d in (axis, forward, up))
                        return add(mul(axis, u), add(mul(forward, c*v+s*w), mul(up, c*w-s*v)))
                    footprint = [abs(add(pivot, rotate(p))[0]) for p in blade.positions]
                    self.assertGreater(min(footprint), lo)
                    self.assertLess(max(footprint), hi)
                    # The top run must clear the airfoil, including at full travel.
                    x = abs(pivot[0])
                    front, back = span_edges(x)
                    for i in range(1, 10):
                        point = add(add(pivot, rotate(LEVER)), mul(linkage_delta(length), .1*i))
                        if point[1] <= pivot[1]:
                            continue
                        skin = foil(x, front, back, (front-point[1])/(front-back), 1)[2]
                        self.assertGreater(point[2]-skin, 1.2)
                front, back = span_edges(at)
                # The swept hinge shortens the moment arm.
                travel = abs(hinge(at)[1] - back)*abs(axis[0])*math.sin(math.radians(throw))
                self.assertTrue(15 <= travel <= 20)

    def test_native_meshes(self):
        for name, mesh in zip(NAMES, self.parts, strict=True):
            with self.subTest(name=name):
                data = encode(name, mesh)
                file = Path(__file__).resolve().parents[2] / 'loader' / 'quad' / (name + '.mesh')
                self.assertEqual(data, file.read_bytes())
                if name in (NAMES[0], NAMES[-1]):
                    check_lights(self, data, mesh, LIGHTS)
                points, normals = decode_vertices(data)
                edges = Counter()
                for i, p in enumerate(points):
                    if mesh.colors[i] in FINISH_UV:
                        self.assertEqual(unpack_from('<hh', data, 84+16*len(points)+4*i),
                                         FINISH_UV[mesh.colors[i]])
                    # 16-bit longitudinal coordinate spans up to 895 mm.
                    self.assertLess(math.dist(tuple(x*1000 for x in p), mesh.positions[i]), .007)
                    self.assertLess(math.dist(normals[i], mesh.normals[i]), .005)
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
