"""The sleigh's carved body, runner set, upholstered bench, parcels and lamps.

All dimensions in millimetres. The ground plane is z = 0. Both guides are
physical fairleads on the dash where the traces continue to the team.
"""
from math import cos, hypot, pi, sin, tau

if __package__:
    from . import pilot
else:
    import pilot
from geometry import Mesh, X, Y, Z, add, sub, mul, unit, cross, local, rz

bezier, mirrored, oval, sweep = pilot.bezier, pilot.mirrored, pilot.oval, pilot.sweep


GUIDES = ((-482, 1150, 1235), (482, 1150, 1235))
GOLD = 'gold'
BRASS = 'orange'
LEATHER = 'chocolate'
WALNUT = 'wood'
LACQUER = 'red'

# Station at the gunwale, station at the chine, height, half width at rim.
# The back rises to shelter the cargo while the waist dips low for boarding.
PROFILE = (
    (-1720, -1450, 1358, 664), (-1640, -1360, 1349, 681),
    (-1550, -1280, 1310, 692), (-1435, -1160, 1232, 701),
    (-1290, -1060, 1129, 706), (-1160, -935, 1052, 708),
    (-1040, -830, 1008, 709), (-930, -750, 982, 709),
    (-815, -665, 979, 708), (-680, -575, 1006, 704),
    (-580, -505, 1064, 699), (-485, -440, 1155, 695),
    (-422, -385, 1215, 692), (-350, -335, 1249, 691),
    (-290, -285, 1248, 692), (-238, -232, 1212, 694),
    (-201, -185, 1131, 698), (-151, -141, 1013, 706),
    (-96, -90, 920, 713), (-26, -21, 837, 719), (62, 68, 762, 723),
    (174, 175, 707, 726), (281, 278, 684, 726),
    (397, 382, 681, 724), (514, 495, 706, 719), (646, 594, 771, 714),
    (773, 706, 876, 704), (871, 790, 975, 695), (952, 861, 1059, 687),
    (1034, 926, 1117, 678), (1092, 973, 1141, 671), (1150, 1010, 1148, 664),
)


def skin(row, u, extra=0.):
    y, bottom, height, radius = row
    return (570+(radius-570)*u + 25*sin(pi*u) + extra,
            bottom+(y-bottom)*u, 388+(height-388)*u)


def panel(m, lower, upper, color, reverse=False):
    for a, b, c, d in zip(lower, lower[1:], upper[1:], upper):
        m.plate([a, d, c, b] if reverse else [a, b, c, d], color)


def sides(m):
    wall = Mesh()
    for outer, finish in ((True, LACQUER), (False, WALNUT)):
        inset = 0 if outer else -44
        rows = [[skin(station, t, inset) for station in PROFILE]
                for t in (0., .16, .38, .66, .85, 1.)]
        for a, b in zip(rows, rows[1:]):
            panel(wall, a, b, finish, not outer)
    for u in (0., 1.):
        panel(wall, [skin(station, u) for station in PROFILE],
              [skin(station, u, -44) for station in PROFILE], LEATHER, not u)
    for u, offset, r, color in ((.02, -8, 24, LEATHER), (.065, 4, 10, GOLD),
                                (.135, 3, 4.5, BRASS), (.88, 3, 7, GOLD),
                                (.933, 3, 4., BRASS), (1, -20, 31, BRASS),
                                (1, 4, 14, GOLD)):
        sweep(wall, [skin(station, u, offset) for station in PROFILE], r, color,
              10 if r >= 10 else 6, axis=X)
    # A rolled flourish on each arm rest.
    path = [(682, -323, 1253), (679, -258, 1262), (675, -213, 1244),
            (679, -191, 1206), (687, -187, 1155), (698, -209, 1111),
            (702, -252, 1093), (704, -298, 1106), (706, -320, 1141),
            (706, -311, 1174), (706, -283, 1185), (706, -260, 1175)]
    sweep(wall, path, 25, BRASS, 10, axis=X)
    oval(wall, path[-1], (38, 34, 34), GOLD)
    mirrored(m, wall)
    for front in (False, True):
        row = PROFILE[-1 if front else 0]
        for depth, material in ((0, LACQUER), ((-41 if front else 41), WALNUT)):
            rings = []
            for t in (0., .16, .38, .66, .85, 1.):
                x, y, z = skin(row, t)
                rings.append([(-x, y+depth, z), (x, y+depth, z)])
            for a, b in zip(rings, rings[1:]):
                panel(m, a, b, material, (depth == 0) == front)
        x, y, z = skin(row, 1)
        d = -1 if front else 1
        for f, radius, color in ((1., 30, BRASS), (.93, 7, GOLD),
                                 (.115, 9, BRASS), (.02, 20, LEATHER)):
            x, y, z = skin(row, f)
            cy = y+d*(15 if f == 1. else -1)
            m.cylinder((-x, cy, z), radius, x*2, color, 12, X)
            if f == 1.:
                m.cylinder((-x, cy-22*d, z+14), 12, x*2, GOLD, 9, X)
                m.box((0, cy+d*26, z-5), (2*x-4, 46, 43), LEATHER, 5)
                for u in (-1, 1):
                    oval(m, (x*u, cy, z), (41, 45, 44), GOLD)


