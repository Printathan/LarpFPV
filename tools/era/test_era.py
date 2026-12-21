"""Check the two tunable builds, blade clearances and baked native fallbacks."""
import json
from math import dist, hypot
from pathlib import Path
import sys
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import era
from bake import encode


class Assembly(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.parts = era.parts()

    def test_presets(self):
        quad = HERE/'presets'/'quad'
        bare, nano = [json.loads((quad/(name+'.json')).read_text('utf8'))
                      for name in ('itsfpv-era-5', 'itsfpv-era-5-osmo')]
        motor = json.loads((HERE/'presets/motor/itsfpv-t-hobby-2306-5-1750kv.json').read_text('utf8'))
        self.assertEqual(motor['motorKV'], 1750)
        self.assertEqual(bare['motor'], motor['name'])
        self.assertEqual(list(bare['motorVariance'].values()), [1]*4)
        for profile, expected in [(bare, .600), (nano, .680)]:
            self.assertAlmostEqual(profile['mass']+4*motor['mass']+4*.0043+.185, expected)
            self.assertFalse(profile['buildIn'])
        for key in ('mass', 'description', 'fileName', 'name'):
            self.assertNotEqual(bare.pop(key), nano.pop(key))
        self.assertEqual(bare, nano)
        hubs = [(round(bare[f'motor{i}Pos']['x']*1000, 4),
                 round(bare[f'motor{i}Pos']['z']*1000, 4)) for i in range(1, 5)]
        self.assertCountEqual(hubs, [p[:2] for p in era.frame.MOTORS])

    def test_discs_and_fittings(self):
        base, a, b, _, equipped, _ = self.parts
        self.assertEqual(base.positions, equipped.positions[:len(base.positions)])
        for rotor in (a, b):
            radius = max(hypot(x,y) for x,y,_ in rotor.positions)
            self.assertTrue(era.RADIUS-.05 < radius <= era.RADIUS)
            self.assertAlmostEqual(min(z for x,y,z in rotor.positions if 6.3 < hypot(x,y) < 6.4), -3., delta=0.01)
            self.assertAlmostEqual(max(p[2] for p in rotor.positions)+30-10.5, 30.25)
        for hub in era.frame.MOTORS:
            other = [dist(h,hub) for h in era.frame.MOTORS if h != hub]
            self.assertGreater(min(other) - 2*era.RADIUS, 5.)
            self.assertAlmostEqual(max(other), 225.)
            for x,y,z in equipped.positions[len(base.positions):]:
                if abs(z-hub[2]) < 4.:
                    self.assertGreater(hypot(x-hub[0],y-hub[1]), era.RADIUS)

    def test_native_meshes(self):
        for name, part in zip(era.NAMES, self.parts, strict=True):
            data=encode(name,part,packed_uv=era.FINISHES)
            self.assertEqual(data, (HERE.parents[1]/'loader/quad'/(name+'.mesh')).read_bytes(),name)
            self.assertLess(len(part.positions), 65536)
            self.assertLess(len(part.faces), 65536)
        for fixed in (self.parts[3],self.parts[5]):
            self.assertGreaterEqual(min(p[2] for p in fixed.positions), -0.01)
            self.assertLessEqual(max(p[2] for p in fixed.positions), 85.)


if __name__ == '__main__':
    unittest.main()
