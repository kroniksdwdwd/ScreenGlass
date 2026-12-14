# ScreenGlass desktop QA capture.
#
# Drives the real application with synthetic input and records the desktop with
# GDI (an external mechanism, not the app's own canvas).
param([string]$OutDir = "$PSScriptRoot\..\screenshots")

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Qa3 {
    public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int count);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    public struct RECT { public int Left, Top, Right, Bottom; }
    public const uint LEFTDOWN = 0x0002;
    public const uint LEFTUP = 0x0004;
    public const byte VK_MENU = 0x12;
    public const byte VK_Q = 0x51;
    public const byte VK_ESC = 0x1B;
    public const uint KEYUP = 0x0002;
}
"@

$exe = "C:\Users\mihol\Desktop\ScreenGlass\src-tauri\target\debug\screenglass.exe"
$appDir = Join-Path $OutDir "application"
$deskDir = Join-Path $OutDir "desktop"
New-Item -ItemType Directory -Force -Path $appDir, $deskDir | Out-Null
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds

function Save-Shot([string]$path) {
    $bmp = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($bounds.X, $bounds.Y, 0, 0, (New-Object System.Drawing.Size($bounds.Width, $bounds.Height)))
    $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

function Crop([string]$src, [string]$dst, [int]$x, [int]$y, [int]$w, [int]$h) {
    $bmp = [System.Drawing.Bitmap]::FromFile($src)
    $x = [math]::Max(0, $x); $y = [math]::Max(0, $y)
    $w = [math]::Min($w, $bmp.Width - $x); $h = [math]::Min($h, $bmp.Height - $y)
    $part = $bmp.Clone((New-Object System.Drawing.Rectangle($x, $y, $w, $h)), $bmp.PixelFormat)
    $part.Save($dst, [System.Drawing.Imaging.ImageFormat]::Png)
    $part.Dispose(); $bmp.Dispose()
}

function Click([int]$x, [int]$y) {
    [Qa3]::SetCursorPos($x, $y) | Out-Null
    Start-Sleep -Milliseconds 200
    [Qa3]::mouse_event([Qa3]::LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [Qa3]::mouse_event([Qa3]::LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 600
}

function Get-PanelRect([int]$procId) {
    $script:rect = $null
    $cb = [Qa3+EnumProc]{
        param($hWnd, $lParam)
        $owner = 0
        [Qa3]::GetWindowThreadProcessId($hWnd, [ref]$owner) | Out-Null
        if ($owner -eq $procId -and [Qa3]::IsWindowVisible($hWnd)) {
            $sb = New-Object System.Text.StringBuilder 256
            [Qa3]::GetWindowText($hWnd, $sb, 256) | Out-Null
            if ($sb.ToString() -eq "ScreenGlass") {
                $r = New-Object Qa3+RECT
                [Qa3]::GetWindowRect($hWnd, [ref]$r) | Out-Null
                $script:rect = [pscustomobject]@{
                    X = $r.Left; Y = $r.Top
                    W = $r.Right - $r.Left; H = $r.Bottom - $r.Top
                }
            }
        }
        return $true
    }
    [Qa3]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
    return $script:rect
}

[Qa3]::SetProcessDPIAware() | Out-Null
Get-Process screenglass -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 800

[Qa3]::keybd_event([Qa3]::VK_ESC, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 80
[Qa3]::keybd_event([Qa3]::VK_ESC, 0, [Qa3]::KEYUP, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 300

[Qa3]::SetCursorPos(760, 420) | Out-Null
Start-Process -FilePath $exe -ArgumentList "--panel"
Start-Sleep -Seconds 5
[Qa3]::SetCursorPos(1400, 780) | Out-Null
Start-Sleep -Milliseconds 600

$proc = Get-Process screenglass | Select-Object -First 1
$rect = Get-PanelRect $proc.Id
if (-not $rect) { Write-Output "panel window not found"; exit 1 }
$scale = [math]::Round($rect.W / 420.0, 3)
Write-Output "panel rect: $($rect.X),$($rect.Y) $($rect.W)x$($rect.H) scale=$scale"

function Shot-Panel([string]$desktopName, [string]$appName) {
    $desktopPath = Join-Path $deskDir $desktopName
    Save-Shot $desktopPath
    Crop $desktopPath (Join-Path $appDir $appName) ($rect.X - 8) ($rect.Y - 8) ($rect.W + 16) ($rect.H + 16)
}

Shot-Panel "01-panel-tray.png" "panel-tray.png"

# Settings: second menu row (CSS offset 132 px from the window top).
Click ([int]($rect.X + 120 * $scale)) ([int]($rect.Y + 132 * $scale))
Shot-Panel "02-panel-settings.png" "panel-settings.png"

# Back, then the translation language list (fourth row).
Click ([int]($rect.X + 32 * $scale)) ([int]($rect.Y + 32 * $scale))
Click ([int]($rect.X + 120 * $scale)) ([int]($rect.Y + 216 * $scale))
Shot-Panel "03-panel-language.png" "panel-language.png"

# Back and close the panel, then capture the overlay.
Click ([int]($rect.X + 32 * $scale)) ([int]($rect.Y + 32 * $scale))
[Qa3]::keybd_event([Qa3]::VK_ESC, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 80
[Qa3]::keybd_event([Qa3]::VK_ESC, 0, [Qa3]::KEYUP, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 500

[Qa3]::keybd_event([Qa3]::VK_MENU, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 60
[Qa3]::keybd_event([Qa3]::VK_Q, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 90
[Qa3]::keybd_event([Qa3]::VK_Q, 0, [Qa3]::KEYUP, [UIntPtr]::Zero)
[Qa3]::keybd_event([Qa3]::VK_MENU, 0, [Qa3]::KEYUP, [UIntPtr]::Zero)
Start-Sleep -Seconds 3

$overlayShot = Join-Path $deskDir "04-overlay.png"
Save-Shot $overlayShot

# Drag a selection over the notepad-like text block.
[Qa3]::SetCursorPos(360, 250) | Out-Null
Start-Sleep -Milliseconds 250
[Qa3]::mouse_event([Qa3]::LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero)
for ($i = 1; $i -le 12; $i++) {
    [Qa3]::SetCursorPos(360 + $i * 40, 250 + $i * 14) | Out-Null
    Start-Sleep -Milliseconds 25
}
[Qa3]::mouse_event([Qa3]::LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Seconds 2

$selectionShot = Join-Path $deskDir "05-overlay-selection.png"
Save-Shot $selectionShot
Crop $selectionShot (Join-Path $appDir "overlay-selection.png") 200 150 900 560

[Qa3]::keybd_event([Qa3]::VK_ESC, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 80
[Qa3]::keybd_event([Qa3]::VK_ESC, 0, [Qa3]::KEYUP, [UIntPtr]::Zero)
Write-Output "done"
