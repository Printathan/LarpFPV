"""Original adult reindeer in harness. All parts share the standing frame in mm.

+X is the animal's right, +Y its nose, +Z up. Each armature has an upper
segment pivoting at the shoulder or hip and a lower segment pivoting at the
carpus or hock. The split runs through overlapping volumes at each joint.
"""
from math import cos, pi, sin, tau
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'whoops'))
from geometry import Mesh, X, Y, Z, IDENTITY, add, basis, circle, cross, mul, sub, unit


def joints(front, side):
    """Proximal pivot, distal pivot and planted hoof centre, in body coordinates."""
    if front:
        return (side*142, 375, 937), (side*148, 357, 438), (side*151, 377, 0)
    return (side*143, -429, 954), (side*151, -571, 430), (side*154, -476, 0)


def rein(side):
    """Rein ring on the cheek strap."""
    return side*117, 1008, 1273


def trace(side):
    """Load-bearing D-ring on the breast strap."""
    return side*262, 280, 842


def _loft(m, rings, color, caps=True):
    """Continuous normals along the coat, including across colour boundaries.

    A face always uses one atlas sample. Split a vertex only where colours
    meet or a sharp crease requires a separate normal.
    """
    n = len(rings[0])
    points = [p for row in rings for p in row]
    normal = [(0., 0., 0.)] * len(points)
    faces = []
    for j in range(len(rings)-1):
        for i in range(n):
            a, b = j*n+i, j*n+(i+1) % n
            tag = color if isinstance(color, str) else color(j, i)
            for tri in ((a, b, a+n), (a+n, b, b+n)):
                p, q, r = (points[k] for k in tri)
                v = unit(cross(sub(q, p), sub(r, p)))
                for k in tri:
                    normal[k] = add(normal[k], v)
                faces.append((tri, tag, v))
    normal = [unit(v) for v in normal]
    vertices = {}
    for tri, tag, v in faces:
        out = []
        for k in tri:
            u = normal[k]
            crease = sum(a*b for a, b in zip(u, v)) < .36
            key = k, tag, v if crease else None
            if key not in vertices:
                vertices[key] = len(m.positions)
                m.positions.append(points[k])
                m.normals.append(v if crease else u)
                m.colors.append(tag)
            out.append(vertices[key])
        m.faces.append(tuple(out))
    if caps:
        for row, j in ((rings[0][::-1], 0), (rings[-1], len(rings)-2)):
            m.plate(row, color if isinstance(color, str) else color(j, 0))


def _oval(p, a, b, n, u=X, v=Y):
    return [add(p, add(mul(u, a*cos(tau*i/n)), mul(v, b*sin(tau*i/n))))
            for i in range(n)]


def _bulb(m, p, dims, color, n=10, rings=6, frame=IDENTITY):
    x, y, z = dims
    bands = []
    for j in range(rings+1):
        t = pi*(j/rings-.5)*.92
        bands.append(_oval(add(p, mul(frame[2], z*sin(t))),
                           x*cos(t), y*cos(t), n, *frame[:2]))
    _loft(m, bands, color)


def _tube(m, path, radius, tag, n=8):
    """Tapered antlers, bezels and straps with a parallel-transported frame."""
    rings = []
    u = basis(sub(path[1], path[0]))[0]
    for j, p in enumerate(path):
        axis = unit(sub(path[min(j+1, len(path)-1)], path[max(j-1, 0)]))
        v = unit(cross(axis, u))
        u = cross(v, axis)
        r = radius[j] if isinstance(radius, (list, tuple)) else radius
        rings.append(circle(p, r, u, v, n))
    _loft(m, rings, tag)


def _ring(m, p, radius, wire, tag, axis=X, n=14):
    u, v, _ = basis(axis)
    bands = []
    for i in range(n):
        out = add(mul(u, cos(i*tau/n)), mul(v, sin(i*tau/n)))
        bands.append(circle(add(p, mul(out, radius)), wire, out, mul(axis, -1), 6))
    _loft(m, bands+[bands[0]], tag, caps=False)


