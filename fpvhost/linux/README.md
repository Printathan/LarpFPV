# PengVIn flight host

The Linux mod opens `libfpvhost.so` from its mod directory. Keep the matching `libfpv.so`, `libanalog.so` and `wing/` beside it. PengVIn owns the HUD compositor and PCM endpoint. The simulator owns the radio and gamepad.

## Building just the host

Run from the project root after [building the simulator](../../tools/linux/sim.md). These commands use a sibling PengVIn checkout, its C SDK and the simulator's patched header.

```sh
stage="$PWD/build/linux/mods/LarpFPV"
headers="$PWD/build/linux/sim/src/libfpv/include"
sdk="$PWD/../PengVIn/crates/pengvin-mod/include"
gcc -std=gnu11 -O2 -Wall -Wextra -Wno-format-truncation -I"$headers" -I"$sdk" \
    -fPIC -fvisibility=hidden -shared -s fpvhost/fpvhost.c -o "$stage/libfpvhost.so" \
    -L"$stage" -lfpv -lm -ldl -pthread -Wl,-z,defs -Wl,-z,relro,-z,now -Wl,-rpath,'$ORIGIN'
```

## Offline tests

The two standalone tests use the real headers and link only the functions they exercise. The session and replay tests run the actual simulator with device input and the Configurator disabled. The session supplies the PengVIn offline loader's zero title base, image size and timestamp. It sends synthetic game events through the real worker and checks draw commands, stereo PCM, camera writes and teardown. It uses a private temporary profile. No game or graphics device is required.

```sh
scratch=$(mktemp -d)
for src in fpvhost/camera_step_test.c fpvhost/linux/platform_test.c; do
    gcc -std=gnu11 -O2 -I"$headers" -I"$sdk" -ffunction-sections -fdata-sections \
        "$src" -Wl,--gc-sections -lm -ldl -pthread -o "$scratch/check" || exit 1
    "$scratch/check" || exit 1
done
for src in fpvhost/linux/session_test.c fpvhost/replay_test.c; do
    gcc -std=gnu11 -O2 -I"$headers" -I"$sdk" -DGetCurrentProcessId=getpid \
        "$src" -L"$stage" -lfpv -lm -ldl -pthread -Wl,-rpath,"$stage" -o "$scratch/check" || exit 1
    (cd "$scratch" && ./check) || exit 1
done
```

## Integration

- Call `fpvhost_start(data_dir, host_api)` once. The first argument is the absolute UTF-8 PengVIn mod data directory. It holds `larpfpv.ini`, `larp_fpv.toml`, `custom_rates.txt` and `fpvhost.log`. With `local_profile=1` it also holds the isolated `data/` profile. Otherwise libfpv chooses its shared profile.
- The System V exports `fpvhost_key`, `fpvhost_mouse` and `fpvhost_overlay` take the SDK event arguments without the mod's user pointer. Forward every overlay callback, including those outside flight. Ctrl+4 draws libfpv's clipped, textured meshes and acquires PengVIn input focus. Block game controls during ticks when bit 0 of `overlay_open` is set. Bit 1 reserves F1 for a custom settings binding. The default F4 in a profile is a logical key. The PengVIn host translates Ctrl+4 to that key and lets bare F4 pass through when the menu is closed.
- The bridge layout stays at version 16. Use `CLOCK_MONOTONIC` for the low 32 bits of the game heartbeat in milliseconds and for world timestamps in microseconds. Detach the camera before destroying it. Stop dispatch before calling `fpvhost_stop()` during shutdown.
- The Fly tab's **Paste Betaflight CLI rates** button and Ctrl+V in a focused text field can read the desktop clipboard through `wl-paste` on Wayland, or `xclip` or `xsel` on X11. These optional tools are looked up in `/usr/bin`. PengVIn's ABI 1.4 program helper starts the selected tool without a shell or network access. If the helper or tool is unavailable, load CLI rates from `custom_rates.txt`. ImGui's Copy operation uses its internal clipboard.
