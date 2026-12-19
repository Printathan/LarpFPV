"""Fin-edge diffusers for the two wings, in millimetres. No extra game objects."""
from collections import defaultdict
from math import cos, dist, sin, tau

from geometry import X, add, cross, mul, sub, unit


def _sections(points):
    # Use the moulding itself so that the rails follow both real edges.
    rows = defaultdict(list)
    for x, y, z in points:
        if abs(x) < 1e-7:
            rows[z].append(y)
    return rows


def _trace(frame, path, axis, profile, colors, *, recess=False):
    """Sweep a closed section. Split at the stripe seams so every triangle
    selects one swatch. Duplicate vertices at a seam keep the same normals.
    """
    count = len(profile)
    smooth = []
    for i, (x, y) in enumerate(profile):
        p, q = profile[i-1], profile[(i+1) % count]
        dx, dy, _ = unit(add(unit((x-p[0], y-p[1], 0)), unit((q[0]-x, q[1]-y, 0))))
        smooth.append((dy, -dx))
    prev = None
    for k, center in enumerate(path):
        a = sub(center, path[k-1]) if k else sub(path[1], center)
        b = sub(path[k+1], center) if k+1 < len(path) else a
        normal = cross(unit(add(unit(a), unit(b))), axis)
        # The Chupito's smaller lower fin has less clearance at the belly.
        t = max(0, min(1, (-center[2]-40)/8.5)) if recess else 0
        sink = .85 * t*t*(3-2*t)
        ring = [add(center, add(mul(axis, x), mul(normal, y-sink))) for x, y in profile]
        section = {}
        for j, color in enumerate(colors):
            for i in (j, (j+1) % count):
                if (i, color) in section:
                    continue
                section[i, color] = len(frame.positions)
                frame.positions.append(ring[i])
                u, v = smooth[i]
                frame.normals.append(unit(add(mul(axis, u), mul(normal, v))))
                frame.colors.append(color)
            if prev is not None:
                left, right = (j, color), ((j+1) % count, color)
                frame.faces.extend(((prev[left], prev[right], section[left]),
                                    (section[left], prev[right], section[right])))
        if k == 0 or k == len(path)-1:
            edge = ring[::-1] if k == 0 else ring
            hub = tuple(sum(a)/count for a in zip(*edge))
            for j in range(count):
                frame.plate([hub, edge[j-1], edge[j]], colors[-1])
        prev = section


def _round(points):
    rounded = [points[0]]
    for a, b, c in zip(points, points[1:], points[2:]):
        r = min(.35*dist(a, b), .35*dist(b, c), 2.55)
        p, q = (add(b, mul(unit(sub(v, b)), r)) for v in (a, c))
        for k in range(9):
            t = k/8
            rounded.append(add(add(mul(p, (1-t)**2), mul(b, 2*t*(1-t))), mul(q, t*t)))
    return rounded + [points[-1]]


def chupito_strips(frame, fin_points):
    rows = _sections(fin_points)
    upper = [(0, -54, 29.25)] + [(0, max(rows[z]), z) for z in sorted(rows) if z >= 30]
    lower = [(0, max(rows[z]), z) for z in sorted(rows, reverse=True) if z <= -13]
    upper += [(0, -190, 137), (0, -190, 28.6)]
    lower += [(0, -187, -48.5), (0, -187, -1)]
    profile = [(1.4*cos(i*tau/16), .60+1.55*sin(i*tau/16)) for i in range(16)]
    colors = ['led_green']*8 + ['green_base']*8
    _trace(frame, _round(upper), X, profile, colors)
    _trace(frame, _round(lower), mul(X, -1), profile, colors, recess=True)


def _fair(path):
    # Round the broader GT shoulder, keeping the long straight return straight.
    for _ in range(3):
        path = [path[0], *(add(mul(a, 1-t), mul(b, t))
                           for a, b in zip(path, path[1:]) for t in (.25, .75)), path[-1]]
    out = [path[0]]
    for p, q in zip(path[1:-1], path[2:]):
        a, b = unit(sub(p, out[-1])), unit(sub(q, p))
        if sum(x*y for x, y in zip(a, b)) < .999999 or dist(out[-1], q) > 40:
            out.append(p)
    return out + [path[-1]]


def mojito_strips(frame, fin_points):
    rows = _sections(fin_points)
    half = [(0, 2.63), (.51, 2.55), (.98, 2.31), (1.33, 1.95), (1.54, 1.52),
            (1.60, 1.05), (1.61, .70), (1.80, .57), (1.87, .39), (1.87, -.10),
            (1.73, -.28), (1.55, -.32), (1.40, -.89)]
    # Flip local X to keep the same outward winding as the round section.
    profile = [(-x, y) for x, y in half] + half[:0:-1]
    colors = ['amber_core' if min(y, profile[(i+1) % len(profile)][1]) >= 2.31
              else 'orange' for i, (_, y) in enumerate(profile)]
    for upper in (True, False):
        levels = sorted((z for z in rows if (z >= 34 if upper else z <= 0)), reverse=not upper)
        lead = [(0, max(rows[z]), z) for z in levels if (z >= 39 if upper else z <= -19)]
        aft = [(0, min(rows[z]), z) for z in reversed(levels)]
        if upper:
            aft = [p for p in aft if p[2] >= 45] + [(0, -429, 40), (0, -428.4, 37.5), (0, -427, 34)]
            dense = []
            for a, b in zip(lead, lead[1:]):
                n = 4 if a[2] <= 73 else 1
                dense.extend(add(mul(a, 1-i/n), mul(b, i/n)) for i in range(n))
            lead = dense + [lead[-1]]
        _trace(frame, _fair(lead + aft), X if upper else mul(X, -1), profile, colors)
