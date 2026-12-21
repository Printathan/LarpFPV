"""ERA five-inch freestyle quad, in mm. X right, Y forward, Z up from skids.

Original profiles drawn from product photos and the side elevation at
https://itsfpv.de/en-int/products/era. The 225 mm diagonal, plate thicknesses,
stack and motor pitches are specified. The X/Y split and other dimensions
are visual estimates. Propellers, nuts and the optional action camera are
separate parts.
"""
from math import atan2, cos, dist, pi, radians, sin, tau
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'whoops'))
from geometry import IDENTITY, Mesh, X, Y, Z, add, local, mul, rz, unit


MOTORS = tuple((x, y, 30.) for y in (67.5, -67.5) for x in (-90., 90.))
CAMERA_MOUNT = (0., 55., 35.)
ARM_BOTTOM, ARM_TOP = 4.5, 10.5
DECK = ARM_TOP + 2 + 20 + 2
CARBON, POLYMER, STEEL = 'dark', 'black', 'lavender'
ACCENT = 'red'
SIDE = (Y, Z, X)
FRONT = (X, Z, (0, -1, 0))


def _rounded(x, y, w, h, r, n=2):
    return [(x + a*(w*.5-r) + r*cos(t), y + b*(h*.5-r) + r*sin(t))
            for k, (a, b) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1)))
            for i in range(n+1) for t in [(k + i/n)*pi/2]]


def _circle(x, y, r, n=10):
    return [(x + r*cos(tau*i/n), y + r*sin(tau*i/n)) for i in range(n)]


def _mirror(half):
    """Trace the right edge from aft to front and return along the left."""
    return half + [(-x, y) for x, y in reversed(half)]


def _turn(a, b, c):
    return (b[0]-a[0])*(c[1]-a[1]) - (b[1]-a[1])*(c[0]-a[0])


def _inset(loop, distance):
    """Meet the parallels of adjacent edges to form the machined chamfer."""
    if not distance:
        return loop
    left = [((a[1]-b[1])/dist(a, b), (b[0]-a[0])/dist(a, b))
            for a, b in zip(loop, loop[1:]+loop[:1])]
    result = []
    for i, (x, y) in enumerate(loop):
        a, b = left[i-1], left[i]
        k = distance / (1 + a[0]*b[0] + a[1]*b[1])
        result.append((x+k*(a[0]+b[0]), y+k*(a[1]+b[1])))
    return result


def _triangulate(outline, holes):
    """Join interior cutouts to their nearest edge vertices for ear clipping.

    All the openings on these parts are separated and have clear approaches
    at their nearest pair. The two copies of a bridge use the same vertices.
    """
    path = outline[:]
    pending = list(holes)
    while pending:
        _, i, j, k = min((dist(a, b), i, j, k)
                         for k, loop in enumerate(pending)
                         for i, a in enumerate(path) for j, b in enumerate(loop))
        hole = pending.pop(k)
        path[i+1:i+1] = hole[j:] + hole[:j+1] + [path[i]]
    while len(path) > 2:
        for i, b in enumerate(path):
            a, c = path[i-1], path[(i+1) % len(path)]
            if _turn(a, b, c) < 1e-7:
                continue
            if any(_turn(a, b, p) >= -1e-8 and _turn(b, c, p) >= -1e-8
                   and _turn(c, a, p) >= -1e-8 for p in path if p not in (a, b, c)):
                continue
            yield a, b, c
            path.pop(i)
            break
        else:
            raise ValueError(f'Crossed outline or bevel around {path[:4]}')


def _plate(m, shape, lo, hi, color, bevel=.2, *, holes=(), frame=IDENTITY,
           edge=None, smooth=True):
    """Cut an irregular sheet with real openings. Use a local frame for side parts."""
    def xyz(p, z):
        return local(frame, p[0], p[1], z)

    contours = []
    for i, loop in enumerate([shape, *holes]):
        area = sum(_turn((0, 0), p, q) for p, q in zip(loop, loop[1:]+loop[:1]))
        if (area < 0) != bool(i):
            loop = list(reversed(loop))
        rim = _inset(loop, bevel)
        contours.append(rim)
        levels = [(rim, lo), (rim, hi)]
        if bevel:
            levels[1:1] = [(loop, lo+bevel), (loop, hi-bevel)]
        m.loft([[xyz(p, z) for p in pts] for pts, z in levels],
               edge or color, smooth=smooth)
    indices = {p: i for i, p in enumerate(p for loop in contours for p in loop)}
    tris = [tuple(indices[p] for p in tri) for tri in _triangulate(contours[0], contours[1:])]
    for z, sign in ((lo, -1), (hi, 1)):
        start = len(m.positions)
        m.positions.extend(xyz(p, z) for p in indices)
        m.normals.extend([mul(frame[2], sign)]*len(indices))
        m.colors.extend([color]*len(indices))
        m.faces.extend(tuple(start+i for i in tri[::sign]) for tri in tris)