def _torso(m):
    # Cross sections from croup to brisket. Narrow at the flank and tucked
    # behind the ribs. The last element defines the dark flank line.
    stations = [
        (-704, 1006, 989, 15, 990),
        (-696, 1047, 922, 53, 931),
        (-668, 1084, 840, 112, 861),
        (-607, 1119, 748, 167, 791),
        (-523, 1136, 692, 208, 748),
        (-435, 1136, 674, 231, 729),
        (-342, 1125, 677, 222, 739),
        (-255, 1114, 676, 211, 731),
        (-165, 1109, 660, 226, 718),
        (-40, 1110, 637, 244, 704),
        (74, 1119, 624, 253, 703),
        (190, 1133, 620, 251, 704),
        (271, 1145, 619, 242, 697),
        (355, 1147, 624, 234, 694),
        (421, 1131, 642, 221, 698),
        (487, 1096, 682, 189, 731),
        (543, 1051, 725, 141, 762),
        (583, 982, 804, 75, 835),
        (599, 927, 882, 19, 890),
    ]
    bands = []
    for y, top, low, radius, line in stations:
        # Track the cream belly and the darker stripe immediately above it.
        # Section parameters are fractions down from the back on each side.
        t = (top-line)/(top-low)
        seam = max(.60, min(.84, t))
        levels = (0, .013, .052, .113, .19, .28, .38, .48, .57,
                  .57 + (seam-.57)*.56, seam, seam+.048, seam+.09,
                  seam+.12, .966, .991, 1.)
        edge = [(radius*(4*h*(1.-h))**.47*(.93+.14*h), y, top*(1.-h)+low*h)
                for h in levels]
        bands.append(edge+[(-x, y, z) for x, y, z in edge[-2:0:-1]])

    def coat(j, i):
        k = min(i, 31-i)
        if k >= 12 or (j < 3 and k >= (0, 0, 4)[j]):
            return 'ivory'
        if j < 4 and k >= j:
            return 'tan'
        if 9 < k < 12 or j == 3 and 5 <= k < 10:
            return 'chocolate'
        if k == 0 or k == 1 and (j < 7 or j > 10):
            return 'chocolate'
        return 'wood'
    _loft(m, bands, coat)
    # The short flag projects behind the rump. A cream border surrounds
    # a narrow darker centre on the upper surface.
    tail = [(851, -795, 9, 8), (872, -798, 31, 18), (919, -787, 44, 27),
            (966, -765, 51, 30), (1007, -742, 54, 34),
            (1038, -697, 50, 31), (1048, -656, 23, 21)]
    _loft(m, [_oval((0, y, z), w, d, 16) for z, y, w, d in tail],
          lambda j, i: 'wood' if j > 0 and 10 <= i <= 13 else 'ivory')
    # Broken, wind-swept tufts at the tip of the flag.
    for i in range(-2, 3):
        _tube(m, [(i*14, -792, 918), (i*13, -803, 877),
                  (i*17, -818, 832+abs(i)*13+(i % 2)*8)],
              [15, 12, 1], 'ivory', 7)


# Neck section planes are perpendicular to the rising line of the neck.
_NECK = unit((0, .56, .83))
_NAPE = (0, -_NECK[2], _NECK[1])


