"""Original 800 mm forward-swept EPP wing. Millimetres, X right, Y nose, Z up.

The frame origin is the simulated centre of gravity. The moving pieces use
their own pivots. Only geometry is generated. No image or game inputs.
"""
import argparse
import hashlib
from math import cos, hypot, pi, radians, sin, sqrt, tau
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'whoops'))
from bake import encode as bake_mesh
from fin_strips import chupito_strips
from geometry import Mesh, X, Y, Z, add, cross, local, mul, rz, sub, unit


HUB = (0, -225, 14)
PUSHER_AXES = (X, Z, (0, -1, 0))
NAMES = ('lfpv_chupito', 'lfpv_pusher', 'lfpv_chupito_l', 'lfpv_chupito_r',
         'lfpv_chupito_arm_l', 'lfpv_chupito_arm_r', 'lfpv_chupito_rod_l',
         'lfpv_chupito_rod_r', 'lfpv_chupito_static')
BLACK = 'dark'
# Keep the fitted colours. Only the two green patches use the emissive shader.
STRIP_UV = {BLACK: (5812, 2812), 'led_green': (1588, 3772), 'green_base': (1212, 5564)}
LIGHTS = {'led_green', 'green_base'}
LIP = 198
LENS = (0, 190, 8)
ROOT = 72
HORN = 141
HINGE = .79
PIVOT_X = 185
SLOT = (79.8, 289.7)
PIN_RADIUS = 1.05
LINK = (0, 77, -1)
LEVER = (0, 1.7, 19)
EYE_OFFSET = 2.45


def encode(name, mesh):
    if name in (NAMES[0], NAMES[-1]):
        return bake_mesh(name, mesh, packed_uv=STRIP_UV, emission=LIGHTS)
    return bake_mesh(name, mesh)


def foam_vertices(mesh):
    """The initial EPP section in each separate frame or elevon mesh."""
    return range(getattr(mesh, 'foam_count', 0))


def ramp(x, a, b):
    t = min(1, max(0, (x-a)/(b-a)))
    return t*t*(3-2*t)


def hermite(a, b, da, db, u):
    return a + (b-a)*u*u*(3-2*u) + u*(1-u)*(da*(1-u)-db*u)


def reflected(half):
    return Mesh([(-x, y, z) for x, y, z in half.positions],
                [(-x, y, z) for x, y, z in half.normals], half.colors,
                [(a, c, b) for a, b, c in half.faces])


def mirror(m, half):
    m.instance(half)
    m.instance(reflected(half))