def _screw(m, center, axis=Z, radius=2.65, finish=STEEL):
    """Low button head with a recessed hex socket, center on seating face."""
    r = radius
    # A hexagonal socket and floor slightly below the annular rim.
    m.lathe(center, [(r, -.08), (r, r*.27), (r*.73, r*.54), (r*.55, r*.54),
                     (r*.49, r*.30)], [finish]*3 + [POLYMER], 9, axis)
    m.cylinder(add(center, mul(axis, r*.27)), r*.48, r*.08, POLYMER, 6, axis)


def _arm(hand=1):
    """Single 6 mm arm, looking out along +X from the centre interlock."""
    m = Mesh()
    # The three fingers extend beyond the 29.3 mm bell in the outward directions.
    half = [(8.1, 2.1), (10.9, 5.1), (29.4, 7.65), (32.5, 7.7),
            (56, 6.1), (79, 5.04), (90.2, 4.84), (95, 5.6),
            (98.9, 7.6), (103.25, 10.9), (106.4, 12.34), (109.1, 12),
            (112., 10.88), (114.4, 10.95), (122.7, 14.4),
            (124.6, 14.65), (126.4, 13.9), (127.32, 12.2), (126.97, 10.2),
            (125.7, 7.66), (126.06, 5.84), (128.65, 3.6), (131.45, 2.85),
            (132.4, 1.52)]
    slot = [(12.8, -1.48), (22.5, -2.32), (23.7, -1.75), (23.7, 1.75),
            (22.5, 2.32), (12.8, 1.48), (12.05, .94), (12.05, -.94)]
    _plate(m, half + [(x, -y) for x, y in reversed(half)], ARM_BOTTOM, ARM_TOP,
           CARBON, .23, holes=[slot, _circle(112.5, 0, 2.35)], edge=POLYMER)

    # Three motor phases run inside a stepped nylon channel. Leave the ends
    # visible between the strain relief, cable wrap and the motor foot.
    for j, pad_y in enumerate((3.85, 7.4, 10.95)):
        # Project the ESC's side pads into each mirrored arm's local axes.
        u = .8*17.09 + .6*pad_y
        v = hand*(.8*pad_y - .6*17.09)
        y = hand*(j-1)*1.82
        m.cable([(u, v, 17.91), (u+1.68, v, 18.45), (25.63, .7*v+.3*y, 17.89),
                 (30, .26*v+.74*y, 15.85), (34.76, y, 12.53), (38.64, y, 11.55),
                 (94, y, 11.55), (99, y, 11.95), (103, y, 13.25),
                 (106, y, 13.4)], .88, POLYMER, 6)

    def cover(w, z0, z1, z2):
        return _mirror([(w, z0), (w, z1), (3.72, z1), (3.52, z2-.36), (3.1, z2)]) + [
            (-w+.65, z0), (-w+.65, z1-.65), (-3.2, z1-.65),
            (-2.9, z2-.64), (2.9, z2-.64), (3.2, z1-.65),
            (w-.65, z1-.65), (w-.65, z0)]
    # One tapered channel. Both ends remain open, with a continuous wall
    # between the inner and outer faces of the moulding.
    profiles = [cover(w, 5.88, 11.35, 13.3) for w in (7.67, 6.36, 5.89, 6.38)]
    paths = [[(x, y, z) for y, z in shape]
             for x, shape in zip((40, 66, 87, 95), profiles)]
    m.loft(paths, POLYMER, smooth=False)
    for end, normal in ((0, -1), (-1, 1)):
        x = paths[end][0][0]
        for tri in _triangulate(profiles[end], ()):
            m.plate([(x, y, z) for y, z in tri[::normal]], POLYMER)
    wrap = [(-6.25, 3.8), (6.25, 3.8), (7.04, 4.65), (7.04, 11.26),
            (6., 12.37), (3.7, 13.9), (-3.7, 13.9), (-6, 12.37),
            (-7.04, 11.26), (-7.04, 4.65)]
    _plate(m, wrap, 59, 75, CARBON, .3, frame=SIDE)
    for x in (59.4, 60.25, 73.75, 74.6):
        _plate(m, [(y*1.017, (z-9)*1.03+9) for y, z in wrap],
               x-.21, x+.21, POLYMER, 0, frame=SIDE)
    return m


