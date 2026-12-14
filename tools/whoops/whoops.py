"""Original Air65 II Freestyle and Meteor75 Pro geometry. X right, Y front, Z up."""
from dataclasses import dataclass
from math import cos, pi, radians, sin, tau

from geometry import Mesh, X, Y, Z, add, basis, local, mul, rz


@dataclass(frozen=True)
class Airframe:
    arm: float       # X and Y components of the motor center
    height: float    # prop center above the underside of the battery cage
    blade: float
    rim: float
    motor: float
    tilt: float
    board: float
    pack: tuple      # W, L, H

    @property
    def meteor(self):
        return self.blade > 20

    @property
    def hubs(self):
        return [(x*self.arm, y*self.arm, self.height)
                for y in (1, -1) for x in (-1, 1)]


MODELS = {
    '65': Airframe(23, 26, 15.5, 17, 4.55, 20, 15.1, (11.7, 60, 6.6)),
    '75': Airframe(28.6, 32, 22.5, 24.5, 6.65, 25, 19.2, (16, 67, 8.6)),
}


def rotor(model, hand):
    """Cambered, twisted three-blade prop with the origin at its hub."""
    m = Mesh()
    r = model.blade
    root = 2.55 if model.meteor else 2.1
    m.lathe((0, 0, 0), [(root-.24, -1.55), (root, -1.3), (root, 1.18),
                        (root-.26, 1.45), (.86, 1.45), (.65, 1.17)],
            ['lavender', 'white', 'white', 'white', 'lavender'], 24)
    m.cylinder((0, 0, 1.1), .52, .24, 'dark', 16)
    # Sample each blade radially. The rotor on the opposite diagonal has
    # the same pitch but mirrored sweep and leading edge.
    blade = Mesh()
    rings = []
    for distance, half_width, sweep, angle, thickness in [
            (.085, .063,  .000, 40, .035),
            (.185, .081,  .020, 37, .032),
            (.320, .117,  .040, 32, .026),
            (.490, .151,  .048, 27, .021),
            (.665, .157,  .035, 23, .017),
            (.820, .147,  .010, 20, .015),
            (.920, .121, -.019, 18, .013),
            (.976, .077, -.046, 17, .011),
            (.996, .026, -.056, 16, .008)]:
        theta = radians(angle * hand * (.82 if model.meteor else 1))
        ring = []
        for u, v in [(1, 0), (.88, .60), (.24, 1), (-.73, .45), (-1, -.3),
                     (-.72, -.57), (.28, -.51), (.93, -.36)]:
            y, z = u*half_width, v*thickness
            ring.append((distance*r, (y*cos(theta)-z*sin(theta)+sweep*hand)*r,
                         (y*sin(theta)+z*cos(theta))*r))
        rings.append(ring)
    blade.loft(rings, 'white', caps=True)
    for i in range(3):
        m.instance(blade, frame=rz(tau*i/3 + hand*.27))
    return m