def _ruff(m):
    # The throat hangs much lower than the narrow nape. Sweep a rounded
    # central keel into the brisket, then taper to the jaw behind the ears.
    stations = [
        (350, 862, 200, 235, 271),
        (400, 902, 219, 227, 296),
        (444, 960, 224, 205, 287),
        (480, 1015, 214, 187, 265),
        (511, 1061, 198, 174, 243),
        (554, 1125, 184, 158, 215),
        (600, 1194, 161, 141, 179),
        (650, 1256, 142, 127, 158),
        (690, 1302, 129, 111, 138),
        (743, 1346, 118, 95, 123),
        (793, 1373, 91, 72, 101),
        (828, 1370, 47, 45, 68),
    ]
    bands = []
    for j, (y, z, rx, rear, front) in enumerate(stations):
        band = []
        for i in range(32):
            a = tau*i/32
            h = cos(a)
            b = rear if h > 0 else front
            # Lift the nape slightly under the cheek to blend with the poll.
            p = add((rx*sin(a), y, z), mul(_NAPE, h*b))
            band.append(add(p, (0, 0, max(0., h)*max(0, j-6)*7)))
        bands.append(band)

    def winter(j, i):
        k = min(i, 31-i)
        if k < 2:
            return 'wood'
        if k < 4:
            return 'tan'
        return 'ivory'
    _loft(m, bands, winter)

    # Narrow locks along the edge of the ruff. Shift both length and start
    # point so the silhouette reads as a single shaggy mane.
    for s in (-1, 1):
        for i, (y, z, width) in enumerate(((665, 804, 38), (671, 860, 68),
                                           (654, 843, 122), (624, 815, 150),
                                           (605, 811, 166), (577, 818, 181))):
            _tube(m, [(s*width, y-63, z+46), (s*width, y-13, z-8),
                      (s*(width-10), y-13, z-65), (s*(width-20), y-41, z-143+i*5)],
                  [49, 40, 25, 1.4], 'ivory', 10)
        for i in range(4):
            # Slim curving fringe below the jaw. The tips trail back.
            _tube(m, [(s*(48+i*14), 818-i*8, 1238),
                      (s*(46+i*13), 812-i*8, 1182),
                      (s*(37+i*12), 808-i*8, 1148),
                      (s*(34+i*10), 784-i*8, 1112+i*5)],
                  [22, 20, 13, 1.5], 'ivory')


def _head(m):
    # Broad cheeks taper into a long, gently dished face. A reindeer's
    # woolly muzzle has a distinct overhang above the lower lip.
    skull = [(658, 1360, 35, 32), (678, 1367, 73, 72),
             (713, 1371, 99, 99), (763, 1369, 110, 118),
             (814, 1360, 118, 119), (861, 1354, 116, 117),
             (906, 1344, 106, 106), (944, 1328, 94, 94),
             (985, 1302, 85, 86), (1027, 1276, 79, 79),
             (1070, 1250, 74, 74), (1106, 1226, 72, 69),
             (1139, 1207, 78, 62), (1175, 1193, 75, 54),
             (1206, 1189, 57, 43), (1220, 1188, 18, 21)]

    def mask(j, i):
        k = min(i, 23-i)
        if k > 8 and j < 9 or k > 9:
            return 'ivory'
        if j < 7 and k < 3 or j >= 11 and k < 2:
            return 'chocolate'
        return 'wood' if k < 6 else 'tan'

    def profile(stations, color):
        _loft(m, [_oval((0, y, z), w, h, 24, Z, X) for y, z, w, h in stations], color)

    profile(skull, mask)
    profile([(828, 1285, 57, 29), (893, 1260, 65, 46), (959, 1237, 64, 43),
             (1047, 1188, 59, 38), (1114, 1154, 59, 29),
             (1153, 1140, 56, 23), (1184, 1139, 40, 17),
             (1195, 1141, 16, 9)], 'ivory')
    # Nose pad and mouth. Nostrils wrap slightly around the outer edges.
    _bulb(m, (0, 1190, 1188), (69, 44, 45), 'chocolate', 16, 8)
    for s in (-1, 1):
        _bulb(m, (s*44, 1219, 1191), (14, 10, 17), 'dark', 10, 5)
        _tube(m, [(s*61, 1054, 1187), (s*65, 1084, 1171),
                  (s*68, 1118, 1158), (s*62, 1153, 1145),
                  (s*46, 1184, 1143), (0, 1200, 1144)],
              [1.5, 3, 3, 3.2, 3.5, 3.8], 'chocolate', 6)
        # Eye rims, dark pupil and a tiny catchlight looking forward.
        a = unit((s, .41, .19))
        frame = basis(a)
        c = (s*103, 893, 1370)
        _bulb(m, c, (27, 36, 8), 'tan', 12, 5, frame)
        _bulb(m, add(c, mul(a, 5)), (20, 28, 9), 'chocolate', 12, 6, frame)
        _bulb(m, add(c, mul(a, 10)), (15, 21, 9), 'dark', 12, 6, frame)
        _bulb(m, add(add(c, mul(a, 18)), (0, 6, 5)), (3.6, 3.6, 3.6), 'white', 7, 4)
        _tube(m, [(s*105, 853, 1401), (s*105, 877, 1402),
                  (s*101, 900, 1394), (s*96, 920, 1377)],
              [2, 7, 6, 2], 'tan', 7)
        # Ears cup towards the nose. Rotate the left one slightly back.
        ear = [(78, 782, 1410, 21, 16), (114, 759, 1425, 26, 31),
               (163, 746, 1444, 24, 42), (205, 731, 1463, 19, 40),
               (235, 727, 1480, 13, 27), (251, 723, 1490, 7, 10),
               (254, 722, 1496, 2, 3)]
        cups = []
        for x, y, z, depth, h in ear:
            cup = []
            for i in range(16):
                t = tau*i/16
                dent = max(0., cos(t))**3 * depth * .86 if 114 <= x <= 235 else 0.
                cup.append((s*x, y+depth*cos(t)-dent+(x-78)*.115*s, z+s*h*sin(t)))
            cups.append(cup)

        def pinna(j, i):
            if 0 < j < 5 and min(i, 15-i) < 3:
                return 'ivory' if min(i, 15-i) == 2 else 'tan'
            return 'chocolate' if j > 3 else 'wood'
        _loft(m, cups, pinna)


