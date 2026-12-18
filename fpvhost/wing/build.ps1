# SPDX-License-Identifier: GPL-3.0-or-later
# Run after tools/env.ps1. Use a scratch output directory, never a live mods folder.
param(
    [Parameter(Mandatory=$true)][string]$InavRoot,
    [Parameter(Mandatory=$true)][string]$JSBSimRoot,
    [Parameter(Mandatory=$true)][string]$LibfpvRoot,
    [Parameter(Mandatory=$true)][string]$LibfpvBuild,
    [Parameter(Mandatory=$true)][string]$BuildDir,
    [switch]$Test
)
$ErrorActionPreference = 'Stop'
$dir = (New-Item -ItemType Directory -Force -Path $BuildDir).FullName
$lib = (Resolve-Path -LiteralPath $LibfpvRoot).Path
$fpv = (Resolve-Path -LiteralPath $LibfpvBuild).Path
$hostDir = Split-Path -Parent $PSScriptRoot
$bin = (New-Item -ItemType Directory -Force -Path "$dir\build").FullName
$notices = (New-Item -ItemType Directory -Force -Path "$bin\wing\licenses").FullName
if (!(Test-Path -LiteralPath "$lib\src\shared\chupito.h") -or !(Test-Path -LiteralPath "$fpv\libfpv.dll")) {
    throw 'Apply libfpv patch 0018 and build the in-process library first.'
}
& "$PSScriptRoot\inav\build.ps1" -InavRoot $InavRoot -Out "$dir\fcbuild" -Test:$Test
& "$PSScriptRoot\dynamics\build.ps1" -JSBSimRoot $JSBSimRoot -Out "$dir\dynbuild" -Test:$Test

g++ -std=c++17 -O2 -Wall -Wextra -shared -o "$bin\wing\chupito.dll" "$PSScriptRoot\module.cpp" "-I$lib\src\shared" "$dir\dynbuild\dynamics.o" "$dir\fcbuild\libinav.a" "$dir\dynbuild\jsb\src\libJSBSim.a" -lwsock32 -lws2_32 -static -static-libgcc -static-libstdc++ -s
if ($LASTEXITCODE) { throw 'Could not link Chupito module' }
Copy-Item -LiteralPath "$PSScriptRoot\dynamics\chupito.xml" -Destination "$bin\wing" -Force
Copy-Item -Path "$dir\fcbuild\INAV-*.txt","$dir\dynbuild\licenses\*.txt" -Destination $notices -Force
Copy-Item -LiteralPath "$fpv\libfpv.dll" -Destination $bin -Force
$flags = @('-O2','-Wall','-Wextra','-Wno-format-truncation',"-I$lib\include","-I$hostDir","-L$fpv",
           '-lfpv','-lwinmm','-lshell32','-lole32','-lws2_32','-lgdi32','-static-libgcc')
gcc -shared -o "$bin\fpvhost.dll" "$hostDir\fpvhost.c" @flags
if ($LASTEXITCODE) { throw 'Could not build host' }

if ($Test) {
    Push-Location -LiteralPath $bin
    try {
        g++ -std=c++17 -O2 -static -o loop_test.exe "$PSScriptRoot\loop_test.cpp" "-I$lib\src\shared"
        if ($LASTEXITCODE) { throw 'Closed loop test compilation failed' }
        & .\loop_test.exe
        if ($LASTEXITCODE) { throw 'Closed loop test failed' }
        foreach ($testName in 'guidance_test','switch_test') {
            g++ -std=c++17 -O2 -static -o "$testName.exe" "$PSScriptRoot\$testName.cpp" "-I$lib\src\shared"
            if ($LASTEXITCODE) { throw "$testName compilation failed" }
            & ".\$testName.exe"
            if ($LASTEXITCODE) { throw "$testName failed" }
        }
        gcc -o session_test.exe "$PSScriptRoot\session_test.c" @flags
        if ($LASTEXITCODE) { throw 'Session test compilation failed' }
        foreach ($hz in 1000,500,8000) {
            & .\session_test.exe $hz
            if ($LASTEXITCODE) { throw "Switching aircraft failed at $hz Hz" }
            & .\session_test.exe $hz elevons
            if ($LASTEXITCODE) { throw "Elevon checks failed at $hz Hz" }
        }
        & .\session_test.exe 1000 glide
        if ($LASTEXITCODE) { throw 'Glide recording test failed' }
        & .\session_test.exe 1000 modes
        if ($LASTEXITCODE) { throw 'Wing navigation and wind test failed' }
        & .\session_test.exe 1000 osd
        if ($LASTEXITCODE) { throw 'Wing OSD test failed' }
        $without = (New-Item -ItemType Directory -Force -Path "$bin\no-wing").FullName
        Copy-Item -LiteralPath '.\libfpv.dll','.\session_test.exe' -Destination $without -Force
        & "$without\session_test.exe" 1000 missing
        if ($LASTEXITCODE) { throw 'Missing module test failed' }
    } finally { Pop-Location }
}
Write-Host "Sandbox output in $bin. Install fpvhost.dll, libfpv.dll and wing/ with matching Rust builds."
