#!/bin/sh
# Builds zdr-spawn.asi, a VISE plugin that spawns props by model name (tools/zdr/README.md, step 6).
# Needs clang (the plugin uses __try/__except, which gcc does not have) and lld with a MinGW-w64 sysroot: on Fedora
# clang, lld and mingw64-gcc-c++; on Windows llvm-mingw or MSYS2's clang64 (there: CXX=clang++).
# CXX = compiler command (default: clang++ for the x86_64-w64-mingw32 target); CXXFLAGS = extra flags, such as
# --sysroot=<mingw>; OUT = output path (default: zdr-spawn.asi here).
# VISE_SDK = sdk/include of VISE at tag v0.3.2; cloned anonymously into a temporary folder if not set.
# SELFTEST=1 first runs the offline check of the config reader (selftest.cpp; under wine on Linux).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
if [ -z "${VISE_SDK:-}" ]; then
    git clone -q --depth 1 --branch v0.3.2 https://github.com/letilav0/VISE "$t/vise"
    VISE_SDK=$t/vise/sdk/include
fi
[ -f "$VISE_SDK/vise.hpp" ] || { echo "VISE_SDK=$VISE_SDK has no vise.hpp (want VISE v0.3.2 sdk/include)" >&2; exit 1; }
cxx() { ${CXX:-clang++ --target=x86_64-w64-mingw32 -fuse-ld=lld} ${CXXFLAGS:-} -std=c++20 -O2 -fms-extensions -Wall \
    -Wextra -I"$VISE_SDK" -static -static-libgcc -static-libstdc++ -s "$@" -lpsapi -lwinpthread; }
if [ -n "${SELFTEST:-}" ]; then
    cxx -I"$here" "$here/selftest.cpp" -o "$t/selftest.exe"
    case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) "$t/selftest.exe" ;; *) WINEDEBUG=-all wine "$t/selftest.exe" ;; esac
fi
OUT=${OUT:-$here/zdr-spawn.asi}
cxx -shared "$here/zdr_spawn.cpp" -o "$OUT"
echo "built $OUT"
