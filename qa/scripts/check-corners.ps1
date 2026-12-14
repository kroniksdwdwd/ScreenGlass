Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class QaCorner {
    public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int count);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    public struct RECT { public int Left, Top, Right, Bottom; }
}
"@

$out = Join-Path $PSScriptRoot "..\tmp-check"
New-Item -ItemType Directory -Force -Path $out | Out-Null
[QaCorner]::SetProcessDPIAware() | Out-Null

Get-Process screenglass -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 700
Start-Process -FilePath "C:\Users\mihol\Desktop\ScreenGlass\src-tauri\target\debug\screenglass.exe" -ArgumentList "--panel"
Start-Sleep -Seconds 4

$proc = Get-Process screenglass | Select-Object -First 1
$script:rect = $null
$cb = [QaCorner+EnumProc]{
    param($hWnd, $lParam)
    $owner = 0
    [QaCorner]::GetWindowThreadProcessId($hWnd, [ref]$owner) | Out-Null
    if ($owner -eq $proc.Id -and [QaCorner]::IsWindowVisible($hWnd)) {
        $sb = New-Object System.Text.StringBuilder 256
        [QaCorner]::GetWindowText($hWnd, $sb, 256) | Out-Null
        if ($sb.ToString() -eq "ScreenGlass") {
            $r = New-Object QaCorner+RECT
            [QaCorner]::GetWindowRect($hWnd, [ref]$r) | Out-Null
            $script:rect = [pscustomobject]@{ X = $r.Left; Y = $r.Top; W = $r.Right - $r.Left; H = $r.Bottom - $r.Top }
        }
    }
    return $true
}
[QaCorner]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
if (-not $script:rect) { Write-Output "panel not found"; exit 1 }
$rect = $script:rect
Write-Output "panel: $($rect.X),$($rect.Y) $($rect.W)x$($rect.H)"

$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($bounds.X, $bounds.Y, 0, 0, (New-Object System.Drawing.Size($bounds.Width, $bounds.Height)))
$g.Dispose()

$pad = 14
$crop = $bmp.Clone((New-Object System.Drawing.Rectangle(($rect.X - $pad), ($rect.Y - $pad), ($rect.W + 2 * $pad), ($rect.H + 2 * $pad))), $bmp.PixelFormat)
$crop.Save((Join-Path $out "panel.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# Zoom the top-left and bottom-right corners 6x so transparency is obvious.
foreach ($spot in @(@{ name = "corner-tl"; x = $rect.X - 6; y = $rect.Y - 6 }, @{ name = "corner-br"; x = $rect.X + $rect.W - 40; y = $rect.Y + $rect.H - 40 })) {
    $part = $bmp.Clone((New-Object System.Drawing.Rectangle($spot.x, $spot.y, 46, 46)), $bmp.PixelFormat)
    $zoom = New-Object System.Drawing.Bitmap(276, 276)
    $zg = [System.Drawing.Graphics]::FromImage($zoom)
    $zg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
    $zg.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
    $zg.DrawImage($part, 0, 0, 276, 276)
    $zg.Dispose()
    $zoom.Save((Join-Path $out ($spot.name + ".png")), [System.Drawing.Imaging.ImageFormat]::Png)
    $zoom.Dispose()
    $part.Dispose()
}

# Sample pixels just inside the window corner and in the middle of the panel.
$inside = $bmp.GetPixel($rect.X + 3, $rect.Y + 3)
$center = $bmp.GetPixel($rect.X + [int]($rect.W / 2), $rect.Y + 40)
Write-Output "pixel(3,3) inside corner = $($inside.R),$($inside.G),$($inside.B)"
Write-Output "pixel(center,40) panel = $($center.R),$($center.G),$($center.B)"
$crop.Dispose()
$bmp.Dispose()
Write-Output "saved to $out"
