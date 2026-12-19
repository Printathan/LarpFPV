"""Original geometry for the 1300 mm TBS Mojito GT. X right, Y forward, Z up.
The aircraft origin is its centre of gravity. All dimensions here are mm.
No game files, downloaded models or images enter the mesh generator.
"""
import argparse
import hashlib
from math import cos, pi, radians, sin, sqrt, tau
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "chupito"))
import chupito as common
from chupito import (BLACK, LEVER, PUSHER_AXES, hermite, linkage,
                     mirror, ramp, reflected, shell)
from geometry import Mesh, Y, Z, add, cross, mul, rz, sub, unit
from fin_strips import mojito_strips

HUB = (0, -486, 16)
LENS = (0, 392, 8)
ROOT, LIM, TIP = 103, 550, 650
# Inboard flaperon, outboard elevon. Each has its own hinge, horn and
# through-wing servo. Both panels on one side follow one INAV output.
# Slot start/end, horn station, centre-to-centre rod length, full throw.
PANELS = ((120, 321, 213, 107, 19), (325, 530, 419, 82, 23))
FOAM = 'graphite_foam'
PLASTIC = 'matte_black'
# Packed UVs in 1/8192 units. The grip region gives the moving panels a
# darker, rougher finish than the fixed mouldings. Keep hardware separate.
FINISH_UV = {FOAM: (3175, 2767), PLASTIC: (1340, 6428), 'amber_core': (5860, 7684)}
LIGHTS = {'orange', 'amber_core'}
NAMES = ('lfpv_mojito', 'lfpv_mojito_prop',
         *(f'lfpv_mojito_{group}{piece}_{side}' for group in ('in', 'out')
           for piece in ('', '_arm', '_rod') for side in 'lr'),
         'lfpv_mojito_static')


def encode(name, mesh):
    lights = LIGHTS if name in (NAMES[0], NAMES[-1]) else None
    return common.bake_mesh(name, mesh, packed_uv=FINISH_UV, emission=lights)


def span_edges(x):
    """Low forward sweep and a broad, rounded outer shoulder."""
    if x < 440:
        nose = hermite(16, 36, 32, 0, (x-ROOT)/(440-ROOT))
    elif x < LIM:
        nose = hermite(36, 29, 0, -15, (x-440)/(LIM-440))
    elif x < 625:
        nose = hermite(29, -9, -15*75/(LIM-440), -139.5, (x-LIM)/75)
    else:
        nose = -102+93*sqrt((TIP-x)/25)
    return nose, -362+.39*x+6.5*ramp(x, 565, TIP)


def hinge(x):
    return x, -292.75+.35*abs(x), 4+.018*abs(x)


def linkage_delta(length):
    # Keep the pin on the servo arm clear of the deeper part of the airfoil.
    return 0, sqrt(length**2 - 5**2), 5


def foil(x, front, back, t, side):
    """Cosine camber, slight reflex at the trailing edge and beveled edges
    around the hinge. Hinge pivots lie on a straight axis on each side.
    """
    c = front-back
    _, hy, hz = hinge(x)
    y = front-t*c
    h = (front-hy)/c
    # Once past the outer servo, ease to a constant section through the tip.
    h = h*(1-ramp(x, 535, LIM)) + .82*ramp(x, 535, LIM)
    camber = hz+c*(.012*(sin(pi*t)-sin(pi*h))+.006*(t**5-h**5))
    skin = .53*c*(.2969*sqrt(t)-.126*t-.3516*t*t+.2843*t**3-.097*t**4)
    for lo, hi, *_ in PANELS:
        cut = ramp(x, lo-2, lo)*(1-ramp(x, hi, hi+2))
        skin -= cut * max(0, skin-2.3*abs(y-hy))
    return x, y, camber+side*skin


def section(x, moving=False):
    front, back = span_edges(x)
    h = (front-hinge(x)[1])/(front-back)
    h = h*(1-ramp(x, 535, LIM)) + .82*ramp(x, 535, LIM)
    fixed = [u*h for u in [0, .002, .007, .016, .030, .051, .085, .127, .18,
                           .254, .333, .427, .54, .645, .75, .85, .93, .967,
                           .980, .986, .991, .994, .998]]
    movable = [h+u*(1-h) for u in [.012, .028, .044, .070, .098, .16, .32, .62, .9, 1]]
    if moving:
        samples = movable
    elif any(lo < x < hi for lo, hi, *_ in PANELS):
        samples = fixed
    else:
        samples = fixed + movable
    return [foil(x, front, back, q, side) for side, steps in
            [(1, samples), (-1, samples[::-1] if moving else samples[:0:-1])]
            for q in steps]


