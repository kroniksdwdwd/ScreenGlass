Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class Kb {
    [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@

# Give the desktop focus, then send Alt+Q.
[System.Windows.Forms.SendKeys]::SendWait("{ESC}")
Start-Sleep -Milliseconds 400

$VK_MENU = 0x12
$VK_Q = 0x51
$KEYUP = 0x02

[Kb]::keybd_event($VK_MENU, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 60
[Kb]::keybd_event($VK_Q, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 80
[Kb]::keybd_event($VK_Q, 0, $KEYUP, [UIntPtr]::Zero)
[Kb]::keybd_event($VK_MENU, 0, $KEYUP, [UIntPtr]::Zero)

Start-Sleep -Seconds 3

$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$shot = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height)
$g = [System.Drawing.Graphics]::FromImage($shot)
$g.CopyFromScreen($bounds.X, $bounds.Y, 0, 0, (New-Object System.Drawing.Size($bounds.Width, $bounds.Height)))
$g.Dispose()
$shot.Save("C:\Users\mihol\Desktop\ScreenGlass\qa\tmp-attachments\overlay-live.png", [System.Drawing.Imaging.ImageFormat]::Png)
$shot.Dispose()
Write-Output "captured"