def _motor():
    """A ventilated bell on exposed copper windings above a five-hole skid."""
    m = Mesh()
    # Mounting screws are on a 16 x 16 mm square. The projecting keel lands
    # before the fasteners. End tapers clear the three carbon fingers.
    top = [(14.15, 1.4), (13.05, 5.2), (12.2, 7.1), (11.45, 10.62),
           (8.76, 12.02), (6.45, 11.95), (3.55, 10.1), (1.6, 9.34)]
    end = top + [(-x, y) for x, y in reversed(top)]
    bolts = [(x, y) for x in (-8, 8) for y in (-8, 8)]
    _plate(m, end + [(x, -y) for x, y in reversed(end)], 2.77, ARM_BOTTOM,
           POLYMER, .24, holes=[_circle(x, y, 2.93, 8) for x, y in bolts]
           + [_circle(0, 0, 2.58)])
    rail = [(2.3, 0), (5.8, 0), (11.8, 1.45), (13.88, 2.87), (12.5, 3.44),
            (-12.5, 3.44), (-13.6, 2.86), (-6.2, 1.65)]
    for y in (-3.56, 3.56):
        _plate(m, rail, -y-1.05, -y+1.05, POLYMER, .21, frame=FRONT, smooth=False)
    for x, y in bolts:
        _screw(m, (x, y, 4.31), (0, 0, -1), 2.56)
    m.cylinder((0, 0, 4.9), 1.91, 5.8, POLYMER)

    # 2306.5 1750KV, 12N14P and a 29.3 mm maximum bell diameter.
    # https://itsfpv.de/en-de/products/its2306-5-1750kv-motor
    hub = (0, 0, ARM_TOP)
    foot = [(8.97, 10.21), (6.95, 10.35), (3.04, 8.14), (0, 7.5),
            (-3.04, 8.14), (-6.95, 10.35), (-8.97, 10.21)]
    outline = [local(rz(k*pi/2), x, y, 0)[:2] for k in range(4) for x, y in foot]
    _plate(m, outline, ARM_TOP, 12.94, 'olive', .25)
    m.cylinder((0, 0, 12.63), 7.07, 10.52, POLYMER, 16)

    # Copper loops over twelve teeth show through the lower gap and vents.
    coil = Mesh()
    coil.loft([[(x, y, z) for x, y in [(5.16, -.94), (r-.6, -2.19),
               (r, -1.43), (r, 1.43), (r-.6, 2.19), (5.16, .94)]]
               for z, r in ((13, 10.64), (14.83, 11.5), (21.33, 11.5),
                            (23.22, 10.47))],
              ['orange', 'wood', 'orange'], caps=True)
    for i in range(12):
        m.instance(coil, frame=rz(i*tau/12))

    # Slight barrel curve, shoulder and annular vent rim. The rotor supplies
    # the nut and 5 mm shaft. Keep every seat exactly 3 mm below the hub.
    ring = [(12.77, 5.01), (13.92, 5.01), (14.27, 5.46), (14.52, 7.28),
            (14.65, 10), (14.52, 12.72), (14.26, 14.47), (13.96, 14.78),
            (13.32, 14.91), (12.77, 5.01)]
    m.lathe(hub, ring, ['olive']*8 + [POLYMER], 40, caps=False)
    m.lathe(hub, [(4.66, 11.47), (5.69, 13.76), (5.35, 15.89),
                  (4.62, 16.5)], [POLYMER, 'olive', 'olive'], 22)
    # Forked spokes give alternating small triangular and large radial vents.
    vane = Mesh()
    fork = [(4.77, -.73), (9.03, -.72), (13.24, -2.34), (13.59, -1.65),
            (10.98, -.41), (10.98, .41), (13.59, 1.65), (13.24, 2.34),
            (9.03, .72), (4.77, .73)]
    _plate(vane, fork, 23.98, 25.21, 'olive', .12)
    # The press slopes down from the prop seat towards the outer rim.
    for i, (x, y, z) in enumerate(vane.positions):
        vane.positions[i] = x, y, z + .121*(13.45-x)
        u, v, w = vane.normals[i]
        vane.normals[i] = unit((u+.121*w, v, w))
    for k in range(14):
        m.instance(vane, frame=rz(k*tau/14))
    _marking(m)
    return m


