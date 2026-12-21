"""Original seated Father Christmas. Millimetres, +Y forward, +Z up.

The eyes, gloves and ends of the reins all share the sleigh's frame.
The head is a separate drawable so FPV sees the hands, not the beard.
"""
from math import cos, pi, sin, sqrt, tau
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'whoops'))
from geometry import Mesh, X, Y, Z, IDENTITY, add, sub, mul, unit, cross, basis, local, rz


EYE = (0, 0, 1740)
FISTS = ((-122, 520, 1462), (122, 520, 1462))
# The leather passes from between the curled fingers to above each index.
GRIP = ((-114, 524, 1502), (114, 524, 1502))


def mirrored(m, piece):
    """Reflect a completed right-hand detail, retaining outward winding."""
    m.instance(piece)
    start = len(m.positions)
    m.positions.extend((-x, y, z) for x, y, z in piece.positions)
    m.normals.extend((-x, y, z) for x, y, z in piece.normals)
    m.colors.extend(piece.colors)
    m.faces.extend((a+start, c+start, b+start) for a, b, c in piece.faces)


def smooth(m, rings, color, caps=True):
    """Loft with continuous lighting around the surface, except at creases."""
    n = len(rings[0])
    points = [p for r in rings for p in r]
    normals = []
    corners = {}
    for j, r in enumerate(rings):
        previous = rings[max(0, j-1)]
        following = rings[min(j+1, len(rings)-1)]
        for i, p in enumerate(r):
            a = sub(r[(i+1) % n], r[i-1])
            b = sub(following[i], previous[i])
            normals.append(unit(cross(a, b)))
    for j in range(len(rings)-1):
        for i in range(n):
            k, h = j*n+i, j*n+(i+1) % n
            for triangle in ((k, h, k+n), (k+n, h, h+n)):
                a, b, c = [points[t] for t in triangle]
                face = unit(cross(sub(b, a), sub(c, a)))
                out = []
                for t in triangle:
                    # The turn at the inside of an elbow or a curled lock
                    # can be tighter than the section itself.
                    normal = normals[t]
                    if sum(a*b for a, b in zip(normal, face)) < .26:
                        normal = face
                    key = (t, normal)
                    if key not in corners:
                        corners[key] = len(m.positions)
                        m.positions.append(points[t])
                        m.normals.append(normal)
                        m.colors.append(color)
                    out.append(corners[key])
                m.faces.append(tuple(out))
    if caps:
        # Some fabric sections are scalloped. A centred fan keeps the
        # triangles inside the edge even on a rippled coat or cuff.
        for r in (rings[0][::-1], rings[-1]):
            mid = tuple(sum(q)/n for q in zip(*r))
            for i, p in enumerate(r):
                m.plate([mid, p, r[(i+1) % n]], color)


def sections(m, profile, color, n=20, frame=IDENTITY, origin=(0, 0, 0), ripple=0):
    """Sections as (height, centre X, centre Y, radius X, radius Y)."""
    rings = []
    for z, x, y, w, d in profile:
        loop = []
        for k in range(n):
            t = tau*k/n
            fold = 1+ripple*(sin(7*t+.004*z)+.46*cos(11*t-.006*z))
            p = local(frame, x+w*cos(t)*fold, y+d*sin(t)*fold, z)
            loop.append(add(origin, p))
        rings.append(loop)
    smooth(m, rings, color)
    return rings


