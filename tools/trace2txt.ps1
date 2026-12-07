# Decodes configurator.trace (fpvhost's Configurator relay recording) into readable lines:
# connections, HTTP upgrade, websocket frames and the MSP messages inside them.
param([string]$Trace, [int]$MaxLines = 4000, [switch]$Hex)
$fs = [IO.File]::Open($Trace, 'Open', 'Read', 'ReadWrite')
$b = New-Object byte[] $fs.Length; [void]$fs.Read($b, 0, $b.Length); $fs.Close()
$p = 0; $conn = 0
$streams = @{}   # dir -> List[byte] of websocket bytes (after HTTP)
$http = @{}
$out = New-Object System.Collections.Generic.List[string]
$t0 = $null
function Add-Line($s) { if ($out.Count -lt $MaxLines) { $out.Add($s) } }
function Parse-Msp([byte[]]$d, [string]$dir, [double]$t) {
    $i = 0; $parts = @()
    while ($i -lt $d.Length) {
        if ($i + 5 -le $d.Length -and $d[$i] -eq 0x24 -and $d[$i+1] -eq 0x4D) {
            $kind = [char]$d[$i+2]; $n = $d[$i+3]; $cmd = $d[$i+4]; $hdr = 5
            if ($n -eq 255 -and $i + 7 -le $d.Length) { $n = $d[$i+5] + 256 * $d[$i+6]; $hdr = 7 }
            $parts += "v1 $kind cmd $cmd len $n"; $i += $hdr + $n + 1
        } elseif ($i + 8 -le $d.Length -and $d[$i] -eq 0x24 -and $d[$i+1] -eq 0x58) {
            $kind = [char]$d[$i+2]; $cmd = $d[$i+4] + 256 * $d[$i+5]; $n = $d[$i+6] + 256 * $d[$i+7]
            $parts += "v2 $kind cmd $cmd len $n"; $i += 8 + $n + 1
        } else {
            $j = $i + 1; while ($j -lt $d.Length -and $d[$j] -ne 0x24) { $j++ }
            $txt = -join ($d[$i..($j-1)] | % { if ($_ -ge 32 -and $_ -lt 127) { [char]$_ } else { '.' } })
            $parts += "raw[$($j-$i)] '$($txt.Substring(0,[math]::Min(60,$txt.Length)))'"; $i = $j
        }
    }
    Add-Line ("{0,8:F3} {1} {2}" -f $t, $dir, ($parts -join ' | '))
}
function Drain([string]$dir, [double]$t) {
    $s = $streams[$dir]
    while ($s.Count -ge 2) {
        $s0 = $s[0]; $op = $s[0] -band 0x0F; $masked = ($s[1] -band 0x80) -ne 0; $len = $s[1] -band 0x7F; $h = 2
        if ($len -eq 126) { if ($s.Count -lt 4) { return }; $len = $s[2] * 256 + $s[3]; $h = 4 }
        elseif ($len -eq 127) { if ($s.Count -lt 10) { return }; $len = 0; for ($k = 6; $k -lt 10; $k++) { $len = $len * 256 + $s[$k] }; $h = 10 }
        $mk = $null; if ($masked) { if ($s.Count -lt $h + 4) { return }; $mk = $s.GetRange($h, 4).ToArray(); $h += 4 }
        if ($s.Count -lt $h + $len) { return }
        $d = $s.GetRange($h, $len).ToArray()
        if ($masked) { for ($k = 0; $k -lt $d.Length; $k++) { $d[$k] = $d[$k] -bxor $mk[$k % 4] } }
        $s.RemoveRange(0, $h + $len)
        if ($Hex -and ($op -eq 2 -or $op -eq 0)) { Add-Line ("{0,8:F3} {1} fin {2} op {3} [{4}] {5}" -f $t, $dir, (($s0 -band 0x80) -ne 0), $op, $d.Length, (($d | % { $_.ToString('x2') }) -join ' ')) }
        elseif ($op -eq 2 -or $op -eq 0 -or $op -eq 1) { Parse-Msp $d $dir $t }
        else { Add-Line ("{0,8:F3} {1} ws opcode {2} len {3}" -f $t, $dir, $op, $len) }
    }
}
while ($p + 9 -le $b.Length) {
    $dir = [string][char]$b[$p]; $ms = [BitConverter]::ToUInt32($b, $p + 1); $len = [BitConverter]::ToUInt32($b, $p + 5); $p += 9
    if ($null -eq $t0) { $t0 = $ms }
    $t = ($ms - $t0) / 1000.0
    if ($p + $len -gt $b.Length) { Add-Line "truncated record"; break }
    $data = New-Object byte[] $len; [Array]::Copy($b, $p, $data, 0, $len); $p += $len
    if ($dir -eq 'N') { $conn++; Add-Line ("{0,8:F3} === connection {1}" -f $t, $conn); $streams = @{ C = (New-Object System.Collections.Generic.List[byte]); D = (New-Object System.Collections.Generic.List[byte]) }; $http = @{ C = $true; D = $true }; continue }
    if ($dir -eq 'A') { Parse-Msp $data 'A' $t; continue }  # one message as the app got it
    $list = $streams[$dir]
    $list.AddRange($data)
    if ($http[$dir]) {
        $arr = $list.ToArray(); $txt = [Text.Encoding]::ASCII.GetString($arr); $e = $txt.IndexOf("`r`n`r`n")
        if ($e -lt 0) { continue }
        Add-Line ("{0,8:F3} {1} HTTP: {2}" -f $t, $dir, (($txt.Substring(0, $e) -split "`r`n") -join ' / '))
        $list.RemoveRange(0, $e + 4); $http[$dir] = $false
    }
    Drain $dir $t
}
$out
