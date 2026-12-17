"""Original 800 mm forward-swept FPV wing, modelled in body millimetres.

The origin is the estimated balance point. X right, Y nose, Z up. The complete
airframe and the two independently moving parts share exactly one rest pose.
Only geometry is produced. The existing loader handles local material binding.
"""
import argparse
import hashlib
from math import cos, radians, sin, tau
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'whoops'))
from bake import encode
from geometry import Mesh, X, Y, Z, rz


HUB = (0, -225, 14)
PUSHER_AXES = (X, Z, (0, -1, 0))
NAMES = ('lfpv_chupito', 'lfpv_pusher', 'lfpv_chupito_static')


def panels(m):
    # The outboard sections sit ahead of the roots. Keep a narrow gap between
    # the moulded nose and each separate trailing elevon. Interleave the paint
    # bands in the skin so both faces remain solid without decal z-fighting.
    def station(x, section):
        t = (abs(x) - 45) / 355
        lead = 12 + 81*t
        chord = 203 - 74*t
        h = 13 - 6*t
        return [(x, lead - q*chord, 12*t + z*h) for q, z in section]

    foil = [(0, 0), (.006, .22), (.02, .42), (.05, .64), (.11, .87),
            (.20, 1.04), (.31, 1.10), (.43, 1.05), (.55, .94),
            (.68, .72), (.75, .56), (.75, -.31), (.56, -.55),
            (.40, -.69), (.29, -.73), (.16, -.68), (.075, -.55),
            (.03, -.37), (.009, -.21)]
    elevon = [(.758, .49), (.78, .54), (.975, .24), (1, .16),
              (1, -.035), (.97, -.08), (.78, -.30), (.758, -.23)]
    for side in (-1, 1):
        # An asymmetric colour band makes roll direction visible in LOS.
        trim = 'yellow' if side > 0 else 'white'
        for profile in (foil, elevon):
            root = 47 if profile is foil else 81
            end = 400 if profile is foil else 397
            xs = [root, 102, 165, 215, 278, 286, 294, 320, 332, 342, 378, end]
            paint = ['dark']*4 + ['white', 'dark', trim, 'dark', trim, 'dark', trim]
            rings = [station(side*x, profile) for x in xs]
            if side < 0:
                rings.reverse()
                paint.reverse()
            m.loft(rings, paint, caps=True)
        # A covered root, two hinge tabs and the servo bay on the underside.
        m.loft([station(side*x, foil) for x in ((36, 46) if side > 0 else (46, 36))],
               'dark', caps=True)
        for x in (98, 188, 261, 366):
            t = (x - 45) / 355
            m.box((side*x, 12+81*t-.755*(203-74*t), 12*t+1),
                  (9, 11, 3), 'dark', 1)
        m.box((side*138, -22, -4), (28, 35, 8), 'dark', 2)
        m.box((side*138, -22, -8.5), (21, 28, 2), 'dark', 1.2)
        for y in (-33, -11):
            m.cylinder((side*138, y, -10), 1.25, 1.3, 'lavender')
        m.beam((side*144, -22, -7), (side*144, -24, -20), 3, 3, 'white')
        m.beam((side*144, -112, 2), (side*144, -114, -15), 4, 4, 'dark')
        m.cable([(side*144, -24, -19), (side*144, -114, -14)], .88, 'lavender', 8)
        # Paired skid rails terminate at the simulated rest height.
        m.box((side*13, 20, -45), (7, 119, 10), 'dark', 2.5)


def body(m):
    # Squared elliptical mouldings with a strong chine along the underside.
    def hull(sections, colors):
        def rnd(v):
            return abs(v)**.68 * (1 if v >= 0 else -1)
        rings = [[(width*rnd(cos(a*tau/36)), y, z-height*rnd(sin(a*tau/36)))
                  for a in range(36)] for y, width, height, z in sections]
        m.loft(rings, colors, caps=True)

    hull([(-196, 17, 17, 12), (-185, 30, 21, 10), (-156, 39, 24, 6),
          (-98, 46, 29, 1), (-45, 50, 35, -5), (-10, 50, 38, -7),
          (63, 48, 38, -7), (95, 43, 36, -6), (139, 34, 29, -2),
          (161, 29, 24, 1), (171, 23, 18, 3)], 'dark')
    # Removable battery cover, two retaining straps and push-open latch.
    hull([(-22, 25, 5, 28), (-11, 31, 8, 28), (9, 32, 11, 28),
          (81, 31, 11, 28), (117, 27, 8, 26), (134, 21, 4, 23)], 'dark')
    for y in (18, 74):
        m.box((0, y, 37), (53, 11, 5.2), 'dark', 2)
        m.box((-18, y, 40), (9, 13, 1.6), 'lavender', 1)
        m.box((-18, y, 41), (5, 9, .8), 'dark')
    m.box((0, -31, 30), (17, 9, 3), 'yellow', 2)
    m.box((0, 111, 34), (13, 6, 2.4), 'yellow', 1)
    for x in (-24, 24):
        for y in range(-70, -23, 8):
            m.box((x, y, 24), (15, 4, 6), 'dark', 1.4)
        m.box((x, 47, -39), (3, 86, 3), 'yellow', 1)
    # Stepped front camera shroud, protective cheeks, glass and catchlight.
    m.box((0, 169, 8), (31, 19, 29), 'dark', 3)
    for sign in (-1, 1):
        m.box((sign*16.5, 171, 8), (3, 25, 31), 'dark', 1)
        m.cylinder((sign*17, 173, 8), 3, 2, 'lavender', 10, (sign, 0, 0))
        m.box((sign*10, 178.8, -2), (3, 1, 3), 'white')
    m.lathe((0, 176, 8), [(12, 0), (12, 3), (11, 4), (11, 8), (10, 9),
                         (10, 11), (9, 12), (8, 12), (7, 13), (4, 14)],
            ['dark', 'lavender', 'dark', 'dark', 'dark', 'lavender', 'dark', 'teal', 'teal'],
            28, Y)
    m.cylinder((0, 189.35, 11), 1.35, .7, 'light_teal', 12, Y)