def wings(m):
    # Start each saddle just inside the fuselage. Its upper and lower skins
    # follow the hull tangent into the cab, then fair into the root airfoil.
    shoulder = [[] for _ in range(17)]
    root = section(ROOT)
    for i, (end, after) in enumerate(zip(root, section(ROOT+1))):
        q = (16-end[1])/(16-span_edges(ROOT)[1])
        y = 100-508*q
        _, top, bottom = dimensions(y)
        side = top if i <= len(root)//2 else bottom
        z = end[2]+(side-end[2])*(.38*sqrt(max(0, sin(pi*q)))+.11*q)
        first = side_wall(y, z)-.25, y, z
        dy = 1.75*(end[1]-y)
        dz = 1.75*(end[2]-z)
        dx = (side_wall(y+.001*dy, z+.001*dz)-side_wall(y, z))*1000
        for j, ring in enumerate(shoulder):
            ring.append(tuple(hermite(a, b, d, (ROOT-first[0])*(c-b), j/len(shoulder))
                              for a, b, c, d in zip(first, end, after, (dx, dy, dz))))
    stations = {ROOT, 110, 220, 330, 440, 545, LIM}
    for lo, hi, *_ in PANELS:
        stations.update([lo-2, lo-1, lo, hi, hi+1, hi+2])
        stations.update(lo+(hi-lo)*u/9 for u in range(1, 9))
    rings = shoulder + [section(x) for x in sorted(stations)]
    rings += [section(LIM+(TIP-LIM)*sin(pi*j/40)) for j in range(1, 20)]
    half = Mesh()
    shell(half, rings, tip=(TIP, -102, hinge(TIP)[2]), blend=blend_root, color=FOAM)
    mirror(m, half)


# Y, radius, top, bottom. The GT has two push-to-open bays and a more
# elongated battery compartment than the Chupito. The spinner shaft and
# nose inlet are both concentric with the end sections.
BODY = [(-433, 21, 37, -5), (-413, 22, 38, -6), (-365, 25, 38, -10),
        (-278, 32, 39, -20), (-205, 44, 43, -31), (-117, 56, 50, -47),
        (-27, 62, 56, -60), (54, 64, 60, -67), (95, 65, 61, -69),
        (154, 64.5, 60, -68), (209, 62, 57, -64), (278, 55, 51, -54),
        (334, 45, 43, -42), (374, 33, 34, -32), (397, 24, 26, -23)]
HATCHES = ((-173, 21), (32, 274))


def dimensions(y):
    i = next(i for i, sec in enumerate(BODY[1:]) if y <= sec[0])
    dist = BODY[i+1][0] - BODY[i][0]

    def value(k):
        def tangent(j):
            def slope(a):
                return (BODY[a+1][k] - BODY[a][k]) / (BODY[a+1][0] - BODY[a][0])
            if j == 0:
                return slope(0)
            if j == len(BODY)-1:
                return slope(j-1)
            a, b = slope(j-1), slope(j)
            return 2*a*b/(a+b) if a*b > 0 else 0

        return hermite(BODY[i][k], BODY[i+1][k], tangent(i)*dist, tangent(i+1)*dist,
                       (y-BODY[i][0])/dist)

    return value(1), value(2), value(3)


def exponent(y):
    return 1-.21*ramp(y, -250, -40)-.09*ramp(y, 250, 327)


def side_wall(y, z):
    w, top, bottom = dimensions(y)
    p = exponent(y)
    height = (2*z-top-bottom)/(top-bottom)
    return w*max(0, 1-abs(height)**(2/p))**(p*.5)


def blend_root(point, normal):
    x, y, z = point
    if x > 73:
        return normal
    gap = x-side_wall(y, z)
    if gap > 6:
        return normal
    e = .01
    gradient = unit((2*e, side_wall(y-e, z)-side_wall(y+e, z),
                     side_wall(y, z-e)-side_wall(y, z+e)))
    u = ramp(gap, .3, 6)
    return unit(add(mul(gradient, 1-u), mul(normal, u)))