def cartouche(m, center, size, frame, color, accent):
    """Embossed eight-point star with faceted rays and a domed centre."""
    c = Mesh()
    for i in range(8):
        h = size * (1 if i % 2 == 0 else .68)
        w = .132*size
        r = rz(pi*i/4)
        apex = local(r, 0, size*.22, size*.186)
        edges = [local(r, x, y, 0) for x, y in
                 ((0, size*.055), (w, .25*size), (0, h), (-w, .25*size))]
        for j in range(4):
            c.plate([edges[j], edges[(j+1) % 4], apex], color if j < 2 else accent)
    oval(c, (0, 0, size*.138), (size*.134,)*3, color, 10, 5)
    m.instance(c, center, frame)


def ornament(m):
    # Large stepped gold stars and climbing acanthus scrolls on the flanks.
    right = Mesh()
    idx = 6
    center = skin(PROFILE[idx], .5, 4)
    cartouche(right, center, 187, (Y, unit((-.208, 0, 1)), unit((1, 0, .208))),
              GOLD, BRASS)
    for way in (-1, 1):
        stations = PROFILE[idx::way][:8]
        pts = [center]
        for j in range(1, len(stations)):
            for k in range(1, 5):
                f = k/4
                u = .5+.11*sin(1.34*(j-1+f))
                a = skin(stations[j-1], u, 5)
                b = skin(stations[j], u, 5)
                pts.append(add(mul(a, 1-f), mul(b, f)))
        sweep(right, pts, [14-10*i/len(pts) for i in range(len(pts))], GOLD, 7)
    for i in (13, 14, 28, 29):
        row = PROFILE[i]
        a = skin(row, .24, 3)
        b = skin(row, .75, 3)
        sweep(right, [a, b], 9, BRASS, 7)
    for i in (3, 12, 16, 21, 24, 28):
        p = skin(PROFILE[i], .51, 2)
        oval(right, p, (14, 27, 27), GOLD, 9, 5)
    mirrored(m, right)
    for row, side in ((PROFILE[0], -1), (PROFILE[-1], 1)):
        _, y, z = skin(row, .53)
        up = unit((0, row[0]-row[1], row[2]-388))
        frame = (mul(X, -side), up, unit((0, side, -side*up[1]/up[2])))
        base = (0, y+side*5, z)
        cartouche(m, base, 251, frame, GOLD, BRASS)
        for j in (-1, 1):
            p = add(base, (j*351, 0, 0))
            cartouche(m, p, 112, frame, GOLD, BRASS)
    # A small raised crest on the driver's side of the dash.
    up = unit((0, 140, 760))
    face = unit((0, -760, 140))
    base = (0, 1060, 942)
    m.box(base, (443, 183, 17), LEATHER, 35, (X, up, face))
    m.box(add(base, mul(face, 10)), (425, 166, 13), BRASS, 29, (X, up, face))
    m.box(add(base, mul(face, 17)), (407, 146, 12), LACQUER, 24, (X, up, face))
    for x in (-134, 0, 134):
        cartouche(m, add(base, (x, -23, 4)), 65 if not x else 36,
                  (X, up, face), GOLD, BRASS)


