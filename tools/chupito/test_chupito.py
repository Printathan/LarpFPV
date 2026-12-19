"""Verify the wing in isolation. No cache, game or simulator needed."""
from collections import Counter
import math
from pathlib import Path
from struct import unpack_from
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from chupito import (HORN, HUB, LENS, LEVER, LINK, LIP, NAMES, PIN_RADIUS, PIVOT_X,
                     ROOT, SLOT, STRIP_UV, LIGHTS, build, dimensions, encode, foam_vertices, hinge,
                     panels, side_wall, span_end, wall_normal)
from geometry import Mesh, Z, add, cross, local, mul, sub, unit
from test_whoops import decode_vertices


def surface(mesh, x, v, *, front=False, foam=False):
    """Outermost intersection from above or in front, in body millimetres."""
    vertical, depth = (2, 1) if front else (1, 2)
    limit = len(foam_vertices(mesh)) if foam else len(mesh.positions)
    result = -math.inf
    for i, j, k in mesh.faces:
        if i >= limit:
            continue
        a, b, c = mesh.positions[i], mesh.positions[j], mesh.positions[k]
        if x < min(a[0], b[0], c[0]) or x > max(a[0], b[0], c[0]):
            continue
        u, w = sub(b, a), sub(c, a)
        det = u[0]*w[vertical] - w[0]*u[vertical]
        if abs(det) < 1e-10:
            continue
        s = ((x-a[0])*w[vertical] - (v-a[vertical])*w[0])/det
        t = (u[0]*(v-a[vertical]) - u[vertical]*(x-a[0]))/det
        if min(s, t, 1-s-t) >= -1e-7:
            result = max(result, a[depth]+s*u[depth]+t*w[depth])
    return result


def packed_mm(name):
    data = Path(__file__).resolve().parents[2] / 'loader' / 'quad' / (name+'.mesh')
    return [mul(p, 1000) for p in decode_vertices(data.read_bytes())[0]]


def hinge_basis(side):
    # Right-pointing axis used for native placement, independent of the bake.
    axis = unit((.939683252, side*.341048639, side*.026100037))
    forward = unit(cross(Z, axis))
    return axis, forward, cross(axis, forward)


def project(p, axes):
    return tuple(sum(a*b for a, b in zip(p, v)) for v in axes)


def check_lights(test, data, mesh, palette):
    """Decode both index buffers back into the original model's vertex order."""
    n = len(mesh.positions)
    off = 84 + 20*n
    magic, start, count, size = unpack_from('<4sIII', data, off)
    test.assertEqual(magic, b'LIT1')
    lit = [i for i, c in enumerate(mesh.colors) if c in palette]
    test.assertEqual(lit, list(range(start, start+count)))
    test.assertEqual(data[84+12*n:84+16*n], b'\xff'*(4*n))
    points, _ = decode_vertices(data)
    body = list(range(start)) + list(range(start+count, n))
    decoded = []
    for idx, (indices, md) in enumerate(((body, off+80), (lit, off+80+size))):
        box = unpack_from('<8f', data, off+16+32*idx)
        for axis in range(3):
            test.assertAlmostEqual(min(points[i][axis] for i in indices), box[axis], places=5)
            test.assertAlmostEqual(max(points[i][axis] for i in indices), box[axis+4], places=5)
        blocks, nt, nr = unpack_from('<III', data, md)
        blocks &= 0xffff
        first = md + 12 + 16*blocks
        refs = unpack_from(f'<{nr}H', data, first+4*nt)
        for word in unpack_from(f'<{nt}I', data, first):
            meshlet = word >> 21
            test.assertLess(meshlet, blocks)
            flags, _, base = unpack_from('<3H', data, md+12+16*meshlet)
            base |= (flags & 0x4000) << 2
            decoded.append(tuple(indices[refs[base+((word >> bit) & 127)]] for bit in (0, 7, 14)))
    test.assertEqual(Counter(decoded), Counter(mesh.faces))