def fuselage(m):
    # Roll the skin in around the open ram-air intake. A separate camera
    # tray sits inside it. The hatch grooves follow the skin curvature.
    stations = {row[0] for row in BODY} | set(range(-430, 397, 8))
    for aft, front in HATCHES:
        for y in (aft, front):
            stations.update(y+d for d in (-7, -4, -2, -1, -.32, .32, 1, 2, 4, 7))
    rings = []

    def ring(y, w, top, bottom, inside=None):
        height = .5*(top-bottom)
        cz = .5*(top+bottom)
        p = exponent(y)
        def curve(v):
            return abs(v)**p * (-1 if v < 0 else 1)
        edge = .71-.105*max(0, 1-(inside or 0)/7)**2 if inside is not None and inside > 0 else .605
        half = [edge*i/10 for i in range(10)]
        half.extend((edge-.028, edge-.008, edge, edge+.008, edge+.028))
        half.extend(edge+(pi-edge)*i/25 for i in range(1, 26))
        points = []
        for a in half + [-q for q in half[-2:0:-1]]:
            inset = 0
            if inside is not None:
                groove = abs(min(inside, (edge-abs(a))*w))
                inset = 1.25*(1-ramp(groove, .36, 1.22))
            points.append(((w-inset)*curve(sin(a)), y, cz+(height-inset)*curve(cos(a))))
        rings.append(points)

    for y in sorted(stations):
        inside = max(min(y-aft, front-y) for aft, front in HATCHES)
        ring(y, *dimensions(y), inside)
    for sec in [(399, 23, 24.5, -21.5), (400, 21.7, 23, -20.2),
                (400, 19.8, 21.2, -18.5), (399, 19, 20.5, -17.7),
                (396, 18.7, 20.5, -17.8), (377, 19.8, 22, -19),
                (352, 21.3, 23, -21), (328, 23, 24, -22)]:
        ring(*sec)
    shell(m, rings, color=FOAM)


def stabilizer(m):
    # The radio fits inside a single swept dorsal fin. A ventral fillet
    # fairs the belly into the motor tube and acts as a tail skid.
    top = [(22, -126, -429, 20), (28, -148, -429, 17), (34, -165, -429, 14),
           (39, -185, -429, 11), (45, -212, -429, 9), (54, -235, -429, 8),
           (73, -260, -429, 7.9), (108, -284, -429, 7.8), (134, -307, -429, 7.7),
           (148, -324, -429, 7.6), (159, -342, -429, 7.4), (167, -359, -429, 7),
           (173, -373, -429, 6.5), (176, -381, -429, 5.8), (178, -389, -427, 4.5)]
    keel = [(-48, -383, -419, 5.5), (-46, -356, -425, 6), (-43, -334, -426, 6.5),
            (-33, -283, -427, 7), (-19, -238, -427, 8), (-9, -221, -427, 10),
            (0, -218, -427, 14), (10, -214, -427, 17)]
    for stations in (top, keel):
        rings = []
        for z, nose, aft, width in stations:
            ring = []
            for i in range(32):
                a = tau*i/32
                t = .5-.5*cos(a)
                ring.append((width*sin(a)*(.69+.61*t), aft+(nose-aft)*t, z))
            rings.append(ring)
        shell(m, rings, color=FOAM)


def hardpoints(m):
    cage = Mesh()
    common.camera(cage)
    m.instance(cage, sub(LENS, common.LENS))
    # Recessed vent and release toggles on both hatches.
    for y in (-92, 47):
        z = dimensions(y)[1]
        m.box((0, y, z-.4), (24, 12, 2.0), BLACK, 2.8)
        m.box((0, y, z+.6), (10, 4, 1.0), BLACK, .9)
    for y in (-46, -40, -34, -28, -22):
        m.box((0, y, dimensions(y)[1]-.4), (32, 2.8, 2.1), BLACK, .9)

    aft = (0, -1, 0)
    # 2826 brushless motor with cooling slots, a taped cup and mounting screws.
    m.lathe((0, -431, 16), [(21, 0), (21.3, 1), (21, 7), (19.8, 8), (19, 9)],
            BLACK, 38, aft)
    m.lathe((0, -439, 16), [(16, 0), (17, 1.5), (17, 4), (13, 5), (13, 10),
                             (17.3, 11), (17.5, 13), (17.5, 28), (17, 30), (14, 32),
                             (8, 33), (7.6, 34)], BLACK, 36, aft)
    for i in range(12):
        a = i*tau/12
        m.cylinder((14*cos(a), -442, 16+14*sin(a)), 1.48, 7, BLACK, 8, aft)
    for i in range(6):
        a = i*tau/6
        axis = (cos(a), 0, sin(a))
        m.cylinder(add((0, -435, 16), mul(axis, 20)), 1.9, 2.1, BLACK, 8, axis)
    m.cylinder((0, -472, 16), 3.8, 19, BLACK, 20, aft)


