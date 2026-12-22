"""Offline seat, sightline, rein contact and native packing checks."""
from math import atan2, degrees, dist, hypot
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import coach
import pilot
import sleigh
from geometry import Mesh, cross, mul, sub, unit
from test_reindeer import inside
from test_whoops import decode_vertices


class Coach(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.body = pilot.body()
        cls.head = pilot.head()
        cls.shell = coach.build()
        cls.cargo = coach.cargo()
        cls.lights = coach.lights()

    def test_sleigh_scale_and_seat(self):
        lo = tuple(min(q) for q in zip(*self.shell.positions))
        hi = tuple(max(q) for q in zip(*self.shell.positions))
        self.assertEqual(lo[2], 0)
        self.assertTrue(1450 < hi[0]-lo[0] < 1650)
        self.assertTrue(3100 < hi[1]-lo[1] < 3300)
        self.assertEqual(min(z for _, _, z in self.body.positions), 426)
        self.assertTrue(1950 < max(z for _, _, z in self.head.positions) < 2100)
        for side in (-1, 1):
            self.assertTrue(any(x*side > 540 and z == 0 for x, y, z in self.shell.positions))

    def test_only_head_near_eyes_and_hands_visible_below_horizon(self):
        eye = pilot.EYE
        self.assertEqual(eye, (0, 0, 1740))
        self.assertLess(min(dist(eye, p) for p in self.head.positions), 20)
        for mesh in (self.shell, self.lights, self.body, self.cargo):
            self.assertGreater(min(dist(eye, p) for p in mesh.positions), 130)
        for hand in pilot.FISTS:
            x, y, z = sub(hand, eye)
            self.assertTrue(8 < abs(degrees(atan2(x, y))) < 22)
            self.assertTrue(15 < degrees(atan2(-z, y)) < 32)

    def test_coach_visibility_covers_one_tick_at_speed(self):
        data = sleigh.bake('lfpv_sleigh', self.shell)
        # Both the outer bounds and every independently culled cluster
        # must include the pilot's eye path through the next 70 ms.
        path = [(x, y, 1.74+dz) for x in (-.55, .55) for dz in (-.60, .60)
                for y in (0., 2.89, 5.04)]
        center = struct.unpack_from('<3f', data, 28)
        radius, = struct.unpack_from('<f', data, 40)
        lo, hi = (struct.unpack_from('<3f', data, at) for at in (44, 60))
        for p in path:
            self.assertTrue(all(a < b < c for a,b,c in zip(lo,p,hi)))
            self.assertLess(dist(p, center), radius)
        start = 84 + len(self.shell.positions)*20
        count = struct.unpack_from('<I', data, start)[0] & 0x7fffffff
        self.assertGreater(count, 0)
        for i in range(count):
            rad, bits = struct.unpack_from('<2xe4xQ', data, start + 12 + 16*i)
            ctr = tuple((((bits >> bit) & 4095)-2047.5)/16 for bit in (0,12,32))
            self.assertLess(max(dist(p, ctr) for p in path), rad)

    def test_reins_and_guides(self):
        reins = Mesh()
        coach.reins(reins)
        self.assertEqual(tuple(coach.GUIDES), ((-482, 1150, 1235), (482, 1150, 1235)))
        for trace, length, radius in [(False, 2200, 13), (True, 2650, 15)]:
            hitch = sleigh.hitch(trace)
            for end in (0, length):
                self.assertLess(min(dist((0, end, 0), v) for v in hitch.positions), radius)
        for p, guide in zip(pilot.GRIP, coach.GUIDES, strict=True):
            self.assertTrue(inside(self.body, p))
            self.assertLess(min(dist(p, v) for v in reins.positions), 1)
            self.assertLess(min(dist(guide, v) for v in reins.positions), 1)
        for side in (-1, 1):
            pin = (side*668, 1030, 515)
            self.assertTrue(inside(reins, pin))

    def test_switch_cannot_remove_santa_or_reins(self):
        reins = Mesh()
        coach.reins(reins)
        permanent = set(self.shell.positions)
        self.assertTrue(permanent.issuperset(self.body.positions))
        self.assertTrue(permanent.issuperset(reins.positions))
        self.assertTrue(set(self.lights.positions).isdisjoint(self.body.positions))
        self.assertFalse(any(tag.startswith('bulb_') for tag in self.shell.colors))

    def test_native_geometry_and_emitter_partition(self):
        start = next(i for i, tag in enumerate(self.lights.colors) if tag.startswith('bulb_'))
        self.assertGreater(start, 0)
        self.assertTrue({'bulb_'+c for c in ('red','white','yellow','teal','blue')} <= set(self.lights.colors))
        for name, m in [('lfpv_santa_gifts', self.cargo), ('lfpv_santa_head', self.head),
                        ('lfpv_sleigh_lights', self.lights), ('lfpv_sleigh', self.shell)]:
            with self.subTest(name=name):
                blob = sleigh.bake(name, m)
                pts, normals = decode_vertices(blob)
                marker = struct.unpack_from('<4sII', blob, 84+len(pts)*20)
                if m is self.lights:
                    self.assertEqual(marker, (b'LIT1', start, len(self.lights.positions)-start))
                else:
                    self.assertNotEqual(marker[0], b'LIT1')
                self.assertEqual(len(pts), len(m.positions))
                self.assertLess(max(dist(mul(p, 1000), q) for p, q in zip(pts, m.positions)), .05)
                self.assertLess(max(abs(hypot(*n)-1) for n in normals), 1.e-5)
                for tri in m.faces:
                    self.assertEqual(len({m.colors[i] for i in tri}), 1)
                    a, b, c = [pts[i] for i in tri]
                    face = unit(cross(sub(b, a), sub(c, a)))
                    for i in tri:
                        self.assertGreater(sum(x*y for x, y in zip(face, normals[i])), .1)


if __name__ == '__main__':
    unittest.main()
