# Pilot gear

The transmitter and headset are original procedural models. The generators share
the whoop geometry and mesh encoder. They need no game files or downloaded art.
The two native props use the same private per-user cache as the quad models.

From the project root, run both generators with Python 3.13 to rebuild the
checked-in meshes before building the loader.

```powershell
python -B tools/pilot/boxer.py --out loader/quad
python -B tools/pilot/visor.py --out loader/quad
```

The radio uses a fixed 84 mm stick spacing. Keep the generator scale and
`mod/src/boxer/fit.rs` in sync. For changes to either mesh, update the corresponding
resource hashes in the loader and use a new private cache directory in the mod.
Keep local cache files out of Git and release packages.

For a visual check, enable **Fly → Pilot gear**, take off on foot, and view the
pilot from above and from the side. Check both grips after the hands settle,
the headset strap, and the return to normal after parking. Repeat with the other
pilot and after a fresh spawn.
