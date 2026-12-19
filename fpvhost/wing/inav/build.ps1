# SPDX-License-Identifier: GPL-3.0-or-later
# Run after tools/env.ps1. The INAV checkout is read-only.
param(
    [Parameter(Mandatory=$true)][string]$InavRoot,
    [Parameter(Mandatory=$true)][string]$Out,
    [switch]$Test
)

$ErrorActionPreference = 'Stop'
$upstream = (Resolve-Path -LiteralPath $InavRoot).Path
$revision = 'd44f2cf6e60cc9318b10551291b596370b5c957b'
# The companion source ZIP contains pinned source trees without Git metadata.
if (Test-Path -LiteralPath "$upstream\.git") {
    $head = git -C $upstream rev-parse --verify HEAD
    if ($LASTEXITCODE -or $head -ne $revision) {
        throw "Expected iNavFlight/inav tag 9.0.1 at $revision"
    }
    $changes = git --no-optional-locks -C $upstream status --porcelain --untracked-files=all -- src/main src/test/unit LICENSE AUTHORS
    if ($LASTEXITCODE -or $changes) { throw 'Use a clean checkout of the pinned INAV sources' }
} elseif ((Get-Content -LiteralPath "$upstream\LarpFPV-revision.txt" -Raw).Trim() -ne $revision) {
    throw "Expected the source snapshot for $revision"
}

$dir = (New-Item -ItemType Directory -Force -Path $Out).FullName
# Internalize firmware symbols and discard unreachable drivers and modes.
# The unit platform defines SITL_BUILD and provides desktop types only.
$flags = @(
    '-std=gnu11', '-O2', '-fwhole-program', '-fno-strict-aliasing',
    '-ffp-contract=off', '-Wall', '-Wextra',
    "-I$PSScriptRoot", "-I$upstream\src\test\unit", "-I$upstream\src\main"
)
gcc @flags -c "$PSScriptRoot\inav.c" -o "$dir\inav.o"
if ($LASTEXITCODE) { throw 'INAV controller compilation failed' }
ar rcsD "$dir\libinav.a" "$dir\inav.o"
if ($LASTEXITCODE) { throw 'INAV archive creation failed' }
gcc @flags -DLARP_MOJITO_GT -c "$PSScriptRoot\inav.c" -o "$dir\mojito_inav.o"
if ($LASTEXITCODE) { throw 'Mojito GT controller compilation failed' }
ar rcsD "$dir\libmojito_inav.a" "$dir\mojito_inav.o"
if ($LASTEXITCODE) { throw 'Mojito GT INAV archive creation failed' }
Copy-Item -LiteralPath "$upstream\LICENSE" -Destination "$dir\INAV-LICENSE.txt"
Copy-Item -LiteralPath "$upstream\AUTHORS" -Destination "$dir\INAV-AUTHORS.txt"

if ($Test) {
    g++ -std=c++17 -O2 -Wall -Wextra -static "$PSScriptRoot\inav_test.cpp" "$dir\libinav.a" -o "$dir\inav_test.exe"
    if ($LASTEXITCODE) { throw 'INAV test build failed' }
    & "$dir\inav_test.exe"
    if ($LASTEXITCODE) { throw 'INAV tests failed' }
}