def _marking(m):
    """Original curved numeric stencils on the outward face, without logos."""
    # The small print uses the same outlines as the stator designation.
    glyphs = {
        '2': [(0, 5), (5, 5), (5, 2), (1, 2), (1, 1), (5, 1),
              (5, 0), (0, 0), (0, 3), (4, 3), (4, 4), (0, 4)],
        '3': [(0, 5), (5, 5), (5, 0), (0, 0), (0, 1), (4, 1),
              (4, 2), (1, 2), (1, 3), (4, 3), (4, 4), (0, 4)],
        '0': [(0, .74), (.63, 0), (4.37, 0), (5, .74), (5, 4.26),
              (4.37, 5), (.63, 5), (0, 4.26)],
        '6': [(0, 4), (1, 5), (4.82, 5), (4.82, 4), (1, 4), (1, 3),
              (4.27, 3), (5, 2.24), (5, .73), (4.22, 0), (0, 0)],
        '.': [(3, 0), (5, 0), (5, 1.2), (3, 1.2)],
        '5': [(0, 5), (5, 5), (5, 4), (1, 4), (1, 3), (5, 3), (5, 0),
              (0, 0), (0, 1), (4, 1), (4, 2), (0, 2)],
        '1': [(0, 4), (2, 5), (3.6, 5), (3.6, 0), (2, 0), (2, 3.8), (0, 3.25)],
        '7': [(0, 5), (5, 5), (2.22, 0), (.73, 0), (3.1, 4), (0, 4)],
        'K': [(0, 0), (0, 5), (1.12, 5), (1.12, 3), (3.4, 5), (5, 5),
              (2.13, 2.48), (5, 0), (3.36, 0), (1.12, 2), (1.12, 0)],
        'V': [(0, 5), (1.26, 5), (2.5, 1.45), (3.74, 5), (5, 5), (3.15, 0), (1.85, 0)],
    }
    # Bend each label onto the barrel so its ends follow the outer surface.
    for text, start, base, w, h, tilt, tag in [
            ('2306.5', -7.86, 19.82, .49, .49, .10, 'white'),
            ('KV1750', .14, 17.83, .199, .254, 0, STEEL)]:
        pos = start
        for ch in text:
            if ch == '.':
                pos -= w*3.23
            glyph = Mesh()
            holes = []
            if ch in '06':
                t = 4 if ch == '0' else 2
                holes = [[(1, 1), (1, t), (4, t), (4, 1)]]
            _plate(glyph, glyphs[ch], -.26, .068, tag, 0, holes=holes, smooth=False)
            for i, (x, y, depth) in enumerate(glyph.positions):
                angle = (pos+w*x+tilt*y)/14.65
                z = base + h*y
                r = 14.65 - abs(z-20.5)*.13/2.72 + depth
                glyph.positions[i] = r*cos(angle), r*sin(angle), z
                u, v, q = glyph.normals[i]
                glyph.normals[i] = local(rz(angle), *unit((q, u, v-tilt*u/h)))
            m.instance(glyph)
            pos += 6.15*w


def _chassis(m):
    # Split deck. The thicker forward plate sits *below* the arms, the
    # rear plate with the electronics sits above them.
    front = _mirror([(5.6, -17.2), (12.4, -18.6), (18.2, -21.5), (24., -22.7),
                     (27.6, -21.), (29., -18.8), (28.06, -14.8), (23.47, -7.6),
                     (22.4, -.16), (23.65, 7.8), (28.35, 15.2), (29, 18.34),
                     (27.9, 21.17), (22.73, 24.56), (19.54, 27.65), (17.34, 33.17),
                     (15.76, 46), (15.68, 60.4), (14.68, 63.11), (11.75, 64.26)])
    vents = [[(-5.27, 51.65), (-4.08, 50.2), (4.08, 49.4), (5.14, 50.76),
              (1.48, 55.43), (-1.6, 55.43)]]
    for s in (-1, 1):
        vents.append([(s*x, y) for x, y in [(4.42, 31.16), (8.92, 31.16),
                      (8.3, 42.4), (6.02, 43.8), (4.16, 42.7), (3.51, 32.1)]])
    _plate(m, front, 2, ARM_BOTTOM, CARBON, .28, holes=vents, edge=POLYMER)
    rear = _mirror([(4, -62.62), (8, -63.76), (11, -66), (15.67, -66.2),
                    (19.26, -64.22), (19.82, -60.68), (19.12, -56.3),
                    (18.78, -31), (20.32, -27.4), (26.74, -22.36),
                    (28.65, -19.6), (28.47, -15.28), (24.37, -8.25),
                    (22.88, -2.4), (22.94, 3.72), (24.91, 10.22), (28.4, 15),
                    (28.5, 19.8), (26.89, 22.35), (23.8, 23.48), (19.64, 22.4),
                    (13.7, 19.7), (6.5, 18.9)])
    cuts = [[(s*x, y) for x, y in [(4, -53), (11.8, -50.47), (12., -39.1),
             (7.67, -39.1), (3.75, -43), (2.86, -51.88)]] for s in (-1, 1)]
    cuts.append([(-5.4, -35.6), (5.4, -35.6), (3.7, -30), (0, -28), (-3.7, -30)])
    _plate(m, rear, ARM_TOP, ARM_TOP+2, CARBON, .27, holes=cuts, edge=POLYMER)

    # Key between the four arms with a red compression layer, tensioned by
    # the centre screw. The arm shoulders each have a single press nut.
    key = _mirror([(4.05, -13.9), (5.42, -12.63), (5.55, -10.45), (4.32, -7.56),
                   (4.3, -5.75), (6.9, -3.55), (10.4, -2.8), (12.83, -3.7),
                   (13.76, -2.7), (13.76, 2.7), (12.83, 3.7), (10.4, 2.8),
                   (6.9, 3.55), (4.3, 5.75), (4.32, 7.56), (5.55, 10.45),
                   (5.42, 12.63), (4.05, 13.9)])
    _plate(m, key, ARM_BOTTOM, ARM_TOP, CARBON, .28)
    _plate(m, [(x*1.017, y*1.017) for x, y in key], 6.75, 8.25, ACCENT, 0)
    for x, y in [(0, 0)] + [(s*24, t*18) for s in (-1, 1) for t in (-1, 1)]:
        _screw(m, (x, y, 2), (0, 0, -1), 2.75, CARBON)
        m.lathe((x, y, ARM_TOP+1.86), [(2.93, 0), (2.93, .75),
                (2.37, 1.1), (1.35, 1.1), (1.05, .55)], [STEEL]*3+[POLYMER], 10)

    roof = _mirror([(11.62, -66.6), (16.65, -65.4), (19.1, -62.25), (18.62, -57.34),
                    (16.03, -52.51), (15.2, -48.5), (15.2, -31.43),
                    (18.6, -26.34), (18.27, -22.39), (15.14, -18.2),
                    (15.14, 18.52), (17, 24.72), (17, 30.25), (15.8, 32.68)])
    _plate(m, roof, DECK-2, DECK, CARBON, .21, holes=[
        _rounded(x, -58, 6, 7.2, 1.5) for x in (-6, 6)], edge=POLYMER)
    for x in (-15.5, 15.5):
        for y in (-61.45, -25):
            m.lathe((x, y, ARM_TOP+2), [(2.6, 0), (2.6, .81), (2.37, 1.2),
                    (2.37, 18.8), (2.6, 19.26), (2.6, 20)],
                    ['grey', CARBON, POLYMER, CARBON, 'grey'], 10)
            _screw(m, (x, y, ARM_TOP), (0, 0, -1), 2.36)
            _screw(m, (x, y, DECK), Z, 2.24, CARBON)
    m.box((0, -13.15, DECK+.86), (29.5, 81.34, 1.72), POLYMER, 2.73)


