"""Osmo Nano in a fixed ERA cradle. All dimensions in mm, +Y forward, +Z up.

The camera-only envelope follows https://www.dji.com/nano/specs. The profiles
and details are visual estimates from https://us.store.dji.com/products/osmo-nano.
The saddle, retention strap and hardware are an original mount design.
"""
from math import cos, pi, radians, sin, tau
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'whoops'))
from geometry import IDENTITY, Mesh, X, Y, add, local, unit


TILT = radians(20)
PITCH = (X, (0, cos(TILT), sin(TILT)), (0, -sin(TILT), cos(TILT)))
BODY_CENTER = (0, -5.2, 22.5)
LENS_X = -14.3
FRONT = (X, (0, 0, -1), Y)
TPU = 'red'


def rounded(width, height, radius, steps):
    """Counterclockwise outline with straight flats between the four arcs."""
    return [(sx*(width/2-radius) + radius*cos(angle),
             sy*(height/2-radius) + radius*sin(angle))
            for i, (sx, sy) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1)))
            for j in range(steps+1) for angle in [(i+j/steps)*pi/2]]


def moulding(m, center, size, radius, profile, colors, frame=IDENTITY, steps=3, smooth=()):
    """Each profile entry gives distance along the tool axis and edge inset."""
    w, h = size
    rings = [[add(center, local(frame, u, v, d))
              for u, v in rounded(w-2*b, h-2*b, radius-b, steps)]
             for d, b in profile]
    start, n = len(m.positions), len(rings[0])
    m.loft(rings, colors, caps=True)
    # Loft splits each band for hard edges. Blend the two normals at each
    # point of a rolled shoulder, keeping the seam and controls crisp.
    for k in smooth:
        for i in range(start+(2*k-1)*n, start+2*k*n):
            m.normals[i] = m.normals[i+n] = unit(add(m.normals[i], m.normals[i+n]))


def optics(m):
    # The fluted removable cover surrounds a recessed glass element. A few
    # narrow reflections suggest the lens coating on the opaque material.
    origin = (LENS_X, 0, 0)
    profile = [(11.1, 7), (11.1, 10.9), (12.3, 11.6), (12.3, 13),
               (13.7, 13.4), (14.04, 13.8), (14.04, 18), (13.64, 18.4),
               (13.02, 18.4), (12.7, 17.98), (12.7, 17.65), (11.45, 17.61),
               (8.24, 17.05), (7.93, 17.22), (7.7, 17.22), (7.48, 17.04),
               (5.7, 17.31), (3.0, 17.53), (2.54, 17.47), (2.17, 17.69),
               (1.75, 17.84), (1.35, 17.9)]
    colors = ['black', 'dark', 'black', 'black', 'dark', 'black', 'grey',
              'dark', 'black', 'black', 'black', 'dark', 'black', 'grey',
              'dark', 'black', 'black', 'dark', 'grey', 'teal', 'black']
    m.lathe(origin, profile, colors, 44, Y)
    for i in range(42):
        t = tau*i/42
        radial = (cos(t), 0, sin(t))
        m.box((LENS_X + 14.08*cos(t), 15.86, 14.08*sin(t)), (.40, 3.32, 1.09),
              'dark', frame=(radial, Y, (-sin(t), 0, cos(t))))
    # Shallow arcs follow the curve of the lens instead of a flat decal.
    for radius, start, end, y, thickness, color in (
            (6.88, .78, 1.88, 17.11, .12, 'blue'),
            (5.92, 3.83, 4.32, 17.25, .085, 'teal'),
            (2.94, .18, 1.32, 17.54, .13, 'blue')):
        m.cable([(LENS_X+radius*cos(a), y, radius*sin(a))
                 for i in range(9) for a in [start+(end-start)*i/8]],
                thickness, color, 6)
    m.cylinder((LENS_X+.66, 17.85, .58), .38, .11, 'lavender', 12, Y)


