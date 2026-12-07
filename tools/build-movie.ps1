# Builds mod\movie\osd.gfx from Osd.hx with the portable Haxe in tools\haxe.
param([string[]]$Extra = @())
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$haxeDir = (Get-ChildItem "$PSScriptRoot\haxe" -Directory | Select-Object -First 1).FullName
$env:HAXE_STD_PATH = "$haxeDir\std"
Push-Location "$root\mod\movie"
try {
    & "$haxeDir\haxe.exe" build.hxml @Extra
    if ($LASTEXITCODE -ne 0) { throw "haxe failed ($LASTEXITCODE)" }
    & "$PSScriptRoot\swf2gfx.ps1" osd.swf osd.gfx
    "osd.gfx: $((Get-Item osd.gfx).Length) bytes"
} finally { Pop-Location }