def oval(m, center, radii, color, n=10, bands=5, frame=IDENTITY):
    """Ellipsoid with shared poles and analytic normals."""
    x, y, z = radii
    start = len(m.positions)
    m.positions.append(sub(center, mul(frame[2], z)))
    m.normals.append(mul(frame[2], -1))
    for j in range(1, bands):
        b = pi*(j/bands-.5)
        for i in range(n):
            a = tau*i/n
            u, v, w = cos(a)*cos(b), sin(a)*cos(b), sin(b)
            m.positions.append(add(center, local(frame, u*x, v*y, w*z)))
            m.normals.append(unit(local(frame, u/x, v/y, w/z)))
    top = len(m.positions)
    m.positions.append(add(center, mul(frame[2], z)))
    m.normals.append(frame[2])
    m.colors.extend([color]*(top-start+1))
    for i in range(n):
        a = start+1+i
        b = start+1+(i+1) % n
        m.faces.append((start, b, a))
        for _ in range(1, bands-1):
            m.faces.extend(((a, b, a+n), (a+n, b, b+n)))
            a, b = a+n, b+n
        m.faces.append((a, b, top))


def sweep(m, points, radii, color, n=10, flat=1., axis=None):
    """Carry an oval section along a 3D seam, garment, or curl."""
    rings = []
    u = axis or basis(sub(points[1], points[0]))[0]
    for i, p in enumerate(points):
        w = unit(sub(points[min(len(points)-1, i+1)], points[max(i-1, 0)]))
        v = unit(cross(w, u))
        u = cross(v, w)
        r = radii if isinstance(radii, (float, int)) else radii[i]
        rings.append([add(p, add(mul(u, r*cos(tau*k/n)), mul(v, r*flat*sin(tau*k/n))))
                      for k in range(n)])
    smooth(m, rings, color)
    return rings


def bezier(a, b, c, d, n=10):
    out = []
    for i in range(n+1):
        t = i/n
        s = 1-t
        out.append(add(add(mul(a, s**3), mul(b, 3*s*s*t)),
                       add(mul(c, 3*s*t*t), mul(d, t**3))))
    return out


def fur(m, center, frame, rx, ry, width, depth, count, phase=0.):
    """Sculpt a soft continuous wool band, then add tufts at the edge."""
    profile = [(p*depth, 0, 0, rx+w*width, ry+w*width)
               for p, w in ((-.5, -.8), (-.53, -.32), (-.44, .09), (-.22, .27),
                            (.12, .31), (.41, .15), (.51, -.26), (.5, -.9))]
    sections(m, profile, 'white', count*2, frame, center, .022)
    for i in range(count):
        a = tau*i/count
        f = .84+.13*cos(i*7.5+phase)
        pos = local(frame, (rx-.12*width)*cos(a), (ry-.12*width)*sin(a),
                    depth*(.12*sin(3*a+phase)-.1))
        oval(m, add(center, pos), (.77*width*f, .77*width*f, .53*depth*f),
             'white' if i % 5 else 'ivory', 7, 4, frame)


def boots_and_trousers(m):
    # The hem rests against the turned boot cuffs just below the knee.
    sweep(m, [(145, -145, 1020), (155, -15, 1010), (175, 97, 1001),
              (181, 210, 981), (185, 285, 970), (196, 341, 938),
              (203, 365, 900), (206, 371, 860), (210, 382, 781)],
          [89, 123, 117, 108, 107, 104, 99, 90, 79], 'red', 24, .97, X)
    foot = Mesh()
    sections(foot, [(0, 0, 62, 76, 164), (12, 0, 62, 82, 172),
                    (31, 0, 62, 82, 171), (36, 0, 60, 78, 160)], 'chocolate')
    sections(foot, [(29, 0, 62, 81, 168), (51, 0, 66, 81, 168),
                    (80, 0, 69, 77, 162), (104, 0, 56, 72, 148),
                    (120, 0, 16, 69, 101), (141, 0, 0, 70, 87),
                    (156, 0, -1, 79, 91), (166, 0, -2, 72, 86),
                    (202, 0, -4, 77, 88), (230, 0, -7, 77, 85),
                    (300, 0, -10, 90, 94), (361, 0, -14, 94, 103),
                    (385, 0, -16, 92, 99)], 'dark', 24)
    sections(foot, [(177, 0, -3, 80, 91), (214, 0, -6, 81, 92)], 'chocolate')
    for x in (-25, 25):
        foot.box((x, 84, 196), (7, 11, 48), 'yellow', 2)
    for h in (174, 218):
        foot.box((0, 84, h), (55, 10, 7), 'yellow', 2)
    fur(foot, (0, -16, 364), IDENTITY, 98, 105, 28, 73, 17)
    m.instance(foot, (214, 392, 426), rz(-.14))


