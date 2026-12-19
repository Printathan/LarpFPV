# SPDX-License-Identifier: GPL-3.0-or-later
# Run after tools/env.ps1. Leave the upstream checkout untouched.
param(
    [Parameter(Mandatory=$true)][string]$JSBSimRoot,
    [Parameter(Mandatory=$true)][string]$Out,
    [int]$Jobs = 6,
    [switch]$Test
)
$ErrorActionPreference = 'Stop'
$jsb = (Resolve-Path -LiteralPath $JSBSimRoot).Path
$revision = '570e8115a102df8f877b11e0e59b964ea483e3c0'
# The companion source ZIP contains pinned source trees without Git metadata.
if (Test-Path -LiteralPath "$jsb\.git") {
    $head = git -C $jsb rev-parse --verify HEAD
    if ($LASTEXITCODE -or $head -ne $revision) {
        throw "Expected JSBSim-Team/jsbsim tag v1.2.3 at $revision"
    }
    $changes = git --no-optional-locks -C $jsb status --porcelain --untracked-files=all -- src CMakeLists.txt COPYING
    if ($LASTEXITCODE -or $changes) { throw 'Use a clean checkout of the pinned JSBSim sources' }
} elseif ((Get-Content -LiteralPath "$jsb\LarpFPV-revision.txt" -Raw).Trim() -ne $revision) {
    throw "Expected the source snapshot for $revision"
}

$dir = (New-Item -ItemType Directory -Force -Path $Out).FullName
$lib = "$dir\jsb\src\libJSBSim.a"
$prefix = "-ffile-prefix-map=$($jsb.Replace('\','/'))=jsbsim -ffile-prefix-map=$jsb=jsbsim"
if ($jsb.Contains(' ')) {
    $prefix = '"-ffile-prefix-map=' + $jsb.Replace('\','/') + '=jsbsim" "-ffile-prefix-map=' + $jsb + '=jsbsim"'
}
cmake -S $jsb -B "$dir\jsb" -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DBUILD_DOCS=OFF -DBUILD_PYTHON_MODULE=OFF "-DCMAKE_CXX_FLAGS=$prefix" "-DCMAKE_C_FLAGS=$prefix"
if ($LASTEXITCODE) { throw 'JSBSim configuration failed' }
cmake --build "$dir\jsb" --target libJSBSim --parallel $Jobs
if ($LASTEXITCODE) { throw 'JSBSim build failed' }

$flags = @(
    '-std=gnu++17', '-DNDEBUG', '-DJSBSIM_STATIC_LINK', '-DXML_STATIC',
    '-D_USE_MATH_DEFINES', '-DNOMINMAX', '-isystem', "$jsb\src",
    "-ffile-prefix-map=$jsb=jsbsim", "-ffile-prefix-map=$PSScriptRoot=wing/dynamics"
)

# MinGW-w64 supports wide file streams. v1.2.3 uses them only under MSVC
# and converts paths to the legacy system code page otherwise. Rebuild just
# this object in the output directory so UTF-8 paths survive on Windows.
$streams = "$jsb\src\simgear\io\iostreams"
$source = Get-Content -Raw -LiteralPath "$streams\sgstream.cxx"
$notice = "// LarpFPV 2026-12-16. Enable wide Windows paths on MinGW as well as MSVC."
$patched = $source.Replace('#if defined(_MSC_VER)', '#if defined(_MSC_VER) || defined(__MINGW32__)')
if ($patched -eq $source) { throw 'Unexpected JSBSim stream source' }
Set-Content -LiteralPath "$dir\sgstream.cxx" -Encoding ASCII -Value @($notice, $patched)
g++ @flags -O3 "-I$streams" "-ffile-prefix-map=$dir=build" -c "$dir\sgstream.cxx" -o "$dir\sgstream.cxx.obj"
if ($LASTEXITCODE) { throw 'Wide path stream compilation failed' }
ar rcsD $lib "$dir\sgstream.cxx.obj"
if ($LASTEXITCODE) { throw 'JSBSim archive update failed' }

g++ @flags -O2 -Wall -Wextra -Wpedantic -fno-fast-math -c "$PSScriptRoot\dynamics.cpp" -o "$dir\dynamics.o"
if ($LASTEXITCODE) { throw 'Wing simulation compilation failed' }
g++ @flags -DLARP_MOJITO_GT -O2 -Wall -Wextra -Wpedantic -fno-fast-math -c "$PSScriptRoot\dynamics.cpp" -o "$dir\mojito_dynamics.o"
if ($LASTEXITCODE) { throw 'Mojito GT simulation compilation failed' }

$licenses = (New-Item -ItemType Directory -Force -Path "$dir\licenses").FullName
Copy-Item -LiteralPath "$jsb\COPYING" -Destination "$licenses\JSBSim-LGPL-2.1.txt"
Copy-Item -LiteralPath "$jsb\src\GeographicLib\LICENSE.txt" -Destination "$licenses\JSBSim-GeographicLib.txt"
Copy-Item -LiteralPath "$jsb\src\simgear\xml\COPYING" -Destination "$licenses\JSBSim-Expat.txt"

if ($Test) {
    gcc -std=c11 -O2 -Wall -Wextra -c "$PSScriptRoot\dynamics_test.c" -o "$dir\dynamics_test.o"
    if ($LASTEXITCODE) { throw 'Wing simulation C test compilation failed' }
    g++ -municode -static "$dir\dynamics_test.o" "$dir\dynamics.o" $lib -lwsock32 -lws2_32 -o "$dir\dynamics_test.exe"
    if ($LASTEXITCODE) { throw 'Wing simulation test link failed' }
    & "$dir\dynamics_test.exe" $PSScriptRoot
    if ($LASTEXITCODE) { throw 'Wing simulation tests failed' }
}
