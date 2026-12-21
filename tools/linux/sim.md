# Linux simulator and wings

Build from the LarpFPV repository root on x86-64 Linux. The build uses GCC and G++, Git, CMake 3.24 or newer, Ninja, pkg-config and Python 3.9 or newer. On Debian 12 the development packages are `build-essential git cmake ninja-build pkg-config python3 libudev-dev libusb-1.0-0-dev`. Include `ca-certificates` to fetch the archive over HTTPS.

Use a scratch directory for both build and staging. Keep the game closed when installing a complete PengVIn mod.

```sh
python3 tools/linux/sim.py --build build/linux/sim \
    --stage build/linux/mods/LarpFPV --test --sdk ../PengVIn
```

The SDK root must contain `crates/pengvin-mod/include/pengvin_mod.h`. A library-only build can omit both `--test` and `--sdk`. Use `-j 2` to limit compiler memory use on smaller machines.

## Inputs

The first build downloads the [v0.15.0 developer ZIP](https://github.com/Printathan/LarpFPV/releases/download/v0.15.0/LarpFPV-source-v0.15.0.zip). For an offline build add `--source-zip /path/to/LarpFPV-source-v0.15.0.zip`. Both paths require SHA-256 `fc4a5920ba648ec91267f2af5bd7596b8834de406d6d98ff43aa01f5dd2e0de9`.

Only the clean source snapshots for libfpv 1.8.0 and its dependencies, INAV 9.0.1 and JSBSim 1.2.3 are extracted. The archive's `REBUILD.md` records their commit IDs. The mod, aircraft adapters, XML files and patches come from this checkout. The script applies the 23 shared libfpv patches, the SDL and Betaflight patches, one Linux Betaflight patch and three Linux libfpv patches. CMake applies libfpv's own Betaflight and SimITL series during configuration.

The default build embeds the three tuning JSON files from `tools/era/presets`. Use `--no-era` in a separate build directory to omit them. The session test verifies selection and model flags for both ERA variants and the switch back to Freestyler. Santa uses the Mojito GT module. Tests exercise his eye camera, yaw, lights, audio switches and replay.

The Linux patches load the wings, restore the ELF export map omitted from the Windows source archive and build a single file with SONAME `libfpv.so`. They place Betaflight's writable parameter registry after `.data` to keep it in a non-executable segment. The Windows build continues using the original patch series.

Linux libfpv patch 0002 updates the PengVIn overlay's default shortcut labels. Patch 0003 publishes ordinary SDL gamepads through `fpv_pengvin_gamepads` and adds input tests. Keep these changes in `patches/` and the expected series count in `tools/linux/sim.py`. The native PengVIn entry library requires the matching rebuilt simulator. A clean build needs no edits under the generated `sim/src` tree.

Use `--prepare-only` to extract and check the local patch series without compiling. The build keeps the prepared trees under `<build>/src` for successive builds and for relinking. After changing patches, use a new build directory. The host needs `<build>/src/libfpv/include` and links against the staged `libfpv.so` with a runtime search path of `$ORIGIN`.

## Runtime layout

All paths below are relative to the mod folder.

| Path | Contents |
| --- | --- |
| `libfpv.so` | In-process Betaflight, SimITL, radio and gamepad input, settings, OSD, overlay, audio synthesis and recording/replay |
| `wing/chupito.so`, `wing/chupito.xml` | Chupito controller and aircraft model |
| `wing/mojito.so`, `wing/mojito.xml` | Mojito GT controller and aircraft model |
| `wing/licenses/` | INAV, JSBSim, GeographicLib and Expat notices |

The simulator polls its own private SDL3 joystick backend. Linux must allow the logged-in user to read the radio or gamepad. The PengVIn host handles UI events and sound output. The shared profile follows `LIBFPV_DATA_DIR`, then `$XDG_CONFIG_HOME/libfpv`, then `~/.config/libfpv`. The host can select a local profile.

Each optional wing uses ABI 4, a private INAV controller and a statically linked JSBSim model at 500 Hz. The simulator loads modules from the `wing` directory beside its own shared object. Missing or incompatible modules and XML files leave the other aircraft available. To relink a modified JSBSim, edit the extracted tree under `<build>/src/jsbsim` and run the build again. Preserve the notices and provide corresponding source and build materials with any distribution.

## Offline tests

`--test` runs the radio, mapping wizard, RC link, replay, video link and sound tests from libfpv. It uses `readelf` from GNU binutils to check the three shared objects for writable executable segments. It also tests the INAV controller, aircraft dynamics, closed loop response, mode selection, navigation and independent state for both loaded wings.

The session tests use a temporary profile and synthetic channels. They check the quad and wing transition, replayed control surfaces and LEDs, contact response and Mojito GT at 500, 1,000 and 8,000 Hz, then gliding, wind, navigation, OSD layout and partial installations. A real controller, the game renderer and actual flight still need in-game verification.