def pod(model):
    """One motor and duct, with the center of the aircraft along local -X."""
    m = Mesh()
    r, bell = model.rim, model.motor
    air = not model.meteor
    inner = model.blade + (.60 if air else .82)
    crown, depth = (3.2, 5.5) if air else (4.1, 7.3)
    # Bell-mouth rim, thinner undercut and scalloped lower edge. A narrow
    # brighter bevel suggests the thin molded plastic with the opaque shader.
    rings = []
    for radius, height, wave in [
            (r-.43, -depth, 1), (r-.20, -depth+.36, 1),
            (r-.16, crown-1.3, 0), (r, crown-.6, 0), (r, crown-.18, 0),
            (r-.22, crown, 0), (inner+.29, crown, 0), (inner, crown-.52, 0),
            (inner, -depth+.25, 1), (inner+.17, -depth, 1), (r-.43, -depth, 1)]:
        ring = []
        for i in range(64):
            a = tau*i/64
            z = height - wave*(.5 + .5*cos(3*a))**3*(1.1 if air else 1.6)
            ring.append((radius*cos(a), radius*sin(a), z))
        rings.append(ring)
    m.loft(rings, ['blue', 'blue', 'teal' if air else 'blue', 'blue',
                   'light_teal' if air else 'lavender', 'blue', 'lavender',
                   'blue', 'blue', 'blue'])

    base = -10 if air else -12.6
    for i in range(3):
        axes = rz(i*tau/3)
        # Tapering open Y cage under each propeller. Forks terminate in the wall.
        node = local(axes, .62*r, 0, base+1.8)
        m.beam(local(axes, bell*.60, 0, base), node, 1.25 if air else 1.7, 1.2, 'blue')
        for side in (-1, 1):
            edge = local(axes, (r-.54)*cos(.18), side*(r-.54)*sin(.18), -depth+.28)
            m.beam(node, edge, .89 if air else 1.26, 1.08, 'blue')
        anchor = local(axes, .82*bell, 0, base-1.2)
        m.cylinder(anchor, .76, .65, 'lavender', 9)
        m.cylinder(add(anchor, (0, 0, -.06)), .40, .12, 'dark', 6)

    # Motor foot, textured coils, dark bell with milled edges, exposed shaft.
    m.lathe((0, 0, 0), [(bell*.83, base-1), (bell+.32, base-.74),
                        (bell+.32, base+.67), (bell-.10, base+.93)],
            ['blue', 'blue', 'lavender'])
    m.cylinder((0, 0, base+.79), bell-.66, -base-4, 'dark', 18)
    for i in range(9):
        axes = rz(tau*i/9)
        m.box(local(axes, bell-.68, 0, base+2.13), (.82, bell*.46, 2.1),
              'orange', .16, axes)
    m.lathe((0, 0, 0), [(bell-.52, base+2.86), (bell, base+3.22),
                        (bell, -3.54), (bell-.31, -3.14), (bell-.92, -3.03)],
            ['lavender', 'dark', 'lavender', 'dark'], 24)
    m.cylinder((0, 0, -3.15), 1.62, .64, 'dark', 14)
    m.cylinder((0, 0, -2.6), .57, 1.47, 'lavender', 12)
    for i in range(6):
        axes = rz(tau*i/6)
        m.box(local(axes, bell*.47, 0, -3.01), (bell*.63, .76, .34), 'lavender', .12, axes)
        m.box(local(axes, bell*.60, bell*.24, -3.025), (bell*.26, .50, .14), 'orange', .12, axes)
    return m


def frame(m, model):
    a, z, r = model.arm, model.height, model.rim
    deck = model.board
    big = model.meteor
    part = pod(model)
    for i in range(4):
        axes = rz(pi/4+i*pi/2)
        m.instance(part, local(axes, a*2**.5, 0, z), axes)
        # Motor leads run below the blades, over each load-bearing arm.
        motor_base = z - (12.6 if big else 10)
        m.beam(local(axes, 6, 0, deck-3.7), local(axes, a*2**.5-1, 0, motor_base),
               3.35 if big else 2.6, 1.81, 'blue')
        for j in (-1, 0, 1):
            m.bend([local(axes, x, j*.67, h) for x, h in [
                (10.6, deck+.73), (16, deck+.85), (a*2**.5-11, motor_base+1.28),
                (a*2**.5-3, motor_base+1.23)]], .32, 'dark', 5, 6)

    # Open, triangulated bridges link neighboring ducts to the board mounts.
    for i in range(4):
        axes = rz(i*pi/2)
        for s in (-1, 1):
            p = local(axes, 15, 0, deck-2)
            q = local(axes, a, s*(a-r+.46), z-4.2)
            d = local(axes, a+r*.37, s*(a-.93*(r-.41)), z-3)
            m.beam(p, q, 1.6, 1.5, 'blue')
            m.beam(q, d, 1.08, 1.27, 'blue')
            m.beam(d, local(axes, a+3, 0, z-3.7), 1.26, 1.3, 'blue')
        m.beam(local(axes, a+3, 0, z-3.7), local(axes, 15, 0, deck-2), 1.65, 1.47, 'blue')
        m.beam(local(axes, a-4, -(a-r+.82), z-4.7),
               local(axes, a-4, a-r+.82, z-4.7), 1.11, 1.13, 'blue')


