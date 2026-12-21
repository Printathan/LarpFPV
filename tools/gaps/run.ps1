# Offline clearance check. Use the same patched libfpv and release mod build as the sandbox.
param([string]$Library = "build/libfpv", [string]$ModTarget = "mod/target", [switch]$Whoops)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../..").Path
Push-Location $root
try {
    . ./tools/env.ps1
    $lib = (Resolve-Path $Library).Path
    $deps = (Resolve-Path "$ModTarget/x86_64-pc-windows-msvc/release/deps").Path
    $math = Get-ChildItem "$deps/liblibm-*.rlib" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (!$math) { throw "Build mod/ in release mode first." }
    $out = New-Item -ItemType Directory -Force build/gap-check
    Set-Location $out
    Copy-Item "$lib/libfpv.dll","$PSScriptRoot/scan.rs","$root/mod/src/world.rs","$root/mod/src/airframe.rs","$root/mod/src/gait.rs" .
    # Compile the real data layout, pose conversion, ray callback and game probe code.
    function Get-GapSection([string]$Source, [string]$Pattern) {
        $match = [regex]::Match($Source, $Pattern, 'Multiline')
        if (!$match.Success) { throw "Missing test input $Pattern" }
        $match.Value
    }
    $bridge = Get-Content "$root/mod/src/bridge.rs" -Raw
    @(
        Get-GapSection $bridge 'pub const MAX_PLANES:[\s\S]*?^}'
        Get-GapSection $bridge '#\[derive\(Clone, Copy, Default, PartialEq\)\]\s+pub struct Props[\s\S]*?^impl Props[\s\S]*?^}'
    ) | Set-Content bridge.inc
    Get-GapSection (Get-Content "$root/mod/src/model.rs" -Raw) '^pub fn rows\([\s\S]*?^}' | Set-Content rows.inc
    $c = Get-Content "$root/fpvhost/fpvhost.c" -Raw
    @(
        Get-GapSection $c '^#define MAX_PLANES [0-9]+'
        Get-GapSection $c '^typedef struct WorldPlane \{[\s\S]*?^\} WorldPlane;'
        Get-GapSection $c '^static float g_surface_margin = [^;]*;'
        Get-GapSection $c '^#define MOVING_MATERIAL [0-9]+'
        Get-GapSection $c '^static float g_ground;'
        Get-GapSection $c '^static WorldPlane g_planes\[MAX_PLANES\];'
        Get-GapSection $c '^static uint32_t g_plane_count;'
        Get-GapSection $c '^static int g_have_world;'
        Get-GapSection $c '^static float dot3\([\s\S]*?^}'
        Get-GapSection $c '^static int cast\([\s\S]*?^}'
        Get-GapSection $c '^static int raycast_ex\([\s\S]*?^}'
    ) | Set-Content host.inc -Encoding ascii
    rustc --edition 2021 --crate-type cdylib -C linker=rust-lld -C panic=abort -O -o scan.dll scan.rs --extern "libm=$($math.FullName)"
    if ($LASTEXITCODE) { throw 'Probe build failed' }
    gcc -std=c11 -O2 -Wall -Wextra -Werror -I. "-I$root/refs/libfpv/include" "$PSScriptRoot/gate.c" "$lib/libfpv.dll.a" -o gate.exe
    if ($LASTEXITCODE) { throw 'Gate test build failed' }
    if ($Whoops) { ./gate.exe --whoops } else { ./gate.exe }
    if ($LASTEXITCODE) { throw 'Gap clearance regression' }
} finally { Pop-Location }
