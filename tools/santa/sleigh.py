"""Bake the original life-size Santa team. Millimetres, +Y forward, Z=0 on the runners."""
import argparse
from math import dist
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'whoops'))
from bake import encode
from geometry import Mesh, add, sub
import coach
import pilot
import reindeer

# Coordinates on the existing local material. Keep these out of global colour matching.
FINISHES = {'skin': (4148, 7668), 'chocolate': (316, 420),
            'tan': (5924, 7708), 'ivory': (2908, 2148), 'gold': (6012, 7892)}
ROW_Y = (3000, 5650, 8300, 10950)
HALF_TRACK = 800
PIVOT = (0, 280, 842)
# The hands are only 52 cm ahead of the eyes. A visibility pass using
# the preceding transform can put them behind the lens at cruise. Cover
# 50 ms at 60 m/s plus clearance for the near plane and turning. Apply
# to the suit and its meshlets only. The hidden head stays independent.
SUIT_VISIBILITY = ((-.60, -.30, .40), (.60, 3.40, 2.35))
# File order is also the relative mesh index used by mod/src/sleigh.rs.
NAMES = ('lfpv_santa_suit', 'lfpv_santa_head', 'lfpv_santa_lines', 'lfpv_deer',
         *(f'lfpv_deer_{axle}_{group}_{part}' for axle in ('fore', 'hind')
           for group in 'ab' for part in ('upper', 'lower')),
         'lfpv_santa_trace', 'lfpv_sleigh_off', 'lfpv_sleigh')


def leather(m, a, b, radius, droop, color):
    """Suspended strap with brass ferrules just inside the fittings."""
    delta = sub(b, a)
    length = dist(a, b)
    def point(t):
        x, y, z = (u + d*t for u, d in zip(a, delta))
        return x, y, z - 4*droop*t*(1-t)
    m.cable([point(i/12) for i in range(13)], radius, color, 8)
    for t in (0., 1.):
        u = t + (1-2*t)*min(0.15, 50/length)
        m.cable([point(t), point(u)], radius*1.43, 'gold', 9)


def hitch(trace=False):
    # Each strap runs along local +Y. In flight each end follows its own
    # fitting so a bank or turn cannot pull the leather out of the ring.
    m = Mesh()
    if trace:
        leather(m, (0, 0, 0), (0, 2650, 0), 12.5, 62., 'red')
    else:
        leather(m, (0, 0, 0), (0, 2200, 0), 11., 86., 'chocolate')
    return m


def pair():
    m = Mesh()
    deer = reindeer.body()
    for sign in (-1, 1):
        placement = sub((sign*HALF_TRACK, 0, 0), PIVOT)
        m.instance(deer, placement)
        for side in (-1, 1):
            # These lines rise and fall with the head, staying connected
            # to the fixed traces at the transverse harness pivot.
            a = add(placement, reindeer.trace(side))
            b = add(placement, reindeer.rein(side))
            leather(m, a, b, 8., 45., 'chocolate')
    return m


def paired_leg(front, group, lower):
    """One pivot shared along X by corresponding legs of the two animals."""
    m = Mesh()
    for driver in (-1, 1):
        side = driver*group
        _, y, z = reindeer.joints(front, side)[int(lower)]
        m.instance(reindeer.leg(front, side, lower), (driver*HALF_TRACK, -y, -z))
    return m


def parts():
    yield pilot.body()
    yield pilot.head()
    yield hitch()
    yield pair()
    for front in (True, False):
        for group in (1, -1):
            for lower in (False, True):
                yield paired_leg(front, group, lower)
    yield hitch(True)
    shell = coach.build()
    yield shell
    lit = Mesh()
    lit.instance(shell)
    lights = coach.lights()
    lights.colors = ['bulb_'+tag for tag in lights.colors]
    lit.instance(lights)
    yield lit


def bake(name, mesh):
    tags = {key for key in mesh.colors if key.startswith('bulb_')}
    assert bool(tags) == (name == 'lfpv_sleigh')
    # Restrict emissive indices to the single contiguous bulb range, even
    # when the same red or gold finish occurs on the coach.
    if tags:
        from bake import z
        uv = {k: tuple(round(v*8192) for v in z.ATLAS[k[5:]][1]) for k in tags}
    else:
        uv = {}
    return encode(name, mesh, packed_uv={**FINISHES, **uv}, emission=tags,
                  visibility=SUIT_VISIBILITY if name == 'lfpv_santa_suit' else ())


def generate(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for name, mesh in zip(NAMES, parts(), strict=True):
        data = bake(name, mesh)
        (folder / (name+'.mesh')).write_bytes(data)
        print(name, len(mesh.positions), 'vertices', len(mesh.faces), 'triangles', len(data), 'bytes')


if __name__ == '__main__':
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument('--out', type=Path, default=Path('loader/quad'))
    generate(args.parse_args().out)