def electronics(m, model):
    h = model.board
    # Diamond-shaped AIO, edge pads, mounting grommets and socket.
    m.box((0, 0, h), (25.5, 25.5, 1.05), 'dark', 1.7, rz(pi/4))
    m.box((0, 0, h+.84), (6, 6, .73), 'blue', .21)
    for i in range(4):
        axes = rz(i*pi/2)
        m.cylinder(local(axes, 14.5, 0, h-3), 1.73, 2.6, 'blue')
        m.cylinder(local(axes, 14.5, 0, h+.42), 1.54, 1.27, 'dark')
        m.cylinder(local(axes, 14.5, 0, h+1.61), 1.07, .34, 'lavender')
        m.cylinder(local(axes, 14.5, 0, h+1.91), .49, .10, 'dark', 6)
        side = rz(pi/4+i*pi/2)
        for k in range(-3, 4):
            m.box(local(side, 11.83, k*2.25, h+.55), (1.54, 1.36, .17), 'yellow', .18, side)
        for k in (-1, 0, 1):
            m.box(local(side, 8.3, k*3.7, h+1), (3.3, 3.04, 1), 'dark', .22, side)
            m.box(local(side, 9.72, k*3.7, h+1.13), (.34, 2.31, .84), 'lavender', 0, side)
    m.box((0, -14.45, h-1.18), (8, 5.6, 2.47), 'lavender', .6)
    m.box((0, -17.24, h-1.18), (6.8, .16, 1.65), 'dark')
    m.box((0, -17.36, h-1.18), (4.65, .14, .59), 'white')
    for i, color in enumerate(('red', 'yellow', 'teal')):
        m.box((10.4, i*1.84-1.84, h+.82), (1.18, 1.22, .68), color)


def battery(m, model):
    w, length, height = model.pack
    # Pouch cell, crimped ends and a printed wrap visible through the open sled.
    j = 1.3 + height*.5
    m.box((0, 0, j), (w, length, height), 'dark', .98)
    m.box((0, 0, j), (w+.2, length-6, height+.16), 'lavender', .65)
    m.box((0, 0, j), (w+.36, length-11, height+.28), 'teal', .51)
    for s in (-1, 1):
        m.box((0, s*(length*.5-7), j), (w+.43, 1.1, height+.33), 'white')
        for i in range(3):
            m.box((s*(w*.5+.21), 13.4+i*2.65, j), (.14, 1.43, height*.67),
                  'yellow' if i == 0 else 'white')
    for i in range(4):
        m.box((0, 14.56+i*2, 1.135), (w*.64, .99, .13), 'white')
    beam_x = w/2+.71
    # The lower edges of the two bands define the resting plane z=0.
    for s in (-1, 1):
        m.box((s*beam_x, 0, model.board-3.8), (1.42, 25.5, 1.5), 'blue')
        y = s*9.8
        m.box((0, y, .65), (w+2.81, 3.3, 1.3), 'blue', .49)
        m.box((0, y, height+2.14), (w+2.8, 2.82, 1.32), 'blue')
        for t in (-1, 1):
            m.beam((t*beam_x, y, .69), (t*beam_x, y, model.board-3.1), 1.34, 2.76, 'blue')
            m.beam((t*beam_x, y, height+2), (t*14.5, 0, model.board-1.66), 1.58, 1.7, 'blue')
            m.beam((t*beam_x, y, height+2), (0, s*14.5, model.board-1.66), 1.58, 1.7, 'blue')
    # Plug, molded collars and red/black power leads looping forward to the PCB.
    tail = -length*.5
    m.box((0, tail-1.94, j), (7.3, 5.31, 4.3), 'white', .61)
    m.box((0, tail-4.39, j), (7.48, .75, 4.49), 'lavender')
    m.box((0, tail-6.4, j), (7.2, 3.41, 4.1), 'white', .47)
    for s, color in ((-1, 'dark'), (1, 'red')):
        m.bend([(s*1.42, tail-7.73, j), (s*1.67, tail-15, j+4.6),
                (s*1.82, tail-13, model.board+5), (s*1.74, tail+.32, model.board+1.84)],
               .85, color, n=8)
        m.bend([(s*1.74, tail+.32, model.board+1.84), (s*1.8, tail+5, model.board+.35),
                (s*5, -18, model.board-1.22), (s*5, -10, model.board+.7)], .85, color, n=8)


