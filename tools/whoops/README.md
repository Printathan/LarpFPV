# Native whoop geometry

These are original procedural interpretations of the two libfpv presets. The
design references were BETAFPV's [Air65 II Freestyle](https://betafpv.com/products/air65-ii-brushless-whoop-quadcopter)
and [Meteor75 Pro](https://betafpv.com/products/meteor75-pro-brushless-whoop-quadcopter).
The generator uses no external models, logos, photographs or game files.

The preset motor spacing, blade diameters and camera tilt drive the geometry.
The shell, wiring, pack, finishes and detailing are visual approximations.
The Air has an open camera cage and the Meteor has a white molded canopy.
The blue guards use colored bevels with the existing opaque material.

| Preset | Motor centers (±X, ±Y, Z) mm | Prop diameter | Tilt | Mesh prefix |
| --- | --- | --- | --- | --- |
| Air65 II Freestyle | 23, 23, 26 | 31 mm | 20° | `lfpv65` |
| Meteor75 Pro | 28.6, 28.6, 32 | 45 mm | 25° | `lfpv75` |

The model uses X right, Y forward, Z up. The battery cage rests at Z = 0.
The generator converts millimeters to meters at export. Each model consists
of a frame, opposite-handed props A and B, and a static assembly. Use A for
front left and rear right, B for front right and rear left. Rear props start
at a half turn relative to the front.

## Offline reproduction

Run from the repository root with Python 3.12 or later. No pip packages are required.

```sh
python -B tools/whoops/test_whoops.py -v
python -B tools/whoops/bake.py --out build/whoops/meshes
```

The tests check the rest pose, dimensions, spindle and rim clearance, closed
surfaces, meshlet references, bounding spheres, material coordinates and
post-quantization normals. The outputs use the same mesh layout as the
[five-inch model](../quad/README.md). Before integration, compare the generated
files to the loader inputs and refresh the cache version and checksums if
the geometry has changed.
