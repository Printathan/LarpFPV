# LarpFPV for PengVIn

Download **LarpFPV-v0.17.0-Linux-PengVIn-x86_64.zip** from [Releases](https://github.com/Printathan/LarpFPV/releases). Linux support is experimental. The mod uses the native [PengVIn mod interface](https://git.gtahub.st/joshdude/PengVIn/src/branch/main/mods/mods.md), ABI 1.4. It expects the same stock 1.0.2.1 game build as the Windows mod. No changes to the launcher, translator, game executable or archives are needed.

## Santa’s Sleigh and the itsFPV ERA presets

Choose **Santa's Sleigh** in **Ctrl+4 → Fly → Aircraft**. Leave 15 m clear ahead, arm at idle and raise the throttle past 30%. Press **Ctrl+F1** for chase view. Motor volume and the audio off setting also control Santa's bells and voice. The sleigh uses the Mojito GT flight module.

In v0.17.0, the sleigh keeps its model and harness when you respawn. The light switch controls only the Christmas lights. The reindeer, legs and reins stay together after bumps. These fixes are shared with Windows, where they were flight-tested. In-game confirmation on PengVIn is still pending.

The two editable **itsFPV ERA** presets have separate tuning profiles. The blue cage is the 600 g quad. The red cage marks the 680 g version with an Osmo Nano.

## PengVIn shortcuts

Hold either Ctrl key and press a **top-row number**. Release the number to finish a tap. Keep holding it for the secondary action.

| Shortcut | Tap | Hold |
|---|---|---|
| Ctrl+1 | Switch between FPV and external view | Track the aircraft from the pilot on supported models |
| Ctrl+2 | Start, park or resume | Start with a fresh aircraft |
| Ctrl+3 | Flip an overturned quad | On foot, add or remove a map spot |
| Ctrl+4 | Open or close settings | No repeat |
| Ctrl+F1 | Wing chase view or enabled quad inspection | |

PengVIn keeps its own function keys. LarpFPV on Windows (Vodka, LarpCity and Larp) keeps F1 through F4. Existing profiles can keep the default F4 value internally. A custom menu key still takes precedence.

## First flight on Fedora

1. Use a [PengVIn build](https://git.gtahub.st/joshdude/PengVIn) supporting mod ABI 1.4. First load a save with all mods disabled. For a Radeon 780M try a 720p window and low graphics settings. Check that the selected Vulkan device is the Radeon. If the unmodified game fails, resolve that before installing LarpFPV.
2. Close the game. Unpack the Linux ZIP to a writable Linux folder. It contains `mods/LarpFPV/mod.toml`, six shared libraries, two aircraft definitions and the notices. Keep the folder together. In **PengVIn Launcher → Mods**, choose that `mods` folder and **enable LarpFPV**. The package starts disabled. If using an existing Mods folder, copy just `LarpFPV` into it after backing up any earlier build.
3. Connect the radio in joystick mode or connect a gamepad. Confirm your Fedora user can see the input device. Launch normally, load a save, then press **Ctrl+4** to set up inputs. Check the channel bars, calibrate and choose **Fly → Aircraft**. Use **Digital** first. A cold start may take longer while building native models.
4. Close the menu and tap **Ctrl+2** in an open area. Tap again to park, again to resume, or hold for a fresh aircraft. **Ctrl+3** flips a quad. Tap **Ctrl+1** for the external view. Hold **Ctrl+1** on a 5-inch quad, Air65 or Meteor75 Pro for tracked line of sight. Tap Ctrl+1 to return to FPV. **Ctrl+F1** selects chase view on a wing.
5. After the baseline flight, choose an external upscaler such as FSR in PengVIn, restart if required and try **Ctrl+4 → Video → Analog**. Check signal loss near the pilot and at distance, then switch back to Digital. Re-enable other mods one at a time. If another menu uses Ctrl+4, give it a separate key.

The Windows SSD can stay read-only for access to the original game data. The mod, profiles, recordings and cache need writable Linux storage. Use a fresh Linux profile for the first test. Do not copy Windows DLLs or generated model caches into the package.

## Radios and gamepads

This build keeps recognized transmitters and calibrated radio devices out of the game's controller input, including on foot and while parked. Connect the transmitter in USB joystick mode and check the channel bars in **Ctrl+4**. No PengVIn device exclusion is required. Keep the bundled `libfpv.so` and `liblarpfpv_pengvin.so` together when updating.

PengVIn ABI 1.4 supplies controller slots without device names. LarpFPV fills those slots from ordinary SDL gamepads, leaving all other slots neutral. A controller that SDL cannot identify as a gamepad will stay neutral. PengVIn-specific button remaps and controller slot order may differ. A transmitter that presents itself as a standard gamepad under an unfamiliar name needs a saved radio calibration for LarpFPV to recognize it.

The filter covers controller input delivered to the game while the mod has input access. PengVIn can still list the radio and handle its own shortcuts. Keyboard and mouse controls are independent.

## What to verify

| Area | Check in a real save |
|---|---|
| Radio, gamepad and keyboard | Move radio sticks and switches on foot and while parked. Check that the player, camera and pause menu stay still, a separate gamepad still works on foot, and Ctrl+4 shows channel movement. Fly, park and reconnect the radio. |
| Quads | Switch between a 5-inch preset, both whoops and a smaller preset. Check launch height, contacts, recovery, animated props, ducts, reflections and model visibility during fast moves. |
| Wings | Switch to TBS Chupito and Mojito GT. Check launch, midair re-arm, Acro, Manual, RTH, Loiter, rates, wind, chase camera, skids, moving elevons, LED switch, pilot name and home arrow. |
| World and pilot | Check the radio grip from below, headset, both pilots, pedestrian toggle, map spots and in-game reactions. Hold Ctrl+3 on foot to save a spot. |
| Video and audio | Try 4:3 and 16:9, all OSD layouts, digital/analog switching, interference, motor volume, perspective and mute. Check the chase camera at matching traffic speed. |
| Persistence | Save settings, capture and replay a short flight, try free camera, restart and check saved choices and recordings. |

The flight and game logic is shared with the Windows mod. Linux uses native ELF libraries, SDL input, PengVIn audio and menu callbacks, and a Vulkan analog receiver. The SDK delivers the receiver callback through an external upscaler before final HUD composition. The upscaler can smooth interference and some HUD elements may remain clean. Without a callback, expect reduced analog effects. Set `analog_gpu=1` under `[settings]` in `larpfpv.ini` to log video callback activity without filtering, `0` to disable the receiver or `2` for normal operation.

**Tested on Fedora 43** with PengVIn 0.3.0, a Radeon 780M and a USB RadioMaster Boxer. Live checks covered the Freestyler, Chupito, menu, radio isolation, parking and camera switching. On this K8 Plus, Series X memory with Series S graphics let a stock save load. Flight averaged about 14–16 FPS while streaming. Stock gameplay was also slow. These runs used different routes and cannot isolate the cost of the mod. Mixed radio and gamepad use, reconnects and other GPUs still need testing.

**Platform differences** include the absence of the optional Windows debug relay and Z-ROX Windows hot reload. For desktop paste install `wl-clipboard` on Wayland or `xclip` or `xsel` on X11. Copy inside the menu uses ImGui's internal clipboard. The Betaflight Configurator connection also depends on PengVIn's process networking policy.

## Troubleshooting

- If the mod fails to start, check the launcher's per-mod log in `<mods>/.pengvin/logs/LarpFPV.log`. Verify the ABI and game version. If the game directory cannot be identified, set `LARP_FPV_GAME_DIR` to the absolute directory containing `game_scarlett_master.exe` in the launcher's environment.
- The data directory is `<mods>/.pengvin/data/LarpFPV/`. It holds `fpvhost.log`, `zrox.log`, `spots.txt`, `larpfpv.ini`, `larp_fpv.toml` and custom rates when present. The script log starts on the first player-ready tick. Keep a copy of these logs before restarting after a problem.
- libfpv uses `LIBFPV_DATA_DIR`, then `$XDG_CONFIG_HOME/libfpv` or `~/.config/libfpv`. To isolate the simulator profile, put `local_profile=1` under `[settings]` in `larpfpv.ini` before launch. This selects `data/` inside the mod's data directory.
- Native resources are built locally from your installation and checked in `$XDG_CACHE_HOME/Printathan/QuadCache` or `~/.cache/Printathan/QuadCache`. Keep this folder private. A failed model check is logged and leaves fallback visuals available.
- To revert, disable LarpFPV in Launcher → Mods while the game is closed, or set `LARP_FPV_OFF=1` for one launch. The existing save and archives remain in place.

## Building from source

Use Linux x86-64, Rust 1.98 or newer with Cargo, GCC/G++, Git, Python 3.9+, CMake 3.24+, Ninja, pkg-config, libudev, libusb 1.0, Vulkan development headers and glslang with HLSL support. On Fedora the development packages include `gcc-c++`, `cmake`, `ninja-build`, `pkgconf-pkg-config`, `systemd-devel`, `libusb1-devel`, `vulkan-loader-devel`, `vulkan-headers` and `glslang`. The Vulkan tests need a Vulkan driver.

From the source root with a sibling PengVIn checkout at `bd66bedcb0c35edd55cee7e90a3a0a9e207dce47` run

```sh
python3 tools/linux/build.py --sdk ../PengVIn --test -j 4
```

The builder checks the SDK digest, the SHA-256 of the [v0.15.0 source snapshot](https://github.com/Printathan/LarpFPV/releases/tag/v0.15.0) and Cargo's lockfile. The snapshot supplies upstream inputs. All mod changes and patches come from this tree. Pass `--source-zip /path/to/LarpFPV-source-v0.15.0.zip` to reuse a copy. Cargo requires its locked crates or access to crates.io. Use `--prepare-only` to check the inputs or `--test-vulkan` to add GPU tests. After modifying patches, use a fresh `--build` directory.

The builder creates `dist/LarpFPV-v0.17.0-Linux-PengVIn-x86_64.zip` and its SHA-256 file. It never deploys to the game. The build includes libfpv 1.8.0, INAV 9.0.1 and JSBSim 1.2.3. To relink a modified JSBSim, edit the prepared sources in `build/linux/sim/src/jsbsim` and repeat the build. Keep the corresponding source, notices and relinking materials together for any distribution.