def shell(m, rings, *, tip=None, blend=None, color=BLACK):
    """Loft a closed surface. Share vertices across the whole moulding for
    smooth lighting, splitting only caps and abrupt normal discontinuities.
    The optional tip closes a tapered foil at a single trailing corner.
    """
    n = len(rings[0])
    points = [p for ring in rings for p in ring]
    faces = []
    offset = 0
    for ring, after in zip(rings, rings[1:]):
        a = list(range(offset, offset+len(ring)))
        offset += len(ring)
        b = list(range(offset, offset+len(after)))
        if len(a) != len(b):
            # A shortened airfoil leaves a slot for a movable surface. Keep
            # the nose continuous and close the exposed side of the slot.
            longer = a if len(a) > len(b) else b
            k = min(len(a), len(b))//2
            for j in range(k, len(longer)//2):
                cap = [points[longer[i]] for i in (j, j+1, -j-1, -j)]
                m.plate(cap if longer is a else cap[::-1], color)
            del longer[k+1:-k]
        for j in range(len(a)):
            k = (j+1) % len(a)
            faces.extend(((a[j], a[k], b[j]), (a[k], b[k], b[j])))
    if tip is not None:
        end = len(points)
        points.append(tip)
        faces.extend((end-n+j, end-n+(j+1) % n, end) for j in range(n))

    normals = [(0, 0, 0)]*len(points)
    flat = []
    for a, b, c in faces:
        normal = unit(cross(sub(points[b], points[a]), sub(points[c], points[a])))
        flat.append(normal)
        for i in a, b, c:
            normals[i] = add(normals[i], normal)
    normals = [unit(v) for v in normals]
    if blend:
        normals = [blend(p, v) for p, v in zip(points, normals)]
    start = len(m.positions)
    m.positions.extend(points)
    m.normals.extend(normals)
    m.colors.extend([color]*len(points))
    for tri, normal in zip(faces, flat):
        indices = []
        for i in tri:
            if sum(a*b for a, b in zip(normals[i], normal)) < .32:
                # Keep the sharp return of a panel groove separate from its skin.
                indices.append(len(m.positions))
                m.positions.append(points[i])
                m.normals.append(normal)
                m.colors.append(color)
            else:
                indices.append(start+i)
        m.faces.append(tuple(indices))
    for ring in [rings[0][::-1]] + ([rings[-1]] if tip is None else []):
        center = tuple(sum(col)/n for col in zip(*ring))
        for k in range(n):
            m.plate([center, ring[k-1], ring[k]], color)


# Cross sections along the spine. Half width, crown and belly relative to CG.
# The underside itself meets the ground. The motor mount grows out of the tail.
BODY = [(-197, 14.8, 28.8, -.8), (-189, 15.1, 29, -1.2),
        (-171, 18.8, 28.7, -4.8), (-141, 25.3, 27.4, -9.3),
        (-102, 33, 27, -14.5), (-68, 39, 29, -20),
        (-30, 43, 33, -29), (12, 45.3, 39.7, -38.5),
        (49, 45, 44.6, -47), (77, 43.5, 46, -50),
        (196, 19.6, 20.4, -19.4)]


def dimensions(y):
    i = next(i for i, row in enumerate(BODY[1:]) if y <= row[0])
    dy = BODY[i+1][0] - BODY[i][0]

    def component(k):
        def secant(j):
            a, b = BODY[j], BODY[j+1]
            return (b[k]-a[k])/(b[0]-a[0])

        def slope(j):
            if j == 0:
                return secant(0)
            a, b = secant(j-1), secant(j)
            return 2*a*b/(a+b) if a*b > 0 else 0

        u = (y-BODY[i][0])/dy
        start, end = BODY[i][k], BODY[i+1][k]
        tangent = dy*slope(i)
        if i == len(BODY)-2:
            # Blend the full shoulder into the lip in a single smooth section.
            # The crown and belly use the same easing, with a tighter curve
            # near the opening. Preserve the incoming slope along the sides.
            return start + tangent*u*(1-u) + (end-start)*u*u*(.7+.3*u)
        return hermite(start, end, tangent, dy*slope(i+1), u)

    w, top, bottom = (component(k) for k in (1, 2, 3))
    return w, (top-bottom)*.5, (top+bottom)*.5, 1-.13*ramp(y, -180, -80)-.18*ramp(y, 145, 196)


def side_wall(y, z):
    w, h, center, power = dimensions(y)
    return w*max(0, 1-abs((z-center)/h)**(2/power))**(power*.5)


def body(m):
    # The access cover uses the same surface as its surroundings. Draw the
    # seam by pressing a narrow groove into the continuous skin on all sides.
    aft, front = -49, 118
    grip = (-26, -23, -20, -17)
    ys = sorted({y for y, *_ in BODY} | set(range(-195, 196, 5))
                | {y+d for y in (aft, front) for d in (-7, -4, -2, -1, -.36, .36, 1, 2, 4, 7)}
                | {y+d for y in grip for d in (-.77, -.23, .23, .77)})
    rings = []

    def rounded(t, p):
        return abs(t)**p * (1 if t > 0 else -1)

    def section(y, w, h, c, p, cover=False):
        # Steering the seam angle in the end bands rounds the hatch corners.
        inside = min(y-aft, front-y)
        corner = min(1, max(0, 1-inside/6))
        edge = .63 - .15*(1-sqrt(1-corner**2)) if cover else .48
        arc = [edge*i/14 for i in range(14)]
        arc.extend([edge-.029, edge-.009, edge, edge+.009, edge+.029])
        arc.extend(edge+(pi-edge)*i/36 for i in range(1, 37))
        ring = []
        for angle in arc + [-q for q in arc[-2:0:-1]]:
            a = abs(angle)
            inset = 0
            if cover:
                inset = .85*(1-ramp(abs(min(inside, (edge-a)*36)), .27, .97))
                # Four shallow grip grooves in the foam, flush between grooves.
                if grip[0]-1 < y < grip[-1]+1:
                    d = min(abs(y-g) for g in grip)
                    inset += .6*(1-ramp(d, .24, .77))*(1-ramp(a, .088, .136))
            ring.append(((w-inset)*rounded(sin(angle), p), y,
                         c+(h-inset)*rounded(cos(angle), p)))
        rings.append(ring)

    for y in ys:
        section(y, *dimensions(y), cover=True)
    # Roll the nose over its lip and back into a real intake tunnel. Only the
    # deep equipment bulkhead closes this shape, behind the camera hardware.
    for y, w, top, bottom in [
            (197.3, 19.1, 19.8, -18.6), (LIP, 18.25, 18.95, -17.7),
            (LIP, 17.2, 17.9, -16.65), (197.2, 16.45, 17.3, -15.95),
            (195.8, 16.2, 17.2, -15.85), (190, 16.4, 18.8, -17),
            (178, 17.3, 21.4, -18.5), (153, 19.7, 22.8, -21)]:
        section(y, w, (top-bottom)/2, (top+bottom)/2, .69)
    shell(m, rings)

def span_end(x):
    return -169 + .402*(x-ROOT)


def swept(x):
    return 12 + .216*(x-ROOT)


def camber(x, q, chord):
    return .030*x + .016*chord*sin(pi*q) + .007*chord*q**5


def hinge(x):
    """Centre of the hinge pin in aircraft coordinates at a signed station."""
    span = abs(x)
    chord = swept(span)-span_end(span)
    return x, swept(span)-HINGE*chord, camber(span, HINGE, chord)


def wing_z(x, q, side, front=None):
    """Cambered, tapered section, with its rounded nose at chord fraction 0."""
    chord = (swept(x) if front is None else front) - span_end(x)
    thickness = .625*chord*(.2969*sqrt(q) - .126*q - .3516*q*q + .2843*q**3 - .097*q**4)
    # Matching bevels clear a full 30-degree throw in either direction.
    # Fade them into the fixed skin just past the ends of the hinge pin.
    bevel = 2.4*chord*abs(q-HINGE)
    depth = ramp(x, 76, SLOT[0])*(1-ramp(x, SLOT[1], 294))
    thickness -= depth * max(0, thickness-bevel)
    return camber(x, q, chord) + side*thickness


def wall_normal(y, z):
    # Gradient of x - side_wall(y, z) on the right half of the hull.
    e = .01
    return unit((2*e, side_wall(y-e, z)-side_wall(y+e, z),
                 side_wall(y, z-e)-side_wall(y, z+e)))


def blend_root(point, normal):
    x, y, z = point
    if x >= 55:
        return normal
    gap = x-side_wall(y, z)
    if gap > 3.8:
        return normal
    u = ramp(gap, .24, 3.8)
    return unit(add(mul(wall_normal(y, z), 1-u), mul(normal, u)))


FIXED = [0, .001, .004, .009, .016, .027, .042, .061, .088, .122, .163,
         .21, .27, .34, .42, .51, .60, .68, .73, .762, .774, .777, .78, .784,
         HINGE-.002]
MOVING = [HINGE+.002, .796, .8, .803, .806, .82, .87, .93, .978, 1]


def panels(m):
    # Keep the outer curved tip and the entire root on the fixed part.
    stations = FIXED + MOVING
    profile = [(q, 1) for q in stations] + [(q, -1) for q in stations[:0:-1]]

    def regular(x, front):
        return [(x, front-q*(front-span_end(x)), wing_z(x, q, s, front)) for q, s in profile]

    # Loft each wing out of the hull along the tangent of the actual hull
    # section. Start slightly inside the skin to cover the hidden joint.
    base = regular(ROOT, swept(ROOT))
    next_ring = regular(ROOT+1, swept(ROOT+1))
    fillet = [[] for _ in range(18)]
    for (q, s), end, after in zip(profile, base, next_ring):
        y = 54 - q*236
        _, h, center, _ = dimensions(y)
        room = h - s*(end[2]-center)
        z = end[2] + s * room * (.48*sqrt(sin(pi*q)) + .20*q*q)
        x = side_wall(y, z)
        dy = 1.83*(end[1]-y)
        dz = 1.8*(end[2]-z)
        dx = (side_wall(y+.001*dy, z+.001*dz)-x)*1000
        first = (x-.16, y, z)
        for i, ring in enumerate(fillet):
            u = i/len(fillet)
            ring.append(tuple(hermite(a, b, d, 37*(c-b), u)
                              for a, b, c, d in zip(first, end, after, (dx, dy, dz))))

    rings = fillet
    for x in (ROOT, 76, 77.5, 79, SLOT[0], 82, 101, 151, 212, 269, 288,
              SLOT[1], 290.4, 292, 294, 296, 304):
        ring = regular(x, swept(x))
        if SLOT[0] < x < SLOT[1]:
            del ring[len(FIXED):1-len(FIXED)]
        rings.append(ring)

    # A cubic planform carries the forward-swept leading edge tangentially
    # around the end. It meets the straight trailing edge at a single corner.
    for j in range(1, 23):
        u = j/23
        x = hermite(304, 400, 162, 10, u)
        y = hermite(swept(304), span_end(400), 162*.216, -193, u)
        rings.append(regular(x, y))
    half = Mesh()
    shell(half, rings, tip=(400, span_end(400), 12), blend=blend_root)
    mirror(m, half)


def elevon():
    # The swept axis pulls the inner trailing corner inboard at full throw,
    # so that end needs more clearance. Both ends are closed foam sections.
    leaf = Mesh()
    rings = []
    for x in (82.2, 101, 125, 151, 182, 212, 242, 269, 288.4):
        chord = swept(x)-span_end(x)
        rings.append([(x, swept(x)-q*chord, wing_z(x, q, side))
                      for side in (1, -1) for q in (MOVING if side == 1 else MOVING[::-1])])
    shell(leaf, rings)
    return leaf


def tail(m):
    # Rounded leading fillets, thin squared trailing edge. The smaller ventral
    # fin stays above the same ground plane as the belly and pusher.
    def section(z, nose, back, width):
        ring = []
        for j in range(36):
            a = tau*j/36
            q = .5-.5*cos(a)
            ring.append((width*sin(a)*(1.28-.60*q), back+(nose-back)*q, z))
        return ring

    upper = [
        (19, -29, -190, 15.2), (24, -39, -190, 14), (27, -48, -190, 12.4),
        (30, -56, -190, 10), (34, -63, -190, 8.1), (39, -69, -190, 7.2),
        (46, -75, -190, 6.9), (60, -84, -190, 6.6), (78, -94, -190, 6.4),
        (94, -104, -190, 6.2), (107, -113, -190, 6.1), (117, -122, -190, 6),
        (124, -131, -190, 5.9), (129, -141, -190, 5.8), (133, -153, -190, 5.7),
        (135, -163, -190, 5.4), (136.4, -175, -190, 4.8), (137, -186, -190, 2.7)]
    lower = [
        (-48.5, -180, -187, 3), (-47, -167, -187, 4.4), (-44, -151, -187, 4.9),
        (-40, -139, -187, 5.3), (-34, -128, -187, 5.6), (-26, -118, -187, 5.9),
        (-19, -108, -187, 6.2), (-13, -95, -187, 6.9), (-9, -78, -187, 8.7),
        (-4, -74, -187, 11.4), (3, -74, -187, 12.8)]
    for rows in (upper, lower):
        shell(m, [section(*values) for values in rows])


def camera(m):
    # Two recessed rails support the camera. Air can pass on both sides of
    # the glass and below the housing, all the way to the back of the duct.
    for sign in (-1, 1):
        m.box((sign*12.6, 168, 5.4), (2.1, 32, 19.8), BLACK, .8)
        m.cylinder((sign*9.5, 175, 8), 3, 4.4, BLACK, 16, (sign, 0, 0))
    m.box((0, 166, 7), (21.6, 29, 20.2), BLACK, 2.1)
    m.lathe((0, 178, LENS[2]), [(10, 0), (10, 4.2), (9.55, 4.75),
                                (9.55, 8.3), (10, 8.8), (10, 10.7), (9.5, 11.1),
                                (8.5, 11.1), (8.2, 10.35), (6.5, 11.05), (4, 11.75),
                                (1.7, LENS[1]-178)], BLACK, 36, Y)


def controls(m, leaf):
    # Equal servo and horn lever vectors form a parallelogram. The pushrod
    # translates as a rigid unit and needs no extra rotation or scaling.
    a, b = hinge(SLOT[0]-1.4), hinge(SLOT[1]+1.4)
    axis = unit(sub(b, a))
    forward = unit(cross(Z, axis))
    up = cross(axis, forward)
    axes = (axis, forward, up)
    horn = hinge(HORN)
    servo = add(horn, LINK)
    fixed = Mesh()
    # Run the pin into both fixed sections to keep the bevel seam closed.
    fixed.cable([a, b], PIN_RADIUS, BLACK, 16)
    q = (swept(HORN)-servo[1])/(swept(HORN)-span_end(HORN))
    lid = (HORN, servo[1], wing_z(HORN, q, 1)-1.1)
    fixed.box(lid, (8.6, 25, 3.5), BLACK, 1.4, axes)
    mirror(m, fixed)
    return linkage(leaf, horn, axes, LINK)


def linkage(leaf, horn, axes, link, wire=BLACK):
    """Parallel cranks and pin-aligned rod shared by the two wing generators."""
    axis, forward, _ = axes

    def lever(mesh, pin, outline):
        # Both upper pins have a shoulder and an outboard retaining head.
        mesh.loft([[add(pin, local(axes, u, v, h)) for v, h in outline]
                   for u in (-1.1, 1.1)], BLACK, smooth=False, caps=True)
        mesh.lathe(pin, [(1.3, -1.95), (1.65, -1.7), (1.65, -1.12), (1.06, -1.12),
                         (1.06, 3.62), (1.75, 3.62), (1.75, 4), (1.4, 4.3)],
                   BLACK, 16, axis)

    # Full-height triangular horn and mounting foot move with the foam.
    leaf.box(add(horn, local(axes, 1.1, -9.8, 3.5)), (8.2, 15.6, 2.9), BLACK, 1.3, axes)
    lever(leaf, add(horn, LEVER), [(-18.8, -15.7), (-4, -15.7), (2.15, -.15),
                                   (1.75, 1.35), (.7, 2), (-1.1, 1.9)])
    arm = Mesh()
    lever(arm, LEVER, [(-4.6, -19.6), (1.7, -19.6), (2.2, .25), (1.55, 1.65),
                       (0, 2.15), (-1.45, 1.8), (-2.35, .25)])

    # The rod's local origin is the horn pin. Each bored eye rides on
    # the shaft, with its sleeve pointing clear of the swinging lever.
    rod = Mesh()
    elbows = []
    for origin, sign in (((0, 0, 0), 1), (link, -1)):
        eye = add(origin, mul(axis, EYE_OFFSET))
        rod.lathe(eye, [(1.15, -1), (2.18, -1), (2.5, -.7), (2.5, .7),
                        (2.18, 1), (1.15, 1), (1.15, -1)], BLACK, 16, axis, caps=False)
        start = add(eye, mul(forward, sign*1.6))
        end = add(eye, mul(forward, sign*6.5))
        rod.cable([start, end], 1.16, BLACK, 12)
        elbows.append(end)
    # Insert the wire into both sleeves so neither mitre opens up in close views.
    overlap = mul(unit(sub(elbows[1], elbows[0])), .6)
    rod.cable([sub(elbows[0], overlap), add(elbows[1], overlap)], .92, wire, 12)
    return arm, rod


def motor(m):
    # Small glass-fibre mounting plate, motor bell, winding slots and shaft.
    rear = (0, -1, 0)
    m.lathe((0, -196, 14), [(14.4, 0), (14.4, 1.8), (13.4, 2.4)], BLACK, 32, rear)
    m.lathe((0, -197, 14), [(12.7, 0), (13, 2), (10, 3), (10, 6), (13, 7),
                            (13.6, 9), (13.6, 17), (12, 19), (7, 20), (6, 21)],
            BLACK, 32, rear)
    for i in range(12):
        a = i*tau/12
        m.cylinder((11*cos(a), -199, 14+11*sin(a)), 1.1, 4.7, BLACK, 8, rear)
    m.cylinder((0, -216, 14), 2.4, 15.5, BLACK, 18, rear)


def propeller():
    prop = Mesh()
    prop.lathe((0, 0, 0), [(7.5, -3.2), (8, -2.7), (8, 2.8), (7.3, 3.4)],
               BLACK, 24)
    prop.cylinder((0, 0, 3), 4.9, 2.8, BLACK, 6)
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
    blade.loft(rings, BLACK, caps=True)
    for i in range(3):
        prop.instance(blade, frame=rz(tau*(i/3+.25)))
    return prop


def build():
    frame = Mesh()
    panels(frame)
    body(frame)
    start = len(frame.positions)
    tail(frame)
    frame.foam_count = len(frame.positions)
    chupito_strips(frame, frame.positions[start:])
    leaf = elevon()
    foam_count = len(leaf.positions)
    camera(frame)
    arm, rod = controls(frame, leaf)
    motor(frame)
    prop = propeller()
    right = Mesh()
    right.instance(leaf, mul(hinge(PIVOT_X), -1))
    leaves = (reflected(right), right)
    leaves[0].foam_count = leaves[1].foam_count = foam_count
    arms = (reflected(arm), arm)
    rods = (reflected(rod), rod)
    complete = Mesh()
    complete.instance(frame)
    complete.instance(prop, HUB, PUSHER_AXES)
    for sign, panel in zip((-1, 1), leaves):
        complete.instance(panel, hinge(sign*PIVOT_X))
    for pair, delta in ((arms, LINK), (rods, LEVER)):
        for sign, piece in zip((-1, 1), pair):
            complete.instance(piece, add(hinge(sign*HORN), delta))
    return frame, prop, *leaves, *arms, *rods, complete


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