def _electronics(m):
    # 30.5 mm isolation stack. ESC on bottom with exposed motor pads, flight
    # controller above with a USB receptacle and a row of peripheral sockets.
    for x in (-15.25, 15.25):
        for y in (-15.25, 15.25):
            m.cylinder((x, y, 12.31), 1.42, 18.68, STEEL, 8)
            for z in (14.21, 21.76):
                m.cylinder((x, y, z), 2.38, 5.91, POLYMER, 10)
            m.cylinder((x, y, 27.61), 2.8, 1.18, ACCENT, 10)
            m.cylinder((x, y, 28.76), 2.63, 1.68, 'grey', 6)
    for z in (16.9, 24.35):
        m.box((0, 0, z), (37.5, 37.5, 1.5), CARBON, 2.22)
    for s in (-1, 1):
        for t in (-1, 1):
            for j in range(3):
                a = 3.85 + 3.55*j
                m.box((17.09*s, t*a, 17.79), (3.8, 2.54, .42), 'orange')
                m.box((12.83*s, t*a, 18.53), (4.1, 2.54, 1.95), POLYMER)
            m.cylinder((8.6*s, 11.64*t, 25.05), 2.16, 2.5, 'grey', 8)
        m.box((s*7.2, 16.2, 26.65), (8.24, 5, 3.18), 'white', .6)
        m.box((s*7.2, 18.58, 26.8), (7.19, .52, 1.98), POLYMER)
        for j in range(4):
            m.box((s*7.2-2.6+j*1.73, 18.8, 26.8), (.5, .45, 1.1), 'orange')
    m.box((0, 0, 26.09), (12.8, 12.8, 2.22), POLYMER, .63, frame=rz(pi/4))
    m.box((16.7, -.5, 26.94), (9.12, 3.72, 6.18), STEEL, .8, SIDE)
    m.box((19.78, -.5, 26.94), (7.66, 2.61, .35), POLYMER, .65, SIDE)
    m.box((19.97, -.5, 26.94), (5.41, .68, .18), CARBON, frame=SIDE)
    m.box((-16.91, 0, 26.2), (4.61, 11.3, 2.65), POLYMER)
    m.box((-19.18, 5.21, 25.61), (.5, 1.78, 1.25), 'light_teal')
    # Shielded video unit on the other deck. Recessed heatsink, side vents,
    # and four fasteners on a 25.5 mm square.
    m.box((0, -43.2, 20.3), (32.3, 30.6, 13.76), POLYMER, 2.37)
    m.box((0, -43.2, 27.55), (31.14, 29.76, 1.24), CARBON, 2.37)
    for s in (-1, 1):
        for t in (-1, 1):
            x, y = s*12.75, -43.2+t*12.75
            _screw(m, (x, y, 28.1), Z, 1.78, 'grey')
            _screw(m, (x, y, ARM_TOP), (0, 0, -1), 1.87, CARBON)
        for j in range(8):
            m.beam((16.15*s, -54.1+j*2.78, 17.38),
                   (16.15*s, -50.33+j*2.78, 23.1), .65, 1.05, CARBON)
    for j in (-2, -1, 0, 1, 2):
        m.box((j*4.07, -43, 28.65), (1.86, 20, 1.2), POLYMER)
    m.cable([(0, -14, 20), (0, -23, 21), (0, -31, 18.85)], 1.98, POLYMER, 8)