def runners(m):
    leg = Mesh()
    # Ski runners and polished steel wear strip. A proper spiral returns
    # to a cast brass rosette at the nose instead of ending in a point.
    side = [(-1684, 197), (-1633, 145), (-1570, 98), (-1490, 64), (-1400, 47),
            (-1290, 41), (-1090, 40), (-600, 40), (-120, 40), (330, 40),
            (761, 40), (921, 47), (1033, 66), (1142, 101), (1244, 158),
            (1321, 228), (1370, 304), (1398, 389), (1402, 466), (1388, 531),
            (1360, 588), (1314, 634), (1260, 660), (1203, 664),
            (1155, 648), (1124, 624), (1103, 584), (1099, 541), (1112, 501),
            (1145, 475), (1185, 470), (1222, 486), (1239, 514),
            (1237, 544), (1216, 568), (1194, 570)]
    path = [(579, y, z) for y, z in side]
    for x, r, color in ((0, 40, BRASS), (29, 15, GOLD), (-29, 15, GOLD)):
        sweep(leg, [add(p, (x, 0, 0)) for p in path], r, color, 12, axis=X)
    miter = [(579, y, z-34) for y, z in side[:12]]
    sweep(leg, miter, 23, 'dark', 8, flat=6/23, axis=X)
    for p in (path[0], path[-1]):
        oval(leg, p, (54, 50, 50), GOLD, 12, 6)
    for y in (-1055, -80, 763):
        leg.box((578, y, 82), (94, 134, 38), LEATHER, 14)
        for d in (-1, 1):
            path = bezier((578, y, 86), (585, y+170*d, 190),
                          (532, y+122*d, 288), (492, y+269*d, 382), 7)
            sweep(leg, path, [42, 35, 26, 24, 22, 24, 31, 35], BRASS, 10)
            sweep(leg, [add(p, (22, 0, 0)) for p in path], 11, GOLD, 7)
            leg.box((491, y+264*d, 368), (115, 111, 32), LEATHER, 12)
        oval(leg, (621, y, 100), (21, 24, 24), GOLD)
        m.cylinder((-576, y, 93), 23, 1152, BRASS, 10, X)
    mirrored(m, leg)
    # Planked floor mounted between two structural cross members.
    m.box((0, -220, 376), (1146, 2472, 60), LEATHER, 13)
    for x in range(-500, 501, 100):
        m.box((x, -220, 416), (97, 2464, 20), WALNUT, 6)


def bench(m):
    m.box((0, -78, 613), (1100, 506, 379), WALNUT, 17)
    m.box((0, -78, 797), (1110, 508, 41), BRASS, 17)
    m.box((0, -386, 857), (1145, 111, 849), LEATHER, 14)
    # The back bends around the shoulders. Stuffed rolls and piping form
    # a separate edge, so the back remains readable behind the red coat.
    for x in (-405, -135, 135, 405):
        m.box((x, -50, 853), (268, 513, 106), LEATHER, 48)
        m.box((x, -317+abs(x)*.075, 1064), (268, 103, 528), LEATHER, 32)
        sweep(m, [(x-132, -265, 900), (x-132, -257, 1314)], 8, WALNUT, 6)
        for z in (958, 1103, 1248):
            oval(m, (x, -268+abs(x)*.075, z), (16, 11, 16), BRASS, 8, 4)
    for side in (-1, 1):
        x = side*520
        m.box((x, -107, 835), (113, 484, 407), WALNUT, 28)
        m.box((x, -107, 1060), (128, 551, 99), LEATHER, 53)
        m.cylinder((x, -362, 1000), 24, 535, BRASS, 9, Y)
    m.cylinder((-569, -285, 1313), 51, 1138, LEATHER, 16, X)
    m.cylinder((-566, -246, 1333), 9, 1132, BRASS, 8, X)
    m.box((0, -950, 600), (1100, 980, 350), WALNUT, 8)
    m.box((0, -987, 812), (1176, 1044, 92), LEATHER, 22)

def ribbon(m, path, width, color, axis):
    """Thin flat strap with broad faces, laid over the curved centreline."""
    u = axis
    strips = []
    for i, p in enumerate(path):
        w = unit(sub(path[min(i+1, len(path)-1)], path[max(i-1, 0)]))
        v = unit(cross(w, u))
        u = cross(v, w)
        strips.append([add(p, add(mul(u, a*width*.5), mul(v, b*width*.077)))
                       for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))])
    m.loft(strips, color, caps=True, smooth=False)


