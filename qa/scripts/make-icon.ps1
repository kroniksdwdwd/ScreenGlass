# ScreenGlass icon pipeline.
#
# The app icon is the same corner-bracket mark that is drawn inside the panel:
# a light glass tile (#ffffff -> #dce8fb) with four rounded blue brackets
# (#5f93d8). This script renders it to a 1024x1024 PNG, which `tauri icon`
# turns into .ico / .icns / the png set, and to docs/logo.png for the README.
param(
    [string]$Out = "$PSScriptRoot\..\assets\icon-source.png",
    [string]$LogoOut = "$PSScriptRoot\..\..\docs\logo.png"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$outDir = Split-Path -Parent ([System.IO.Path]::GetFullPath($Out))
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$logoDir = Split-Path -Parent ([System.IO.Path]::GetFullPath($LogoOut))
New-Item -ItemType Directory -Force -Path $logoDir | Out-Null

$size = 1024
$bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
$g.Clear([System.Drawing.Color]::Transparent)

# --- 1. Glass tile with the same radius ratio as .logo in the panel --------
$radius = 232
$d = $radius * 2
$tile = New-Object System.Drawing.Drawing2D.GraphicsPath
$tile.AddArc(0, 0, $d, $d, 180, 90)
$tile.AddArc($size - $d, 0, $d, $d, 270, 90)
$tile.AddArc($size - $d, $size - $d, $d, $d, 0, 90)
$tile.AddArc(0, $size - $d, $d, $d, 90, 90)
$tile.CloseFigure()

$fill = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
    (New-Object System.Drawing.Point(0, 0)),
    (New-Object System.Drawing.Point($size, $size)),
    [System.Drawing.Color]::FromArgb(255, 255, 255, 255),
    [System.Drawing.Color]::FromArgb(255, 220, 232, 251)
)
$g.FillPath($fill, $tile)

$edge = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(28, 20, 24, 35), 4)
$g.DrawPath($edge, $tile)

# --- 2. Four corner brackets, drawn in the 24x24 viewBox of the panel SVG --
$mark = 640.0
$scale = $mark / 24.0
$offset = ($size - $mark) / 2.0

$matrix = New-Object System.Drawing.Drawing2D.Matrix
$matrix.Translate($offset, $offset)
$matrix.Scale($scale, $scale)
$g.Transform = $matrix

$brackets = New-Object System.Drawing.Drawing2D.GraphicsPath
$k = 1.4359 # 0.5523 * corner radius (2.6)
# top-left
$brackets.StartFigure()
$brackets.AddLine(4, 9, 4, 6.6)
$brackets.AddBezier(4, 6.6, 4, (6.6 - $k), (6.6 - $k), 4, 6.6, 4)
$brackets.AddLine(6.6, 4, 9, 4)
# top-right
$brackets.StartFigure()
$brackets.AddLine(15, 4, 17.4, 4)
$brackets.AddBezier(17.4, 4, (17.4 + $k), 4, 20, (6.6 - $k), 20, 6.6)
$brackets.AddLine(20, 6.6, 20, 9)
# bottom-right
$brackets.StartFigure()
$brackets.AddLine(20, 15, 20, 17.4)
$brackets.AddBezier(20, 17.4, 20, (17.4 + $k), (17.4 + $k), 20, 17.4, 20)
$brackets.AddLine(17.4, 20, 15, 20)
# bottom-left
$brackets.StartFigure()
$brackets.AddLine(9, 20, 6.6, 20)
$brackets.AddBezier(6.6, 20, (6.6 - $k), 20, 4, (17.4 + $k), 4, 17.4)
$brackets.AddLine(4, 17.4, 4, 15)

$pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 95, 147, 216), 1.8)
$pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
$pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
$pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
$g.DrawPath($pen, $brackets)

$g.Transform = New-Object System.Drawing.Drawing2D.Matrix
$g.Dispose()
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)

# --- 3. Smaller logo for the README ---------------------------------------
$logo = New-Object System.Drawing.Bitmap(512, 512, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$lg = [System.Drawing.Graphics]::FromImage($logo)
$lg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$lg.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
$lg.DrawImage($bmp, 0, 0, 512, 512)
$lg.Dispose()
$logo.Save($LogoOut, [System.Drawing.Imaging.ImageFormat]::Png)

$logo.Dispose()
$bmp.Dispose()

Write-Output "icon: $Out"
Write-Output "logo: $LogoOut"
