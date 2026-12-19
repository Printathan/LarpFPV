# Chupito and Mojito GT flight dynamics

This is a six-degree-of-freedom simulation for LarpFPV. JSBSim integrates the aircraft and atmosphere. Each wing has an original XML model defining its mass, shape parameters, force and moment curves, and fixed pusher. The C++ adapter handles the servos, motor spool, unit conversions and flight lifecycle. The surrounding host supplies controller outputs, timing, game coordinates and collisions.

The model uses estimated parameters. There are no flight logs, measured inertia, wind-tunnel data or thrust measurements behind these coefficients. Treat the results as simulator behavior.

## Windows build

Use Git, MinGW-w64 x86-64, PowerShell, CMake and Ninja. From the LarpFPV tree with a clean [JSBSim v1.2.3 checkout](https://github.com/JSBSim-Team/jsbsim/tree/570e8115a102df8f877b11e0e59b964ea483e3c0) at `..\jsbsim`, run

```powershell
. .\tools\env.ps1
.\fpvhost\wing\dynamics\build.ps1 -JSBSimRoot ..\jsbsim -Out .\build\dynamics -Test
```

Use `g++ -static` for the final link. After the caller objects add `build\dynamics\dynamics.o build\dynamics\jsb\src\libJSBSim.a -lwsock32 -lws2_32`. The optional test is a C11 client linked to exactly these files. The build uses GCC C++17 and CMake Release, with the shared library, Python and documentation targets off.

For the GT, link `mojito_dynamics.o` instead of `dynamics.o`. The build compiles this adapter with `LARP_MOJITO_GT`. Put each model in the UTF-8 directory passed to `wing_init`, with `chupito.xml` beside `chupito.dll` and `mojito.xml` beside `mojito.dll`. Each module reads its own aircraft file. The models have no output, network, engine-file or script directives. There is no dependency on stock JSBSim aircraft, a JSBSim installation or Python at runtime.

## Host contract

- Use the one instance from one thread. After `wing_init`, call `wing_launch` before stepping. Launch resets the integration history, surfaces, wind and motor without re-reading the model. Use `wing_close` on shutdown.
- Launch at 16 m/s with the nose 8.8° up on the Chupito or at 22 m/s with the nose 8.1° up on the Mojito GT. Both start on a 5° rising flight path with 50% motor spool, level wings and zero body rates. The caller supplies heading clockwise from north.
- Each `wing_step` advances 2 ms. Pause by skipping calls. All operations except close return zero on failure. Discard failed samples and relaunch or reinitialize before resuming.
- Inputs are already mixed physical elevon demands, up positive, clipped independently to ±1. Positive pitch raises both trailing edges. A right roll lowers the left edge and raises the right. There is no rudder or thrust vectoring. Differential drag induces a small adverse yaw.
- Wind is air mass motion towards north, east and down in m/s. Ground velocity and true airspeed are separate. Body axes are forward, right and down. Heading wraps at one turn. All angles and angular rates are radians and radians per second.
- The internal reference is sea level at zero latitude and longitude. Displacement uses the local north/east projection and change in altitude. The host controls world placement. The model has no ground contacts, so the offline tests can descend below launch altitude.

## Mojito GT parameters and checks

The [TBS Mojito GT specifications](https://www.team-blacksheep.com/product/tbs-mojito-gt-kit) give a 1.30 m span, 2.2–4.9 kg all-up weight, four control surfaces and a stock 6S configuration. The model represents a 2.50 kg build. Estimated principal inertias are 0.083, 0.053 and 0.131 kg·m² for roll, pitch and yaw. The equivalent wing area is 0.317 m² and the mean aerodynamic chord is 0.255 m. The drag model combines 0.015 profile drag, induced drag proportional to the square of lift, control deflection, sideslip and flow separation. The simplified propeller model starts at 43 N static thrust at full power. Its effective thrust line includes pitch trim.

`../mojito_test.cpp` checks both DLLs together. In still air a simulated pilot trims pitch to hold height through normal Acro stick inputs. The model reaches about 121 km/h at 49% power and 250 km/h at full power in that test. Neutral sticks can produce a climb. The same test also covers Manual throws, retaining control positions through a collision, returning from high speed, and crosswind orbits of 35, 55 and 120 m.

## Chupito parameters and assumptions

The [TBS Chupito manual, sections 3 and 6](https://www.team-blacksheep.com/media/files/tbs-chupito-manual.pdf) gives 800 mm span, nominal 650 g mass, 5×3×3 propeller, elevon directions, ±15 mm roll and ±12 mm pitch travel. The [servo specifications](https://www.team-blacksheep.com/product/tbs-chupito-ser) give 0.15 s per 60° unloaded at 6 V. These are reference data. The following are simulation choices.

| Quantity | Estimate and rationale |
| --- | --- |
| Planform | An equivalent 180 mm root and 100 mm tip over 800 mm give 0.112 m² area. Allow 146 mm mean aerodynamic chord for the center section. The forward sweep and fins enter through lumped stability derivatives. |
| Mass and inertia | A fixed all-up 0.650 kg including an assumed 6S setup. Principal inertias of 0.009, 0.006 and 0.014 kg·m² model a concentrated center body with light outer panels. The datum is the nominal CG. Products of inertia are zero. |
| Lift and drag | Lift slope 0.070 per degree near trim. Clean peak lift coefficient 1.04 at 14° gives an estimated 1 g stall near 9.45 m/s at sea level. Lift falls and drag rises through separation. Clean drag starts at 0.030 plus 0.070 times lift coefficient squared. Sideslip and control motion add drag. |
| Stability and controls | A pitch slope of −0.0026 per degree gives a static margin about 3.7% of chord. Full symmetric travel changes lift and pitch coefficients by −0.26 and +0.19 before separation. This places the effective restoring force about 0.73 chord aft of the CG. Control authority diminishes with separation and sideslip. The roll and yaw derivatives model bank response to sideslip and passive directional damping. |
| Servos | Approximate ±19 mm peak travel and ±30° servo-arm swing. Individual first-order 25 ms lags with a 400°/s slew limit follow the controller's already scheduled pulses. Linkage offsets, backlash and flex are omitted. |
| Motor | A 65 ms spool lag drives an estimated 11 N static thrust. At full spool the thrust falls linearly to zero at 54.5 m/s axial airspeed. The force acts 170 mm aft and 2.1 mm above the CG. Battery sag, reaction torque, propeller braking and windmilling are omitted. |

## Chupito offline checks

The C bench checks heading, time step, three-axis wind, malformed input, relaunch repeatability, elevon signs and saturation, cruise, climb, glide, a powered dive and stall recovery. It times 60,000 steps with the Windows performance counter. Timing depends on the machine and excludes the controller, host and renderer.

At neutral surfaces, the standalone model settles near 16.3 m/s at 0.443 power. Power off gives about 9.2 metres forward per metre lost. A two-second power-off pull at +0.6 on both surfaces passes through separation. Releasing the controls restores attached flow while losing about 12 m in the next two seconds. The high-speed check uses −0.0591 on both elevons and full power. It descends about 96 m before settling near 38.8 m/s. Fixed neutral surfaces at full power can pitch into a loop.

The separate INAV test supplies active pitch correction. In still air the rate controller settles near 15.7 m/s after launch with 0.43 power, and full power from launch gives roughly 40° nose up. These values depend on controller history. No attitude or airspeed limit is imposed by the aerodynamic model.

## Source and notices

The model, adapter and bench are original LarpFPV work under GPL-3.0-or-later. No vendor aircraft file, firmware tune or third-party vehicle definition is included here.

The script checks JSBSim commit `570e8115a102df8f877b11e0e59b964ea483e3c0`. It compiles a copy of [SimGear's sgstream.cxx](https://github.com/JSBSim-Team/jsbsim/blob/v1.2.3/src/simgear/io/iostreams/sgstream.cxx) in the output directory with the wide Windows path branch enabled on MinGW. The rebuilt stream object replaces its narrow-path counterpart in the static archive. The upstream checkout stays clean.

The build copies the [JSBSim LGPL 2.1 license](https://github.com/JSBSim-Team/jsbsim/blob/v1.2.3/COPYING), [GeographicLib MIT notice](https://github.com/JSBSim-Team/jsbsim/blob/v1.2.3/src/GeographicLib/LICENSE.txt) and [Expat notice](https://github.com/JSBSim-Team/jsbsim/blob/v1.2.3/src/simgear/xml/COPYING) to `licenses` in the output directory. For a release, preserve those notices and provide corresponding sources, the stream change, and build materials for rebuilding and relinking the combined module.