def coat(m):
    # A barrel chest, rounded paunch, and slight forward lean over the knees.
    profile = [(900, 0, -42, 167, 139), (933, 0, -43, 231, 202),
               (980, 0, -32, 268, 225), (1063, 0, -8, 288, 247),
               (1110, 0, -10, 280, 253), (1149, 0, -16, 265, 240),
               (1187, 0, -23, 252, 227), (1244, 0, -23, 253, 229),
               (1280, 0, -20, 274, 245), (1338, 0, -28, 266, 232),
               (1417, 0, -48, 251, 213), (1480, 0, -64, 239, 180),
               (1525, 0, -76, 221, 152), (1555, 0, -82, 189, 129),
               (1575, 0, -89, 124, 102), (1580, 0, -89, 91, 87)]
    sections(m, profile, 'red', 42, ripple=.018)
    fur(m, (0, -17, 1009), IDENTITY, 282, 239, 31, 83, 39)
    sections(m, [(1142, 0, -16, 266, 241), (1148, 0, -14, 278, 257),
                 (1166, 0, -17, 272, 251), (1228, 0, -18, 269, 247),
                 (1248, 0, -18, 271, 248), (1253, 0, -19, 257, 230)],
             'chocolate', 36)
    for x in (-78, 78):
        m.box((x, 233, 1198), (15, 22, 121), 'yellow', 5)
    for z in (1142, 1254):
        m.box((0, 236, z), (154, 24, 16), 'yellow', 6)
    for x in (-122, 121):
        m.box((x, 205, 1198), (24, 24, 120), 'dark', 5, rz(-x*.0038))
    m.box((40, 243, 1198), (104, 14, 12), 'orange', 3)
    for z, y in [(1095, 240), (1283, 225), (1358, 193), (1422, 163), (1507, 95)]:
        oval(m, (0, y, z), (39, 33, 68), 'white', 12, 7)
        oval(m, (0, y+30, z), (16, 9, 16), 'yellow', 10, 6)
    fur(m, (0, -60, 1543), IDENTITY, 170, 156, 46, 113, 23)


def sleeve(m):
    # Piecewise tailoring keeps the jacket gathered inside the elbow while
    # the outside seam follows the extended forearm to the glove cuff.
    sweep(m, [(176, -82, 1491), (223, -76, 1492), (263, -46, 1461),
              (290, 3, 1399), (305, 32, 1343), (319, 57, 1302), (322, 83, 1275),
              (318, 136, 1247), (305, 183, 1243), (290, 223, 1252),
              (271, 260, 1272), (255, 284, 1291), (245, 302, 1304),
              (232, 324, 1316), (218, 345, 1329), (200, 380, 1352),
              (182, 411, 1367), (169, 430, 1378)],
          [73, 97, 107, 106, 99, 105, 94, 101, 94, 96, 99, 92, 87, 99,
           93, 97, 100, 90], 'red', 24, .97, Y)
    tangent = unit((-48, 86, 65))
    fur(m, (172, 425, 1378), basis(tangent), 100, 95, 29, 89, 24)
    sweep(m, [(187, 395, 1356), (164, 434, 1392), (142, 472, 1423),
              (134, 497, 1440)], [71, 68, 52, 46], 'chocolate', 18, .9, X)
    sweep(m, [(156, 448, 1402), (150, 457, 1410), (146, 465, 1417)],
          [68, 69, 62], 'tan', 18, .93, X)
    # Flashed piping and an embossed brass clasp on each cuff.
    sweep(m, [(145, 468, 1419), (142, 473, 1424)], 61, 'yellow', 16, .91, X)
    oval(m, (129, 432, 1463), (12, 10, 12), 'gold', 12, 7)