def _camera(m, cage):
    """Moulded nylon cage with a recessed two-screw camera pivot on each cheek."""
    cheek = [(27, 17.5), (28.2, 10.2), (31., 6.26), (35.6, 4.32),
             (61.1, 4.32), (65.4, 6.24), (66.5, 9.57), (66.2, 13.1),
             (61.54, 26.6), (61.75, 31.22), (60.8, 34.18), (58.1, 35),
             (40.5, 35), (37.4, 34.5), (32.8, 31.96), (29, 31.96), (27, 29.9)]
    inset = [(38.8, 19.36), (40.08, 15.71), (43.76, 12.53), (51.4, 11.49),
             (53.8, 12.3), (55.4, 15.22), (54.83, 19.4), (53, 23.01),
             (51.52, 24.31), (45.57, 25.1), (41.43, 24.2), (39.2, 22.58)]
    for s in (-1, 1):
        axis = mul(X, s)
        _plate(m, cheek, *sorted((s*10.38, s*15.92)), cage, .82, holes=[inset], frame=SIDE)
        _plate(m, inset, *sorted((s*9.06, s*15.03)), POLYMER, .25, frame=SIDE)
        for y, z in ((45.97, 21.4), (48.59, 15.76)):
            _screw(m, (s*15, y, z), axis, 1.95)
        _screw(m, (s*15.78, 32.79, 11.88), axis, 2.65, CARBON)
        m.cylinder((s*15.78, 48, 31.81), 2.98, .24, cage, 12, axis)
        _screw(m, (s*15.97, 48, 31.81), axis, 2.24, CARBON)
        _screw(m, (s*12.94, 29.31, DECK), Z, 2.3, CARBON)
    # Wrap the lower lip around the edge of the front plate and protect the
    # lens with a separate upper brow. The action camera sits on the flat roof.
    _plate(m, _rounded(0, 62.68, 31.8, 9.12, 3.83, 4), ARM_BOTTOM, 7.91, cage, .85)
    _plate(m, _rounded(0, 63.5, 33.94, 11.4, 4.86, 4), 2.2, 6.42, cage, .8)
    _plate(m, _rounded(0, 63.7, 32.18, 10.95, 4.55, 4), 7.34, 9.44, cage, .64)
    _plate(m, _rounded(0, 48.48, 31.57, 31.62, 3.08, 4), 30.6, 33.87,
           cage, .72)
    _plate(m, _rounded(0, 60.24, 33.48, 10.65, 4.3, 4), 29.61, 32.26, cage, .81)
    # The empty frame has a raised receiver with a dark keyed socket.
    _plate(m, _rounded(0, 54.5, 22.1, 23, 2.5, 3), 33.5, CAMERA_MOUNT[2], cage, .42,
           holes=[_rounded(0, 54.4, 11.52, 14, 1.61)])
    m.box((0, 54.4, 33.86), (11.78, 14.26, .41), POLYMER, 1.5)
    for x in (-9.65, 0, 9.65):
        _screw(m, (x, 60.58, 2), (0, 0, -1), 2.48)

    # Independent FPV camera angle, free to differ from the Nano cradle.
    angle = radians(25)
    lens = Mesh()
    lens.box((0, -.85, 0), (20, 11.8, 17.72), POLYMER, 1.84)
    lens.box((0, 4.34, 0), (19.62, 19.52, 4.68), CARBON, 3.7, FRONT)
    lens.lathe((0, 0, 0), [(9.44, 5.53), (9.72, 7.51), (9.72, 9.7),
               (9.26, 10.47), (8.88, 10.47), (8.88, 11.49), (9.46, 11.75),
               (9.46, 12.6), (8.9, 13.15), (7.59, 13.15), (7.38, 12.92),
               (6.47, 12.92), (6.47, 12.54)], [POLYMER, CARBON, POLYMER,
               'grey', POLYMER, CARBON, 'grey', CARBON, POLYMER, 'grey', CARBON, POLYMER],
               28, Y)
    lens.lathe((0, 0, 0), [(6.49, 12.47), (5.96, 12.85), (5.51, 13.36),
               (4.84, 13.78), (3.58, 14.17), (2.74, 14.31)],
               ['blue', POLYMER, CARBON, POLYMER, 'teal'], 24, Y)
    lens.cylinder((0, 14.27, 0), 2.47, .12, POLYMER, 22, Y)
    lens.cylinder((-1.83, 14.26, 1.65), .75, .19, 'white', 10, Y)
    lens.cylinder((2.81, 13.86, -2.14), .57, .36, 'light_teal', 8, Y)
    m.instance(lens, (0, 50.78, 15.43), (X, (0, cos(angle), sin(angle)),
                                        (0, -sin(angle), cos(angle))))
    m.bend([(0, 46, 13), (2, 34, 14), (4, 23, 23), (1.1, 17, 23)], 1.34, POLYMER)

    # The small tilted dipole on the left cheek is independent of the video aerial.
    tilt = (0, -sin(angle), cos(angle))
    origin = (-18.02, 34.2, 21.77)
    m.box(origin, (5.78, 9.7, 12.67), POLYMER, 1.75,
          frame=(X, (0, cos(angle), sin(angle)), tilt))
    m.cylinder(add(origin, mul(tilt, -16)), .67, 32, POLYMER, 8, tilt)
    for s in (-1, 1):
        m.lathe(origin, [(1.02, 14.6), (1.51, 15.35), (1.51, 20.58),
                (1.21, 21.23), (.5, 21.54)], POLYMER, 9, mul(tilt, s))