def pusher():
    # Two glass-filled blades, wider roots, washed-out tips. Sweep only one
    # blade and duplicate it by exactly half a turn about the motor shaft.
    prop = Mesh()
    prop.lathe((0, 0, 0), [(10, -5), (11, -4), (11, 4.4), (10, 5)], BLACK, 28)
    prop.cylinder((0, 0, 4.9), 7, 3.8, BLACK, 6)
    rings = []
    for radius, sweep, width, pitch, thick in [
            (7, 0, 5, 48, 2.5), (14, 0, 7, 44, 2.25), (21, .2, 9, 40, 1.95),
            (31, .7, 10.5, 34, 1.8), (46, 1, 11.5, 29, 1.6), (58, 1, 11, 24, 1.4),
            (72, .2, 9.8, 20, 1.25), (86, -1, 7, 17, 1), (94, -2, 5, 15, .77),
            (99, -2.4, 3, 14, .56), (101.45, -2.6, .45, 14, .41)]:
        c, s = cos(radians(pitch)), sin(radians(pitch))
        rings.append([(radius, sweep + x*width*c - z*thick*s, x*width*s + z*thick*c)
                      for x, z in [(1, 0), (.9, .55), (.32, 1), (-.65, .58), (-1, -.08),
                                   (-.62, -.53), (.24, -.62), (.89, -.32)]])
    blade = Mesh()
    blade.loft(rings, BLACK, caps=True)
    for angle in (0, pi):
        prop.instance(blade, frame=rz(angle))
    return prop


def flap(frame, lo, hi, at, length, _angle):
    leaf = Mesh()
    shell(leaf, [section(lo+3.6+(hi-lo-5.3)*i/11, moving=True) for i in range(12)],
          color=PLASTIC)
    a, b = hinge(lo-1), hinge(hi+1)
    axis = unit(sub(b, a))
    forward = unit(cross(Z, axis))
    axes = axis, forward, cross(axis, forward)
    pin = hinge(at)
    link = linkage_delta(length)
    servo = add(pin, link)
    fixed = Mesh()
    fixed.cable([a, b], 1.35, BLACK, 18)
    front, back = span_edges(at)
    lid = foil(at, front, back, (front-servo[1])/(front-back), -1)
    fixed.box(add(lid, (0, 0, .95)), (19, 31, 3.7), BLACK, 1.4, axes)
    mirror(frame, fixed)
    arm, rod = linkage(leaf, pin, axes, link, wire='white')
    pieces = []
    pivot = Mesh()
    pivot.instance(leaf, mul(pin, -1))
    for part in (pivot, arm, rod):
        pieces.extend((reflected(part), part))
    return pieces


def build():
    frame = Mesh()
    wings(frame)
    fuselage(frame)
    start = len(frame.positions)
    stabilizer(frame)
    mojito_strips(frame, frame.positions[start:])
    hardpoints(frame)
    prop = pusher()
    complete = Mesh()
    parts = []
    for panel in PANELS:
        pieces = flap(frame, *panel)
        parts.extend(pieces)
        _, _, at, length, _ = panel
        for i, mesh in enumerate(pieces):
            pivot = hinge((-1 if i%2 == 0 else 1)*at)
            offset = [(0, 0, 0), linkage_delta(length), LEVER][i//2]
            complete.instance(mesh, add(pivot, offset))
    complete.instance(frame)
    complete.instance(prop, HUB, PUSHER_AXES)
    return frame, prop, *parts, complete


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True)
    out = parser.parse_args().out
    out.mkdir(parents=True, exist_ok=True)
    for name, mesh in zip(NAMES, build(), strict=True):
        data = encode(name, mesh)
        (out / (name + '.mesh')).write_bytes(data)
        layout = int.from_bytes(hashlib.blake2b(data, digest_size=7).digest(), 'little') << 8
        print(name, len(mesh.positions), 'vertices', len(mesh.faces), 'triangles',
              f'layout {layout:#018x}', hashlib.sha256(data).hexdigest())