def _antler(m, s):
    """Palmated brow tine, back-swept beam and forward-facing crown."""
    def tine(t, r, *, beam=False):
        def velvet(j, i):
            if beam and j < 3:
                return 'chocolate'
            return 'tan' if j < len(t)-2 else 'ivory'
        _tube(m, [(s*x, y, z) for x, y, z in t], r, velvet, 10 if beam else 7)

    _bulb(m, (s*56, 783, 1460), (37, 42, 37), 'chocolate', 12)
    tine([(52, 782, 1448), (73, 770, 1495), (102, 746, 1533),
          (143, 708, 1562), (198, 641, 1588), (248, 583, 1619),
          (297, 549, 1654), (339, 541, 1699), (371, 562, 1744),
          (386, 601, 1777), (393, 662, 1797), (390, 736, 1812),
          (375, 812, 1826), (357, 869, 1835), (332, 915, 1854),
          (322, 933, 1865)],
         [28, 26, 24, 22, 20, 19, 19, 18, 18, 16, 16, 16, 15, 12, 6, 2],
         beam=True)
    # Flattened brow shovels are especially prominent on bulls.
    t = 16 if s > 0 else -10
    tine([(102, 746, 1533), (106, 801, 1537), (95, 862, 1526),
          (70, 934, 1514), (58, 999, 1514), (57, 1041, 1520),
          (52, 1075+t, 1537), (51, 1091+t, 1556)],
         [17, 15, 13, 12, 16, 17, 9, 2])
    tine([(60, 1011, 1516), (79, 1043, 1530), (94, 1065, 1553),
          (98, 1070, 1580+t)], [12, 12, 7, 2])
    tine([(58, 1038, 1515), (44, 1077, 1510), (38, 1110+t, 1517),
          (37, 1129+t, 1527)], [12, 10, 6, 2])
    # Bez tines between the brow and the outer branch.
    tine([(164, 684, 1571), (160, 737, 1601), (148, 801, 1624),
          (142, 872, 1639), (118, 932, 1662), (98, 973, 1692+t)],
         [17, 15, 14, 13, 8, 2])
    tine([(148, 799, 1622), (167, 831, 1656), (175, 845, 1685),
          (166, 854, 1706)], [11, 9, 6, 2])
    tine([(241, 593, 1614), (251, 595, 1652), (246, 603, 1697),
          (231, 624, 1736), (238, 647, 1774+t)], [15, 13, 11, 7, 2])
    tine([(247, 601, 1693), (265, 610, 1714), (273, 624, 1737),
          (271, 635, 1755)], [10, 9, 6, 2])
    # Crown with asymmetrical tips and gently curved rear guards.
    tine([(343, 543, 1706), (387, 519, 1720), (432, 493, 1724),
          (466, 465, 1757+t)], [14, 12, 8.5, 2])
    tine([(384, 601, 1776), (431, 597, 1815), (454, 604, 1853),
          (459, 622, 1885-t)], [16, 14, 9, 2])
    tine([(393, 660, 1797), (376, 676, 1832), (349, 707, 1877),
          (327, 730+t, 1912)], [15, 13, 9, 2])
    tine([(389, 737, 1810), (400, 775, 1844), (400, 816, 1875),
          (390, 845, 1894+t)], [13, 11, 6, 2])
    tine([(370, 826, 1828), (380, 878, 1814), (384, 936, 1817),
          (377, 966+t, 1828)], [12, 10, 6, 2])