def lens(m, model, base):
    axis = (0, cos(radians(model.tilt)), sin(radians(model.tilt)))
    frame = (X, (0, axis[2], -axis[1]), axis)
    m.box(base, (12.65, 12.3, 4.3), 'dark', 1.34, frame)
    m.lathe(base, [(5.72, 1.74), (5.72, 3.1), (5.09, 3.7), (5.09, 6.25),
                   (5.38, 6.46), (5.38, 7.25), (4.92, 7.77), (4.26, 7.77),
                   (4.01, 7.35), (3.52, 7.41), (2.76, 7.78), (1.42, 8.1)],
            ['dark', 'lavender', 'dark', 'dark', 'dark', 'dark', 'lavender',
             'dark', 'dark', 'teal', 'dark'], 32, axis)
    m.cylinder(add(base, local(frame, 1.9, -1.32, 7.86)), .64, .13, 'light_teal', 10, axis)
    m.cylinder(add(base, local(frame, 2.63, -.48, 7.76)), .26, .14, 'white', 9, axis)
    for i in range(16):
        t = tau*i/16
        p = add(base, local(frame, 5.09*cos(t), 5.09*sin(t), 4.02))
        m.cylinder(p, .21, 2, 'dark', 5, axis)


def open_cage(m, model):
    """Reinforced camera hoop and narrow, open truss of the Air."""
    base = (0, 8.1, 29.45)
    lens(m, model, base)
    center = (0, 8.28, 29.9)
    forward = (0, .94, .342)
    m.lathe(center, [(7.89, -2.45), (8.02, -2.28), (8.02, .98), (7.63, 1.45),
                     (6.39, 1.45), (6.39, -2.45), (7.89, -2.45)],
            ['blue', 'blue', 'light_teal', 'blue', 'blue', 'blue'], 30, forward, False)
    for s in (-1, 1):
        m.bend([(s*4.24, 6.38, 35.21), (s*5.6, -.74, 40.32),
                (s*4.54, -8.6, 35.2), (s*1.7, -14.05, 17.28)], 1.07, 'blue', 10, 8)
        m.bend([(s*14.33, 0, 16), (s*12.1, 1, 22), (s*9.18, 4.6, 25.8),
                (s*7.5, 8.1, 29.4)], 1.41, 'blue', 7, 8)
        m.bend([(s*14.33, 0, 16), (s*11.7, -3.83, 22.56), (s*5, -7.4, 29),
                (s*4.24, -7.68, 30.65)], .95, 'blue', 7, 8)
        m.beam((s*7.27, 7.8, 28), (s*3, 13.45, 16.6), 1.86, 1.51, 'blue')
        m.cylinder((s*7.66, 8.14, 29.42), 1.77, .74, 'blue', 12, (s, 0, 0))
        m.cylinder((s*8.22, 8.14, 29.42), .93, .43, 'lavender', 10, (s, 0, 0))
        m.cylinder((s*8.6, 8.14, 29.42), .41, .19, 'dark', 6, (s, 0, 0))
        m.bend([(s*1.58, 6.3, 27.6), (s*4.37, 2, 21), (s*5.44, -6, 24),
                (s*4, -5, 15.6)], .57, 'yellow' if s > 0 else 'dark')
    m.beam((-4.75, 0, 36.37), (4.75, 0, 36.37), 1.61, 1.46, 'blue')
    m.beam((-3.8, -8, 30.7), (3.8, -8, 30.7), 1.9, 1.53, 'blue')
    m.box((0, -13.81, 17.48), (5.04, 3.38, 2.57), 'blue', .61)
    m.box((0, 13.31, 16.57), (7.48, 2.89, 1.84), 'blue', .55)


