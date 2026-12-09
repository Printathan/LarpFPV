# LarpFPV

An FPV drone mod for the game run through [Larp](https://github.com/larpcity/larp). Fly a
simulated quad with your EdgeTX radio or a gamepad (Xbox, PlayStation): a real Betaflight flight controller (via
[libfpv](https://github.com/hammerill/libfpv)), analog or digital video, Betaflight's own OSD, prop
and motor sound, and libfpv's own settings window in the game (F4) for radio and controller setup,
rates, tuning, the OSD layout and Betaflight's CLI.

No trainer, no patched game files: Larp loads the mod from its `mods` folder.

**Tested with:** Larp v1.2.2, v1.2.3 and v1.2.4, and the latest CNF release (12/05/2026), the
build Larp is forked from.

## Install

Download the latest `LarpFPV-v*.zip` from Releases. Close the game first. Any of these works:

1. **Merge the Larp folder:** copy the `Larp` folder from the zip into the folder that holds your
   Larp folder (the one with `series-x.cmd` in it) and say yes to merging folders.
2. **Copy the mods folder:** copy the `mods` folder from the zip's `Larp` folder into your `Larp`
   folder.
3. **Add to an existing mods folder:** if you already have `Larp\mods` with other mods, copy
   `LarpFPV.dll` and the `LarpFPV` folder (keep everything inside it) into it. Other mods are
   unaffected; Larp loads every `.dll` in `mods`.

You should end up with:

```
Larp\mods\LarpFPV.dll
Larp\mods\LarpFPV\fpvhost.dll
Larp\mods\LarpFPV\libfpv.dll
Larp\mods\LarpFPV\mods\larp_fpv.dll
```

Start the game with Larp as usual. To uninstall, delete `Larp\mods\LarpFPV.dll` and the
`Larp\mods\LarpFPV` folder.

## Controls

| Key | Action |
| --- | --- |
| F2 (tap) | Start flying; while flying, park the drone where it is and go back to your character; tap again to fly on from there |
| F2 (hold) | A fresh drone on the ground in front of your character |
| F3 | Flip the drone upright |
| F4 | Settings window (use the mouse; F4 or Esc closes it) |

### Radio

Fly with an EdgeTX radio plugged in by USB in joystick mode. Set it up in F4 > Radio: the setup
maps your sticks and switches (arm, flight modes, turtle mode) as you move them.

An ExpressLRS radio's Bluetooth joystick ("ExpressLRS Joystick") works too. It has no USB vendor or
product ID, which SDL's DirectInput driver used to refuse (`patches/sdl-0001-*`), and it can come back
with a different device ID after reconnecting, so a radio set up once is recognised by its name too
(`patches/libfpv-0003-*`).

### Gamepad

Any Xbox or PlayStation controller (or another one Windows sees as a gamepad) works with no setup;
F4 > Radio sets it up your own way if you like. A radio is better for real FPV flying: a gamepad's throttle stick springs back to the middle.

| Xbox | PlayStation | Action |
| --- | --- | --- |
| Left stick up | Left stick up | Throttle (centre = idle) |
| Left stick left / right | Left stick left / right | Yaw |
| Right stick | Right stick | Pitch and roll |
| A | Cross | Arm / disarm |
| X | Square | Flight mode: Angle (self-levelling, the default) / Acro |
| B | Circle | Flip the drone upright |
| Y | Triangle | Turtle mode (flip over after a crash) on / off |

"Flip upright" can go on a radio switch too: F4 > Radio > "Set up game controls". Each flip of the
switch, either way, flips the drone upright.

While flying, the game's own HUD (minimap, markers, popups, subtitles) is hidden; it comes back when
you park or pause.

Parking, and a fresh drone on a held F2, were inspired by schuberty's fork
(https://github.com/Printathan/LarpFPV/issues/3).

While flying, your controller, mouse and keyboard fly only the drone, not your character. Start or Esc pauses the game as usual: the drone pauses with it and the controls go back to the game's menu until you unpause.

F5 to F10 belong to Larp (F5 on-foot keys, F6 mouse capture, F7 first-person view, F8 vehicle camera
auto-center, F9 performance panel, F10 Larp's settings) and are never used by the mod. If you pick another key for the
settings window in its own options, avoid those.

## Settings (F4)

F4 opens libfpv's settings window over the game; the game is held still while it is open.

- **Fly:** the drone's status and why it won't arm, Repair, Respawn, wind, and LarpFPV's own
  settings as buttons: rate presets (Beginner, Betaflight default, Freestyle, Racing), analog or
  digital video, aspect ratio, OSD style (Betaflight / simple / off), props in view, analog signal
  loss and sound tone (Soft takes the edge off the motors' whine).
- **Radio:** radio and controller setup.
- **Drone:** the quad (Freestyler 5" 6S, PropEater 5" racer, BetaFPV Air65 and the other libfpv
  presets).
- **Rates, Tuning, OSD, Import & CLI, Camera & sound, Controls:** Betaflight's rates and filters,
  the OSD layout editor, a real quad's `diff` import and Betaflight's CLI, camera angle, field of
  view, volumes and where you hear the drone from.
- **Configurator:** Betaflight Configurator connects to `ws://localhost:5761` (app.betaflight.com,
  Options > manual connection mode). While it is connected the drone won't arm, like a real quad on USB.

Each quad starts with a LarpFPV OSD layout the first time you fly it; after that the layout is yours.

The drone takes no damage and the battery never runs out. Water only slows it down.

## How it works

| Part | Folder | What it does |
| --- | --- | --- |
| `LarpFPV.dll` | `loader/` | Loaded by Larp from `mods`; links the Z-ROX mod into the game. |
| `larp_fpv.dll` | `mod/` | Z-ROX mod inside the game: collision probes, flight keys, overlay (OSD, props, video look), keeps the controls from the character. |
| `osd.gfx` | `mod/movie/` | The overlay movie (Haxe, built into `larp_fpv.dll`). |
| `fpvhost.dll` | `fpvhost/` | Runs libfpv on its own thread (about 400 Hz), writes the game camera, plays sound, draws libfpv's settings window over the game (`ui.c`), owns LarpFPV's own options. |
| `libfpv.dll` | built from libfpv | The simulator and Betaflight SITL. |

`zrox/` is the Z-ROX SDK (GPL-3.0-or-later) the mod is built on.

## Building

Windows, with Rust (MSVC target, rust-lld), MinGW-w64 gcc, CMake, Ninja, Git and Haxe 4.3.
`tools/env.ps1` puts portable copies on PATH; say where they are in `tools/env.local.ps1` (see the comment in `env.ps1`).

1. libfpv v1.5.4 with submodules into `refs/libfpv`, then apply the patches:
   `patches/libfpv-*.patch` in `refs/libfpv`, `patches/sdl-*.patch` in `refs/libfpv/third_party/SDL`, and
   `patches/betaflight-0001-*.patch` in `refs/libfpv/third_party/betaflight`, and, once libfpv has
   applied its own SimITL patches, `patches/simitl-0001-*.patch` in `refs/libfpv/third_party/SimITL`
   (`git apply --ignore-whitespace`).
   Build: `cmake -S refs/libfpv -B build/libfpv -G Ninja -DCMAKE_BUILD_TYPE=Release` then
   `cmake --build build/libfpv --parallel`.
2. fpvhost:
   ```
   gcc -O2 -Wall -Wextra -Wno-format-truncation -shared -o build\fpvhost\fpvhost.dll fpvhost\fpvhost.c -Irefs\libfpv\include -Lbuild\libfpv -lfpv -lwinmm -lshell32 -lole32 -lws2_32 -lgdi32 -static-libgcc
   ```
3. Overlay movie: `tools\build-movie.ps1`.
4. Mod and loader: `cargo build --release` in `mod/` and in `loader/`.
5. Release zip: `tools\package.ps1 -Version 0.5`.

## License

GPL-3.0 (see `LICENSE`). Uses libfpv (GPL-3.0 / MIT parts), Betaflight (GPL-3.0), Z-ROX
(GPL-3.0-or-later), DejaVu fonts and Betaflight's OSD font; see `mod/movie/DejaVu-LICENSE` and
`mod/movie/BFONT-README.md`.
