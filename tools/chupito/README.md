# Chupito native model

The [TBS manual, pages 10–12 and 26–28](https://www.team-blacksheep.com/media/files/tbs-chupito-manual.pdf)
describes an 800 mm forward-swept black EPP wing with a 5 × 3 three-blade
pusher and a central vertical stabilizer. The [TBS Chupito Set gallery](https://www.team-blacksheep.com/product/tbs-chupito-set)
provided visual references for the airframe. The generator creates original
geometry from numeric profiles. It uses no photos, CAD downloads or game files.

The leading edge curves around each wingtip to a sharp trailing corner.
The top-mounted servo arms connect to the elevon horns via pushrods. The
hatch follows the curvature of the fuselage, with a recessed perimeter
and four shallow grip grooves. The rounded intake surrounds the camera
and leaves room for airflow around it. Green LED strips follow the exposed
edges of the upper and lower fins. Each flying or parked model has an
ordinary surface and a separate `standard_emissive` surface for the strips.
The loader reads a checked two-material layout from the local installation
and replaces both sets of geometry. The colours come from the same local
texture as before. Switching the LEDs off loads an unlit body on demand.
It reuses just the ordinary surface, including the continuous fin edges.
Only one body is visible at a time. No extra point light is attached.

Coordinates are in millimetres around the estimated centre of gravity,
with X right, Y forward and Z up. The lens at (0, 190, 8) sits 8 mm
behind the intake lip. The top strip reaches Z = 139.15. The lower strip
sits just above the belly plane at Z = −50. The pusher hub is at
(0, −225, 14). The pusher keeps its existing speed limit to reduce strobing.

The v16 host publishes one motor and reserves bit 31 of the prop damage mask
for wings. Bit 30 is clear for Chupito and set for [Mojito GT](../mojito/README.md).
Bit 29 means the LEDs are off. Older recordings leave it clear.
F1 and tracking use the game's native objects. A complete wing
covers streaming delays and parking. The wing is hidden in the goggles.
Its wingtip probes operate independently of the model display setting.

## Elevons and pushrods

Each elevon pivots along the original crease at 79% chord. The foam bevels
allow ±30° travel, about ±17.7 mm at the inboard trailing corner. The
control horn is part of the elevon. A matching servo arm and a rigid
pushrod form a parallelogram that keeps both ends of the rod on their pins.

Let `s` be −1 for the left wing and +1 for the right. Use the following
aircraft coordinates in mm before converting to metres at runtime.

| Symbol | Meaning | Value |
| --- | --- | --- |
| A | Unit hinge axis toward aircraft right | `(0.939683252, 0.341048639 s, 0.026100037 s)` |
| C | Elevon pivot | `(185 s, −89.97778, 7.46345709)` |
| H | Hinge point under the control horn | `(141 s, −105.94714, 6.24134143)` |
| S | Servo pivot | `H + (0, 77, −1)` |
| V | Neutral vector from pivot to upper pin | `(0, 1.7, 19)` |

Let `R` be a right-handed rotation around A by −30° times the filtered
servo position in [−1, 1]. Positive output raises the trailing edge.
Apply `R` to the elevon at C and the servo arm at S. Place the pushrod at
`H + R(V)`, keeping its orientation fixed relative to the aircraft.
Its other end reaches `S + R(V)`. Both eye centres already sit 2.45 mm
outboard of their pin origins in the mesh, an offset of `2.45 s A` under
the retaining heads. Applying this offset again would unseat both eyes.

## Rebuild and verify

Run these commands from the repository root with Python 3.13. The native
probe test uses the Rust compiler environment from `tools/env.ps1` and a
release build of `mod/`.

```powershell
python -B tools/chupito/chupito.py --out loader/quad
python -B tools/chupito/test_chupito.py -v
. ./tools/env.ps1
./tools/chupito/test_native.ps1
```

The tests check both material index buffers, encoded positions and normals, closed surfaces, rest
pose, pusher clearance and hinge alignment. They check the four rod eyes
against the pins and test slot and pushrod clearance at one-degree intervals
through the full throw. The native probe test checks live identification,
shaft orientation and wall contacts across different bank angles. Use
`-ModTarget` and `-Output` for a separate Cargo target and test directory.

After geometry changes, refresh the layout IDs and resource digests in
`loader/src/quad_cache.rs` and the checksums and cache version in
`mod/src/spin_files.rs`. Keep all nine wing meshes in `loader/quad`. The
frame, pusher and complete fallback are `lfpv_chupito`, `lfpv_pusher` and
`lfpv_chupito_static`. Each side has an elevon, servo arm and rod with
suffixes `_l`, `_arm_l` and `_rod_l` on the left and `_r`, `_arm_r` and
`_rod_r` on the right. The loader uses the player's own installation to
build the drawables and type pack in
`%LOCALAPPDATA%\Printathan\QuadCache\1021-sleigh-era-v3`. Keep this generated
cache private.