def _video_antenna(m):
    """Rear TPU lead guide and tilted capped video aerial."""
    m.box((0, -64, 22.52), (28.61, 7.68, 10.8), POLYMER, 1.86)
    for x in (-14.6, 14.6):
        m.cylinder((x, -61.44, 16.47), 3.79, 11.48, POLYMER, 12)
    mast = Mesh()
    mast.lathe((0, 0, 0), [(5.74, -2.15), (5.74, 5.94), (4.4, 7.89),
               (4.4, 12), (3.18, 12.7), (2.28, 13.13)], POLYMER, 16)
    mast.cylinder((0, 0, 12.56), 2.07, 26.46, CARBON, 14)
    mast.lathe((0, 0, 36), [(3.28, 0), (3.28, 2.57), (4.74, 3.42),
               (7.89, 4.95), (8.67, 5.72), (8.67, 6.71), (8.48, 7.09),
               (8.48, 20.5), (8.22, 21.41), (7.36, 21.97), (5.8, 22.27)],
               [POLYMER, CARBON, POLYMER, CARBON, 'grey', POLYMER, POLYMER,
                CARBON, POLYMER, CARBON], 24)
    for i in range(4):
        axes = rz(tau*i/4)
        mast.box(local(axes, 8.46, 0, 53.78), (.31, .91, 5.59), CARBON, frame=axes)
    angle = radians(25)
    m.instance(mast, (0, -66, 22.67),
               (X, (0, cos(angle), sin(angle)), (0, -sin(angle), cos(angle))))


def _pack(m):
    """Six-cell 76 x 36 x 34 mm pack with folded ends and two webbing straps."""
    # Rounded shrink film pulled in over the folded silver pouches at each end.
    center = DECK + 1.72 + 17
    m.loft([[(x, y, z) for x, z in _rounded(0, center, 36-2*b, 34-2*b, 3.72-b, 3)]
            for y, b in [(24, 2.1), (23.69, 1.07), (22.44, .23), (20.88, 0),
                         (-48.88, 0), (-50.44, .23), (-51.69, 1.07), (-52, 2.1)]],
           ['grey', CARBON, CARBON, 'grey', CARBON, CARBON, 'grey'], caps=True)
    for y in (23.9, -51.9):
        for i in range(6):
            m.box((0, y, center-11.7+4.68*i), (29.4, 4.22, .84),
                  STEEL if i % 2 else 'grey', 1.75, FRONT)
        m.box((0, y, center-1.5), (11.46, 1.4, 29.05), POLYMER, .54)
    # The graphics and 6S callout use filled polygons, no fonts or logos.
    for s in (-1, 1):
        m.box((18.03*s, -11, center), (29.76, 24.32, .24), POLYMER, 1.91, SIDE)
        for y, finish, w in [(-23.33, ACCENT, 6.15), (-15.64, 'white', 1.81),
                             (-12.03, ACCENT, 1.24)]:
            _plate(m, [(y, 42.78), (y+w, 42.78), (y+w+8.01, 63.64), (y+8.01, 63.64)],
                   *sorted((s*18.09, s*18.27)), finish, 0, frame=SIDE)
        for i in range(4):
            m.box((18.17*s, 1.24, 43.68+2.04*i), (2.68, .91, .19),
                  'white', frame=SIDE)
    m.box((0, -10.9, center+17.04), (26.84, 30.6, .18), POLYMER, 2.07)
    six = [(-8.53, -1.74), (-7.3, 2.62), (-5.8, 3.72), (-1.23, 3.72), (-1.69, 2.34),
           (-5.64, 2.34), (-5.98, 1.11), (-2.1, 1.11), (-1.47, .4), (-2.63, -3.23),
           (-3.38, -3.84), (-7.93, -3.84), (-8.74, -3.04)]
    letter_s = [(0, -2.37), (4.15, -2.37), (4.72, -.73), (1.02, -.73), (.32, .15),
            (1.26, 3.2), (1.97, 3.72), (7.21, 3.72), (6.82, 2.34),
            (2.87, 2.34), (2.48, .96), (6.28, .96), (6.79, .37), (5.64, -3.26),
            (4.85, -3.84), (-.45, -3.84)]
    _plate(m, six, 70.29, 70.48, 'white', 0, holes=[
        [(-6.53, -.51), (-3.97, -.51), (-4.51, -2.33), (-7.01, -2.33)]])
    _plate(m, letter_s, 70.29, 70.48, ACCENT, 0)
    for y, s in [(13.87, -1), (-35.86, 1)]:
        web = _rounded(0, 51.39, 39.12, 40.62, 5.35, 3)
        bore = _rounded(0, 51.39, 36.02, 37.76, 3.91, 3)
        _plate(m, web, -y-7.35, -y+7.35, POLYMER, .29, holes=[bore], frame=FRONT)
        # Doubled tail of the webbing, textile border, stitches and buckle.
        _plate(m, _rounded(-1.75*s, y, 29.4, 13.72, 2.1, 3), 71.5, 72.81, CARBON, .38)
        _plate(m, _rounded(-1.75*s, y, 26.2, 10.58, 1.44), 72.68, 72.99, POLYMER, .12)
        for t in (-1, 1):
            for j in range(8):
                m.box((-1.75*s-10.5+3*j, y+t*5.76, 72.83), (1.82, .39, .18), 'grey')
        for i in range(3):
            x = i*4.52-6.33-1.75*s
            _plate(m, [(x, y-3.2), (x+2.33, y-3.2), (x+5.71, y+3.2),
                       (x+3.38, y+3.2)], 72.94, 73.12,
                   ACCENT if i == 0 else 'white', 0)
        _plate(m, _rounded(y, 47.96, 18.36, 10.67, 2.98, 3),
               *sorted((s*19.46, s*21.61)), CARBON, .36, frame=SIDE,
               holes=[_rounded(y, 47.96, 14.89, 7.32, 1.83)])
        m.cylinder((s*20.51, y-7.69, 48.82), .93, 15.38, 'grey', 8, Y)


