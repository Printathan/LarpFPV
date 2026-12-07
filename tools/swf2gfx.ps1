# PowerShell port of Z-ROX's menu/swf2gfx.py (GPL-3.0-or-later): turns an uncompressed SWF into the
# GFX file the game loads: signature "GFX", an ExporterInfo tag (code 1000) right after the header,
# and no SetBackgroundColor tag (the movie is drawn over the game).
# Usage: swf2gfx.ps1 in.swf out.gfx
param([Parameter(Mandatory)] [string]$Src, [Parameter(Mandatory)] [string]$Dst)
$ErrorActionPreference = 'Stop'
$d = [System.IO.File]::ReadAllBytes((Resolve-Path $Src))
if ([System.Text.Encoding]::ASCII.GetString($d, 0, 3) -ne 'FWS') { throw 'expected an uncompressed SWF (FWS)' }
$nbits = $d[8] -shr 3
$headerEnd = 8 + [math]::Floor((5 + 4 * $nbits + 7) / 8) + 4
$exporter = [byte[]]@(0, 0, 0x0A, 0x01, 0, 0, 0, 0, 0, 0, 0, 0)
$tagHeader = [BitConverter]::GetBytes([uint16]((1000 -shl 6) -bor 10))
$exporter[0] = $tagHeader[0]; $exporter[1] = $tagHeader[1]
$body = New-Object System.IO.MemoryStream
$body.Write($d, 8, $headerEnd - 8)
$body.Write($exporter, 0, $exporter.Length)
$o = $headerEnd
while ($o -lt $d.Length) {
    $start = $o
    $h = [BitConverter]::ToUInt16($d, $o)
    $code = $h -shr 6; $length = $h -band 63
    $o += 2
    if ($length -eq 63) { $length = [BitConverter]::ToUInt32($d, $o); $o += 4 }
    $o += $length
    if ($code -ne 9) { $body.Write($d, $start, $o - $start) }
    if ($code -eq 0) { break }
}
$b = $body.ToArray()
$out = New-Object System.IO.MemoryStream
$out.Write([System.Text.Encoding]::ASCII.GetBytes('GFX'), 0, 3)
$out.WriteByte($d[3])
$out.Write([BitConverter]::GetBytes([uint32](8 + $b.Length)), 0, 4)
$out.Write($b, 0, $b.Length)
[System.IO.File]::WriteAllBytes($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Dst), $out.ToArray())