def tail(m):
    # A single swept central fin houses the receiver. The upper and lower
    # mouldings meet along a narrow contrasting band.
    def section(z, front, back, width):
        return [(width*sin(a*tau/24), (front+back)/2 - (front-back)*cos(a*tau/24)/2, z)
                for a in range(24)]
    m.loft([section(*s) for s in [
        (12, -49, -191, 10), (38, -65, -194, 9), (74, -96, -196, 8),
        (82, -103, -196, 7.5), (116, -139, -197, 6), (124, -148, -197, 5.7),
        (134, -161, -194, 4.8), (137, -168, -188, 4)]],
        ['dark', 'dark', 'white', 'dark', 'yellow', 'dark', 'dark'], caps=True)
    for s in (-1, 1):
        m.beam((s*7, -118, 42), (s*6, -160, 107), 2, 2.5, 'dark')
        m.box((s*8, -129, 57), (1.8, 16, 18), 'dark', .7)
    # Rear motor on a glass-fibre firewall, winding slots and spindle.
    m.box((0, -196, 14), (35, 35, 3), 'dark', 3, PUSHER_AXES)
    rear = (0, -1, 0)
    for x in (-12, 12):
        for z in (2, 26):
            m.cylinder((x, -197, z), 1.7, 1.6, 'lavender', 10, rear)
    m.lathe((0, -197, 14), [(12.7, 0), (13, 2), (10, 3), (10, 6), (13, 7),
                            (13.6, 9), (13.6, 17), (12, 19), (7, 20), (6, 21)],
            ['dark', 'lavender', 'orange', 'dark', 'dark', 'dark', 'lavender', 'dark', 'dark'],
            32, rear)
    for i in range(12):
        a = i*tau/12
        m.cylinder((11*cos(a), -199, 14+11*sin(a)), 1.1, 4.7, 'orange', 8, rear)
    m.cylinder((0, -216, 14), 2.4, 15.5, 'lavender', 18, rear)


def propeller():
    prop = Mesh()
    prop.lathe((0, 0, 0), [(7.5, -3.2), (8, -2.7), (8, 2.8), (7.3, 3.4)],
               'dark', 24)
    prop.cylinder((0, 0, 3), 4.9, 2.8, 'lavender', 6)
    blade = Mesh()
    rings = []
    # 5 x 3 pusher. Vary the blade angle with radius and round off the tip.
    for radius, drift, width, pitch, thick in [
            (5, 0, 3.2, 43, 1.4), (13, .3, 5, 39, 1.35), (24, 1.3, 7, 29, 1.25),
            (32, 1.4, 7.8, 23, 1.15), (39, 1.5, 8.3, 19, 1.1), (48, .4, 8.4, 15, 1),
            (54, -1, 7.5, 14, .93), (58, -1.6, 6.5, 13, .85),
            (61, -2.3, 4.7, 12, .7), (63, -2.8, 2.2, 11, .5),
            (63.4, -2.8, .44, 11, .3)]:
        c, s = cos(radians(pitch)), sin(radians(pitch))
        rings.append([(radius, drift + u*width*c - v*thick*s, u*width*s + v*thick*c)
                      for u, v in [(1, 0), (.88, .55), (.28, 1), (-.65, .56),
                                   (-1, -.1), (-.63, -.5), (.42, -.55), (.91, -.32)]])
    blade.loft(rings, ['dark']*6 + ['yellow', 'dark', 'yellow', 'yellow'], caps=True)
    for i in range(3):
        prop.instance(blade, frame=rz(tau*(i/3+.25)))
    return prop


def build():
    frame = Mesh()
    panels(frame)
    body(frame)
    tail(frame)
    prop = propeller()
    complete = Mesh()
    complete.instance(frame)
    complete.instance(prop, HUB, PUSHER_AXES)
    return frame, prop, complete


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True)
    out = parser.parse_args().out
    out.mkdir(parents=True, exist_ok=True)
    for name, mesh in zip(NAMES, build()):
        data = encode(name, mesh)
        (out / (name + '.mesh')).write_bytes(data)
        layout = int.from_bytes(hashlib.blake2b(data, digest_size=7).digest(), 'little') << 8
        print(name, len(mesh.positions), 'vertices', len(mesh.faces), 'triangles',
              f'layout {layout:#018x}', hashlib.sha256(data).hexdigest())
