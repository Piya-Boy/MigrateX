# Compare two screenshots of the same size (design/fidelity/README.md).
#
# Splits the images into Cell x Cell tiles and lists every tile in which more than
# MinPixels pixels differ by more than Threshold in any channel, worst first. Text
# antialiasing differs between the browser and egui, so judge the listed tiles by eye:
# a tile is a finding only when a shape, position, size, or color differs.
#
# Usage: diff.ps1 -A ref.png -B app.png [-Cell 40] [-Threshold 48] [-MinPixels 12]
#        [-W 880 -H 660]  (compare only the top-left W x H)
#        [-Mask mask.png]  (write A faded, with differing pixels in red)
param(
    [Parameter(Mandatory)] [string] $A,
    [Parameter(Mandatory)] [string] $B,
    [int] $Cell = 40,
    [int] $Threshold = 48,
    [int] $MinPixels = 12,
    [int] $W = 0,
    [int] $H = 0,
    [string] $Mask = ''
)
Add-Type -AssemblyName System.Drawing
$ia = [System.Drawing.Bitmap]::new($A)
$ib = [System.Drawing.Bitmap]::new($B)
try {
    $w = [Math]::Min($ia.Width, $ib.Width)
    $h = [Math]::Min($ia.Height, $ib.Height)
    if ($W -gt 0) { $w = [Math]::Min($w, $W) }
    if ($H -gt 0) { $h = [Math]::Min($h, $H) }
    $rect = [System.Drawing.Rectangle]::new(0, 0, $w, $h)
    $fmt = [System.Drawing.Imaging.PixelFormat]::Format32bppArgb
    $da = $ia.LockBits($rect, 'ReadOnly', $fmt)
    $db = $ib.LockBits($rect, 'ReadOnly', $fmt)
    $ba = [byte[]]::new($da.Stride * $h)
    $bb = [byte[]]::new($db.Stride * $h)
    [System.Runtime.InteropServices.Marshal]::Copy($da.Scan0, $ba, 0, $ba.Length)
    [System.Runtime.InteropServices.Marshal]::Copy($db.Scan0, $bb, 0, $bb.Length)
    $ia.UnlockBits($da); $ib.UnlockBits($db)
    $out = $null
    if ($Mask) { $out = [byte[]]::new($ba.Length) }
    $cols = [Math]::Ceiling($w / $Cell)
    $counts = @{}
    $total = 0
    for ($y = 0; $y -lt $h; $y++) {
        $row = $y * $da.Stride
        for ($x = 0; $x -lt $w; $x++) {
            $i = $row + $x * 4
            $d = [Math]::Max([Math]::Max([Math]::Abs($ba[$i] - $bb[$i]), [Math]::Abs($ba[$i + 1] - $bb[$i + 1])), [Math]::Abs($ba[$i + 2] - $bb[$i + 2]))
            if ($null -ne $out) {
                $g = [byte](255 - (255 - $ba[$i + 1]) / 4)
                $out[$i] = $g; $out[$i + 1] = $g; $out[$i + 2] = $g; $out[$i + 3] = 255
            }
            if ($d -gt $Threshold) {
                if ($null -ne $out) { $out[$i] = 0; $out[$i + 1] = 0; $out[$i + 2] = 255 }
                $k = [Math]::Floor($y / $Cell) * $cols + [Math]::Floor($x / $Cell)
                $counts[$k] = 1 + $counts[$k]
                $total++
            }
        }
    }
    if ($null -ne $out) {
        $m = [System.Drawing.Bitmap]::new($w, $h, $fmt)
        $dm = $m.LockBits($rect, 'WriteOnly', $fmt)
        [System.Runtime.InteropServices.Marshal]::Copy($out, 0, $dm.Scan0, $out.Length)
        $m.UnlockBits($dm)
        $m.Save($Mask, [System.Drawing.Imaging.ImageFormat]::Png)
        $m.Dispose()
    }
    "differing pixels: $total of $($w * $h)"
    $counts.GetEnumerator() | Where-Object { $_.Value -gt $MinPixels } | Sort-Object Value -Descending | ForEach-Object {
        $cx = ($_.Key % $cols) * $Cell
        $cy = [Math]::Floor($_.Key / $cols) * $Cell
        "tile x=$cx y=$cy ${Cell}x${Cell}: $($_.Value) px"
    }
} finally {
    $ia.Dispose(); $ib.Dispose()
}
