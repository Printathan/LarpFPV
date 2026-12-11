# zdr-spawn (VISE plugin)

`zdr-spawn.asi` spawns props by model name once your character is in the world. With the patched
asset plugin from `../vise-vfs-early` it shows custom models made with `tools/zdr` (see step 6 of
`tools/zdr/README.md`). It needs [VISE](https://github.com/letilav0/VISE) (MIT); tested with the
VISE 0.3.2 runner bundle on Linux (Larp under Proton) only. Game build 1.0.2.1 only.

## Build

Run `build.sh` (sh, on Linux or in MSYS2 on Windows). It needs clang and lld with a MinGW-w64
sysroot: on Fedora `clang`, `lld` and `mingw64-gcc-c++`; on Windows llvm-mingw or MSYS2's clang64
(there `CXX=clang++`). It fetches VISE's SDK at tag v0.3.2 unless `VISE_SDK` points to it, and writes
`zdr-spawn.asi` here. `SELFTEST=1` first tests the config reader (under Wine on Linux). Build
`../vise-vfs-early/build.sh` the same way.

## Install

Install the VISE runner bundle where its README says. Then, beside it:

    plugins/vise-vfs.asi                            from ../vise-vfs-early, replacing the bundle's
    plugins/zdr-spawn.asi
    plugins/zdr-spawn.txt                           what to spawn
    mods/stream/<pack>/am_shop_fixings.ztyp         the type file from tools/zdr, step 4
    mods/stream/<pack>/addon/<model>.zdr            one per model; the folder must be called addon

Under Wine or Proton add `xinput1_4=n,b` to `WINEDLLOVERRIDES`, or Wine loads its own xinput
instead of VISE.

`zdr-spawn.txt` is read from beside the `.asi`, top to bottom. One model name per line spawns the
models side by side 1.5 m in front of your character, frozen. `examples/` shows the other lines
(place at a world point, teleport, collision probe); the full list is above `read_config` in
`zdr_spawn.cpp`. Each run logs `ZDRSPAWN` lines in VISE's log and ends with `ZDRSPAWN done` or
`ZDRSPAWN FAIL`.

## Uninstall

Delete `plugins/zdr-spawn.asi`, `plugins/zdr-spawn.txt` and your pack folder in `mods/stream`, and
put the bundle's own `plugins/vise-vfs.asi` back.
