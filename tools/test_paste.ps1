# Test paste-to-attach: put image into clipboard, focus input, Ctrl+V, snap result
param([string]$MachineName = "", [string]$ChatBtn = "")
$ROOT = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$APP  = "$ROOT\app\target\release\lanmate-app.exe"

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class TP {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[TP]::SetProcessDPIAware() | Out-Null

Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 800
Start-Process -FilePath $APP
Start-Sleep -Seconds 5

# 0) optional: open a chat session via UIA (click machine item, then chat button)
if ($MachineName -ne "") {
    powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\ui_drive.ps1" -ClickText $MachineName | Out-Null
    Start-Sleep -Milliseconds 800
    if ($ChatBtn -ne "") {
        powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\ui_drive.ps1" -ClickText $ChatBtn | Out-Null
        Start-Sleep -Milliseconds 1200
    }
}

# 1) put a PNG into clipboard as bitmap
$png = Join-Path $env:TEMP "paste-test.png"
$src = Get-ChildItem "$ROOT\app\app\ui\emoji\qqPng\*.png" | Select-Object -First 1
$img = [System.Drawing.Image]::FromFile($src.FullName)
$bmp = New-Object System.Drawing.Bitmap($img)
$img.Dispose()
[System.Windows.Forms.Clipboard]::SetImage($bmp)
Write-Output "clipboard set from: $($src.Name)"

# 2) click into chat input area (bottom center of window)
$proc = Get-Process lanmate-app | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
$h = $proc.MainWindowHandle
[TP]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 400
$r = New-Object TP+RECT
[TP]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.Right - $r.Left; $ht = $r.Bottom - $r.Top
$cx = $r.Left + [int]($w * 0.55); $cy = $r.Top + $ht - [int]($ht * 0.09)
[TP]::SetCursorPos($cx, $cy) | Out-Null
Start-Sleep -Milliseconds 200
[TP]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero); [TP]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
Start-Sleep -Milliseconds 500

# 3) Ctrl+V
[System.Windows.Forms.SendKeys]::SendWait("^v")
Start-Sleep -Seconds 2

# 4) snap
powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName lanmate-app -OutPath "$env:TEMP\paste-attached.png"
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Write-Output "done"
