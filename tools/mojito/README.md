# TBS Mojito GT native model

The [TBS kit gallery](https://www.team-blacksheep.com/product/tbs-mojito-gt-kit)
and the [Mojito GT product page](https://www.team-blacksheep.com/pp/tbs-mojito-gt)
provided visual references for the long fuselage, rounded tips, single dorsal
fin and four control surfaces. The [assembly manual](https://www.team-blacksheep.com/media/download/tbs-mojito-gt-kit/dl-0-gF566pv3QT1cXoUkIC49ZHSgZqrrvTsL.pdf)
provided the 1300 mm span and the 107 mm inboard and 82 mm outboard linkage
lengths. The generator creates original geometry from numeric profiles. Its
inputs contain no images, downloaded models or game resources.

The profiles and hardware placement are estimates from the product photos.
Coordinates use millimetres around the simulated centre of gravity with X
right, Y forward and Z up. The camera at (0, 392, 8) sits 8 mm behind the
intake lip. The belly reaches Z = −69, the foam fin reaches Z = 178 and
the upper LED strip reaches Z = 180.63. The
two-blade 8-inch pusher turns about (0, −486, 16). Each leading edge gets
seven collision probes, with two more near each hinge line and four along
the fuselage. Keep these coordinates in sync with the wing simulator and
`mod/src/world.rs`.

The host marks a wing with bit 31 of the v16 prop damage mask. For Mojito GT
it also sets bit 30, preserving identification of older Chupito recordings.
Bit 29 disables the LEDs. The pusher occupies the first motor slot. The next two floats carry the left
and right servo positions. Each side couples the inboard flaperon and the
outboard elevon, with ±19° and ±23° travel respectively. Each panel pivots
about a swept hinge with its own parallel servo arm and rigid pushrod.
For visibility in chase view, the GT animation maps normalized servo position
`x` to `4x / sqrt(1 + 15x²)` before applying those limits. At 10% input both
trailing edges move about 7 mm. Neutral, the end stops, servo timing, flight
physics and recorded inputs are unchanged. Live and replay use the same curve.
While the assembly is visible, `zrox.log` reports peak movement in mm for
the inner left/right and outer left/right panels, measured from the native
transforms relative to the wing over the preceding reporting interval.

The fixed wing, fuselage, bay covers and fins use graphite-grey foam. All
four movable panels use matte black plastic. The model uses two UV samples
from the local material for these finishes. The horns, linkages, propeller
and camera keep their own finishes. The renderer controls the final sheen.

Orange LED strips with a lighter amber centre follow both exposed fin
edges. The strips use the native `standard_emissive` material in the same
object as the frame, including the parked model. They share the original
colour map with the foam. Only the strips use the emissive shader. Bloom
depends on the renderer and no additional point light is attached.

The game's renderer draws 14 objects in flight. Switching the LEDs off
loads the ordinary shell on demand, with the same foam and linkages.
Only one body is visible at a time. A complete model
covers parking and streaming delays. The chase camera scales its default
distance by the span ratio of 1.625 to frame the entire wing.

## Rebuild and verify

From the project root, using Python 3.13 and a release build of `mod/`, run

```powershell
python -B tools/mojito/mojito.py --out loader/quad
python -B tools/mojito/test_mojito.py -v
. ./tools/env.ps1
./tools/chupito/test_native.ps1
```

Python checks the baked meshes, intake, bays, static pose, propeller and
linkages. The shared Rust harness checks both aircraft, including preset
identification, hinge and linkage motion, chase framing and narrow gaps
across a range of bank angles.

Keep all 15 `lfpv_mojito*.mesh` files in `loader/quad`. After geometry
changes, refresh the layout IDs and resource digests in `loader/src/quad_cache.rs`,
and the checksums and cache version in `mod/src/spin_files.rs`. The loader
builds native resources from the player's installation under
`%LOCALAPPDATA%\Printathan\QuadCache\1021-sleigh-era-v3`. Keep that cache private.
