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
if (!(Test-Path -LiteralPath "$lib\src\shared\chupito.h") -or !(Test-Path -LiteralPath "$fpv\libfpv.dll") -or
    !(Select-String -LiteralPath "$lib\src\shared\chupito.h" -SimpleMatch 'kChupitoAbi = 4;' -Quiet) -or
    !(Select-String -LiteralPath "$lib\include\libfpv.h" -SimpleMatch 'FPV_DRONE_MOJITO_GT' -Quiet) -or
    !(Select-String -LiteralPath "$lib\include\libfpv.h" -SimpleMatch 'FPV_DRONE_SANTA_SLEIGH' -Quiet) -or
    !(Select-String -LiteralPath "$lib\include\libfpv.h" -SimpleMatch 'FPV_DRONE_ERA_NANO' -Quiet) -or
    !(Select-String -LiteralPath "$lib\include\libfpv.h" -SimpleMatch 'FPV_DRONE_WING_LEDS_OFF' -Quiet)) {
    throw 'Apply libfpv through patch 0023 and build the in-process library first.'
}
& "$PSScriptRoot\inav\build.ps1" -InavRoot $InavRoot -Out "$dir\fcbuild" -Test:$Test
& "$PSScriptRoot\dynamics\build.ps1" -JSBSimRoot $JSBSimRoot -Out "$dir\dynbuild" -Test:$Test

# Each DLL owns its own controller and flight model. Both use the same wing ABI.
foreach ($model in 'chupito','mojito') {
    $variant = if ($model -eq 'mojito') {
        @('-DLARP_MOJITO_GT', "$dir\dynbuild\mojito_dynamics.o", "$dir\fcbuild\libmojito_inav.a")
    } else {
        @("$dir\dynbuild\dynamics.o", "$dir\fcbuild\libinav.a")
    }
    g++ -std=c++17 -O2 -Wall -Wextra -shared -o "$bin\wing\$model.dll" "$PSScriptRoot\module.cpp" "-I$lib\src\shared" @variant "$dir\dynbuild\jsb\src\libJSBSim.a" -lwsock32 -lws2_32 -static -static-libgcc -static-libstdc++ -s
    if ($LASTEXITCODE) { throw "Could not link $model module" }
    Copy-Item -LiteralPath "$PSScriptRoot\dynamics\$model.xml" -Destination "$bin\wing" -Force
}
Copy-Item -Path "$dir\fcbuild\INAV-*.txt","$dir\dynbuild\licenses\*.txt" -Destination $notices -Force
Copy-Item -LiteralPath "$fpv\libfpv.dll" -Destination $bin -Force
$flags = @('-O2','-Wall','-Wextra','-Wno-format-truncation',"-I$lib\include","-I$hostDir","-L$fpv",
           '-lfpv','-lwinmm','-lshell32','-lole32','-lws2_32','-lgdi32','-static-libgcc')
$voices = "$dir\santa-audio.o"
windres -I $hostDir -O coff -i "$hostDir\santa.rc" -o $voices
if ($LASTEXITCODE) { throw 'Could not embed sleigh audio' }
gcc -shared -o "$bin\fpvhost.dll" "$hostDir\fpvhost.c" $voices @flags
if ($LASTEXITCODE) { throw 'Could not build host' }

if ($Test) {
    Push-Location -LiteralPath $bin
    try {
        g++ -std=c++17 -O2 -static -o loop_test.exe "$PSScriptRoot\loop_test.cpp" "-I$lib\src\shared"
        if ($LASTEXITCODE) { throw 'Closed loop test compilation failed' }
        & .\loop_test.exe
        if ($LASTEXITCODE) { throw 'Closed loop test failed' }
        foreach ($testName in 'guidance_test','switch_test','mojito_test') {
            g++ -std=c++17 -O2 -static -o "$testName.exe" "$PSScriptRoot\$testName.cpp" "-I$lib\src\shared"
            if ($LASTEXITCODE) { throw "$testName compilation failed" }
            & ".\$testName.exe"
            if ($LASTEXITCODE) { throw "$testName failed" }
        }
        gcc -std=c11 -O2 -Wall -Wextra -Werror -o santa_voice_test.exe "$hostDir\santa_voice_test.c" $voices
        if ($LASTEXITCODE) { throw 'Santa voice test compilation failed' }
        & .\santa_voice_test.exe
        if ($LASTEXITCODE) { throw 'Santa voice test failed' }
        gcc -o session_test.exe "$PSScriptRoot\session_test.c" @flags
        if ($LASTEXITCODE) { throw 'Session test compilation failed' }
        foreach ($hz in 1000,500,8000) {
            & .\session_test.exe $hz
            if ($LASTEXITCODE) { throw "Switching aircraft failed at $hz Hz" }
            & .\session_test.exe $hz elevons
            if ($LASTEXITCODE) { throw "Elevon checks failed at $hz Hz" }
            & .\session_test.exe $hz contact
            if ($LASTEXITCODE) { throw "Wing contact checks failed at $hz Hz" }
            & .\session_test.exe $hz mojito
            if ($LASTEXITCODE) { throw "Mojito GT flight and replay checks failed at $hz Hz" }
            & .\session_test.exe $hz santa
            if ($LASTEXITCODE) { throw "Santa flight and replay checks failed at $hz Hz" }
        }
        & .\session_test.exe 1000 era
        if ($LASTEXITCODE) { throw 'Check that the ERA presets were staged before configuring libfpv.' }
        & .\session_test.exe 1000 santa-off
        if ($LASTEXITCODE) { throw 'Santa audio-off test failed' }
        & .\session_test.exe 1000 glide
        if ($LASTEXITCODE) { throw 'Glide recording test failed' }
        & .\session_test.exe 1000 modes
        if ($LASTEXITCODE) { throw 'Wing navigation and wind test failed' }
        & .\session_test.exe 1000 osd
        if ($LASTEXITCODE) { throw 'Wing OSD test failed' }
        foreach ($only in 'none','chupito','mojito') {
            $partial = (New-Item -ItemType Directory -Force -Path "$bin\only-$only").FullName
            Copy-Item -LiteralPath '.\libfpv.dll','.\session_test.exe' -Destination $partial -Force
            if ($only -ne 'none') {
                $oneWing = (New-Item -ItemType Directory -Force -Path "$partial\wing").FullName
                Copy-Item -LiteralPath ".\wing\$only.dll",".\wing\$only.xml" -Destination $oneWing -Force
            }
            & "$partial\session_test.exe" 1000 "only-$only"
            if ($LASTEXITCODE) { throw "Wing discovery failed with $only installed" }
        }
    } finally { Pop-Location }
}
Write-Host "Sandbox output in $bin. Install fpvhost.dll, libfpv.dll and wing/ with matching Rust builds."
