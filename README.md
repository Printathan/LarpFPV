# LarpFPV

An FPV drone mod for the game run through [Larp](https://github.com/larpcity/larp) or Vodka. Fly a
simulated quad with your EdgeTX radio or a gamepad (Xbox, PlayStation): a real Betaflight flight controller (via
[libfpv](https://github.com/hammerill/libfpv)), analog or digital video, Betaflight's own OSD, prop
and motor sound, and libfpv's own settings window in the game (F4) for radio and controller setup,
rates, tuning, the OSD layout and Betaflight's CLI.

No trainer, no patched game files: Larp (or Vodka) loads the mod from its `mods` folder.

**Tested with:** Larp v1.2.2, v1.2.3, v1.2.4, and v1.3.0 and the latest CNF release (12/05/2026), the
build Larp is forked from; and Vodka 0.5.4, skuza's fork of larp.

## Install

Download the latest `LarpFPV-v*.zip` from Releases. Close the game first.

**On Larp,** any of these works:

1. **Merge the Larp folder:** copy the `Larp` folder from the zip into the folder that holds your
   Larp folder (the one with `series-x.cmd` in it) and say yes to merging folders.
2. **Copy the mods folder:** copy the `mods` folder from the zip's `Larp` folder into your `Larp`
   folder.
3. **Add to an existing mods folder:** if you already have `Larp\mods` with other mods, copy
   `LarpFPV.dll` and the `LarpFPV` folder (keep everything inside it) into it. Other mods are
   unaffected; Larp loads every `.dll` in `mods`.

**On Vodka:** copy `LarpFPV.dll` and the `LarpFPV` folder from the zip's `Larp\mods` folder into the
`mods` folder beside `vodka.exe` (make that folder if it isn't there), then start the game from Vodka's
launcher. The zip has the same files for both. Where this page says `Larp\mods`, read Vodka's `mods` folder.

You should end up with:

```
Larp\mods\LarpFPV.dll
Larp\mods\LarpFPV\fpvhost.dll
Larp\mods\LarpFPV\libfpv.dll
Larp\mods\LarpFPV\mods\larp_fpv.dll
Larp\mods\LarpFPV\mods\larp_fpv.toml
```

Start the game with Larp as usual. To uninstall, delete `Larp\mods\LarpFPV.dll` and the
`Larp\mods\LarpFPV` folder.

## Controls

| Key | Action |
| --- | --- |
| F2 (tap) | Start flying; while flying, park the drone and go back to your character; tap again to fly on from where it rests |
| F2 (hold) | A fresh drone on the ground in front of your character |
| F3 | Flip the drone upright |
| F1 | While flying: the game's own camera, to watch the drone from outside; F1 again for the drone's camera. If you pick F1 as the settings window's key, F1 opens that window and the outside view has no key. |
| F4 | Settings window (use the mouse; F4 or Esc closes it) |

### Radio

Fly with an EdgeTX radio plugged in by USB in joystick mode. Set it up in F4 > Radio: the setup
maps your sticks and switches (arm, flight modes, turtle mode) as you move them.

An ExpressLRS radio's Bluetooth joystick ("ExpressLRS Joystick") works too.

A 3-position switch can be one Betaflight channel with three positions (say Acro, Horizon, Angle)
instead of an on/off switch. Set the radio up in F4 > Radio first; during that setup, leave the switch
at its low end for the rest step and flip it to its high end for the Angle step, so its middle position
lands at the centre. Then close the game, open `%APPDATA%\libfpv\radio_mappings.json`, find your
radio under `devices` and set `"analog"` to `true` in that switch's entry in its `channels` (add the
key if it is missing; the 5th entry is AUX1, the 6th AUX2, and so on). Then give the middle position a
mode in F4 > Import & CLI, for example Horizon on AUX2's middle (Angle stays on its high position):
`aux 6 2 1 1300 1700 0 0`, then `save`. Setting the radio up again in F4 > Radio sets `"analog"` back
to `false`.

To check a radio, `Larp\mods\LarpFPV\fpvhost.log` lists each device found with its axes, buttons and
GUID (the key of its entry in `radio_mappings.json`), which device flies (`input:`) and, while flying,
the AUX channels as Betaflight gets them, with arm, angle, horizon and turtle (`switches:`).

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

A parked drone disarms and goes quiet, and falls or settles until it comes to rest, like a real
quad you stop flying. F2 flies on from where it rests: arm as usual, with the throttle down. If it
lies upside down, flip it upright (F3) or use turtle mode; if it then does not arm, flip your arm
switch off and on again.

Parking, and a fresh drone on a held F2, were inspired by schuberty's fork
(https://github.com/Printathan/LarpFPV/issues/3).

While flying, your controller, mouse and keyboard fly only the drone, not your character. Start or Esc pauses the game as usual: the drone pauses with it and the controls go back to the game's menu until you unpause.

F5 to F10 belong to Larp and Vodka (F5 on-foot keys, F6 mouse capture, F7 first-person view, F8 vehicle camera
auto-center, F9 performance panel, F10 Larp's settings) and are never used by the mod. If you pick another key for the
settings window in its own options, avoid those.

## Props in view

The camera sees the drone's own props, as on a real quad: the preset's prop size and blade count (ducts on a whoop), each one spinning at its motor's speed. On by default; switch it in F4 > Fly > Props in view. A choice saved with an earlier version is kept, so if you turned props off before, turn them back on there.

## Pedestrians

People notice the drone while it flies (not while it is parked or the game is paused):

- **They look at it:** people within about 12 m who can see the drone turn to face it.
- **They step away:** a drone buzzing past closer than about 2.5 m makes them walk a few metres
  away from it, running if it was fast. After a few seconds they go back to what they were doing,
  and the same person won't do it again for a while.
- **Hits hurt, by how hard they are:** the damage follows the impact energy, ½ × drone weight ×
  impact speed² (the speed relative to the person). A tiny whoop does almost nothing; a 5" at full
  speed takes most of a person's health. Only drones of 250 g and up can knock someone over
  (ragdoll), and only from a solid hit; whoops never do. The drone's weight is the quad picked in
  F4 > Drone, read from libfpv's preset files.

Story and mission characters are left alone: they don't look, step away or take damage, so a hit
can't break a mission. The drone still bounces off them.

| Drone (weight) | 5 m/s | 15 m/s | 30 m/s |
| --- | --- | --- | --- |
| BetaFPV Air65 (26 g) | 0.3 J, nothing | 2.9 J, 0.2% | 11.7 J, 1.5% |
| Fluid75 (33 g) | 0.4 J, nothing | 3.7 J, 0.3% | 15 J, 2% |
| Meteor 75 Pro (Chonky AF Edition) (49 g) | 0.6 J, 0.03% | 5.5 J, 0.5% | 22 J, 3% |
| PropEater 5" (489 g) | 6 J, 0.6% | 55 J, 11%, knock-over | 220 J, 67%, knock-over |
| Freestyler 5" (552 g) | 7 J, 0.7% | 62 J, 13%, knock-over | 249 J, 78%, knock-over |

(Percent of the person's health; every hit that does damage takes at least 1 point.)

Knock-over first asks the game to make the person fall, and gives the shove once they are down: in testing, the shove alone did not visibly make anyone fall. This way works in the game. Looking, stepping away and the damage work.

Every hit is written to `Larp\mods\LarpFPV\zrox.log` ("ped hit": the drone, its weight, the impact
speed, energy, damage, health before and after, knocked over or not), for tuning. The numbers are
settings in `Larp\mods\LarpFPV\mods\larp_fpv.toml` (read when the game starts; delete a line for
the built-in value):

| Setting | Default | What it does |
| --- | --- | --- |
| `peds` | `true` | All of the above on or off |
| `peds_look_range` | `12.0` | Metres within which people look at the drone |
| `peds_look_cooldown_ms` | `8000` | How often one person turns to look again |
| `peds_close_pass` | `2.5` | Metres: a drone passing closer makes people step away |
| `peds_close_pass_speed` | `3.0` | m/s: ...when passing at least this fast (or hovering at half the distance) |
| `peds_walk_away` | `7.0` | Metres they walk away |
| `peds_walk_away_ms` | `6000` | How long before they go back to what they were doing |
| `peds_walk_cooldown_ms` | `10000` | How long before the same person steps away again |
| `peds_damage_scale` | `0.06` | Damage in % of health = scale × energy (J) ^ exponent |
| `peds_damage_exponent` | `1.3` | |
| `peds_min_energy` | `0.5` | Joules: softer touches do no damage |
| `peds_max_damage_pct` | `100` | Most one hit can take, in % of health |
| `peds_ragdoll_min_mass_g` | `250` | Lighter drones never knock anyone over |
| `peds_ragdoll_min_energy` | `40` | Joules needed to knock someone over (a 5" at about 12 m/s) |
| `peds_ragdoll_push` | `40` | The shove that goes with a knock-over (the game's own units) |
| `peds_hit_cooldown_ms` | `300` | One person takes at most one hit in this time |

## Settings (F4)

F4 opens libfpv's settings window over the game; the game is held still while it is open.

- **Fly:** the drone's status and why it won't arm, Repair, Respawn, wind, and LarpFPV's own
  settings as buttons: rate presets (Beginner, Betaflight default, Freestyle, Racing), analog or
  digital video, aspect ratio, OSD style (Betaflight / simple / off), props in view, analog signal
  loss, sound tone (Soft takes the edge off the motors' whine), the physics and pilot gear (below).
- **Radio:** radio and controller setup.
- **Drone:** the quad (Freestyler 5" 6S, PropEater 5" racer, BetaFPV Air65 and the other libfpv
  presets, and LarpFPV's Meteor 75 Pro (Chonky AF Edition): BetaFPV's 75 mm 1S whoop with its stock
  tune, and at about 49 g ready to fly an unusually heavy one).
- **Rates, Tuning, OSD, Import & CLI, Camera & sound, Controls:** Betaflight's rates and filters,
  the OSD layout editor, a real quad's `diff` import and Betaflight's CLI, camera angle, field of
  view, volumes and where you hear the drone from.
- **Configurator:** Betaflight Configurator connects to `ws://localhost:5761` (app.betaflight.com,
  Options > manual connection mode). While it is connected the drone won't arm, like a real quad on USB.

Each quad starts with a LarpFPV OSD layout the first time you fly it; after that the layout is yours.

**Pilot gear** (default Off): while you fly, the character wears VR-style goggles (the game takes the cap off
for them) and holds a game controller as a stand-in radio. Parking puts the clothes back exactly as they were.
Switch it on in F4 > Fly > Pilot gear; a change applies from the next take-off or when the drone flies on.

**Physics:** Classic (libfpv as before, the default) or V3, optionally with a gravity boost of x1.3, x1.5
or x1.7. The gravity boost works on any quad: the drone falls faster, fading back to normal gravity
between 5 and 13 m/s of fall. V3 also adds a ground and ceiling effect (more thrust close to the
ground, less under a ceiling) and thrust that falls off differently in a climb, for quads that set
them in their JSON (`groundEffectStrength`, `ceilingEffectStrength`, `inflowExponent`); libfpv's own
presets don't set them, so on those V3 flies like Classic apart from the gravity boost. Betaflight
stays the flight controller either way. A change applies from the next take-off (hold F2 for a fresh
drone).

The drone takes no damage. The battery never runs out unless `battery_drain=1` is set under
`[settings]` in `LarpFPV\larpfpv.ini`, which makes the drain stick across restarts; the "Battery
drains" checkbox in libfpv's Drone tab lasts only until the next start or the next change of the
Physics option. Water only slows it down.

**Moving vehicles and people** (default On, no button): cars, buses and people that move knock the
drone away when they run into it, and a drone that lands on a car or bus rides along and turns with it.
`moving_surfaces=0` under `[settings]` in `Larp\mods\LarpFPV\larpfpv.ini` (edit it with the game
closed; LarpFPV writes that file while it runs) turns it off: they stay solid but count as standing
still, so a car the drone lands on drives off from under it. To try it, land on the roof of a car
waiting at a light and let it drive off. `Larp\mods\LarpFPV\fpvhost.log` says at the start whether it
is on and that its self-check passed, and notes each time the drone lands on or leaves something moving
and at what speeds; send that file along if riding goes wrong.

Larger quads grip moving things harder than whoops (friction 0.9 for a whoop, 1.5 with 5" props, 1.8
with 7"), so they hold on a roof against the wind; `riding_grip` under `[settings]` scales that extra
grip in percent (default 100, 0 gives every quad the whoop's grip, up to 300).

**Gaps and walls:** the drone collides with surfaces 2 cm proud of where the game's line probes find
them, and fits through windows, doors and gaps it is narrower than; the camera alone is kept 7 cm
clear of walls, so it never shows what is behind them. `surface_margin_mm` under `[settings]` changes
the 2 cm (0 to 100; it used to be 60). A drone that sinks into a floor or a car roof it was resting on is
pushed back up; `Larp\mods\LarpFPV\zrox.log` notes each time ("drone sank ... pushed back up").

Once the drone is 15 m from your character, the game loads the world around the drone instead of
around the character: the game keeps vehicles solid only near where it loads, and with the old 60 m
handover the drone flew through cars and buses 30 to 68 m out.

**Sound:** F4 > Camera & sound > "Hear the drone from" decides where both the drone and the game are
heard while you fly:

- **The drone:** the motors and the game's own sound (traffic, people, music) as heard from the drone.
- **The pilot:** the motors and the game's sound as heard from where your character stands, facing the
  character's way.
- **Nowhere: drone sound off:** no motors or beeps, only the game around your character.
- **Auto:** from the drone on the drone's camera, from the pilot on the outside view (F1).

The game's own drone prop flies where the drone is, so you can watch it from outside (F1). It is
hidden while the FPV camera shows, since that camera sits inside it. A parked drone's prop stays
where the drone rests until you fly on or take a fresh drone. `drone_model=0` under `[settings]` in
`LarpFPV\larpfpv.ini` turns it off.

## How it works

| Part | Folder | What it does |
| --- | --- | --- |
| `LarpFPV.dll` | `loader/` | Loaded by Larp or Vodka from `mods`; links the Z-ROX mod into the game. |
| `larp_fpv.dll` | `mod/` | Z-ROX mod inside the game: collision probes, flight keys, overlay (OSD, props, video look), keeps the controls from the character, pedestrian reactions (`peds.rs`). |
| `osd.gfx` | `mod/movie/` | The overlay movie (Haxe, built into `larp_fpv.dll`). |
| `fpvhost.dll` | `fpvhost/` | Runs libfpv on its own thread (about 400 Hz), writes the game camera, plays sound, draws libfpv's settings window over the game (`ui.c`), owns LarpFPV's own options. |
| `libfpv.dll` | built from libfpv | The simulator and Betaflight SITL. |

`zrox/` is the Z-ROX SDK (GPL-3.0-or-later) the mod is built on.

## Building

Windows, with Rust (MSVC target, rust-lld), MinGW-w64 gcc, CMake, Ninja, Git and Haxe 4.3.
`tools/env.ps1` puts portable copies on PATH; say where they are in `tools/env.local.ps1` (see the comment in `env.ps1`).

1. libfpv v1.5.4 with submodules into `refs/libfpv`, then apply the patches:
   `patches/libfpv-*.patch` in `refs/libfpv`, `patches/sdl-*.patch` in `refs/libfpv/third_party/SDL`, and
   `patches/betaflight-0001-*.patch` in `refs/libfpv/third_party/betaflight`. LarpFPV's SimITL change
   comes in through `libfpv-0010` as libfpv's own SimITL patch 0034, so libfpv's configure applies it
   with the rest of its series. `.gitattributes` keeps the patches' exact bytes (SimITL has CRLF files),
   so plain `git apply` works on Windows and Linux alike.
   Build: `cmake -S refs/libfpv -B build/libfpv -G Ninja -DCMAKE_BUILD_TYPE=Release` then
   `cmake --build build/libfpv --parallel`.
2. fpvhost:
   ```
   gcc -O2 -Wall -Wextra -Wno-format-truncation -shared -o build\fpvhost\fpvhost.dll fpvhost\fpvhost.c -Irefs\libfpv\include -Lbuild\libfpv -lfpv -lwinmm -lshell32 -lole32 -lws2_32 -lgdi32 -static-libgcc
   ```
3. Overlay movie: `tools\build-movie.ps1`.
4. Mod and loader: `cargo build --release` in `mod/` and in `loader/`.
5. Release zip: `tools\package.ps1 -Version 0.8`.

## Credits

**Special thanks to [schuberty](https://github.com/schuberty)**, whose fork and ideas
([issue #3](https://github.com/Printathan/LarpFPV/issues/3)) shaped a lot of LarpFPV, and who
contributed:

- ExpressLRS Bluetooth joystick as a radio ([#2](https://github.com/Printathan/LarpFPV/pull/2))
- The Meteor 75 Pro (Chonky AF Edition) preset ([#4](https://github.com/Printathan/LarpFPV/pull/4))
- 3-position switches on one AUX channel, and radio logging ([#5](https://github.com/Printathan/LarpFPV/pull/5))
- The Physics V3 option ([#6](https://github.com/Printathan/LarpFPV/pull/6))
- Parking that disarms the drone and lets it come to rest ([#7](https://github.com/Printathan/LarpFPV/pull/7))
- Pedestrians that really fall when knocked over, and mission characters left alone ([#8](https://github.com/Printathan/LarpFPV/pull/8))
- The F1 outside view with the game's drone prop, and hearing the game from the character ([#9](https://github.com/Printathan/LarpFPV/pull/9))
- Vehicles and people as moving surfaces the drone bumps into and rides on ([#10](https://github.com/Printathan/LarpFPV/pull/10))
- Pilot gear: goggles and a stand-in radio while flying ([#11](https://github.com/Printathan/LarpFPV/pull/11))

LarpFPV is built on:

- [libfpv](https://github.com/hammerill/libfpv) by hammerill: the simulator, Betaflight and the
  settings window
- [Betaflight](https://github.com/betaflight/betaflight): the flight controller
- [SimITL](https://github.com/AJ92/SimITL) by AJ92: the flight physics behind libfpv
- [Larp](https://github.com/larpcity/larp): runs the game and loads the mod
- Z-ROX: the mod runtime
- DejaVu fonts and Betaflight's OSD font

Command names and argument layouts were checked against VISE, Kerosene and the vicehook/scripthook-vi NativeDB
(CC BY 4.0). Only facts were used; no code was taken.

## License

GPL-3.0 (see `LICENSE`). Uses libfpv (GPL-3.0 / MIT parts), Betaflight (GPL-3.0), Z-ROX
(GPL-3.0-or-later), DejaVu fonts and Betaflight's OSD font; see `mod/movie/DejaVu-LICENSE` and
`mod/movie/BFONT-README.md`.
