Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class Win {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
}
"@

$exe = "C:\Users\mihol\Desktop\ScreenGlass\src-tauri\target\debug\screenglass.exe"
Get-Process screenglass -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 600

[Win]::SetCursorPos(80, 90) | Out-Null
Start-Process -FilePath $exe -ArgumentList "--panel"
Start-Sleep -Seconds 4

$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$shot = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height)
$g = [System.Drawing.Graphics]::FromImage($shot)
$g.CopyFromScreen($bounds.X, $bounds.Y, 0, 0, (New-Object System.Drawing.Size($bounds.Width, $bounds.Height)))
$g.Dispose()
$shot.Save("C:\Users\mihol\Desktop\ScreenGlass\qa\tmp-attachments\panel-live.png", [System.Drawing.Imaging.ImageFormat]::Png)
$shot.Dispose()
Write-Output "screenshot saved $($bounds.Width)x$($bounds.Height)"
