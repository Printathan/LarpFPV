# TBS Chupito sandbox

Select **Fly → Aircraft → TBS Chupito (INAV)** while disarmed and out of replay. Leave your normal unmixed radio profile and channel assignments in place. Use the same arm switch as the quads. The wing controller mixes the two elevons.

* Spawn with F2 in an open area facing the intended path. Start with the arm switch off and throttle at idle. Arm below 8% throttle to raise the wing 1.5 m. Advance through 30% for a simulated 16 m/s hand launch. Start around 50% power and adjust toward 43–45% for cruise.
* Roll to bank, pull back to raise the nose. The wing has no rudder. Acro and Manual have no automatic leveling. In either of those modes, zero throttle glides. Disarming in the air cuts power and centers the controls for the rest of that glide. After touchdown, lower the arm switch before arming again. Hold F2 to reset.
* Tap F1 for external view or hold for tracking. In flight, **Ctrl+F1** switches between FPV and a chase camera behind the wing. The camera stays 1.60 m from the wing in open air. It pulls in when the flight probes detect a wall behind the wing, eases back out when clear and falls back to FPV if there is too little room. The wing has a separate camera angle, initially level. Select a quad again in Fly to return to its Betaflight controls and previous quad camera setting. Selecting the wing turns off the quad-only war override.
* The wing OSD is drawn by the simulator. Its speed is airspeed in km/h, its height is relative to launch, and its percentage is motor command. The Simple and Off choices remain available. Voltage, current, RPM and thrust are estimates. There is no wing battery depletion model yet.

## Flying modes

Select a mode under **Fly**. Acro is the default. The wing's tuning and switch assignments are saved separately from the quad settings.

* **Acro** uses INAV rate control. Use **Rates** to set roll and pitch speed and expo. The defaults are 180°/s roll, 120°/s pitch and 30% expo.
* **Manual** sends stick commands to INAV's elevon mixer without gyro stabilization. Adjust roll throw, pitch throw and expo under **Rates**.
* **Loiter** circles the location where you engaged it at the entry altitude.
* **Return home** flies back to the hand-launch point and circles there until you switch modes. It targets the higher of your entry altitude and 40 m above launch. There is no automatic landing.

Loiter and RTH take over bank, pitch and power after launch. Both fly clockwise at a default radius of 55 m. Use **Fly → Wing switches and navigation** to change the radius or RTH minimum height. Allow space for the turn and a clear path above terrain and buildings. The controller does not detect obstacles. When resuming pilot control, your current sticks and throttle take effect. Disarming or losing the radio link cuts power. The Wind switch applies to all four modes.

### Optional controls

* **Gamepad** — Press **D-pad Up** once to engage RTH and again to return to the previous pilot mode (Acro or Manual). Select another D-pad direction or Off under **Gamepad RTH**. This requires the gamepad to be the active flight controller.
* **Radio** — Under **Wing switches and navigation**, assign **RTH switch**, **Loiter switch** and **Manual switch** independently. They default to Off. Choose a mapped AUX2–AUX6 channel or a spare radio axis or button. Move a switch with the list open to see it marked high. A high switch overrides the Fly selection. RTH takes priority over Loiter, then Manual. Lower all switches to resume the Fly selection. AUX1 stays assigned to arming.

## Implementation

The optional module runs the [INAV 9.0.1 fixed-wing rate controller and servo mixer](inav/README.md) and [JSBSim 1.2.3](dynamics/README.md) at 500 Hz in the existing simulator thread. The host supplies the launch, arming, RC link, wind and terrain contacts. The module does not start a process, require a simulator window, or open INAV ports. The stock libfpv in-process path continues to run Betaflight on quads. LarpFPV supplies Loiter and RTH guidance from game coordinates, feeding simulated stick commands to the INAV controller. This build omits the INAV GPS, navigation and firmware OSD stacks and the Configurator interface.

The 800 mm, 650 g, 6S setup is a first estimate for simulated flight. Effective thrust offset and aerodynamics are tuned for stable flight, pending comparison with pilot observations. Landing uses damped ground contact. See [native wing geometry and tests](../../tools/chupito/README.md) for the original external mesh, animated pusher, collision probes and fixed visual elevons. The model stays hidden in goggles view, including in reflections.

## Build locally

Build libfpv through patch 0018 and the matching loader and Rust mod as in the [main build guide](../../README.md). With clean checkouts of [INAV 9.0.1](https://github.com/iNavFlight/inav/tree/9.0.1) and [JSBSim 1.2.3](https://github.com/JSBSim-Team/jsbsim/tree/v1.2.3), run from the repository root.

```powershell
. .\tools\env.ps1
.\fpvhost\wing\build.ps1 -InavRoot ..\inav -JSBSimRoot ..\jsbsim -LibfpvRoot .\refs\libfpv -LibfpvBuild .\build\libfpv -BuildDir .\build\chupito -Test
```

The script checks upstream revisions and leaves those trees intact. Tests include the controller, dynamics, their combined response, mode switches, gamepad toggling, wind, orbit tracking, preset switching at three simulation rates, replay and the missing-module fallback. They run with synthetic input in a private directory.

Use only the following sandbox outputs, after backing up the existing mod and closing the game.

| Build output | Destination |
| --- | --- |
| Matching loader and mod | `mods/LarpFPV.dll` and `mods/LarpFPV/mods/larp_fpv.dll` |
| `build/chupito/build/fpvhost.dll` and `libfpv.dll` | `mods/LarpFPV/` |
| `build/chupito/build/wing/` including XML and notices | `mods/LarpFPV/wing/` |

Keep the stock analog DLL. If the wing module or XML fails initialization, the remaining presets still work. No edits to the game or translator are needed. Never package test profiles, offline tools, game files or the per-user cache. This branch is for local testing. Public packaging and the corresponding source distribution for the linked libraries require a separate review.
