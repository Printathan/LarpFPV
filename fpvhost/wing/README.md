# Flying the TBS Chupito, Mojito GT and Santa’s Sleigh

In **F4 → Fly → Aircraft**, select **TBS Chupito (INAV)** or **TBS Mojito GT (INAV)** while on the ground, disarmed and out of replay. Leave your normal unmixed radio profile and channel assignments in place. Use the same arm switch as the quads. INAV handles the elevon mixing.

| Simulated aircraft | Span | Flying mass | Launch speed | Starting throttle | Level cruise throttle |
| --- | --- | --- | --- | --- | --- |
| Chupito | 800 mm | 650 g | 16 m/s | 50% | 43–45% |
| Mojito GT | 1,300 mm | 2,500 g | 22 m/s | 55–60% | About 49% |

The GT uses an estimated 2.5 kg build and the stock 6S power setup. We tuned it against [TBS’s published performance figures](https://www.team-blacksheep.com/product/tbs-mojito-gt-kit). Expect about 120 km/h at cruise with the nose trimmed for level flight. Leave more room to turn and slide on landing than with the Chupito.

* Spawn with F2 in an open area facing the intended path. Start with the arm switch off and throttle at idle. Arm at 8% throttle or less to raise the wing 1.5 m. Advance through 30% for a simulated hand launch. Continue to the starting throttle shown above.
* Roll to bank, pull back to raise the nose. The wing has no rudder. Acro and Manual have no automatic leveling. In either of those modes, zero throttle glides.
* Disarming in flight cuts power and centers the controls. Switch arm back on during the glide to resume the same flight, with the original home point and timer. Acro and Manual use your current throttle and stick positions immediately. Loiter and RTH manage power automatically. Disarmed glides stay in your recording. Land or hold F2 to reset before changing aircraft or playing a recording.
* After signal loss, wait for the link to return and cycle the arm switch off and on.
* A light scrape leaves you in control. Pull up and add power to fly away, or cut power and let the wing slide. An off-centre hit can roll or turn the wing. A hard strike can send it tumbling. Scrapes and bumps are audible during live flight only.
* The flight ends in place after three seconds of contact below 1 m/s relative to the surface, or three seconds pinned against an obstacle. A fast slide can last longer. Flying clear cancels the timer. Once stopped, switch arm off and return to idle before arming again. Hold F2 to reset at any time.
* Tap F1 for external view or hold for tracking. In flight, **Ctrl+F1** switches between FPV and a chase camera behind the wing. In open air the camera sits 1.60 m behind the Chupito or 2.61 m behind the wider Mojito GT. It pulls in when the flight probes detect a wall behind the wing, eases back out when clear and falls back to FPV if there is too little room. The wing has a separate camera angle, initially level. Select a quad again in Fly to return to its Betaflight controls and previous quad camera setting. Selecting the wing turns off the quad-only war override.
* The wing OSD is drawn by the simulator. Its speed is airspeed in km/h, its height is relative to launch, and its percentage is motor command. The Simple and Off choices remain available. Voltage, current, RPM and thrust are estimates. There is no wing battery depletion model yet.

## Santa’s Sleigh

Choose **Santa’s Sleigh** under **F4 → Fly → Aircraft**. Start in a wide, open area with at least 14 metres clear ahead. The lead pair of reindeer is about 12 metres ahead of Santa. Obstacles along the team’s path count as contacts.

Launch and fly with the Mojito GT controls and throttle settings above. The sleigh uses the GT flight module with separate, gentler rates. Acro starts at 150°/s roll and 70°/s pitch. Manual starts with 82% throw on both axes. Loiter, RTH, switch assignments and wing OSD follow the pilot between aircraft. The LED switch controls the Christmas lights.

In Acro and Manual, the usual yaw control steers the sleigh up to 90°/s without requiring a bank. Center the stick to ease out of the turn. The lead pair swings furthest to the side. Loiter and RTH take over steering until you return to a pilot-controlled mode.

FPV looks through Santa’s eyes, 1.74 m above the runners and angled 9° down by default. Adjust **Santa's view (deg)** independently from wing tilt. The reindeer follow turns, pitch and bank, with each pair taking up a little more of the bend. The bells jingle in flight and soften under four occasional voice lines. To silence both, set **Motor sound volume** to zero or **Hear the drone from** to **Nowhere**.

## Wing OSD

With either wing selected, choose **Fly → OSD → Wing** in F4. Open the **OSD** tab to show or hide elements. Select a name and click the grid to move it. Placing a hidden element also turns it on. The grid uses sample readings so you can arrange airborne fields before takeoff. The outline reserves space for changing values. **Reset wing layout** restores the original layout. Edits save automatically and leave the Betaflight profiles alone.

**Pilot name** shows **LARPFPV** in the top right by default. You can position or hide it independently of **Aircraft name**.

Home distance appears in Loiter and RTH by default. Enable **Home distance in all modes** to see it in Acro and Manual too. Home direction uses a 16-way arrow relative to the nose. Up points straight ahead and down means home is behind you. It appears in flight at least one metre from launch. Heading is a separate numeric readout. Flight time starts at launch. Vertical speed uses metres per second. Hiding pilot prompts keeps RXLOSS and respawn alerts at the selected position in the Wing display.

## Flying modes

Select a mode under **Fly**. Acro is the default. Each wing saves its own Acro and Manual rates. They share switch assignments, navigation settings, camera tilt and OSD layout. Quads retain their own settings.

* **Acro** uses INAV rate control. Use **Rates** to set roll and pitch speed and expo. Both wings default to 180°/s roll and 30% expo. Pitch defaults to 120°/s for the Chupito and 90°/s for the Mojito GT.
* **Manual** sends stick commands to INAV's elevon mixer without gyro stabilization. Adjust roll throw, pitch throw and expo under **Rates**.
* **Loiter** circles the location where you engaged it at the entry altitude.
* **Return home** flies back to the hand-launch point and circles there until you switch modes. It targets the higher of your entry altitude and 40 m above launch. There is no automatic landing.

Loiter and RTH take over bank, pitch and power after launch. Both fly clockwise at a default radius of 55 m. Use **Fly → Wing switches and navigation** to change the radius or RTH minimum height. Allow space for the turn and a clear path above terrain and buildings. The controller does not detect obstacles. When resuming pilot control, your current sticks and throttle take effect. Disarming or losing the radio link cuts power. The Wind switch applies to all four modes.

### Optional controls

* **Gamepad** — Press **D-pad Up** once to engage RTH and again to return to the previous pilot mode (Acro or Manual). Select another D-pad direction or Off under **Gamepad RTH**. This requires the gamepad to be the active flight controller.
* **Radio** — Under **Wing switches and navigation**, assign **RTH switch**, **Loiter switch** and **Manual switch** independently. They default to Off. Choose a mapped AUX2–AUX6 channel or a spare radio axis or button. Move a switch with the list open to see it marked high. A high switch overrides the Fly selection. RTH takes priority over Loiter, then Manual. Lower all switches to resume the Fly selection. AUX1 stays assigned to arming.

* **Fin LEDs** — In **F4 → Fly → Wing switches and navigation → LED switch**, choose **Always on** (default), a free AUX2–AUX6 channel, or a spare radio axis or button. High lights both strips and low turns them off. The switch list marks high inputs and reserves the flight mode assignments. Assigning the LED channel to a flight mode later restores **Always on**. Both wings share the same binding. Unavailable inputs and gamepads leave the LEDs on.

Parking keeps the last LED state. Replays use the recorded state and older flights default to lit. The first switch off may take a moment while the game loads the unlit body. The propeller and elevons keep moving.

## Implementation

Each optional wing module runs the [INAV 9.0.1 fixed-wing rate controller and servo mixer](inav/README.md) and [JSBSim 1.2.3](dynamics/README.md) at 500 Hz in the existing simulator thread. The host supplies the launch, arming, RC link, wind and terrain contacts. The module does not start a process, require a simulator window, or open INAV ports. The stock libfpv in-process path continues to run Betaflight on quads. LarpFPV supplies Loiter and RTH guidance from game coordinates, feeding simulated stick commands to the INAV controller. This build omits the INAV GPS, navigation and firmware OSD stacks and the Configurator interface.

Both airframes use estimated aerodynamic and mass properties for simulated flight. Effective thrust offset and aerodynamics are tuned for stable flight, pending comparison with pilot observations. The contact solver passes linear and angular velocity changes to JSBSim before the next flight step. The belly and motor housing support a skid while the flexible propeller tips can pass over the ground. See the [Chupito](../../tools/chupito/) and [Mojito GT](../../tools/mojito/) generators for the original external meshes, animated pushers, collision probes and moving elevons. The model stays hidden in goggles view, including in reflections.

In the external and chase views the elevons and linkages follow the simulated controller after mixing, travel limits and lag. The GT has four servo outputs. The model averages the two on each side for aerodynamics, animation and recording. The two panels on each side move together. Independent crow braking is unsupported. Pulling back raises both trailing edges. Roll moves them in opposite directions. New recordings preserve both positions for replay. Older recordings play with the elevons centred.

## Build locally

On Linux, use the [PengVIn simulator build](../../tools/linux/sim.md). It builds the same INAV controllers and JSBSim flight models, exports the same wing interface and runs the offline flight tests against the Linux host.

### Windows

Build libfpv through patch 0023 and the matching loader and Rust mod as in the [main build guide](../../README.md). With clean checkouts of [INAV 9.0.1](https://github.com/iNavFlight/inav/tree/9.0.1) and [JSBSim 1.2.3](https://github.com/JSBSim-Team/jsbsim/tree/v1.2.3), run from the repository root.

```powershell
. .\tools\env.ps1
.\fpvhost\wing\build.ps1 -InavRoot ..\inav -JSBSimRoot ..\jsbsim -LibfpvRoot .\refs\libfpv -LibfpvBuild .\build\libfpv -BuildDir .\build\chupito -Test
```

The script checks upstream revisions and leaves those trees intact. Tests include the controller, dynamics, their combined response, mode switches, gamepad toggling, wind, orbit tracking, replay and the missing-module fallback. At 500, 1,000 and 8,000 Hz, the tests cover preset switching, pulling out of a graze, sliding to a stop, rearming, and glancing and head-on impacts. They compare sleigh speed and banking against the GT and check the eye position, runner height, silent motor audio, gait and replay. They run with synthetic input in a private directory.

Use the following build outputs, after backing up the existing mod and closing the game.

| Build output | Destination |
| --- | --- |
| Matching loader and mod | `mods/LarpFPV.dll` and `mods/LarpFPV/mods/larp_fpv.dll` |
| `build/chupito/build/fpvhost.dll` and `libfpv.dll` | `mods/LarpFPV/` |
| `build/chupito/build/wing/` including XML and notices | `mods/LarpFPV/wing/` |

Install the matching host, loader, mod, libfpv and wing module together. The wing interface uses ABI 4 to pass collision impulses into the flight model. Update `libfpv.dll`, both controller DLLs and their matching XML files together. Keep the stock analog DLL. The launcher checks each wing independently. If a DLL or XML cannot load, the other presets remain available. No edits to the game or translator are needed. Never package test profiles, offline tools, game files or the per-user cache. The companion source ZIP on the [release page](https://github.com/Printathan/LarpFPV/releases) includes the controller and dynamics sources, build scripts and a guide to rebuilding the DLLs. The dynamics build applies a small MinGW path fix to a local copy of JSBSim’s stream implementation.
