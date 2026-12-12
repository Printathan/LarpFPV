#!/bin/sh
# Builds vise-vfs.asi = VISE's vise-vfs plugin at commit 5c929eb plus vise-vfs-early.patch: the stream hook goes in
# from a thread within about 0.6 s, and files in mods/stream/**/addon/ are registered as add-ons at the first
# archive mount after that, before the game reads its type files (tools/zdr/README.md, step 6).
# Same compiler setup as ../vise-spawn/build.sh (CXX, CXXFLAGS, OUT). Also runs VISE's portable unit tests natively
# with the host compiler (HOST_CXX, default c++).
# VISE_SRC = a git clone of github.com/letilav0/VISE; cloned anonymously into a temporary folder if not set.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
REV=5c929eb13f1a5c3e1f6fb5b7ed00930ab701686e
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
if [ -z "${VISE_SRC:-}" ]; then
    git clone -q https://github.com/letilav0/VISE "$t/vise"
    VISE_SRC=$t/vise
fi
git -C "$VISE_SRC" cat-file -e "$REV^{commit}" 2>/dev/null || git -C "$VISE_SRC" fetch -q origin
mkdir "$t/src"
git -C "$VISE_SRC" archive "$REV" plugins/vise-vfs sdk/include | tar -x -C "$t/src"
(cd "$t/src" && git apply "$here/vise-vfs-early.patch")
mkdir "$t/shim" && echo '#include_next <windows.h>' > "$t/shim/Windows.h"  # sources include <Windows.h>; mingw ships windows.h (include_next: on a case-insensitive disk the shim would include itself)
src=$t/src/plugins/vise-vfs
${HOST_CXX:-c++} -std=c++20 -O1 -I"$src/src" "$src/tests/vfs_tests.cpp" -o "$t/vfs_tests"
"$t/vfs_tests" > "$t/tests.log" || { cat "$t/tests.log"; exit 1; }; tail -1 "$t/tests.log"
OUT=${OUT:-$here/vise-vfs.asi}
${CXX:-clang++ --target=x86_64-w64-mingw32 -fuse-ld=lld} ${CXXFLAGS:-} \
    -std=c++20 -O2 -fms-extensions -Wall -Wextra -DUNICODE -D_UNICODE -DWIN32_LEAN_AND_MEAN -DNOMINMAX \
    -I"$t/shim" -I"$t/src/sdk/include" -static -static-libgcc -static-libstdc++ -s -shared \
    "$src/src/plugin_entry.cpp" "$src/src/fidevice_hook.cpp" "$src/src/stream_hook.cpp" -o "$OUT" -lpsapi -lwinpthread
echo "built $OUT"
