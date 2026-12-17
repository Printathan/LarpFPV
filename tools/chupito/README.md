# Chupito native model

The [TBS manual, pages 10–12 and 26–28](https://www.team-blacksheep.com/media/files/tbs-chupito-manual.pdf)
describes an 800 mm forward-swept black EPP wing with a 5 × 3 three-blade
pusher and a central vertical stabilizer. The geometry, section profiles,
hardware details and orientation stripes here are original approximations.
The generator uses no CAD downloads, logos, photographs or game files.

Coordinates are in millimetres around the estimated centre of gravity,
with X right, Y forward and Z up. The lens is at (0, 190, 8), the
pusher hub at (0, −225, 14), and the underside of the skids at Z = −50.
The neutral elevons are fixed. Only the pusher rotates, with the existing
display speed limit to reduce strobing.

The v16 host publishes one motor and reserves bit 31 of the prop damage mask
for the wing. F1 and tracking use the game's native objects. A complete wing
covers streaming delays and parking. The wing is hidden in the goggles.
Its wingtip probes operate independently of the model display setting.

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

The tests check the encoded positions and normals, closed surfaces, rest
pose, pusher clearance, live identification, shaft orientation and wall
contacts across different bank angles. Use `-ModTarget` and `-Output` for
a separate Cargo target and test directory.

After geometry changes, refresh the layout IDs and resource digests in
`loader/src/quad_cache.rs` and the checksums and cache version in
`mod/src/spin_files.rs`. Keep the three original wing `.mesh` files in
`loader/quad`. The loader builds private drawables and the type pack under
`%LOCALAPPDATA%\Printathan\QuadCache` using the player's own installation.
Keep this generated cache private.