def glove(m):
    # Right palm. Four leather-covered fingers fold back over the rein, and
    # the thumb comes over the top. The knuckles sit forward of the thumb.
    palm = sections(m, [(1447, 191, 499, 23, 18),
                        (1453, 190, 502, 31, 31), (1468, 191, 506, 39, 46),
                        (1496, 193, 510, 38, 54), (1527, 196, 509, 35, 56),
                        (1544, 197, 517, 33, 48), (1553, 199, 515, 26, 38),
                        (1558, 202, 517, 13, 23)], 'wood', 24)
    # Spacing and length decrease towards the little finger.
    for i, (z, reach, r) in enumerate([(1541, 0, 15.4), (1515, 4, 15.2),
                                       (1489, 1, 14.4), (1467, -6, 13.0)]):
        y = 553+reach
        path = [(205, y-19, z-1), (199, y-4, z), (187, y+8, z+1),
                (172, y+11, z+2), (158, y+8, z+1), (148+i, y, z-2),
                (144+i, y-12, z-4), (147+i, y-24, z-5),
                (155+i, y-30, z-6), (159+i, y-30, z-6)]
        sweep(m, path, [r*a for a in (.95, 1, 1.1, 1., .92, .95, .9, .84, .65, .36)],
              'wood', 14, .94, Z)
        sweep(m, [(x, y-1, z+r*.92) for x, y, z in path[1:6]], 1.15, 'chocolate', 6)
    thumb = sweep(m, [(177, 479, 1495), (169, 488, 1511), (160, 492, 1536),
                      (152, 505, 1552), (146, 521, 1553), (141, 535, 1548),
                      (138, 544, 1538), (135, 547, 1529), (135, 547, 1523)],
                  [23, 25, 24, 22, 19, 19, 17, 12, 5], 'wood', 18, .93, X)
    # Stitch directly on the glove's contours so the seams remain visible
    # when seen edge-on from the driver's seat.
    sweep(m, [r[12] for r in thumb[1:7]], [1., 2., 2., 2., 1.8, 1.], 'chocolate', 7)
    for i in (17, 18, 19):
        sweep(m, [r[i] for r in palm[3:]], [1., 1.7, 1.7, 1.5, .9], 'chocolate', 7)
    for row in palm[2:5]:
        sweep(m, row[-3:]+row[:3], [1., 2., 2., 2., 2., 1.], 'chocolate', 7)


def body():
    m = Mesh()
    coat(m)
    half = Mesh()
    boots_and_trousers(half)
    sleeve(half)
    hand = Mesh()
    glove(hand)
    half.instance(hand, sub(FISTS[1], (182, 520, 1510)))
    mirrored(m, half)
    return m


