# Santa's Sleigh

This preset uses the Mojito GT INAV and JSBSim modules. Select **F4 → Fly → Aircraft → Santa's Sleigh** while disarmed. Start outdoors with at least 15 m clear ahead. Arm at idle, advance past 30% throttle and try 55–60% for the first pass. Use **Ctrl+F1** for chase, then switch back to see the gloves and reins. The pilot's usual wing LED switch controls the lanterns and coloured lights. The harness bells jingle while airborne and Santa cycles through four calls.

## How the assembly fits together

The sleigh, gifts, rigging, ornaments, pilot and animals use original procedural geometry. The mixer in `fpvhost/santa_voice.h` plays recorded harness bells and four synthetic voice clips. Both go silent on landing, parking, pause, zero motor volume or **Hear the drone from → Nowhere**. Switching audio back on starts with bells.

- The authoring axes are X right, Y forward and Z up, in millimetres. Runner and hoof soles share Z = 0. The simulator's centre of gravity is 900 mm above the runners. Santa's eyes are another 840 mm above it.
- The coach, Santa's suit and hands, and the reins up to the dash guides share a single drawable. Its visibility bounds cover 70 ms of forward travel at 72 m/s. The gifts are separate to stay within the native triangle limit. FPV hides only the head. The LED switch toggles the bulbs and sockets independently of the coach.
- Four pairs occupy stations at 3.00, 5.65, 8.30 and 10.95 m. The pair bodies pivot around the harness cross-axis. Each pair has eight moving limb meshes. Corresponding leg segments on the two animals share a hinge axis and the inside and outside legs follow different phases.
- In Acro and Manual the yaw stick turns the whole flight path about world up at up to 90°/s, with a 3% deadband and 105 ms response time. The simulator converts wind, home coordinates and contact velocities into the GT frame and sends the actual heading and spin to the OSD, replay and rig. Loiter and Return Home take over steering.
- `mod/src/gait.rs` supplies 55 transforms. Actual angular velocity and speed determine how the four pairs follow the bend and bank. Sixteen flexible rein and trace sections meet the moving chest rings. The recorded simulation clock sets the gait and the legs plant when parked.
- `mod/src/sleigh.rs` streams the parts in batches and excludes each from the aircraft's own probes. The mod disables independent gravity and collision on the visual parts. Before updating them, it checks their positions and orientations against the previous frame. A persistent displacement triggers an individual replacement. The log records light changes, opacity, displacement counts and repairs for live flights and replays.
- Keep the 32 contact stations in `world.rs` and patch `0022` together. The two runners also get ground checks near the launch surface. Collision uses simplified contact volumes, so individual antler tines and reins can pass through small objects.

## Build and checks

Use the toolchain in the project README and apply the libfpv patches through `0023`. From the project root, run the following with the same Python environment as the other model tools.

```powershell
python -B tools/santa/test_coach.py -v
python -B tools/santa/test_reindeer.py -v
python -B tools/santa/sleigh.py --out loader/quad
.\tools\chupito\test_native.ps1
```

The native test uses the release build of `mod`. It checks the sleigh's dimensions, hinge connections, hoof clearances, full stride, chase view and leading collision probes as well as both wings. The wing build script's `-Test` option covers the voice, flight comparisons, lighting and replay.

The fifteen baked mesh files are ordered by `sleigh.NAMES`. Changing them also requires refreshing the loader's layout IDs, checksums, sizes and SHA-256 values, the shared type pack and the versioned cache path. The loader assembles the final resources on the player's PC under `%LOCALAPPDATA%\Printathan\QuadCache\1021-sleigh-era-v3`. Keep those generated files out of source and downloads.

## Sound

The mixer layers eight single and eight double shakes from [Sleigh Bells Shaking by se2001](https://freesound.org/people/se2001/sounds/478601/), released under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The rhythm follows the 1.8 Hz stride. Each layer varies the timing, level, stereo position and playback speed and avoids repeating the same take twice in a row.

The 48 kHz mono bank in `fpvhost/santa/bells.wav` is embedded via `santa.rc`. To rebuild it, install NumPy and FFmpeg and run `python tools/santa/bells.py 478601_8472935-hq.mp3` from the repository root using the [source recording](https://cdn.freesound.org/previews/478/478601_8472935-hq.mp3). The script checks the source hash, filters the recording, cuts and fades the strokes and balances their levels.

Santa starts after 8–12 seconds and leaves 35–60 seconds between calls. Bells soften under his voice. The four original lines use the `am_santa` voice from [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M). The host embeds the rendered 24 kHz mono voice clips.

To recreate the speech, put `kokoro-v1.0.onnx` and `voices-v1.0.bin` from [kokoro-onnx v1.0 weights](https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0) beside the [Kokoro config.json](https://huggingface.co/hexgrad/Kokoro-82M/blob/main/config.json) outside the repository. Run `python tools/santa/voice.py <weights-folder>` from the project root with NumPy, SciPy and ONNX Runtime installed. The speech generator and weights are unnecessary for playing or compiling the mod.
