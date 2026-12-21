# Run after the release builds in README.md. Only named files enter the ZIP.
param([Parameter(Mandatory = $true)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version)
$ErrorActionPreference = 'Stop'
$top = Split-Path $PSScriptRoot
Set-Location $top

# One version everywhere: the sources say it, and the built DLLs carry it.
$sources = @{
    'loader\Cargo.toml' = (Select-String -Path loader\Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches.Groups[1].Value
    'mod\Cargo.toml'    = (Select-String -Path mod\Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches.Groups[1].Value
    'fpvhost\fpvhost.c' = (Select-String -Path fpvhost\fpvhost.c -Pattern '^#define FPVHOST_VERSION "(.*)"' | Select-Object -First 1).Matches.Groups[1].Value
}
foreach ($s in $sources.GetEnumerator()) {
    if ($s.Value -ne $Version) { throw "$($s.Key) says version '$($s.Value)', not $Version" }
}
$built = 'loader\target\release\LarpFPV.dll', 'build\chupito\build\fpvhost.dll', 'build\fpvhost\analog.dll', 'mod\target\x86_64-pc-windows-msvc\release\larp_fpv.dll'
foreach ($dll in $built) {
    $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Resolve-Path $dll)))
    if (-not $text.Contains($Version)) { throw "$dll has no '$Version' in it: rebuild it after the version change" }
}

$wingBuild = 'build\chupito\build'
if ((Get-FileHash "$wingBuild\libfpv.dll").Hash -ne (Get-FileHash 'build\libfpv\libfpv.dll').Hash) {
    throw 'Rebuild the wing and host against this libfpv before packaging'
}

$root = "dist\LarpFPV-v$Version-Windows-Larp-Vodka-x64"
$zip = "$root.zip"
if ((Test-Path -LiteralPath $root) -or (Test-Path -LiteralPath $zip)) {
    throw "Move the existing $root and its ZIP out of dist before packaging again."
}
$m = "$root\Larp\mods"
$wing = "$m\LarpFPV\wing"
New-Item -ItemType Directory -Force "$m\LarpFPV\mods", "$root\licenses", "$wing\licenses" | Out-Null
Copy-Item loader\target\release\LarpFPV.dll $m\
Copy-Item "$wingBuild\fpvhost.dll", build\fpvhost\analog.dll, "$wingBuild\libfpv.dll" "$m\LarpFPV\"
Copy-Item mod\target\x86_64-pc-windows-msvc\release\larp_fpv.dll, mod\larp_fpv.toml "$m\LarpFPV\mods\"
$aircraft = 'chupito.dll', 'chupito.xml', 'mojito.dll', 'mojito.xml'
foreach ($file in $aircraft) {
    Copy-Item -LiteralPath "$wingBuild\wing\$file" -Destination $wing
}
$notices = 'INAV-LICENSE.txt', 'INAV-AUTHORS.txt', 'JSBSim-LGPL-2.1.txt', 'JSBSim-Expat.txt', 'JSBSim-GeographicLib.txt'
foreach ($notice in $notices) {
    Copy-Item -LiteralPath "$wingBuild\wing\licenses\$notice" -Destination "$wing\licenses\"
}
Copy-Item LICENSE "$root\licenses\GPL-3.0.txt"
Copy-Item tools\santa\SOUND-NOTICES.txt "$root\licenses\Santa-audio.txt"
Copy-Item tools\zdr\LICENSE.vicerpf "$root\licenses\vicerpf-MIT.txt"
Copy-Item tools\quad\NOTICE.txt "$root\licenses\quad-dependencies.txt"
Copy-Item tools\zdr\LICENSE.third-party "$root\licenses\vise-skate-MIT.txt"
Copy-Item tools\quad\README.md "$root\licenses\quad-CC0.md"
$expected = @('LarpFPV.dll','LarpFPV\analog.dll','LarpFPV\fpvhost.dll','LarpFPV\libfpv.dll','LarpFPV\mods\larp_fpv.dll','LarpFPV\mods\larp_fpv.toml')
$expected += $aircraft | ForEach-Object { "LarpFPV\wing\$_" }
$expected += $notices | ForEach-Object { "LarpFPV\wing\licenses\$_" }
$base = (Resolve-Path $m).Path
$actual = Get-ChildItem $base -File -Recurse -Force | ForEach-Object { $_.FullName.Substring($base.Length + 1) }
if (Compare-Object $expected $actual) { throw "Unexpected files in the mod package" }
Copy-Item refs\libfpv\LICENSE-MIT "$root\licenses\libfpv-MIT.txt"
Copy-Item refs\libfpv\LICENSE "$root\licenses\libfpv-GPL.txt"
Copy-Item refs\libfpv\third_party\SDL\LICENSE.txt "$root\licenses\SDL.txt"
Copy-Item refs\libfpv\third_party\betaflight\LICENSE "$root\licenses\betaflight.txt"
Copy-Item refs\libfpv\third_party\SimITL\LICENSE "$root\licenses\SimITL.txt"
Copy-Item refs\libfpv\third_party\fmt\LICENSE.rst "$root\licenses\fmt.txt"
Copy-Item refs\libfpv\third_party\imgui\LICENSE.txt "$root\licenses\imgui.txt"
Copy-Item refs\libfpv\third_party\libwebsockets\LICENSE "$root\licenses\libwebsockets.txt"
Copy-Item refs\libfpv\third_party\nlohmann\LICENSE.MIT "$root\licenses\nlohmann.txt"
Copy-Item refs\libfpv\third_party\zstd\LICENSE "$root\licenses\zstd-BSD.txt"
Copy-Item mod\movie\DejaVu-LICENSE "$root\licenses\DejaVu-LICENSE.txt"
Copy-Item mod\movie\BFONT-README.md "$root\licenses\Betaflight-font.md"
(Get-Content tools\README-release.txt -Raw).Replace('{VERSION}', $Version) | Set-Content "$root\README.txt" -Encoding utf8 -NoNewline

Compress-Archive -Path "$root\*" -DestinationPath $zip
Get-Item $zip | Select-Object FullName, Length