def parcel(m, pos, angle, size, paper, trim, patterned):
    """Folded parcel with a fitted lid, crossed wrap, bow loops and tails."""
    w, d, h = size
    box = Mesh()
    box.box((0, 0, h*.5), (w, d, h), paper, 5)
    box.box((0, 0, h-23), (w+8, d+8, 47), paper, 5)
    band = min(w, d)*.117
    for side in (-1, 1):
        box.box((0, side*(d*.5+2.5), h*.5), (band, 7, h), trim, 1)
        box.box((side*(w*.5+2.5), 0, h*.5), (7, band, h), trim, 1)
    box.box((0, 0, h+2), (w+12, band, 5), trim, 2)
    box.box((0, 0, h+4), (band, d+12, 5), trim, 2)
    for sign in (-1, 1):
        x = w*sign
        bow = [(x*u, t*d*sign, h+d*z) for u, t, z in
               ((0, .00, .065), (.073, .030, .139), (.144, .067, .20),
                (.212, .088, .226), (.253, .102, .21), (.27, .112, .157),
                (.245, .092, .11), (.19, .081, .088), (.065, .04, .072), (0, 0, .078))]
        ribbon(box, bow, band*.85, trim, Y)
        ribbon(box, [(x*u, sign*d*t, h+d*z) for u, t, z in
                     ((0, 0, .07), (.064, -.07, .067), (.156, -.103, .049),
                      (.258, -.15, .045), (.371, -.238, .026))], band*.88, trim, Y)
    oval(box, (0, 0, h+d*.075), (band*.94, band*.89, band*.70), trim, 9, 5)
    if patterned:
        for f in (-1, 1):
            for u in (-.28, .28):
                for v in (.29, .64):
                    x, y, z = u*w, f*(d/2+.65), v*h
                    r = min(w, d, h)*.065
                    for dx, dz in ((0, r), (r*.76, 0)):
                        a = (x+dx, y, z+dz)
                        b = (x-dz*.29, y, z+dx*.29)
                        c = (x-dx, y, z-dz)
                        e = (x+dz*.29, y, z-dx*.29)
                        box.plate([a, b, c, e] if f < 0 else [a, e, c, b], trim)
    m.instance(box, pos, rz(angle))


def gifts(m):
    # Lower parcels form a snug three-by-two layer. Pile smaller gifts in
    # different directions above them. The tallest boxes stay below the hat.
    stack = [
        (-393, -1274,  858,  .055, 369, 493, 425, 'blue',       'ivory'),
        (   0, -1276,  858, -.010, 368, 466, 450, 'teal',       GOLD),
        ( 384, -1270,  858, -.043, 360, 485, 438, 'red',        'white'),
        (-387,  -742,  858, -.025, 357, 507, 337, 'red',        GOLD),
        (   0,  -750,  858,  .020, 378, 497, 383, 'lavender',   'red'),
        ( 389,  -747,  858, -.011, 368, 486, 353, 'teal',       'white'),
        (-403, -1257, 1291, -.114, 307, 395, 234, 'white',      'red'),
        ( -68, -1275, 1316,  .086, 302, 402, 321, 'red',        GOLD),
        ( 359, -1285, 1304,  .121, 412, 355, 251, 'light_teal', BRASS),
        (-372,  -750, 1203,  .194, 357, 339, 316, 'teal',       'ivory'),
        (  10,  -744, 1249, -.031, 329, 325, 332, 'blue',       'lavender'),
        ( 376,  -735, 1219, -.134, 349, 344, 245, 'orange',     'red'),
        ( 417,  -726, 1472,  .25,  230, 242, 171, 'red',        'white'),
    ]
    for i, (x, y, z, angle, w, d, h, paper, trim) in enumerate(stack):
        parcel(m, (x, y, z), angle, (w, d, h), paper, trim, i % 3 != 1)


def reins(m):
    # A short loop hangs from the palms. The working parts come out over
    # index fingers through brass keepers, then pass through the fairleads.
    right = Mesh()
    p = pilot.GRIP[1]
    end = GUIDES[1]
    rein = bezier(p, (114, 526, 1544), (140, 560, 1538), (179, 619, 1504), 7)
    rein += bezier(rein[-1], (263, 761, 1418), (387, 972, 1309), end, 12)[1:]
    # Rolled edges maintain a readable silhouette along the whole length
    # even when looking directly down the reins from the driver's seat.
    sweep(right, rein, 13, LEATHER, 14, .84, X)
    for k in (7, 9, 12, 17):
        axis = unit(sub(rein[k+1], rein[k-1]))
        right.cylinder(add(rein[k], mul(axis, -6)), 16, 12, GOLD, 12, axis)
    sweep(right, [(0, 457, 1106), (44, 461, 1117), (78, 470, 1148),
                  (100, 477, 1200), (116, 494, 1260), (117, 514, 1338),
                  (115, 529, 1393), (113, 537, 1463), p], 11, LEATHER, 10, .82, Y)
    ring = [add(end, (34*cos(i*tau/18), 0, 38*sin(i*tau/18))) for i in range(19)]
    sweep(right, ring, 8, GOLD, 8)
    right.lathe((482, 1150, 1160), [(24, 0), (26, 14), (16, 22), (13, 42)],
                BRASS, 12)
    # Low tow eyes connect the outboard traces to the forward runner.
    anchor = (668, 1030, 515)
    sweep(right, [(579, 1108, 511), (603, 1052, 494), (635, 1029, 494)],
          [24, 26, 25], BRASS, 10)
    eye = [add(anchor, (37*cos(i*tau/18), 0, 37*sin(i*tau/18))) for i in range(19)]
    sweep(right, eye, 11, GOLD, 9)
    right.cylinder((631, 1030, 515), 12, 74, BRASS, 10, X)
    mirrored(m, right)