def _band(m, p, u, v, a, b, width, n=28):
    """Convex leather with rolled edges and continuous brass piping."""
    w = cross(u, v)
    cross_section = [(-.5, -9), (-.5, 2), (-.42, 6), (-.33, 6), (-.30, 5),
                     (.30, 5), (.33, 6), (.42, 6), (.5, 2), (.5, -9)]
    profile = [_oval(add(p, mul(w, t*width)), a+r, b+r, n, u, v)
               for t, r in cross_section]
    paint = ['chocolate', 'red', 'yellow', 'red', 'red',
             'red', 'yellow', 'red', 'chocolate']
    _loft(m, profile, lambda j, i: paint[j], caps=False)


def _bell(m, p, size):
    x, y, z = p
    a = size
    _ring(m, p, a*.48, .12*a, 'orange', Y, 8)
    _bulb(m, (x, y, z-a*1.28), (a, a, a), 'yellow', 10, 5)
    # Equatorial raised rim and paired vents distinguish these from studs.
    m.cylinder((x, y, z-a*1.35), a*1.06, a*.17, 'orange', 10)
    for dx, dy in ((1, 0), (-1, 0), (0, -1)):
        _bulb(m, (x+dx*a*.82, y+dy*a*.82, z-a*1.76),
              (.21*a, .21*a, .26*a), 'chocolate', 6, 3)