def _power(m):
    """Mated XT60, two routed power pairs and the stowed balance connector."""
    for s in (-1, 1):
        y = -13.41+s*3.73
        tag = ACCENT if s > 0 else POLYMER
        m.cable([(15.5, y, 16), (19.87, y, 17.56), (23.93, y, 22.2),
                 (24.17, y, 32.56), (23.8, y, 57.56), (23.46, y, 67.46),
                 (21.71, y, 72.85), (18.41, y, 75.33), (14.21, y, 76.19),
                 (11.22, y, 76.19)], 1.78, tag, 9)
        m.cable([(-7.4+s*3.47, -51.52, 61), (-7.4+s*3.47, -56.6, 63),
                 (-8.5+s*3.48, -59.06, 68.31), (-13+s*3.86, -57.61, 73.44),
                 (-18.2+s*2.65, -51.87, 76.37), (-20.4+s*2.17, -41, 77.19),
                 (-20.64+s*2.13, y-8.15, 76.92), (-19.43+s*1.08, y-3.06, 76.66),
                 (-16.36, y, 76.19), (-11.22, y, 76.19)], 1.78, tag, 9)
        for t in (-1, 1):
            m.cylinder((11.6*t, y, 76.19), 2.4, 2.28, POLYMER, 10, mul(X, t))
    xt = [(-21.1, 71.54), (-8.61, 71.54), (-5.49, 74.21), (-5.49, 78.13),
          (-8.61, 80.84), (-21.1, 80.84)]
    _plate(m, xt, -10.54, -.22, 'yellow', .39, frame=SIDE, smooth=False)
    _plate(m, xt, -.25, 10.67, 'yellow', .44, frame=SIDE, smooth=False)
    for s in (-1, 1):
        _plate(m, xt, *sorted((10.44*s, 12.51*s)), CARBON, .54, frame=SIDE)
        for x in (5.24, 6.87, 8.49):
            m.box((s*x, -14.1, 80.88), (.62, 11, .41), 'orange')
    # Printed double lead guide and strain relief at the ESC end.
    m.box((23.92, -13.52, 27.25), (5.57, 13.93, 5.86), CARBON, .92)
    m.box((21.94, -13.52, 20.46), (5.73, 14.11, 4.1), POLYMER, .9)
    for i in range(7):
        x = 2.13+2.34*i
        m.bend([(x, -51.72, 48), (x, -61, 50), (x, -58, 68), (x, -48.82, 72.2)],
               .68, ACCENT if i == 0 else POLYMER, 6, 5)
    m.box((9.12, -46.51, 72.9), (18.1, 7.02, 4.98), 'white', .64)
    for i in range(7):
        m.box((2.12+i*2.33, -46.26, 75.4), (1.43, 2.29, .3), CARBON)


def build(action_cam=False):
    """Return the airframe with 27 mm prop seats and the selected cage color.

    The standard cage is blue. The action camera version uses a red cage
    with the same receiver. The mount and camera are a separate assembly.
    """
    mesh = Mesh()
    arms = {s: _arm(s) for s in (-1, 1)}
    motor = _motor()
    for x, y, _ in MOTORS:
        axes = rz(atan2(y, x))
        mesh.instance(arms[1 if x*y > 0 else -1], frame=axes)
        mesh.instance(motor, (x, y, 0), axes)
    _chassis(mesh)
    _electronics(mesh)
    _camera(mesh, ACCENT if action_cam else 'blue')
    _video_antenna(mesh)
    _pack(mesh)
    _power(mesh)
    return mesh
