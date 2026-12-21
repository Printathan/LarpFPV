# Offline Chupito checks. Use the compiler environment from tools/env.ps1.
param([string]$ModTarget = "mod/target", [string]$Output = "build/chupito-tests")
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../..").Path
Push-Location $root
try {
    $deps = (Resolve-Path "$ModTarget/x86_64-pc-windows-msvc/release/deps").Path
    $math = Get-ChildItem "$deps/liblibm-*.rlib" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (!$math) { throw "Build mod/ in release mode first." }
    $out = New-Item -ItemType Directory -Force $Output
    Set-Location $out
    function Get-NativeSection([string]$Source, [string]$Pattern) {
        $match = [regex]::Match($Source, $Pattern, 'Multiline')
        if (!$match.Success) { throw "Missing test input $Pattern" }
        $match.Value
    }
    # Exercise the production probe path against the mock wall in tools/gaps.
    $scan = Get-Content "$root/tools/gaps/scan.rs" -Raw
    $scan.Replace('../../zrox/crates/zrox-rt/src/math.rs','math.rs') | Set-Content scan.rs
    Copy-Item "$root/zrox/crates/zrox-rt/src/math.rs","$root/mod/src/airframe.rs" .
    (Get-Content "$root/mod/src/world.rs" -Raw).Replace('fn tip_tracks(', 'pub fn tip_tracks(') | Set-Content world.rs
    $bridge = Get-Content "$root/mod/src/bridge.rs" -Raw
    @(
        Get-NativeSection $bridge 'pub const MAX_PLANES:[\s\S]*?^}'
        (Get-NativeSection $bridge '#\[derive\(Clone, Copy, Default, PartialEq\)\]\s+pub struct Props[\s\S]*?^impl Props[\s\S]*?^}').Replace('fn matches_count(', 'pub fn matches_count(')
    ) | Set-Content bridge.inc
    Get-NativeSection (Get-Content "$root/mod/src/model.rs" -Raw) '^pub fn rows\([\s\S]*?^}' | Set-Content rows.inc
    Get-NativeSection (Get-Content "$root/mod/src/spin.rs" -Raw) '^fn phase_step\([\s\S]*?^fn rotor_basis\([\s\S]*?^}' | Add-Content scan.rs
    Copy-Item "$root/mod/src/chase.rs","$root/mod/src/gait.rs","$root/tools/santa/test_motion.rs" .
    Get-Content "$PSScriptRoot/test_native.rs" -Raw | Add-Content scan.rs
    rustc --edition 2021 -C linker=rust-lld -C panic=abort -O -o test-native.exe scan.rs --extern "libm=$($math.FullName)"
    if ($LASTEXITCODE) { throw 'Chupito probe build failed' }
    ./test-native.exe
    if ($LASTEXITCODE) { throw 'Chupito native checks failed' }
} finally { Pop-Location }