class Chupito(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.parts = build()

    def test_rest_and_sweep(self):
        frame, prop, *moving, whole = self.parts
        x, y, z = zip(*whole.positions)
        self.assertEqual((min(x), max(x), min(z)), (-400, 400, -50))
        self.assertAlmostEqual(max(z), 139.15, delta=.03)
        self.assertEqual(max(frame.positions[i][2] for i in foam_vertices(frame)), 137)
        self.assertEqual(max(y), LIP)
        self.assertTrue(any(y < -140 and z < -46 for x, y, z in frame.positions))
        self.assertEqual(whole.positions[:len(frame.positions)], frame.positions)
        for i, (x, y, z) in enumerate(prop.positions, len(frame.positions)):
            self.assertLess(math.dist(whole.positions[i], (x, HUB[1]-z, HUB[2]+y)), 1e-9)
        offset = len(frame.positions) + len(prop.positions)
        pivots = [hinge(s*PIVOT_X) for s in (-1, 1)]
        pivots.extend(add(hinge(s*HORN), delta) for delta in (LINK, LEVER) for s in (-1, 1))
        for part, pivot in zip(moving, pivots, strict=True):
            for i, point in enumerate(part.positions):
                self.assertLess(math.dist(whole.positions[offset+i], add(pivot, point)), 1e-9)
                self.assertEqual(whole.normals[offset+i], part.normals[i])
            offset += len(part.positions)
        self.assertEqual(len(whole.positions), offset)
        self.assertAlmostEqual(max(math.hypot(x, y) for x, y, z in prop.positions), 63.5,
                               delta=.1)
        # Leave only the spindle within the swept blade volume.
        for p in frame.positions:
            x, y, z = sub(p, HUB)
            if abs(y) < 6:
                r = math.hypot(x, z)
                self.assertTrue(r < 3 or r > 65)

    def test_elevon_throw_and_clearance(self):
        frame, _, left, right = self.parts[:4]
        fixed = packed_mm(NAMES[0])[:len(foam_vertices(frame))]
        for side, part, name in ((-1, left, NAMES[2]), (1, right, NAMES[3])):
            pivot = (185*side, -89.97778, 7.46345709)
            axes = hinge_basis(side)
            axis, forward, up = axes
            self.assertLess(math.dist(pivot, hinge(side*PIVOT_X)), 1e-6)
            for x in (81, HORN, 289):
                _, y, z = project(sub(hinge(side*x), pivot), axes)
                self.assertLess(math.hypot(y, z), 1e-6)
                self.assertEqual(surface(frame, side*x, span_end(x)+8, foam=True), -math.inf)

            # The two bevels each clear half the maximum throw. The pin
            # runs inside both mouldings so the long seam stays closed.
            front = [project(sub(p, pivot), axes) for p in fixed
                     if SLOT[0]+.01 < side*p[0] < SLOT[1]-.01]
            leaf = [project(p, axes) for p in packed_mm(name)]
            n = len(foam_vertices(part))
            for sense, skin in ((1, front), (-1, leaf[:n])):
                bisector = math.tan(math.radians(15))
                self.assertGreater(min(sense*y-bisector*abs(z) for _, y, z in skin), .06)
                for span in (-1, 1):
                    self.assertLess(min(math.hypot(y, z) for x, y, z in skin if span*x > 100),
                                    PIN_RADIUS)

            # Positive command raises the trailing edge on either side. Sweep
            # the actual baked part, including the horn, through both stops.
            trailing = min(leaf[:n], key=lambda p: p[1])
            for deg in range(-30, 31):
                a = math.radians(deg)
                c, s = math.cos(a), math.sin(a)
                spans = [side*(pivot[0] + x*axis[0] + (y*c+z*s)*forward[0] + (z*c-y*s)*up[0])
                         for x, y, z in leaf]
                self.assertGreater(min(spans), SLOT[0]+.25)
                self.assertLess(max(spans), SLOT[1]-.25)
                if abs(deg) == 30:
                    _, y, z = trailing
                    travel = ((c-1)*z-s*y)*up[2]
                    self.assertAlmostEqual(travel, math.copysign(17.7, deg), delta=.5)

    def test_pushrod_bearings(self):
        fixed = packed_mm(NAMES[0])
        self.assertEqual(LINK, (0, 77, -1))
        self.assertEqual(LEVER, (0, 1.7, 19))
        for side, i in ((-1, 2), (1, 3)):
            axes = hinge_basis(side)
            pivot = hinge(side*PIVOT_X)
            horn = (141*side, -105.94714, 6.24134143)
            lever, arm, rod = (packed_mm(NAMES[k]) for k in (i, i+2, i+4))

            # Measure the actual rings on both baked pins and both eyes.
            # The outboard retaining head extends past the eye on each pin.
            def ring(points, center, radius, axial):
                selected = set()
                for p in points:
                    x, y, z = project(sub(p, center), axes)
                    if abs(side*x-axial) < .01 and abs(math.hypot(y, z)-radius) < .01:
                        selected.add(p)
                self.assertEqual(len(selected), 16)
                return tuple(sum(values)/len(selected) for values in zip(*selected))

            joints = []
            for piece, root, pin, end in ((lever, pivot, add(sub(horn, pivot), LEVER), (0, 0, 0)),
                                           (arm, add(horn, LINK), LEVER, LINK)):
                start = ring(piece, pin, 1.06, -1.12)
                stop = ring(piece, pin, 1.06, 3.62)
                ring(piece, pin, 1.75, 3.62)
                middle = add(start, mul(sub(stop, start), (2.45+1.12)/(3.62+1.12)))
                eye = mul(add(ring(rod, end, 1.15, 1.45), ring(rod, end, 1.15, 3.45)), .5)
                joints.append((root, middle, eye))

            lid = max(z for x, y, z in fixed if 125 < side*x < 155 and -130 < y < -10)
            for deg in range(-30, 31):
                c, s = math.cos(math.radians(deg)), math.sin(math.radians(deg))

                def rotate(p):
                    x, y, z = project(p, axes)
                    return local(axes, x, c*y+s*z, c*z-s*y)

                origin = add(horn, rotate(LEVER))
                self.assertGreater(origin[2]+min(p[2] for p in rod), lid+.5)
                for root, middle, eye in joints:
                    self.assertLess(math.dist(add(root, rotate(middle)), add(origin, eye)), .005)

    def test_round_tips_and_root_blend(self):
        wings = Mesh()
        panels(wings)
        for sign in (-1, 1):
            leading = {}
            for x, y, z in wings.positions:
                leading[x*sign] = max(leading.get(x*sign, -math.inf), y)
            self.assertGreater(leading[304] - leading[ROOT], 48)
            edge = sorted((x, y) for x, y in leading.items() if x >= 304)
            angles = [math.atan2(d-b, c-a) for (a, b), (c, d) in zip(edge, edge[1:])]
            self.assertGreater(angles[0], .12)
            self.assertLess(angles[-1], -1.4)
            self.assertTrue(all(0 < a-b < .17 for a, b in zip(angles, angles[1:])))
            self.assertEqual(len({p for p in wings.positions if p[0] == sign*400}), 1)
        # The joint is tangent to the hull on both its upper and lower surfaces.
        checked = 0
        for (x, y, z), n in zip(wings.positions, wings.normals):
            if 0 < x < 55 and 0 <= x-side_wall(y, z) < .45:
                self.assertGreater(sum(a*b for a, b in zip(n, wall_normal(y, z))), .99)
                checked += 1
        self.assertGreater(checked, 30)

    def test_nose_taper(self):
        # Use the mould line before the hatch groove and the rolled intake lip.
        profiles = [(h+c, h-c) for _, h, c, _ in map(dimensions, range(80, 197, 4))]
        taper = []
        for side, heights in zip(('crown', 'belly'), zip(*profiles)):
            taper.append(heights[0]-heights[-1])
            with self.subTest(side=side):
                angles = [math.atan2(a-b, 4) for a, b in zip(heights, heights[1:])]
                self.assertGreater(min(angles), 0)
                self.assertLess(max(abs(a-b) for a, b in zip(angles, angles[1:])),
                                math.radians(4))
        # Each face contributes at least a third of the narrowing.
        self.assertGreaterEqual(min(taper), max(taper)/2)

    def test_intake_and_camera(self):
        frame = self.parts[0]
        self.assertEqual(LENS, (0, 190, 8))
        self.assertAlmostEqual(surface(frame, 0, 8, front=True), 190)
        self.assertGreater(surface(frame, 17.7, 6, front=True), LENS[1]+7)
        # The opening must reach the inner bulkhead around the camera, not
        # stop at a flat black plate just behind its rim.
        for x, z in [(14.8, 6), (-14.8, 6), (0, -5)]:
            self.assertAlmostEqual(surface(frame, x, z, front=True), 153)

    def test_lid_and_top_linkages(self):
        frame = self.parts[0]
        for y in (-10, 0, 65, 90):
            _, h, center, _ = dimensions(y)
            self.assertAlmostEqual(surface(frame, 0, y), center+h, delta=.02)
        # The cover seam is recessed. No straps or raised batteries on top.
        _, h, center, _ = dimensions(118)
        self.assertLess(surface(frame, 0, 118), center+h-.5)
        # Sample the wire between the outboard eye fittings at neutral.
        for side in (-1, 1):
            for offset, y in ((4, -45), (1.75, -75), (1, -99)):
                x = side*(HORN+offset)
                top = surface(frame, x, y, foam=True)
                self.assertTrue(math.isfinite(top))
                self.assertGreater(surface(self.parts[-1], x, y)-top, 3)
        hardware = frame.positions[len(foam_vertices(frame)):]
        self.assertTrue(all(z > 0 for x, y, z in hardware if abs(x) > 100))

    def test_native_meshes(self):
        for name, mesh in zip(NAMES, self.parts):
            with self.subTest(name=name):
                data = encode(name, mesh)
                strips = name in (NAMES[0], NAMES[-1])
                self.assertEqual(set(mesh.colors), set(STRIP_UV) if strips else {'dark'})
                if strips:
                    check_lights(self, data, mesh, LIGHTS)
                    lit = [p for p, tag in zip(mesh.positions, mesh.colors) if tag == 'led_green']
                    self.assertGreater(max(p[2] for p in lit), 139)
                    self.assertTrue(-50 < min(p[2] for p in lit) < -49)
                    self.assertGreater(min(p[1] for p in lit), HUB[1]+20)
                    self.assertLess(max(abs(p[0]) for p in lit), 1.41)
                    for i, tag in enumerate(mesh.colors):
                        self.assertEqual(unpack_from('<hh', data, 84+16*len(mesh.colors)+4*i),
                                         STRIP_UV[tag])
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