def _tack(m):
    # Headstall and noseband. Set off the reins from the muzzle with a
    # cheek buckle and guide ring, and buckle the headstall under the ear.
    _band(m, (0, 1012, 1285), Z, X, 84, 83, 30, 20)
    _band(m, (0, 773, 1364), Z, X, 128, 115, 32, 20)
    _band(m, (0, 273, 882), Z, X, 269, 254, 68, 36)
    _band(m, (0, -159, 883), Z, X, 232, 236, 45, 32)
    _band(m, (0, 561, 1112), _NAPE, X, 193, 189, 74, 32)
    # Saddle fittings and brass rosettes along the spine.
    for y, z in ((273, 1151), (-159, 1112)):
        _bulb(m, (0, y, z), (27, 19, 10), 'orange')
        _ring(m, (0, y, z+12), 15, 4, 'yellow', Y, 10)
    for s in (-1, 1):
        def belt(points, r, color='red'):
            _tube(m, [(s*x, y, z) for x, y, z in points], r, color)

        belt([(112, 775, 1352), (125, 811, 1341), (119, 880, 1322),
              (104, 939, 1302), (97, 979, 1285), (105, 1007, 1272)], 10)
        _ring(m, rein(s), 20, 5, 'yellow', X, 12)
        _bulb(m, (s*96, 1009, 1276), (20, 15, 16), 'orange')
        m.cylinder((s*81, 1008, 1291), 8, 38, 'yellow', 8, (s, 0, 0))
        _bulb(m, (s*122, 778, 1347), (8, 16, 16), 'yellow')
        # Draw the pull from the traces up to the padded neck collar.
        belt([(257, 272, 847), (263, 361, 892), (239, 459, 973),
              (200, 550, 1084), (151, 666, 1037), (95, 711, 1004)],
             (20, 22, 22, 20, 15, 12), 'chocolate')
        belt([(270, 278, 850), (279, 365, 892), (255, 465, 974),
              (215, 550, 1084), (168, 672, 1036), (111, 717, 1002)],
             (10, 13, 13, 12, 8, 6))
        belt([(217, -162, 957), (233, -75, 964), (244, 20, 968),
              (238, 116, 962), (245, 213, 903), (253, 280, 849)], 15)
        belt([(229, -165, 952), (249, -75, 962), (257, 20, 965),
              (252, 116, 962), (258, 213, 903), (267, 280, 847)], 5, 'yellow')
        _ring(m, trace(s), 36, 8, 'yellow')
        _bulb(m, (s*242, 285, 858), (26, 24, 25), 'orange')
        for x, y, z in ((159, 274, 1096), (225, 274, 1019),
                        (151, -159, 1064), (222, -159, 978),
                        (185, 502, 1151), (195, 551, 1119)):
            _bulb(m, (s*x, y, z), (10, 12, 11), 'yellow', 8, 4)
        # Small bells hang from the traces and shoulder straps.
        for x, y, z, r in ((261, 105, 963, 27), (257, -69, 963, 25),
                           (274, 310, 878, 27), (224, 540, 1087, 24)):
            _bell(m, (s*x, y, z), r)


def body():
    m = Mesh()
    _torso(m)
    _ruff(m)
    _head(m)
    for s in (-1, 1):
        _antler(m, s)
    _tack(m)
    return m


def _limb(m, s, rows, n=16):
    """Muscle sections ascending from the distal joint."""
    bands = [_oval((s*x, y, z), width, depth, n) for z, x, y, width, depth, _ in rows]
    _loft(m, bands, lambda j, i: rows[j][-1])


def _upper(m, front, s):
    # The front elbow points back. The rear stifle folds forward above
    # the prominent hock. Continue well into the chest or haunch so a
    # rotating limb never opens a gap between these volumes.
    if front:
        rows = [
            (392, 148, 355, 11, 13, 'chocolate'),
            (401, 148, 355, 29, 34, 'chocolate'),
            (425, 148, 356, 41, 47, 'chocolate'),
            (449, 148, 358, 43, 48, 'chocolate'),
            (485, 148, 356, 39, 46, 'chocolate'),
            (542, 147, 339, 46, 59, 'chocolate'),
            (590, 146, 311, 56, 73, 'chocolate'),
            (637, 145, 286, 63, 91, 'wood'),
            (674, 144, 283, 72, 108, 'wood'),
            (715, 145, 304, 80, 118, 'wood'),
            (759, 147, 338, 86, 129, 'wood'),
            (813, 148, 360, 93, 143, 'wood'),
            (879, 146, 375, 96, 149, 'wood'),
            (940, 142, 371, 91, 144, 'wood'),
            (994, 131, 340, 78, 131, 'wood'),
            (1047, 122, 313, 62, 108, 'wood'),
            (1088, 106, 288, 43, 74, 'wood'),
            (1105, 92, 281, 15, 32, 'wood'),
        ]
    else:
        rows = [
            (384, 151, -575, 13, 17, 'chocolate'),
            (398, 151, -575, 33, 36, 'chocolate'),
            (418, 151, -575, 43, 49, 'chocolate'),
            (445, 151, -570, 48, 57, 'chocolate'),
            (463, 151, -551, 48, 68, 'chocolate'),
            (494, 151, -518, 48, 70, 'chocolate'),
            (536, 149, -474, 53, 83, 'chocolate'),
            (580, 147, -439, 59, 98, 'chocolate'),
            (636, 145, -396, 71, 125, 'wood'),
            (700, 146, -374, 87, 150, 'wood'),
            (752, 147, -384, 96, 166, 'wood'),
            (814, 145, -416, 102, 177, 'wood'),
            (889, 141, -448, 108, 179, 'wood'),
            (950, 137, -456, 102, 165, 'wood'),
            (1013, 129, -453, 90, 137, 'wood'),
            (1061, 115, -442, 67, 102, 'wood'),
            (1101, 109, -429, 47, 62, 'wood'),
            (1118, 102, -423, 19, 25, 'wood'),
        ]
    # Let the darker socks climb into the brown coat around the elbow
    # and stifle, avoiding a horizontal seam across an articulating limb.
    rings = []
    for j, (z, x, y, width, depth, tag) in enumerate(rows):
        row = _oval((s*x, y, z), width, depth, 20)
        if j in (6, 7, 8):
            tilt = {6: 14, 7: 24, 8: 10}[j] * (1 if front else -1)
            row = [(a, b, c+tilt*sin(tau*i/20)) for i, (a, b, c) in enumerate(row)]
        rings.append(row)
    _loft(m, rings, lambda j, i: rows[j][-1])


