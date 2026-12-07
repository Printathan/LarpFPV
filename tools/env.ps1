# Dot-source this (". .\tools\env.ps1") to put portable build tools on PATH for this shell;
# nothing is installed system-wide. Where the tools are is machine-specific: put it in
# tools\env.local.ps1 (not committed), which sets
#   $tc  - a folder with rustup\, cargo\ and msvc-sysroot\ (xwin) for the Rust MSVC build
#   $w23 - a folder with mingit\, cmake\cmake-3.31.8-windows-x86_64\, ninja\ and mingw64\
$tc = $null; $w23 = $null
$local = Join-Path $PSScriptRoot 'env.local.ps1'
if (Test-Path $local) { . $local } else { Write-Warning "tools\env.local.ps1 is missing: see tools\env.ps1" }

$env:RUSTUP_HOME = "$tc\rustup"
$env:CARGO_HOME  = "$tc\cargo"
$env:RUSTUP_TOOLCHAIN = '1.98.1-x86_64-pc-windows-msvc'
$rustBin = "$tc\rustup\toolchains\1.98.1-x86_64-pc-windows-msvc\bin"

# MSVC and Windows SDK import libraries (xwin sysroot) for rust-lld.
$sys = "$tc\msvc-sysroot"
$env:LIB = @(
    "$sys\VC\Tools\MSVC\14.44.17.14\lib\x64",
    "$sys\Windows Kits\10\Lib\10.0.26100\ucrt\x64",
    "$sys\Windows Kits\10\Lib\10.0.26100\um\x64"
) -join ';'
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = 'rust-lld'

$env:PATH = @(
    $rustBin,
    "$w23\mingit\cmd",
    "$w23\cmake\cmake-3.31.8-windows-x86_64\bin",
    "$w23\ninja",
    "$w23\mingw64\bin",
    $env:PATH
) -join ';'
