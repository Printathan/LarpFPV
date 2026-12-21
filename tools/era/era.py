"""Two 5.1 x 3 x 3 assemblies and their shared right- and left-hand rotors.

Author in mm. +X right, +Y forward, +Z up from the skids. No game inputs.
"""
import argparse
from math import cos, sin, tau, atan2
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import frame
import nano
from geometry import Mesh, rz
from bake import encode

FINISHES = {'black': (1340, 6428), 'grey': (3175, 2767), 'olive': (4540, 2338)}
# Order matches native_quad.rs and spin.rs. Both versions can fall back to
# the complete static aircraft while the separate blades stream in.
NAMES = ('lfpv_era_frame', 'lfpv_era_a', 'lfpv_era_b', 'lfpv_era_static',
         'lfpv_era_nano', 'lfpv_era_n_static')
RADIUS = 64.77


def rotor(hand):
    """A pitched, swept tri-blade with a flanged hex locknut and shaft."""
    m = Mesh()
    m.lathe((0, 0, 0), [(6.35, -3), (7, -2.2), (7, 1.75), (6.2, 2.65)],
            ['red', 'red', 'red'], 26)
    m.lathe((0, 0, 0), [(5.9, 2.65), (5.9, 3.4), (5.25, 3.73)], 'black', 22)
    m.lathe((0, 0, 0), [(4.95, 3.73), (4.95, 6.8), (4.27, 7.42)], ['grey', 'black'], 6)
    m.lathe((0, 0, 0), [(3.5, 7.42), (3.18, 7.86), (2.45, 7.86)], 'black', 16)
    # M5 threaded shaft. Overall height from the 10.5 mm motor pad is 30.25 mm.
    m.lathe((0, 0, 0), [(2.36, 7.86), (2.5, 8.15), (2.36, 8.53),
                         (2.5, 8.95), (2.36, 9.33), (2.5, 9.75),
                         (2.36, 10.13), (2.5, 10.4), (2.15, 10.75)], 'lavender', 16)
    blade = Mesh()
    sections = []
    for radius, sweep, chord, thick in [
            (4.7, 0., 6.8, 2.6), (8, .9, 8.5, 2.4), (13, 2., 10.5, 2.1),
            (20, 3.4, 13, 1.86), (30, 4.1, 15.1, 1.58), (40, 3., 16., 1.35),
            (50, 1.3, 15.7, 1.19), (57, -.8, 13.65, 1.04),
            (61, -2., 11., .99), (63.1, -3., 7.6, .86),
            (64.17, -3.9, 4., .81), (64.6, -4., .92, .71)]:
        # Pitch is 3 inches of advance per revolution. Ease the incidence
        # into the moulded hub and mirror the camber on the opposite diagonal.
        angle = hand*atan2(76.2, tau*max(radius, 14.))
        section = []
        for u, v in [(1., 0.), (.94,.40), (.55,.64), (0.,.63), (-.76,.19),
                     (-1.,-.24), (-.55,-.30), (.28,-.36), (.88,-.31)]:
            y, z = hand*u*chord*.5, thick*v
            section.append((radius, hand*sweep + y*cos(angle) - z*sin(angle),
                            y*sin(angle) + z*cos(angle)))
        sections.append(section if hand > 0 else section[::-1])
    blade.loft(sections, 'red', caps=True)
    for i in range(3):
        m.instance(blade, frame=rz(i*tau/3 + hand*.38))
    return m


def assembled(body, a, b):
    m = Mesh()
    m.instance(body)
    for motor, blades in zip(frame.MOTORS, (a, b, b, a), strict=True):
        m.instance(blades, motor)
    return m


def parts():
    body = frame.build()
    a, b = rotor(-1), rotor(1)
    camera = Mesh()
    camera.instance(frame.build(action_cam=True))
    camera.instance(nano.build(frame.CAMERA_MOUNT))
    return (body, a, b, assembled(body, a, b), camera, assembled(camera, a, b))


def generate(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for name, mesh in zip(NAMES, parts(), strict=True):
        data = encode(name, mesh, packed_uv=FINISHES)
        (folder/(name+'.mesh')).write_bytes(data)
        print(name, len(mesh.positions), 'vertices', len(mesh.faces), 'triangles', len(data), 'bytes')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True)
    generate(parser.parse_args().out)
