# LarpFPV

An FPV drone mod for the game run through [Larp](https://github.com/larpcity/larp). Fly a
simulated quad with your EdgeTX radio or a gamepad (Xbox, PlayStation): a real Betaflight flight controller (via
[libfpv](https://github.com/hammerill/libfpv)), analog or digital video, Betaflight's own OSD, prop
and motor sound, and the Betaflight Configurator for tuning, rates and switches.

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
| F6 | Start / stop flying |
| F5 | Flip the drone upright |
| F8 | Options menu (arrows choose and change, Enter opens, F8 or Backspace closes) |

### Radio

Fly with an EdgeTX radio plugged in by USB in joystick mode. Set your arm switch, turtle mode and
flight modes in Betaflight's Modes tab: F8 menu > Betaflight Configurator > Enter. While the
Configurator is connected the drone won't arm, like a real quad on USB.

Radios that don't show as an EdgeTX joystick (DJI FPV Remote Controller 2, for example) need a
mapping file, as LarpFPV has no radio setup screen yet. libfpv reads it once at start from
`%APPDATA%\libfpv\radio_mappings.json`, so restart the game after changing it.
[`docs/radio-mappings/dji-fpv-rc2.json`](docs/radio-mappings/dji-fpv-rc2.json) is a working file for
the DJI FPV Remote Controller 2 (Windows names it "DJI HID Interface"):

| Channel | DJI FPV Remote Controller 2 |
| --- | --- |
| Roll, pitch, throttle, yaw | Sticks (Mode 2) |
| AUX1 | 2-position switch |
| AUX2, AUX3 | 3-position switch (one end each) |
| AUX4 | Start/Stop button, toggles (arm) |
| AUX5 | Button 0, while held |

Copy it there, or if you already have the file, add its `devices` entry to yours and set
`preferred` to its `guid`. Channels use libfpv's order (roll, pitch, throttle, yaw, AUX1 to AUX6);
each one takes a stick `axis` or a `button` (-1 for none), `inverted`, `toggle` (each press flips
it) and `center`. Then set the modes in Betaflight's Modes tab as above.

### Gamepad

Any Xbox or PlayStation controller (or another one Windows sees as a gamepad) works with no setup.
A radio is better for real FPV flying: a gamepad's throttle stick springs back to the middle.

| Xbox | PlayStation | Action |
| --- | --- | --- |
| Left stick up | Left stick up | Throttle (centre = idle) |
| Left stick left / right | Left stick left / right | Yaw |
| Right stick | Right stick | Pitch and roll |
| A | Cross | Arm / disarm |
| X | Square | Flight mode: Angle (self-levelling, the default) / Acro |
| B | Circle | Flip the drone upright |
| Y | Triangle | Turtle mode (flip over after a crash) on / off |

While flying, your controller, mouse and keyboard fly only the drone, not your character. Start or Esc pauses the game as usual: the drone pauses with it and the controls go back to the game's menu until you unpause.

F7, F9 and F10 belong to Larp and are never used by the mod.

## Options (F8)

Drone preset (Freestyler 5" 6S, PropEater 5" racer, BetaFPV Air65 and the other libfpv presets),
analog or digital video, aspect ratio, OSD (Betaflight / simple / off), camera angle, field of
view, rates, throttle expo, where you hear the drone from, volumes, sound tone (Soft takes the edge off the motors' whine), props in view, analog signal
loss, and a link that opens the Betaflight Configurator already connected to the drone.

The drone takes no damage and the battery never runs out. Water only slows it down.

## How it works

| Part | Folder | What it does |
| --- | --- | --- |
| `LarpFPV.dll` | `loader/` | Loaded by Larp from `mods`; links the Z-ROX mod into the game. |
| `larp_fpv.dll` | `mod/` | Z-ROX mod inside the game: collision probes, menu keys, overlay (OSD, props, video look). |
| `osd.gfx` | `mod/movie/` | The overlay movie (Haxe, built into `larp_fpv.dll`). |
| `fpvhost.dll` | `fpvhost/` | Runs libfpv on its own thread (about 400 Hz), writes the game camera, plays sound, owns the options, relays the Betaflight Configurator link. |
| `libfpv.dll` | built from libfpv | The simulator and Betaflight SITL. |

`zrox/` is the Z-ROX SDK (GPL-3.0-or-later) the mod is built on.

## Building

Windows, with Rust (MSVC target, rust-lld), MinGW-w64 gcc, CMake, Ninja, Git and Haxe 4.3.
`tools/env.ps1` puts portable copies on PATH; say where they are in `tools/env.local.ps1` (see the comment in `env.ps1`).

1. libfpv v1.5.4 with submodules into `refs/libfpv`, then apply the patches:
   `patches/libfpv-*.patch` in `refs/libfpv`, and
   `patches/betaflight-0001-*.patch` in `refs/libfpv/third_party/betaflight`.
   Build: `cmake -S refs/libfpv -B build/libfpv -G Ninja -DCMAKE_BUILD_TYPE=Release` then
   `cmake --build build/libfpv --parallel`.
2. fpvhost:
   ```
   gcc -O2 -Wall -Wextra -Wno-format-truncation -shared -o build\fpvhost\fpvhost.dll fpvhost\fpvhost.c -Irefs\libfpv\include -Lbuild\libfpv -lfpv -lwinmm -lshell32 -lole32 -lws2_32 -static-libgcc
   ```
3. Overlay movie: `tools\build-movie.ps1`.
4. Mod and loader: `cargo build --release` in `mod/` and in `loader/`.
5. Release zip: `tools\package.ps1 -Version 0.3`.

## License

GPL-3.0 (see `LICENSE`). Uses libfpv (GPL-3.0 / MIT parts), Betaflight (GPL-3.0), Z-ROX
(GPL-3.0-or-later), DejaVu fonts and Betaflight's OSD font; see `mod/movie/DejaVu-LICENSE` and
`mod/movie/BFONT-README.md`.
