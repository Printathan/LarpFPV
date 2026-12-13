# Five-inch quad

The model is adapted from [FPV quadcopter 5 in freestyle, assembled](https://www.innerscene.com/tools/library/3d-parts/fpv-quadcopter-5-in-freestyle-assembled-8b538f52) by Innerscene Corp, [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The importer checks the original GLB SHA-256. The simplified mesh, paint layout, battery markings, and two rotor variants are baked offline.

To reproduce the four five-inch geometry files, save the original as `tools/quad/freestyle.glb`. In that directory run `node bake.cjs` and then `python bake.py` with Python 3.13. No game inputs are used. Each .mesh stores a vertex count, quantization offset and scale, bounds, a name identifier, vertex attributes and meshlets. The [two whoops](../whoops/README.md) use the same format with their own generator.

At runtime the loader uses vicerpf-core to read two local resources from the player's own installation, verifies their SHA-256 and constructs the private drawables and type pack. The loader checks the complete output digests on every launch. The mod registers only private names. The stock drone remains available as fallback. Never distribute the generated cache, archive data, keys or game code. Compatibility signatures are permitted only as data.

The loader example `cargo run --release --example quad_cache -- "path/to/game_scarlett_master.exe"` exercises the same cache path without launching the game. Run from loader/. After any geometry change, refresh the layout identifiers, output digests, manifest checksums and cache version together.