def face(m):
    # Jaw, temples and brow. Flatten the central part of the face slightly
    # so the eyes sit on one plane either side of the bridge.
    profile = [(1590, -53, 44, 38), (1608, -55, 65, 62),
               (1633, -63, 81, 72), (1668, -72, 91, 80),
               (1696, -75, 95, 86), (1721, -77, 95, 85),
               (1738, -78, 92, 77), (1753, -77, 95, 79),
               (1764, -78, 98, 87), (1782, -78, 98, 89),
               (1812, -81, 94, 82), (1839, -87, 73, 69), (1854, -90, 43, 42)]
    rings = []
    for z, cy, rx, ry in profile:
        row = []
        for i in range(44):
            a = tau*i/44
            y = sin(a)
            row.append((rx*cos(a), cy+ry*(y**.72 if y > 0 else y), z))
        rings.append(row)
    smooth(m, rings, 'skin')
    # Warm nose and a broad laugh behind the moustache.
    sections(m, [(1681, 0, 16, 7, 7), (1687, 0, 21, 18, 18),
                 (1695, 0, 23, 25, 23), (1708, 0, 22, 22, 26),
                 (1721, 0, 14, 15, 21), (1743, 0, 5, 12, 15),
                 (1764, 0, 0, 10, 9)], 'skin', 24)
    oval(m, (0, 18, 1657), (39, 4, 14), 'chocolate', 20, 8)
    sweep(m, [(-31, 21, 1664), (-18, 22, 1661), (0, 22, 1659),
              (18, 22, 1661), (31, 21, 1664)], [2, 4, 4, 4, 2], 'ivory', 10)
    right = Mesh()
    oval(right, (15, 28, 1690), (5, 5, 3), 'chocolate')
    oval(right, (50, -9, 1699), (35, 21, 26), 'skin', 16, 8)
    oval(right, (96, -82, 1707), (16, 22, 35), 'skin', 14, 8)
    oval(right, (109, -80, 1706), (4, 11, 19), 'tan', 10, 6)
    # Glasses sit low enough to see the smiling eyes over their rims.
    oval(right, (34, -5, EYE[2]), (17, 10.7, 7.8), 'ivory', 20, 8)
    oval(right, (33, 4, EYE[2]), (6.3, 2.3, 6.5), 'blue', 12, 6)
    oval(right, (33, 6, EYE[2]), (3.8, 1., 4.8), 'dark', 12, 6)
    oval(right, (35, 7, 1742), (1.5, .8, 1.5), 'white', 8, 4)
    sweep(right, [(14, 2, 1742), (24, 6, 1747), (35, 5, 1748),
                  (47, 0, 1746), (56, -6, 1741)], [1.1, 2, 2.6, 2., 1.1], 'wood', 7)
    sweep(right, [(14, 4, 1737), (24, 7, 1734), (37, 6, 1733),
                  (47, 1, 1734), (58, -6, 1739)], [2., 4., 5., 4., 1.], 'skin', 8)
    sweep(right, [(12, 7, 1757), (20, 10, 1762), (32, 11, 1766),
                  (43, 7, 1765), (57, 0, 1760), (68, -6, 1754)],
          [4, 9, 10, 9, 6, 2], 'white', 12)
    frame = [(47+28*cos(tau*i/28), 29-6*cos(tau*i/28), 1711+20*sin(tau*i/28))
             for i in range(29)]
    sweep(right, frame, 1.8, 'yellow', 7)
    sweep(right, [(74, 23, 1711), (80, 18, 1712), (92, -15, 1723),
                  (99, -62, 1737), (103, -87, 1737), (103, -98, 1726)],
          1.7, 'yellow', 7)
    mirrored(m, right)
    sweep(m, [(19, 35, 1714), (13, 40, 1720), (0, 42, 1722), (-13, 40, 1720),
              (-19, 35, 1714)], 2., 'yellow', 8)


