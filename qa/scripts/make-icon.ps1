# ScreenGlass icon pipeline.
#
# The reference artwork is a 16x16 pixel icon. Everything here keeps the
# chunky pixel look: we resample the reference to exactly 16x16, sharpen the
# cells slightly, then upscale with nearest-neighbour only.
param(
    [string]$Source = "$PSScriptRoot\..\assets\icon-source.png",
    [switch]$PixelsOnly
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot "..\.."))
if (-not (Test-Path (Join-Path $root "package.json"))) { $root = (Get-Location).Path }
$iconDir = Join-Path $root "src-tauri\icons"
New-Item -ItemType Directory -Force -Path $iconDir | Out-Null

if (-not (Test-Path $Source)) { throw "icon source not found: $Source" }

$src = [System.Drawing.Bitmap]::FromFile($Source)

# --- 1. Resample the reference down to the native 16x16 grid ----------------
$grid = New-Object System.Drawing.Bitmap(16, 16, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($grid)
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
$g.DrawImage($src, (New-Object System.Drawing.Rectangle(0, 0, 16, 16)))
$g.Dispose()
$src.Dispose()

# --- 2. Sharpen the cells so the upscaled icon stays crisp ------------------
$mean = 0.0
for ($y = 0; $y -lt 16; $y++) {
    for ($x = 0; $x -lt 16; $x++) { $mean += $grid.GetPixel($x, $y).GetBrightness() }
}
$mean /= 256.0
$strength = 1.45
for ($y = 0; $y -lt 16; $y++) {
    for ($x = 0; $x -lt 16; $x++) {
        $c = $grid.GetPixel($x, $y)
        $r = [math]::Max(0, [math]::Min(255, [int]($c.R + ($c.R / 255.0 - $mean) * 255.0 * ($strength - 1))))
        $g2 = [math]::Max(0, [math]::Min(255, [int]($c.G + ($c.G / 255.0 - $mean) * 255.0 * ($strength - 1))))
        $b = [math]::Max(0, [math]::Min(255, [int]($c.B + ($c.B / 255.0 - $mean) * 255.0 * ($strength - 1))))
        $grid.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(255, $r, $g2, $b))
    }
}

# Transparent rounded corners, so the icon sits nicely on any tray colour.
$transparent = [System.Drawing.Color]::FromArgb(0, 0, 0, 0)
$grid.SetPixel(0, 0, $transparent)
$grid.SetPixel(15, 0, $transparent)
$grid.SetPixel(0, 15, $transparent)
$grid.SetPixel(15, 15, $transparent)

function Resize-Pixel([System.Drawing.Bitmap]$source, [int]$size) {
    $out = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $gfx = [System.Drawing.Graphics]::FromImage($out)
    $gfx.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
    $gfx.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
    $gfx.CompositingMode = [System.Drawing.Drawing2D.CompositingMode]::SourceCopy
    $gfx.DrawImage($source, 0, 0, $size, $size)
    $gfx.Dispose()
    return $out
}

# Master image used by `tauri icon` (ICO / ICNS / mobile assets).
$master = Resize-Pixel $grid 1024
$master.Save((Join-Path $root "app-icon.png"), [System.Drawing.Imaging.ImageFormat]::Png)
$master.Dispose()
Write-Output "wrote app-icon.png (1024, 16x16 pixel art upscaled)"

if ($PixelsOnly) {
    # Exact nearest-neighbour renders, so small sizes never get blurred by the
    # generic resize that `tauri icon` performs.
    $targets = @(
        @{ Name = "32x32.png"; Size = 32 },
        @{ Name = "64x64.png"; Size = 64 },
        @{ Name = "128x128.png"; Size = 128 },
        @{ Name = "128x128@2x.png"; Size = 256 },
        @{ Name = "icon.png"; Size = 512 }
    )
    foreach ($target in $targets) {
        $bmp = Resize-Pixel $grid $target.Size
        $bmp.Save((Join-Path $iconDir $target.Name), [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
    }
    Write-Output "wrote crisp PNG sizes into src-tauri/icons"
}

$grid.Dispose()