def _lower(m, front, s):
    _, (x, y, z), (u, v, _) = joints(front, s)
    # Slender cannon bone, tendon at the back and a short sloping pastern.
    # The welt above the hoof remains visible from behind in chase view.
    x, u = abs(x), abs(u)
    _limb(m, s, [
        (37, u, v-12, 24, 26, 'tan'),
        (60, u, v-15, 42, 46, 'tan'),
        (83, u, v-23, 40, 46, 'ivory'),
        (105, u, v-40, 36, 44, 'ivory'),
        (131, u, v-53, 39, 47, 'chocolate'),
        (150, u, v-58, 42, 52, 'chocolate'),
        (176, u, v-62, 37, 46, 'chocolate'),
        (207, u, v-63, 31, 39, 'chocolate'),
        (246, u-1, (v-63)*.70+y*.30, 28, 35, 'chocolate'),
        (326, x+1, (v-63)*.38+y*.62, 28, 35, 'chocolate'),
        (z-71, x, (v-63)*.18+y*.82, 31, 38, 'chocolate'),
        (z-31, x, y, 38, 43, 'chocolate'),
        (z, x, y, 42, 45, 'chocolate'),
        (z+28, x, y, 32, 35, 'chocolate'),
        (z+41, x, y, 11, 17, 'chocolate'),
    ])
    for h in (-1, 1):
        # Two independent splayed claws. Keep the soles on Z=0.
        _limb(m, s, [
            (0, u+23*h, v, 21, 62, 'dark'),
            (6, u+24*h, v+1, 23, 66, 'dark'),
            (16, u+25*h, v+1, 24, 65, 'dark'),
            (38, u+25*h, v-2, 24, 54, 'dark'),
            (62, u+21*h, v-12, 22, 41, 'dark'),
            (71, u+19*h, v-18, 18, 31, 'chocolate'),
            (76, u+18*h, v-19, 15, 18, 'chocolate'),
        ], 12)
        _tube(m, [(s*(u+21*h), v-75, 145), (s*(u+25*h), v-92, 119),
                  (s*(u+28*h), v-99, 90), (s*(u+31*h), v-96, 81)],
              [14, 16, 8, 2], 'dark', 8)


def leg(front, side, lower):
    """One articulated piece of a leg in the common body rest frame."""
    m = Mesh()
    if lower:
        _lower(m, front, side)
    else:
        _upper(m, front, side)
    return m
