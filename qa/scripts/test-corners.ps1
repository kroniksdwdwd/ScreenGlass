Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class Win2 {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@

$exe = "C:\Users\mihol\Desktop\ScreenGlass\src-tauri\target\debug\screenglass.exe"
Get-Process screenglass -ErrorAction SilentlyContinue | Stop-Process -Force
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 800

# White background window so transparency is easy to judge.
Start-Process notepad
Start-Sleep -Seconds 2
$np = Get-Process notepad | Select-Object -First 1
[Win2]::SetForegroundWindow($np.MainWindowHandle) | Out-Null
Start-Sleep -Milliseconds 300

[Win2]::SetCursorPos(320, 180) | Out-Null
Start-Process -FilePath $exe -ArgumentList "--panel"
Start-Sleep -Seconds 4

$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$shot = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height)
$g = [System.Drawing.Graphics]::FromImage($shot)
$g.CopyFromScreen($bounds.X, $bounds.Y, 0, 0, (New-Object System.Drawing.Size($bounds.Width, $bounds.Height)))
$g.Dispose()
$shot.Save("C:\Users\mihol\Desktop\ScreenGlass\qa\tmp-attachments\corners-test.png", [System.Drawing.Imaging.ImageFormat]::Png)

# Sample the four window corners (panel is placed at the cursor, 420x620).
foreach ($pt in @(@(322, 182), @(738, 182), @(322, 798), @(738, 798))) {
    $c = $shot.GetPixel($pt[0], $pt[1])
    Write-Output "corner $($pt[0]),$($pt[1]) = $($c.R),$($c.G),$($c.B)"
}
$shot.Dispose()
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
Write-Output "done"
