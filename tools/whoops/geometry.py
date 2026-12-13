"""Small swept-surface primitives for the two whoops. All modelling units are mm."""
from dataclasses import dataclass, field
from math import cos, hypot, sin, tau

X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)
IDENTITY = (X, Y, Z)


def add(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def mul(a, n):
    return (a[0] * n, a[1] * n, a[2] * n)


def cross(a, b):
    return (a[1]*b[2] - a[2]*b[1], a[2]*b[0] - a[0]*b[2], a[0]*b[1] - a[1]*b[0])


def unit(a):
    return mul(a, 1.0 / hypot(*a))


def basis(axis):
    """Right-handed local axes with Z along axis."""
    w = unit(axis)
    u = unit(cross(Y if abs(w[1]) < .9 else X, w))
    return u, cross(w, u), w


def rz(angle):
    c, s = cos(angle), sin(angle)
    return (c, s, 0), (-s, c, 0), Z


def local(frame, x, y, z):
    return add(mul(frame[0], x), add(mul(frame[1], y), mul(frame[2], z)))


def circle(center, radius, u, v, n):
    return [add(center, add(mul(u, radius*cos(tau*i/n)), mul(v, radius*sin(tau*i/n))))
            for i in range(n)]


@dataclass
class Mesh:
    positions: list = field(default_factory=list)
    normals: list = field(default_factory=list)
    colors: list = field(default_factory=list)
    faces: list = field(default_factory=list)

    def instance(self, part, center=(0, 0, 0), frame=IDENTITY):
        start = len(self.positions)
        self.positions.extend(add(center, local(frame, *v)) for v in part.positions)
        self.normals.extend(local(frame, *v) for v in part.normals)
        self.colors.extend(part.colors)
        self.faces.extend((a + start, b + start, c + start) for a, b, c in part.faces)

    def plate(self, outline, color):
        """Convex polygon, CCW as seen from the outside."""
        normal = unit(cross(sub(outline[1], outline[0]), sub(outline[2], outline[0])))
        start = len(self.positions)
        self.positions.extend(outline)
        self.normals.extend([normal]*len(outline))
        self.colors.extend([color]*len(outline))
        self.faces.extend((start, start+i, start+i+1) for i in range(1, len(outline)-1))

    def loft(self, rings, colors, *, caps=False, smooth=True):
        """Join closed CCW sections. Materials split at each band, never across a face."""
        n = len(rings[0])
        if isinstance(colors, str):
            colors = [colors]*(len(rings)-1)
        if len(colors) != len(rings)-1 or any(len(r) != n for r in rings):
            raise ValueError('Mismatched sections or materials')
        for lo, hi, color in zip(rings, rings[1:], colors):
            if not smooth:
                for i in range(n):
                    j = (i+1) % n
                    self.plate([lo[i], lo[j], hi[j], hi[i]], color)
                continue
            # Keep crisp edges between bands, with continuous lighting around each ring.
            start = len(self.positions)
            for ring in lo, hi:
                for i, p in enumerate(ring):
                    # Average directions rather than lengths. On a twisted
                    # blade a long chord would swamp the narrow trailing edge.
                    tangent = add(unit(sub(p, ring[i-1])), unit(sub(ring[(i+1) % n], p)))
                    self.positions.append(p)
                    self.normals.append(unit(cross(tangent, sub(hi[i], lo[i]))))
                    self.colors.append(color)
            for i in range(n):
                a, b = start+i, start+(i+1) % n
                self.faces.extend(((a, b, a+n), (a+n, b, b+n)))
        if caps:
            self.plate(rings[0][::-1], colors[0])
            self.plate(rings[-1], colors[-1])

    def lathe(self, base, profile, colors, n=16, axis=Z, caps=True):
        """A rotational profile described by (radius, height) samples."""
        u, v, w = basis(axis)
        rings = [circle(add(base, mul(w, z)), radius, u, v, n) for radius, z in profile]
        self.loft(rings, colors, caps=caps)

    def cylinder(self, base, radius, height, color, n=12, axis=Z):
        self.lathe(base, [(radius, 0), (radius, height)], color, n, axis)

    def box(self, center, size, color, bevel=0, frame=IDENTITY):
        x, y, z = (d*.5 for d in size)
        b = bevel
        outline = [(-x, -y), (x, -y), (x, y), (-x, y)]
        if b > 0:
            if b >= min(x, y):
                raise ValueError('Chamfer too large')
            outline = [(-x+b, -y), (x-b, -y), (x, -y+b), (x, y-b),
                       (x-b, y), (-x+b, y), (-x, y-b), (-x, -y+b)]
        self.loft([[add(center, local(frame, a, c, h)) for a, c in outline] for h in (-z, z)],
                  color, caps=True, smooth=False)

    def beam(self, a, b, width, depth, color):
        """A rectangular rib, width measured horizontally."""
        w = unit(sub(b, a))
        u = unit(cross(Z if abs(w[2]) < .99 else Y, w))
        self.box(mul(add(a, b), .5), (width, depth, hypot(*sub(b, a))), color,
                 frame=(u, cross(w, u), w))

    def cable(self, path, radius, color, n=7):
        """Transport a circular section along the path, avoiding visible twists."""
        if len(path) == 2:
            delta = sub(path[1], path[0])
            self.cylinder(path[0], radius, hypot(*delta), color, n, delta)
            return
        rings = []
        u = basis(sub(path[1], path[0]))[0]
        for i, p in enumerate(path):
            t = unit(sub(path[min(i+1, len(path)-1)], path[max(0, i-1)]))
            v = unit(cross(t, u))
            u = cross(v, t)
            rings.append(circle(p, radius, u, v, n))
        self.loft(rings, color, caps=True)

    def bend(self, points, radius, color, segments=8, n=7):
        a, b, c, d = points
        def curve(t):
            s = 1-t
            return add(add(mul(a, s**3), mul(b, 3*s*s*t)),
                       add(mul(c, 3*s*t*t), mul(d, t**3)))
        self.cable([curve(i/segments) for i in range(segments+1)], radius, color, n)
