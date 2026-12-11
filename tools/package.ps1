# Builds the release zip (dist\LarpFPV-v<version>.zip) from the last builds of the four DLLs.
# Run after building libfpv, fpvhost, the loader and the mod (see README.md, "Building").
param([string]$Version = '0.8.5')
$ErrorActionPreference = 'Stop'
$top = Split-Path $PSScriptRoot
Set-Location $top

$root = "dist\LarpFPV-v$Version"
if (Test-Path $root) { Remove-Item $root -Recurse -Force -Confirm:$false }
$m = "$root\Larp\mods"
New-Item -ItemType Directory -Force "$m\LarpFPV\mods", "$root\licenses" | Out-Null
Copy-Item loader\target\release\LarpFPV.dll $m\
Copy-Item build\fpvhost\fpvhost.dll, build\libfpv\libfpv.dll "$m\LarpFPV\"
Copy-Item mod\target\x86_64-pc-windows-msvc\release\larp_fpv.dll, mod\larp_fpv.toml "$m\LarpFPV\mods\"
Copy-Item LICENSE "$root\licenses\GPL-3.0.txt"
Copy-Item refs\libfpv\LICENSE-MIT "$root\licenses\libfpv-MIT.txt"
Copy-Item mod\movie\DejaVu-LICENSE "$root\licenses\DejaVu-LICENSE.txt"
Copy-Item mod\movie\BFONT-README.md "$root\licenses\Betaflight-font.md"
(Get-Content tools\README-release.txt -Raw).Replace('{VERSION}', $Version) | Set-Content "$root\README.txt" -Encoding utf8 -NoNewline

$zip = "dist\LarpFPV-v$Version.zip"
if (Test-Path $zip) { Remove-Item $zip -Confirm:$false }
Compress-Archive -Path "$root\*" -DestinationPath $zip
Get-Item $zip | Select-Object FullName, Length