def camera():
    """Landscape camera in its own frame. Dock contacts face down."""
    m = Mesh()
    # The two end ports terminate 0.13 mm proud of the side wall.
    moulding(m, (.065, 0, 0), (57.17, 28.6), 6.8,
             [(-9.6, 3.95), (-9.33, 2.36), (-8.44, 1.04), (-7.21, .27),
              (-5.68, 0), (4.35, 0), (4.52, .18), (4.78, .18), (4.95, 0),
              (5.65, 0), (7.15, .29), (8.47, 1.09), (9.32, 2.39), (9.6, 3.95)],
             ['dark']*5+['black']*3+['dark']*5, FRONT, 6, (1, 2, 3, 4, 9, 10, 11, 12))
    optics(m)
    # Shutter button, red recording indicator, front mic and two end ports.
    moulding(m, (12.15, -.3, 14), (10.7, 7.85), 3.87,
             [(0, 0), (.44, 0), (.73, .46), (.93, 1.16), (1.0, 1.8)],
             ['black', 'grey', 'dark', 'dark'], steps=5)
    moulding(m, (23.45, 9.26, 0), (3.81, 6.56), 1.82,
             [(0, 0), (.45, .15), (.61, .58)], ['black', 'grey'], FRONT)
    moulding(m, (23.45, 9.81, 0), (1.23, 3.67), .59,
             [(0, 0), (.19, .11)], 'red', FRONT)
    m.cylinder((15.56, 9.52, 0), .64, .16, 'black', 14, Y)
    for y in (-3.6, 3.6):
        m.cylinder((-28.48, y, 0), .59, .17, 'black', 12, (-1, 0, 0))
    # Magnetic dock pad, contact grid and two latching recesses.
    m.box((0, 0, -14.27), (11.38, 9.7, .26), 'black', .88)
    for x in (-3, 0, 3):
        for y in (-3, -1, 1, 3):
            m.cylinder((x, y, -14.5), .52, .15, 'lavender', 8)
    for sign in (-1, 1):
        m.box((sign*19, 0, -14.26), (8.49, 8, .35), 'black', .7)
        m.box((sign*19, .7, -14.4), (3.63, 5, .18), 'grey', .5)
    return m


def strap(m):
    # Follow the case over the top, then pass through the slot in the tray.
    # Loft a closed loop of rectangular sections around X in the YZ plane.
    def loop(x, extra):
        return [(x, y, z-1.15) for y, z in
                rounded(19.1+2*extra, 30.8+2*extra, 3.86+extra, 5)]

    section = [(.6, 0), (.6, .75), (1, 1.08), (5.67, 1.08),
               (6.07, .75), (6.07, 0), (.6, 0)]
    m.loft([loop(x, extra) for x, extra in section],
           ['black', 'dark', 'black', 'dark', 'black', 'black'])
    m.box((3.33, -10.97, .18), (7.48, 1.65, 6.78), 'dark', .62)
    m.box((3.33, -11.89, .18), (5.14, .56, 4.62), 'black')
    m.box((3.33, -12.13, .08), (6.38, .66, 1.16), 'grey')
    m.box((3.33, 10.57, -7.2), (5.32, .41, 2.49), 'red')
    for i in range(6):
        m.box((3.33, 10.58, 1.18+i*1.58), (4.46, .26, .29), 'dark')


def saddle():
    m = Mesh()
    m.box((0, 0, -15.98), (51, 20, 3.6), TPU, 2.38)
    for side in (-1, 1):
        x = 19.75*side
        # Retaining lips support the camera at the ends. Keep the front
        # lip beneath the lower edge of the protruding lens housing.
        m.box((x, -9.7, -10.52), (8.92, 2.85, 12.26), TPU, .98)
        m.box((x, 9.1, -13.54), (9.12, 2.74, 5.33), TPU, .99)
        m.box((x, -11.09, -9.84), (6.26, .34, 1.26), TPU)
    strap(m)
    return m


def foot():
    """Level deck, wedge rails and four recessed hex socket heads."""
    m = Mesh()
    m.box((0, 0, 1.2), (29, 22, 2.4), TPU, 2.34)
    for sign in (-1, 1):
        # The rail follows the lower face of the tilted tray.
        p = [(sign*7, y, 1.85) for y in (-8.2, 9.86)]
        q = [add(BODY_CENTER, local(PITCH, sign*7, y, -17.29)) for y in (-9.41, 9.56)]
        outline = [p[0], p[1], q[1], q[0]]
        m.loft([[(x+dx, y, z) for x, y, z in outline] for dx in (-1.7, 1.7)],
               TPU, caps=True, smooth=False)
        for y in (-7.59, 7.59):
            x = sign*11.53
            m.lathe((x, y, 2.24), [(2.16, 0), (2.16, .47), (1.84, .74)],
                    ['grey', 'lavender'], 12)
            m.cylinder((x, y, 2.89), .94, .21, 'black', 6)
    return m


def build(mount):
    """Return the complete assembly at the centre of the frame's top deck."""
    m = Mesh()
    m.instance(foot(), mount)
    center = add(mount, BODY_CENTER)
    m.instance(saddle(), center, PITCH)
    m.instance(camera(), center, PITCH)
    return m
