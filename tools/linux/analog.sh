#!/bin/sh
# Build the PengVIn receiver. The SDK and generated shaders stay out of the mod.
set -eu
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ] || { [ "$#" -eq 3 ] && [ "$3" != "--test" ]; }; then
    echo "usage: $0 OUT_DIR PENGVIN_MOD_INCLUDE [--test]" >&2
    exit 2
fi
out=$1
sdk=$2
root=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
src=$root/fpvhost/vulkan
cc=${CC:-cc}
glslang=${GLSLANG:-glslangValidator}
if ! command -v "$glslang" >/dev/null && [ "$glslang" = glslangValidator ]; then
    glslang=glslang
fi
if [ ! -f "$sdk/pengvin_mod.h" ]; then
    echo "Expected PengVIn SDK header at $sdk/pengvin_mod.h" >&2
    exit 1
fi

mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -f "$tmp/pass0.h" "$tmp/pass1.h" "$tmp/pass2.h" "$tmp/analog-test"; rmdir "$tmp"' EXIT
for i in 0 1 2; do
    "$glslang" -V --target-env vulkan1.1 -D -S comp "-DPASS=$i" -e main \
        --vn "pass$i" -o "$tmp/pass$i.h" "$src/analog.comp.hlsl"
done
"$cc" -std=c11 -O2 -Wall -Wextra -fPIC -fvisibility=hidden -shared -Wl,-z,defs \
    -I"$sdk" -I"$tmp" "$src/analog.c" -lvulkan -lm -o "$out/libanalog.so"

if [ "$#" -eq 3 ]; then
    "$cc" -std=c11 -O2 -Wall -Wextra -I"$sdk" "$src/test.c" -L"$out" \
        -lanalog -lvulkan -lm -o "$tmp/analog-test"
    LD_LIBRARY_PATH="$out${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" "$tmp/analog-test"
fi