def lantern(m, lit, base, front):
    x, y, z = base
    if not front:
        m.box((x, y+70, z+15), (45, 170, 30), LEATHER, 5)
    m.lathe(base, [(42, -24), (45, 5), (63, 12), (64, 24), (52, 38)], BRASS, 8)
    lit.lathe(base, [(42, 32), (50, 80), (56, 151)], 'yellow', 8)
    for i in range(0, 8, 2):
        a = tau*i/8
        sweep(m, [add(base, (r*cos(a), r*sin(a), h)) for h, r in ((31, 44), (155, 58))],
              6., LEATHER, 6)
    m.lathe(base, [(60, 147), (72, 155), (70, 163), (39, 191), (22, 200),
                   (18, 222)], [BRASS, GOLD, LEATHER, BRASS, GOLD], 8)
    oval(m, (x, y, z+222), (19, 19, 21), GOLD, 9, 5)


def string(m, sockets, lit, path, spacing, seed, down):
    colors = ('red', 'white', 'teal', 'yellow', 'blue', 'white')
    sweep(m, path, 7, 'dark', 6)
    count = seed
    distance = spacing*.5
    for a, b in zip(path, path[1:]):
        v = sub(b, a)
        length = hypot(*v)
        while distance <= length:
            p = add(a, mul(v, distance/length))
            sweep(sockets, [p, add(p, mul(down, 17))], 11, LEATHER, 6)
            # Small classic pear bulbs, bright cores over dark wire.
            lit.lathe(add(p, mul(down, 11)), [(8, 0), (14, 12), (13, 25), (5, 38)],
                      colors[count % len(colors)], 7, down)
            count += 1
            distance += spacing
        distance -= length


def illuminate():
    hard, sockets, lit = Mesh(), Mesh(), Mesh()
    for s in (-1, 1):
        lantern(hard, lit, (s*646, 1115, 1161), True)
        lantern(hard, lit, (s*540, -1698, 848), False)
        side = []
        for i, row in enumerate(PROFILE):
            x, y, z = skin(row, 1., 33)
            side.append((s*x, y, z-33-41*(1-cos(i*pi/4))))
            if not i % 8 or i == len(PROFILE)-1:
                sweep(hard, [(s*(x-39), y, z), side[-1]], 7, LEATHER, 7)
                oval(hard, side[-1], (11, 11, 11), GOLD, 7, 4)
        string(hard, sockets, lit, side, 113, s, unit((s*.35, 0, -1)))
        sweep(hard, [side[0], (s*665, -1740, 1320), (s*600, -1740, 1321)],
              7, 'dark', 6)
        sweep(hard, [side[-1], (s*665, 1174, 1111), (s*600, 1177, 1116)],
              7, 'dark', 6)
    for f in (-1, 1):
        y = 1177 if f > 0 else -1740
        z = 1116 if f > 0 else 1321
        arc = [(x, y, z-51*(1-cos(pi*x/300))) for x in range(-600, 601, 50)]
        string(hard, sockets, lit, arc, 100, f+1, unit((0, f*.45, -1)))
        sweep(hard, [(0, y, z), (0, y-f*33, z+31)], 8, LEATHER, 7)
        oval(hard, (0, y, z), (12, 12, 12), GOLD, 8, 4)
    # The strand inside the dash is visible from the driver's seat.
    path = [(x, 1093, 1154-20*(1-cos(x*pi/260))) for x in range(-520, 521, 40)]
    string(hard, sockets, lit, path, 93, 2, unit((0, -1, -.44)))
    return hard, sockets, lit


def build():
    # The gloves and their contact points must survive every lighting change.
    # Split the cargo out to stay under the 16-bit triangle limit.
    m = pilot.body()
    for fn in (sides, ornament, runners, bench, reins):
        fn(m)
    m.instance(illuminate()[0])
    return m


def cargo():
    m = Mesh()
    gifts(m)
    return m


def lights():
    # The two-material lamp object has its own non-emissive socket geometry.
    # Wires and lantern housings stay attached to the permanent coach.
    _, sockets, bulbs = illuminate()
    bulbs.colors = ['bulb_'+tag for tag in bulbs.colors]
    sockets.instance(bulbs)
    return sockets
