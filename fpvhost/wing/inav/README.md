# Embedded INAV fixed-wing controller

The Windows simulator links the rate controller and servo mixer from [INAV 9.0.1](https://github.com/iNavFlight/inav/tree/d44f2cf6e60cc9318b10551291b596370b5c957b). The virtual wing uses the rate controller in Acro and the direct servo mixer in Manual. For RTH and Loiter, the simulator supplies guidance to the rate controller. It omits the firmware scheduler, arming logic, navigation, attitude estimation, configuration storage, hardware drivers, network services and standalone SITL executable. The game supplies calibrated controls, simulated body rates and a fixed clock.

## Developer build

Use Git, PowerShell and the project's MinGW-w64 x86-64 tools. From the project root with a clean INAV checkout in `..\inav`, run

```powershell
. .\tools\env.ps1
.\fpvhost\wing\inav\build.ps1 -InavRoot ..\inav -Out .\build\inav -Test
```

The script verifies commit `d44f2cf6e60cc9318b10551291b596370b5c957b` and leaves the upstream checkout intact. Link `libinav.a` after the calling object files. The controller needs no additional software installed on the player's computer. The optional C++ test links that same archive and checks servo direction, combinations, saturation, rate feedback, Manual gyro bypass, user rates, expo, throws, throttle cut, filtering, reset repeatability and timing.

## Simulation contract

Call `inav_reset` before flight and when restarting. While armed, call `inav_step` once for each 2 ms simulation interval on the same thread. Pause by skipping calls. Invalid timesteps and nonfinite inputs return neutral outputs without advancing the controller. Keep all three output pointers valid.

* Pass centered sticks in [-1, 1] before expo, positive right and nose up. Throttle is [0, 1]. These are named axes after radio mapping. INAV's internal pitch sign is reversed relative to the wing.
* Pass body roll and pitch rates in rad/s and airspeed in m/s. The simulated gyro uses INAV's 25 Hz PT1 filter. The Chupito leaves both throttle and airspeed gain attenuation disabled. The Mojito GT uses INAV's airspeed gain attenuation with JSBSim's true airspeed.
* Use left and right outputs directly, positive trailing edge up. INAV combines and clips the elevons once and filters them at 20 Hz. The adapter holds each result until the next 330 Hz output deadline, quantized to the 500 Hz clock. The airframe models mechanical lag and servo speed.
* The virtual pusher takes the normalized INAV throttle curve, with zero mapped to motor cut. The game owns arming and launch. The physical build's idle setting and servo trim offsets are omitted for the symmetric virtual wing.

## Controller and tuning provenance

The build compiles a second controller archive, `libmojito_inav.a`, with `LARP_MOJITO_GT` for `mojito.dll`. Each DLL has private controller history, actuators, guidance and aerodynamic state. The [TBS Mojito GT INAV 9 profile](https://www.team-blacksheep.com/media/download/tbs-mojito-gt-kit/dl-1-Tu5Jd3HS_kAUnkKccXYF76Uxjey8jxo3.txt) specifies 180 and 90 deg/s roll and pitch rates, 30% expo and four servos. The outer pair mix 80% roll and 60% pitch. The inner pair mix 60% roll and 80% pitch. The simulated servos apply travel limits and filtering individually before the two panels on each wing are averaged for aerodynamics and animation. There is no separate crow input. Using the simulation's airspeed signal with a 28 m/s reference and exponent 1 is a simulator tuning choice.

`inav.c` compiles unmodified upstream `src/main/flight/pid.c` and `servos.c`, `fc/rc_curves.c`, and the associated common math and filter sources in one translation unit. This permits a reset of file-local histories. INAV's unit-test platform supplies desktop types and `SITL_BUILD`. The adapter provides static configuration storage and simulated firmware inputs. `settings_generated.h` supplies declarations for inactive settings interfaces. GCC's `-fwhole-program` keeps firmware symbols private.

The [TBS Chupito profile 1](https://www.team-blacksheep.com/media/download/tbs-chupito-set/dl-1-JZS6nRJub6PaQei4k6KYbaAnx6O05v-F.txt) is an INAV 8.0.1 configuration diff. This port uses its roll and pitch gains, 180 and 120 deg/s rates, 30% expo, 10 Hz D-term cutoff, 25 Hz gyro cutoff and four stabilized mixer rules. Omitted roll feedforward defaults to 50 in [8.0.1](https://github.com/iNavFlight/inav/blob/8.0.1/src/main/fc/settings.yaml) and [9.0.1](https://github.com/iNavFlight/inav/blob/9.0.1/src/main/fc/settings.yaml). The 9.0.1 controller retains its I-term lock and filter behavior. The D-term setting requests PT2. Upstream [filter initialization and selection](https://github.com/iNavFlight/inav/blob/9.0.1/src/main/common/filter.c#L319-L352) actually use a biquad at that cutoff. The adapter preserves this behavior.

## License

The adapter is GPL-3.0-or-later. INAV incorporates work by the INAV and Cleanflight contributors. Use the GPLv3 option for dual-licensed files. The build copies the pinned [license](https://github.com/iNavFlight/inav/blob/9.0.1/LICENSE) and [credits](https://github.com/iNavFlight/inav/blob/9.0.1/AUTHORS) to `INAV-LICENSE.txt` and `INAV-AUTHORS.txt`. Include the license and credits with any distribution and make the corresponding source, including the pinned upstream sources, this adapter and build instructions, available alongside it.
