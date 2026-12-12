# vise-vfs-early (patched VISE asset plugin)

`vise-vfs-early.patch` changes VISE's `vise-vfs` plugin (MIT, `LICENSE.VISE`) so that new models
under their own names load: files in `mods/stream/**/addon/` are registered before the game reads its
type files. Stock VISE registers them too late. Tested with the VISE 0.3.2 runner bundle on Linux
(Larp under Proton) only.

`build.sh` fetches VISE at commit 5c929eb unless `VISE_SRC` points to a clone, applies the patch,
runs VISE's unit tests for the plugin with the host compiler (`HOST_CXX`, default `c++`), and writes
`vise-vfs.asi` here. The compiler setup is the same as for `../vise-spawn` (clang, lld, a MinGW-w64
sysroot).

The built `vise-vfs.asi` replaces the bundle's `plugins/vise-vfs.asi`. Install, the folder layout
and uninstall are in [../vise-spawn/README.md](../vise-spawn/README.md).
