# LarpFPV

Fly an FPV quad, a TBS Chupito or a TBS Mojito GT through the city with your radio or a gamepad.

LarpFPV runs in the `mods` folder on [Vodka](https://github.com/skuza-oss/vodka) and
[Larp](https://github.com/larpcity/larp). Choose your aircraft in **F4 → Fly → Aircraft**.
Quads use Betaflight through [libfpv](https://github.com/hammerill/libfpv).
Both wings use the INAV fixed-wing controller and JSBSim. All aircraft share your
input setup, analog and digital video, and local flight recordings.

## What's new in v0.15.0

- **TBS Mojito GT (INAV)** joins the Chupito under **F4 → Fly → Aircraft**. The 1.3 m GT has a two-blade pusher and its own rate settings. Press **Ctrl+F1** to see all four control surfaces and their linkages move in chase view.
- **Skids and recoveries** let both wings scrape the ground, slide or pull away under power. You can hear the contact in live flight. Catching a wingtip can roll the aircraft. A hard hit can send it tumbling.
- **Switchable tail lights** glow green on the Chupito and orange on the Mojito GT. They start on. New recordings capture switch changes and older wing recordings play with the lights on.

### First wing flight

1. Pick **TBS Chupito (INAV)** or **TBS Mojito GT (INAV)** in Fly while disarmed. Use the same unmixed input profile as your quads.
2. Face open space, press **F2**, arm at idle and advance through **30% throttle** to launch. Start around 50% on the Chupito or 55–60% on the Mojito GT.
3. Pull back to climb. Acro is the default. Use **D-pad Up** on a gamepad to return home, then press it again to resume pilot control.
4. Return Home circles over launch until you switch modes. Loiter circles where you engaged it. Allow room for the turn. Neither mode avoids obstacles or lands for you.

A fast skid can last longer than three seconds. The flight ends in place after three seconds below 1 m/s relative to a surface while touching it, or three seconds pinned against an obstacle. Flying clear cancels the timer. Hold **F2** to reset immediately.

Choose **F4 → Fly → Wing switches and navigation → LED switch** to assign a spare AUX switch. High turns the strips on and low turns them off. The assignment applies to both wings.

See the [wing guide](fpvhost/wing/README.md) for radio assignments, OSD settings, tuning, wind and how the simulation works.

Download the **LarpFPV-v0.15.0.zip** player build from [Releases](https://github.com/Printathan/LarpFPV/releases) and update all the mod files together. For source builds, follow the [build instructions](#building).

## Install

1. Download the latest `LarpFPV-v*.zip` from [Releases](https://github.com/Printathan/LarpFPV/releases).
2. Close the game.
3. Copy the mod in:
   - **Vodka:** open the zip's `Larp\mods` folder and copy `LarpFPV.dll` and the `LarpFPV` folder into
     the `mods` folder next to `vodka.exe` (make that folder if it isn't there).
   - **Larp:** copy the `Larp` folder from the zip next to your own `Larp` folder (the one with
     `series-x.cmd` in it) and say yes to merging the folders.
4. Start the game the way you normally do.

When upgrading, merge the folders and replace all files included in the ZIP. Keep your `data` folder and `larpfpv.ini`. Back up any edits to `larp_fpv.toml` before replacing it.

To uninstall, delete `LarpFPV.dll` and the `LarpFPV` folder from `mods`.

To clear the generated models, close the game and delete `%LOCALAPPDATA%\Printathan\QuadCache\1021-mojito-v5`. Older builds use separate folders.

## Native quads and outside views

Select Freestyler 5″, 270 Supra or PropEater in F4 to see a game-rendered freestyle quad. Each propeller follows its own motor. Tap F1 for the outside camera or hold it for 0.6 seconds to follow the drone from the pilot’s viewpoint. Release to keep tracking, then tap F1 to return to FPV.

Air65 II Freestyle and Meteor75 Pro have native models with animated props and blue guards. Tap F1 to see them or park the drone with F2. The in-camera guards follow the lens tilt and field of view when props are on. Hold F1 to track either whoop just like a 5″ quad. Other presets keep the standard tap-F1 view.

FPV reflections are on by default for 5″ quads and both native whoops. Visibility depends on the glass. To turn them off, set `fpv_reflections = false` in `mods\LarpFPV\mods\larp_fpv.toml` and restart the game. Existing settings files with this value keep reflections off.

The optional inspection camera starts off. To enable it, leave reflections on, set `fpv_reflection_test = true` in the same file and restart. From FPV, hold Ctrl and tap F1 for a closer look. Tap F1 again to return.

## Analog video

Choose **Video → Analog** in F4 for the DVR picture. The receiver softens fine detail, spreads color at edges and applies interference to the camera and OSD together. **Analog signal loss** toggles breakup independently. Distance-based breakup begins at 25 m and reaches full snow at 690 m. Digital and F1 bypass the receiver. Prop rendering follows motor movement, and the outside model retries loading if it was unavailable at takeoff.

For graphics issues, close the game, set `analog_gpu=0` under `[settings]` in `mods\LarpFPV\larpfpv.ini` and restart. Remove that line or set it to `2` to restore the default. See [receiver diagnostics](fpvhost/ANALOG.md).

## Controls

| Key | What it does |
| --- | --- |
| **F2** | Start flying. Tap again to park the drone and go back to your character, and again to fly on. |
| **F2 (hold)** | A fresh drone on the ground in front of you |
| **F3** | Flip the drone upright |
| **F3 (hold, not flying)** | Save an FPV spot on the map where you stand (on the pause map: at your waypoint). Hold near a spot to remove it. Spots show once your save has discovered a Top Fun Drones location. Tip: pick Drone Races in the map legend to see them easily. They're kept in `mods\LarpFPV\spots.txt`. |
| **Tap F1** | Switch between FPV and the standard game camera on any aircraft |
| **Ctrl+F1** | Toggle the chase camera in flight on either wing |
| **Hold F1 for 0.6 s** | Track either wing, a 5″ quad, Air65 II Freestyle or Meteor75 Pro from the pilot’s eye level. Release to stay in LOS and tap F1 to return to FPV. |
| **F4** | Settings (radio setup, rates, tuning, OSD, quad choice, camera, sound) |

### Fly with a radio

Plug in an EdgeTX radio by USB in joystick mode (an ExpressLRS Bluetooth joystick works too). Open
**F4 > Radio** and move your sticks and switches when asked: that's the whole setup. Arm, flight modes
and turtle mode go on switches like on a real quad.

**Radio plus gamepad:** play the game with the gamepad and fly with the radio. While the radio is
connected, the drone listens only to it: the gamepad drives your character on foot and is ignored by the
drone (sticks and buttons) while you fly. If the radio drops out mid-flight, the drone failsafes; once
it has disarmed, the gamepad can fly it (press A to arm). Turn this off in F4 > Fly > "Gamepad while
flying" (or `radio_only_flying=0` in `larpfpv.ini`) to let the gamepad fly whenever no radio is set up.

### Fly with a gamepad

Any Xbox or PlayStation controller works with no setup. A radio feels much more like the real thing,
since a gamepad's throttle stick springs back to the middle.

| Xbox | PlayStation | What it does |
| --- | --- | --- |
| Left stick up / down | Left stick up / down | Throttle (centre = idle) |
| Left stick left / right | Left stick left / right | Yaw |
| Right stick | Right stick | Pitch and roll |
| A | Cross | Arm / disarm |
| X | Square | Angle (self-levelling, the default) or Acro |
| B | Circle | Flip upright |
| Y | Triangle | Turtle mode |

### Good to know

- **Native models** include a [CC0 freestyle quad](tools/quad/README.md), two [original whoops](tools/whoops/README.md), the [Chupito](tools/chupito/), the [Mojito GT](tools/mojito/) and [original pilot gear](tools/pilot/README.md). The loader reads your 1.0.2.1 installation and assembles private resources in `%LOCALAPPDATA%\Printathan\QuadCache\1021-mojito-v5`. Keep this cache local. Check `LarpFPV.log` if the stock model remains visible. No game or translator files are changed.
- **Pick your quad** in F4 > Drone: 5" freestyle and racing quads, whoops like the BetaFPV Air65, and
  more. A heavy 5" hits harder than a whoop.
- **New to FPV?** Stay in Angle mode and pick the Beginner rates in F4 > Fly.
- **Your own Betaflight rates:** copy rate lines (`rateprofile`, `set rates_type`, `..._rc_rate`, `..._srate`,
  `..._expo`, `..._rate_limit`, `thr_mid`, `thr_expo`) from a Betaflight CLI `diff` and click **Paste Betaflight
  CLI rates (clipboard)** in F4 > Fly. They're saved to `mods\LarpFPV\custom_rates.txt` under **Rates: Custom
  (CLI)**. Only Custom applies your saved rates to each quad you switch to. It overwrites the
  corresponding Betaflight values on that quad. Choose **Keep current** before switching to keep
  individual tunes. Built-in rates apply once to the selected quad. Profiles 0–3 are supported.
  Close the Configurator CLI before pasting. Invalid rates leave the last good import in place.
- **Crashed upside down?** Press F3, use turtle mode, or hit B or Circle on a gamepad. If it then won't arm, flip your arm switch off
  and on.
- **Parking** disarms the drone and leaves it where it lands. Throttle down and arm to fly on.
- **Wind simulation** starts off on new installs and upgrades from v0.11.0 or earlier,
  even if another libfpv game has wind enabled. Turn it on in **F4 → Fly → Wind** to fly in the game's
  weather, with gusts, stronger wind at altitude and shelter behind walls. LarpFPV saves
  the switch in `larpfpv.ini` as `wind_enabled`. The wind noise volume is a separate audio setting.
- **F4 → Fly → Pilot gear** equips Jason or Lucia with FPV goggles and a Boxer-style radio.
  The pilot holds the radio with both hands. Enable it before takeoff or resume. It starts off.
- **F4 → Fly → NPC reactions** switches pedestrian reactions on or off during flight.
  With it off, pedestrians stop reacting to the drone and take no impact damage from the mod.
  The drone still collides with them. Your choice survives a restart.
- **War mode** (off by default): you fly a 7" war drone, 25% heavier than the Nomade, with a trigger
  on its nose: it explodes when anything touches the front, or when it hits a vehicle or a person.
  Animals don't set it off and are kept safe from the blast. A
  camera shows the blast for 3 seconds, then you're back with your character; F2 takes off a new drone. Turn it on in F4 > Fly > War mode (`war_mode=1` in
  `larpfpv.ini`). Turning it off gives you your own quad back.
- **While flying,** your controls fly only the drone. Esc or Start pauses the game as usual.
- **Betaflight Configurator** can connect to the sim drone: in Configurator, use manual connection
  mode with `ws://localhost:5761`.
- **The drone doesn't break,** and the battery lasts forever unless you turn draining on (see
  [Settings file](#settings-file-larpfpvini)).

### Buy the drone in the game (optional)

Off by default: F2 then gives you the drone for free. To buy it in the game instead, open
`mods\LarpFPV\mods\larp_fpv.toml`, change `shop = false` to `shop = true`, and restart the game. If the file is not there, create
it with the two lines `[mod]` and `shop = true`.

1. Take out the phone. Its home screen has a **Drone Store** tile with a drone-racing picture. Select
   it: the **Drone Store** page opens inside the phone. Under the title it says how your order stands.
2. Select **Shop**, then **FPV drone $500** to order it. The money comes out of your wallet cash, but
   the order only goes through once the story has given you a bank account; if it can't go through, a
   message says why. B goes back to the Drone Store page, B again to the home screen.
3. Delivery takes 3 hours of in-game time, about 22 minutes of real play (an in-game minute is about
   7.3 real seconds). Only time while you play counts: loading screens and the pause menu don't.
4. The parcel is left on the ground beside the mailbox next to Jason's house, at the foot of the post,
   and marked on the map. Walk up to it on foot and press the interact button once to pick it up.
   From then on F2 flies the drone as usual.

If you can't get to the parcel, open **Shop** again and pick **Bring the parcel to me**: it is put
down beside you instead.

Good to know:

- The purchase is stored once for this game installation, not per save. Loading an older save keeps
  the drone, and gives you back the money as that save had it.
- If the game crashes or closes while you pay, the order counts as placed when you start again. You
  are never charged twice.
- Sleeping or skipping time in the game doesn't make the delivery come sooner.
- Setting `shop` back to `false` gives you the drone for free again.
- The tile's picture is one that ships with the game.
- The Drone Store page is the phone's own Settings screen, borrowed: while you're in the store it
  shows the store's words, and what you press there changes no setting. The real Settings tile opens
  the usual Settings screen.
- The tile and the page change the phone's data in the game's memory, never a file. They were made for
  game version 1.0.2.1; if anything there doesn't look as expected, the tile switches itself off until
  the next start, and `zrox.log` says why. If only the list can't be shown, the next time you open the
  store **Shop** is replaced by the order itself (**FPV drone $500**), so you can still buy it.
- If the tile is off for that reason and you don't own the drone yet, F2 flies it for free until the
  next start (a message says so once); what you bought or ordered is kept.

Debug switches for scripted tests exist; they are described at the top of `mod/src/shop.rs` and
`mod/src/phoneapp.rs`.

Something wrong? `mods\LarpFPV\fpvhost.log` and `mods\LarpFPV\zrox.log` say what the mod saw. Attach
them to an [issue](https://github.com/Printathan/LarpFPV/issues).

---

## Record and replay a flight

1. **F4 → Replay → Record flights** is on by default. Arm, fly a line, then land and disarm.
2. With an aircraft active and on the ground, select a recent or kept flight in **F4 → Replay** and press **Play**. Press **F2** first if you need to start or resume your aircraft.
3. Choose **Goggles (DVR)** for the pilot's view or **Free camera** to watch from outside. Close the menu to move the free camera. You can pause, seek or change speed in the Replay tab.
4. Press **Stop** to return to the live aircraft. Parking or starting a fresh aircraft with **F2** also ends playback.

The live aircraft stays paused while the world keeps moving. Traffic, pedestrians and lighting can change. The recorded path stays the same, so the quad may pass through a vehicle that's moved into its path.

Recordings live in `recordings\larp-fpv` under the active libfpv profile. Recent flights share a 200 MB limit by default. Use **Keep** to save a flight outside that limit. Each `.fpvrec` file stores flight data. Open the accompanying `.bbl` log in Betaflight Blackbox Explorer to inspect gyro response, setpoints and motors.

## For tinkerers and contributors

Everything below is for changing how LarpFPV behaves or working on its code.

### Installed files

```
mods\LarpFPV.dll                     loader, picked up by Larp or Vodka
mods\LarpFPV\analog.dll              analog video receiver
mods\LarpFPV\fpvhost.dll             runs libfpv, camera, sound, the F4 window
mods\LarpFPV\libfpv.dll              the simulator and Betaflight SITL
mods\LarpFPV\wing\chupito.dll        INAV controller and JSBSim
mods\LarpFPV\wing\chupito.xml        Chupito airframe and aerodynamics
mods\LarpFPV\wing\mojito.dll         Mojito GT controller and JSBSim
mods\LarpFPV\wing\mojito.xml         Mojito GT airframe and aerodynamics
mods\LarpFPV\wing\licenses\          component notices
mods\LarpFPV\mods\larp_fpv.dll       the in-game mod
mods\LarpFPV\mods\larp_fpv.toml      pilot gear, reflections, spots and pedestrian settings
mods\LarpFPV\larpfpv.ini             LarpFPV's own settings (written by the mod)
mods\LarpFPV\fpvhost.log, zrox.log   logs
```

libfpv keeps its own settings (radio mappings, rates, tuning, OSD) in `%APPDATA%\libfpv`.

### Settings file (larpfpv.ini)

Most options are buttons in F4 > Fly. A few live only in `mods\LarpFPV\larpfpv.ini`, under
`[settings]`. Edit it with the game closed, since the mod writes it while running.

| Setting | Default | What it does |
| --- | --- | --- |
| `npc_reactions` | `1` | Saved by Fly. Set to `0` to turn off pedestrian reactions |
| `radio_only_flying` | `1` | `1`: while a radio is connected, the gamepad never flies the drone (also a button in F4 > Fly). `0`: a gamepad flies when no radio is set up |
| `battery_drain` | `0` | `1` makes the battery drain, and keeps that across restarts |
| `moving_surfaces` | `1` | `0`: cars and people still block the drone but no longer push or carry it |
| `riding_grip` | `100` | How hard bigger quads grip moving roofs, in percent (0 to 300) |
| `surface_margin_mm` | `20` | How far from a surface the drone collides, in mm (0 to 100) |
| `drone_model` | `1` | `0` hides the game's drone prop in the outside view (F1) |
| `camera_hz` | `1000` | How many times a second the drone camera is written while flying, on an even clock (100 to 2000) |
| `overlay_key` | *(unset)* | Choose `F11`, `F12`, `F4`, `Insert`, `Delete`, `PageUp`, `PageDown` or a supported numeric libfpv key. `F1` takes over outside view. F2, F3 and F5–F10 are reserved. The override is applied on startup through libfpv. |
| `local_profile` | `0` | Set to `1` to isolate this installation's radio, tunes and settings in `mods\LarpFPV\data`. Otherwise it uses the shared libfpv profile. |

The camera stays a few cm clear of walls. On the 5″ presets, extra probes follow the swept
propeller edges and the top and bottom of the frame through openings. The shared 5″ model spans
about 29 cm level and square to a gap, or 35 cm at 45° yaw. The angle of approach, surface
margin and the game's collision geometry all affect clearance.

### Pedestrian settings (larp_fpv.toml)

`mods\LarpFPV\mods\larp_fpv.toml` is read when the game starts. Delete a line to get the built-in value.

Pedestrians may look at any quad or walk out of its way. Only unducted quads in the 5″ class
or larger can make them run. The mod checks prop size as you change presets.

| Setting | Default | What it does |
| --- | --- | --- |
| `peds` | `true` | Initial NPC reactions setting until you choose a value in Fly. The saved `npc_reactions` setting takes precedence |
| `peds_look_range` | `12.0` | Metres within which people look at the drone |
| `peds_look_cooldown_ms` | `8000` | How often one person turns to look again |
| `peds_close_pass` | `2.5` | Metres: a drone passing closer makes people step away |
| `peds_close_pass_speed` | `3.0` | m/s: ...when passing at least this fast (or hovering at half the distance) |
| `peds_walk_away` | `7.0` | Metres they get away (they find a way around walls) |
| `peds_walk_away_ms` | `6000` | How long before they go back to what they were doing |
| `peds_walk_cooldown_ms` | `10000` | How long before the same person steps away again |
| `peds_escape_speed` | `12.0` | Pass speed in m/s that triggers escape |
| `peds_escape_buzzes` | `3` | Close passes by the same person that trigger escape (0 disables this trigger) |
| `peds_escape_buzz_window_ms` | `60000` | Time window in which those passes count |
| `peds_escape_witness` | `15.0` | Metres: people this close to someone the drone hurts run off too (0: never) |
| `peds_escape_distance` | `50.0` | Metres they run from the drone before calming down |
| `peds_escape_ms` | `25000` | The longest they keep running |
| `peds_damage_scale` | `0.06` | Damage in % of health = scale × energy (J) ^ exponent |
| `peds_damage_exponent` | `1.3` | |
| `peds_min_energy` | `0.5` | Joules: softer touches do no damage |
| `peds_max_damage_pct` | `100` | Most one hit can take, in % of health |
| `peds_ragdoll_min_mass_g` | `250` | Lighter drones never knock anyone over |
| `peds_ragdoll_min_energy` | `40` | Joules needed to knock someone over (a 5" at about 12 m/s) |
| `peds_ragdoll_push` | `40` | The shove that goes with a knock-over (the game's own units) |
| `peds_hit_cooldown_ms` | `300` | One person takes at most one hit in this time |

Impact energy is ½ × drone weight × speed². Story and mission characters are left alone so a hit can't
break a mission. Each hit is logged to `zrox.log` as `ped hit`.

### Radio extras

- **3-position switch on one channel** (for example Acro / Horizon / Angle): set the radio up in
  F4 > Radio, leaving the switch low for the rest step and high for the Angle step. With the game
  closed, open `%APPDATA%\libfpv\radio_mappings.json`, find your radio under `devices`, and set
  `"analog": true` on that switch's entry in `channels` (5th entry = AUX1, 6th = AUX2, ...). Then give
  the middle position a mode in F4 > Import & CLI, e.g. `aux 6 2 1 1300 1700 0 0` and `save`. Running
  the radio setup again resets `"analog"` to `false`.
- **Flip upright on a switch:** F4 > Radio > "Set up game controls".
- **Debugging a radio:** `fpvhost.log` lists each device with its axes, buttons and GUID, which one is
  flying (`input:`), and the AUX channels Betaflight sees (`switches:`).

### Physics

F4 > Fly > Physics: **Classic** (default) or **V3**, each with an optional gravity boost (x1.3, x1.5,
x1.7) that fades out between 5 and 13 m/s of fall. V3 adds ground and ceiling effect and different
thrust falloff in a climb, but only for quads whose JSON sets `groundEffectStrength`,
`ceilingEffectStrength` or `inflowExponent`; libfpv's stock presets don't. Changes apply from the next
take-off.

### Custom models (optional)

The game can show your own models as props, such as race gates. You don't need this to fly, and the
release zip doesn't include it. It needs Python 3, [vicerpf](https://github.com/0x000NULL/vicerpf),
files from your own copy of the game, and [VISE](https://github.com/letilav0/VISE) with two plugins
from `tools/` (a patched VISE asset plugin and a spawn plugin). Tested on Linux (Larp under Proton)
only. [tools/zdr/README.md](tools/zdr/README.md) has the whole route.

### Code layout

| Part | Folder | What it does |
| --- | --- | --- |
| `LarpFPV.dll` | `loader/` | Loaded by Larp or Vodka from `mods`; links the Z-ROX mod into the game |
| `larp_fpv.dll` | `mod/` | Rust, inside the game: collision probes, flight keys, overlay (OSD, props, video look), input blocking, pedestrians (`peds.rs`) |
| `osd.gfx` | `mod/movie/` | The overlay movie (Haxe, built into `larp_fpv.dll`) |
| `fpvhost.dll` | `fpvhost/` | C: runs libfpv on its own thread (1 kHz while flying), writes the game camera, plays sound, draws the F4 window (`ui.c`), owns `larpfpv.ini` |
| `analog.dll` | `fpvhost/` | D3D12 analog video receiver and signal effects |
| `libfpv.dll` | `patches/` | Built from libfpv with LarpFPV's patches |
| `wing/chupito.dll` and `wing/mojito.dll` | `fpvhost/wing/` | Fixed-wing controllers, guidance and flight dynamics |

`zrox/` is the Z-ROX SDK (GPL-3.0-or-later) the mod is built on.

### Building

Windows, with Rust (MSVC target, rust-lld), MinGW-w64 gcc and g++ with D3D12 headers, CMake, Ninja, Git and Haxe 4.3.
`tools/env.ps1` puts portable copies on PATH; say where they are in `tools/env.local.ps1` (see the
comment in `env.ps1`).

1. Clone **[libfpv v1.8.0](https://github.com/hammerill/libfpv/releases/tag/v1.8.0)** with submodules into `refs/libfpv`. Apply `patches/libfpv-*.patch` in
   numerical order through `0021` in `refs/libfpv`. Apply `patches/sdl-*.patch` in
   `refs/libfpv/third_party/SDL` and `patches/betaflight-0001-*.patch` in
   `refs/libfpv/third_party/betaflight`. LarpFPV's SimITL
   change comes in through `libfpv-0010` as libfpv's own SimITL patch 0034, so libfpv's configure
   applies it with the rest. `.gitattributes` keeps the patches' exact bytes (SimITL has CRLF files),
   so plain `git apply` works on Windows and Linux. Keep the patched library and host together.
   The in-process build needs no separate libfpv runtime. The prebuilt split DLL lacks the
   custom frame fields and host controls.
   ```
   cmake -S refs/libfpv -B build/libfpv -G Ninja -DCMAKE_BUILD_TYPE=Release -DLIBFPV_SPLIT_PROCESS=OFF -DLIBFPV_BUILD_EXAMPLES=OFF
   cmake --build build/libfpv --parallel
   ```
2. **Host, wing and analog receiver** (PowerShell). Check out INAV 9.0.1 in `..\inav` and JSBSim v1.2.3 in `..\jsbsim`. The [wing build guide](fpvhost/wing/README.md#build-locally) covers the native module and tests.
   ```
   .\fpvhost\build-analog.ps1 -Test
   .\fpvhost\wing\build.ps1 -InavRoot ..\inav -JSBSimRoot ..\jsbsim -LibfpvRoot .\refs\libfpv -LibfpvBuild .\build\libfpv -BuildDir .\build\chupito -Test
   ```
3. **Overlay movie:** `tools\build-movie.ps1`
4. **Mod and loader:** Before the first loader build, run `git clone https://github.com/0x000NULL/vicerpf tools/dl/vicerpf-quad` and `git -C tools/dl/vicerpf-quad checkout --detach 582b5abee574c5a748728199322627dd7914d8ef` from the project root. The loader uses its MIT-licensed core crate. Players do not need the checkout. Then run `cargo build --release` in `mod/` and in `loader/`

   **Offline clearance test** — run `.\tools\gaps\run.ps1` from the project root after building libfpv
   and the mod. It uses a synthetic wall, the actual mod probes, the host ray callback and the built
   simulator. It checks level, angled and off-centre passes, low slots and two whoop presets.
   Run `.\tools\gaps\run.ps1 -Whoops` for guard clearance and 12 in-place preset changes.
   These cover both directions on a steady floor, with one missed ground reading and in
   free flight. During controller calibration the flight clock and body stay at the last actual step.

   **Offline check of fpvhost** (no game needed): `gcc -O2 -o build\chupito\build\smoke.exe fpvhost\smoke.c`,
   run `smoke.exe` beside both DLLs in `build\chupito\build`. It takes off,
   checks the camera writes and lets go; it ends with `PASS` (exit code 0) or the first `FAIL`.
   For the rate import tests, build `gcc -O2 -o build\chupito\build\rates-test.exe fpvhost\rates_test.c -Irefs\libfpv\include -Lbuild\libfpv -lfpv -lwinmm -lshell32 -lole32 -lws2_32 -lgdi32 -static-libgcc`
   and run it beside the DLLs. Both tests create private profiles in their working directory.
   Build `fpvhost/camera_step_test.c` with the same flags as the rates test to check the FPV
   camera at different frame rates, near obstacles and through interruptions.
   Build `fpvhost/replay_test.c` the same way to record a synthetic flight and check the replay
   controls, paused live pose, restart and parking. Optional `.fpvrec` paths exercise more flights.
5. Run `tools\package.ps1 -Version 0.15.0` to build the player ZIP. The release also includes a separate source ZIP with the simulation libraries, patch series and rebuild instructions.

F5 to F10 belong to Larp and Vodka; don't bind mod keys there.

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
- [INAV 9.0.1](https://github.com/iNavFlight/inav/tree/9.0.1) for fixed-wing control and [JSBSim 1.2.3](https://github.com/JSBSim-Team/jsbsim/tree/v1.2.3) for wing dynamics
- [Betaflight](https://github.com/betaflight/betaflight): the flight controller
- [SimITL](https://github.com/AJ92/SimITL) by AJ92: the flight physics behind libfpv
- [Larp](https://github.com/larpcity/larp): runs the game and loads the mod
- Z-ROX: the mod runtime
- [Zstandard](https://github.com/facebook/zstd) for compression of flight recordings (BSD-3-Clause)
- DejaVu fonts and Betaflight's OSD font

Command names and argument layouts were checked against VISE, Kerosene and the vicehook/scripthook-vi
NativeDB (CC BY 4.0). Only facts were used; no code was taken.

## License

GPL-3.0 (see `LICENSE`). Uses libfpv (GPL-3.0 / MIT parts), Betaflight and INAV (GPL-3.0), JSBSim (LGPL-2.1), Z-ROX
(GPL-3.0-or-later), DejaVu fonts and Betaflight's OSD font; see `mod/movie/DejaVu-LICENSE` and
`mod/movie/BFONT-README.md`.
