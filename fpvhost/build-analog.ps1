# From the project root after dot-sourcing tools/env.ps1
param([string]$Out = "$PSScriptRoot\..\build\fpvhost", [switch]$Test)
$ErrorActionPreference='Stop'
$outDir=(New-Item -ItemType Directory -Force -Path $Out).FullName
Push-Location $PSScriptRoot
try {
    g++ -std=c++17 -O2 -static analog_compile.cpp -o "$outDir\compile-analog.exe" -ld3dcompiler_47
    if ($LASTEXITCODE) {throw 'Shader compiler build failed'}
    $version = (Select-String -Path fpvhost.c -Pattern '^#define FPVHOST_VERSION "(.*)"').Matches.Groups[1].Value
    if (!$version) {throw 'Missing host version'}
    "#define ANALOG_VERSION `"$version`"" | Set-Content -Encoding Ascii "$outDir\analog_shader.h"
    & "$outDir\compile-analog.exe" | Add-Content -Encoding Ascii "$outDir\analog_shader.h"
    if ($LASTEXITCODE) {throw 'Shader compilation failed'}
    g++ -std=c++17 -O2 -Wall -Wextra -static -shared analog.cpp "-I$outDir" -o "$outDir\analog.dll" -ldxgi -ldxguid -luuid
    if ($LASTEXITCODE) {throw 'Receiver build failed'}
    if ($Test) {
        g++ -std=c++17 -O2 -Wall -Wextra -static analog_test.cpp "-I$outDir" -o "$outDir\analog-test.exe" -ld3d12 -ldxgi -ldxguid -luuid
        if ($LASTEXITCODE) {throw 'Test build failed'}
        & "$outDir\analog-test.exe"
        if ($LASTEXITCODE) {throw 'WARP test failed'}
        & "$outDir\analog-test.exe" hardware
        if ($LASTEXITCODE) {throw 'Hardware test failed'}
    }
} finally {Pop-Location}