def whiskers(m):
    sections(m, [(1356, 0, 191, 18, 18), (1387, 0, 180, 72, 51),
                 (1432, 0, 161, 111, 75), (1480, 0, 136, 136, 91),
                 (1540, 0, 98, 144, 97), (1590, 0, 67, 129, 85),
                 (1632, 0, 21, 102, 47), (1650, 0, 4, 79, 23)], 'ivory', 28, ripple=.042)
    right = Mesh()
    for i in range(9):
        # Wavy cheek tufts join the collar and flow down across the coat.
        t = i/8
        dz = 31*cos(i*3.7)
        x = 16+t*86
        y = -5+cos(t*pi*.5)*56
        z = 1628+80*t
        pts = [(x*.88, y-22, z), (x, y, z-27), (x*1.12, y+31, 1597),
               (x*1.16+7, 134-45*t, 1542+dz*.3), (x*1.26-8, 190-62*t, 1490),
               (x*1.28+7, 214-58*t, 1446+dz*.42),
               (x*1.2, 228-65*t, 1392+dz*.8+33*t),
               (x*1.18-15, 218-58*t, 1371+dz+40*t)]
        sweep(right, pts, [13, 22, 26, 28, 25, 22, 15, 3.5],
              'ivory' if i % 4 == 1 else 'white', 10, .86)
    for i in range(4):
        sweep(right, [(94, -34-i*18, 1783), (93+i*2, -38-i*18, 1738),
                      (98, -32-i*20, 1680), (105, -55-i*18, 1632),
                      (97, -45-i*28, 1572), (124, -49-i*26, 1532)],
              [14, 16, 22, 30, 29, 9], 'ivory' if i % 2 else 'white', 10)
    # Long divided locks down the chin, with overlapping curls on the nape.
    for i in range(6):
        t = i/5
        x = 9+88*t
        dy = -t*t*43
        a = 21*sin(4*i)
        sweep(right, [(x*.79, 25, 1642+37*t), (x*.83, 69+dy, 1627+35*t),
                      (x*.91+6, 134+dy, 1586+22*t), (x*1.1, 180+dy, 1551),
                      (x*1.13-6, 208+dy, 1502), (x*1.17+4, 238+dy, 1450+a),
                      (x*1.08+7, 249+dy, 1401+a), (x*.92-5, 233+dy, 1368+a),
                      (x*.78, 201+dy, 1340+a)],
              [13, 17, 20, 21, 21, 19, 16, 12, 3],
              'white' if i % 3 else 'ivory', 12)
        x = 9+18*i
        dy = 65*t*t
        sweep(right, [(x*.9, -165+dy, 1813), (x, -174+dy, 1770),
                      (x*1.05+2, -182+dy, 1725), (x*1.11-4, -176+dy, 1680),
                      (x*1.16+5, -170+dy, 1630), (x*1.25, -192+dy, 1585+a),
                      (x*1.38-8, -192+dy, 1533+a), (x*1.32, -165+dy, 1511+a)],
              [15, 20, 21, 23, 23, 21, 17, 4], 'white' if i % 3 else 'ivory', 11)
    sweep(right, [(0, 25, 1684), (16, 39, 1683), (34, 47, 1678), (54, 44, 1668),
                  (76, 36, 1663), (93, 26, 1668), (105, 22, 1682)],
          [11, 15, 17, 16, 13, 8, 2], 'white', 16)
    sweep(right, [(0, 40, 1688), (19, 52, 1687), (35, 60, 1681),
                  (55, 58, 1672), (79, 46, 1665), (99, 30, 1671)],
          [2, 5, 6, 5, 3, 1], 'ivory', 8)
    mirrored(m, right)


def cap(m):
    sections(m, [(1777, 0, -84, 97, 101), (1798, 0, -84, 118, 112),
                 (1823, 1, -84, 122, 119), (1859, 7, -86, 115, 115),
                 (1869, 8, -86, 123, 121), (1882, 10, -88, 118, 116),
                 (1910, 21, -100, 114, 115), (1945, 29, -112, 105, 108),
                 (1971, 43, -127, 89, 94), (1991, 67, -149, 79, 80),
                 (2007, 80, -160, 58, 58), (2015, 89, -167, 23, 22)],
             'red', 38, ripple=.034)
    sweep(m, [(61, -136, 1948), (112, -162, 1953), (149, -185, 1940),
              (177, -192, 1906), (192, -197, 1863), (198, -197, 1817),
              (200, -193, 1786), (197, -190, 1767)],
          [62, 57, 50, 42, 38, 26, 20, 11], 'red', 22, .96, Y)
    fur(m, (0, -82, 1813), IDENTITY, 121, 116, 30, 72, 31)
    pom = (198, -188, 1747)
    oval(m, pom, (51, 52, 54), 'white', 14, 9)
    for k in range(22):
        a = k*2.39996
        b = (2*k-21)/22
        h = sqrt(1-b*b)
        c = add(pom, mul((h*cos(a), h*sin(a), b), 40))
        oval(m, c, (18, 18, 20), 'ivory' if k % 4 == 0 else 'white', 7, 4)


def head():
    m = Mesh()
    face(m)
    whiskers(m)
    cap(m)
    return m