def micro_canopy(m, model):
    """The Meteor's white streamlined shell has raised cheeks and side louvers."""
    # Cross sections (front to rear) with integral brows above the lens.
    profile = [(14.45, 5.84, 25.64, 37.8), (11.6, 8.32, 22.94, 40.79),
               (6.2, 9.71, 21.91, 42.28), (0, 10.87, 21.54, 41.2),
               (-6.6, 9.28, 22.51, 37.3), (-12.9, 6.53, 23.37, 31.93),
               (-16.8, 3.62, 23.17, 27.44)]
    rings = []
    for y, width, floor, peak in profile:
        rings.append([(x*width, y, floor+(peak-floor)*h) for x, h in [
            (-.79, 0), (.79, 0), (1, .15), (.94, .61), (.74, .84), (.41, .98),
            (0, 1), (-.41, .98), (-.74, .84), (-.94, .61), (-1, .15)]])
    m.loft(rings, 'white', caps=True)
    lens(m, model, (0, 12.41, 33.76))
    for s in (-1, 1):
        m.beam((s*9, 0, 27), (s*14.57, 0, 20.8), 5.78, 2.42, 'white')
        m.beam((s*8.25, 6, 25.88), (s*3.25, 13, 20), 2.73, 2.39, 'white')
        m.beam((s*7.46, -6.6, 25.23), (s*1.33, -14.16, 20.67), 2.15, 2.7, 'white')
        m.cylinder((s*13.92, 0, 21.2), 1.21, 1.57, 'lavender', 12)
        m.cylinder((s*13.92, 0, 22.7), .55, .14, 'dark', 6)
        for i in range(3):
            # Recess contrast and a projecting molded lip on each cooling slit.
            y = .84 + i*2.46
            x = 10.55-.18*y
            m.beam((s*x, y, 27.7), (s*(x-.35), y+.69, 32.43), 1.25, 1.3, 'blue')
            m.beam((s*(x-.1), y+.67, 27.33), (s*(x-.54), y+1.36, 32.19), .74, 1.53, 'white')
        m.beam((s*4.38, -7, 36.34), (s*4.7, 2.18, 41.7), 1.23, .98, 'white')
        m.beam((s*1.65, -10.88, 33.63), (s*3.34, -4.61, 38.52), .83, .89, 'blue')
    m.box((0, -16.35, 25.68), (5.34, 2.32, 2.97), 'white', .53)
    m.box((0, -17.55, 25.67), (3.11, .28, 1.19), 'red')


def antenna(m, model):
    h = 26 if model.meteor else 28
    m.bend([(0, -9, model.board+.34), (0, -5.7, h+4), (0, -13, h+1.2),
            (0, -23, h+3.8)], .61, 'dark', 10, 8)
    m.cable([(0, -21.3, h+3.39), (0, -37.9, h+7.71)], 1, 'dark', 10)
    m.cable([(0, -22, h+3.58), (0, -24, h+4.1)], 1.21, 'lavender', 10)
    m.cable([(0, -37.5, h+7.6), (0, -38.69, h+7.92)], 1.06, 'dark', 10)


def build(key):
    model = MODELS[key]
    body = Mesh()
    frame(body, model)
    electronics(body, model)
    battery(body, model)
    (micro_canopy if model.meteor else open_cage)(body, model)
    antenna(body, model)
    a, b = rotor(model, -1), rotor(model, 1)
    full = Mesh()
    full.instance(body)
    for k, part in enumerate((a, b, b, a)):
        full.instance(part, model.hubs[k], rz(pi if k >= 2 else 0))
    return body, a, b, full
