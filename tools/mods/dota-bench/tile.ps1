# The centre of the hero tile the menu's hero grid lights up for a search (its teal border), as
# "x y", or "none". Taken from the tool the loadout reference pictures were made with
# (Preview 1to1 Plan): the border is the only teal of that shade on the page.
param([string]$In)
Add-Type -AssemblyName System.Drawing
$bmp = [System.Drawing.Bitmap]::FromFile($In)
$rect = New-Object System.Drawing.Rectangle 0, 0, $bmp.Width, $bmp.Height
$data = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
$bytes = New-Object byte[] ($data.Stride * $bmp.Height)
[System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $bytes, 0, $bytes.Length)
$bmp.UnlockBits($data); $bmp.Dispose()
$xs = New-Object System.Collections.Generic.List[int]; $ys = New-Object System.Collections.Generic.List[int]
for ($y = 150; $y -lt [Math]::Min(880, $rect.Height); $y += 2) {
  $row = $y * $data.Stride
  for ($x = 250; $x -lt [Math]::Min(1680, $rect.Width); $x += 2) {
    $i = $row + $x * 3; $b = $bytes[$i]; $g = $bytes[$i + 1]; $r = $bytes[$i + 2]
    if ($g -gt 105 -and [Math]::Abs($g - $b) -lt 12 -and $r -lt 40 -and ($g - $r) -gt 80) { $xs.Add($x); $ys.Add($y) }
  }
}
if ($xs.Count -lt 40) { Write-Output 'none'; exit 0 }
$xs.Sort(); $ys.Sort(); $m = [int]($xs.Count / 2)
Write-Output "$($xs[$m]) $($ys[$m])"
