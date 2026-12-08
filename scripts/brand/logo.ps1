# Downscales the brand image (Icon.png, the mockups' sidebar logo blob) to the sidebar size.
# Usage: powershell -NoProfile -File scripts/brand/logo.ps1 [-Size 56]
# Writes assets/brand/logo-<Size>.png. 56 = the 28px logo at 2x; the app samples it down
# with mipmaps for 1x. Deterministic for a given Windows GDI+; the hash is recorded in
# assets/brand/README.md.
param([int]$Size = 56)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$src = [System.Drawing.Image]::FromFile((Join-Path $root 'Icon.png'))
try {
    $dst = New-Object System.Drawing.Bitmap($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($dst)
    try {
        $g.CompositingMode = [System.Drawing.Drawing2D.CompositingMode]::SourceCopy
        $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $attr = New-Object System.Drawing.Imaging.ImageAttributes
        $attr.SetWrapMode([System.Drawing.Drawing2D.WrapMode]::TileFlipXY)
        $rect = New-Object System.Drawing.Rectangle(0, 0, $Size, $Size)
        $g.DrawImage($src, $rect, 0, 0, $src.Width, $src.Height, [System.Drawing.GraphicsUnit]::Pixel, $attr)
    } finally { $g.Dispose() }
    $out = Join-Path $root "assets/brand/logo-$Size.png"
    $dst.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
    $dst.Dispose()
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { -join ($sha.ComputeHash([System.IO.File]::ReadAllBytes($out)) | ForEach-Object { $_.ToString("x2") }) } finally { $sha.Dispose() }
} finally { $src.Dispose() }
