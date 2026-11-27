# 截取指定进程的主窗口并保存为 PNG（PrintWindow 方式，不依赖屏幕 DC）
# 用法: powershell -File snap.ps1 -ProcName lanmate-app -OutPath C:\path\out.png
param(
    [string]$ProcName = "lanmate-app",
    [string]$OutPath = "$env:TEMP\snap.png"
)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Win32Snap {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
# 关键：必须在 Add-Type 定义类型之后再调用（且在首次任何窗口 API 之前）。
# 若进程 DPI-unaware，GetWindowRect 返回 DPI 虚拟化后的缩小尺寸，
# 而 PrintWindow(PW_RENDERFULLCONTENT) 输出物理像素内容 → 位图偏小、右侧/底部被裁
[Win32Snap]::SetProcessDPIAware() | Out-Null
$proc = Get-Process -Name $ProcName -ErrorAction Stop | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $proc) { Write-Error "未找到 $ProcName 的可见主窗口"; exit 1 }
$hwnd = $proc.MainWindowHandle

$rect = New-Object Win32Snap+RECT
[Win32Snap]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
if ($w -le 0 -or $h -le 0) { Write-Error "窗口尺寸异常: ${w}x${h}"; exit 1 }

$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
# PW_RENDERFULLCONTENT (2)：抓取 DWM 合成内容（WebView2/DirectComposition 窗口必需）
$ok = [Win32Snap]::PrintWindow($hwnd, $hdc, 2)
$g.ReleaseHdc($hdc)
$g.Dispose()
if (-not $ok) { $bmp.Dispose(); Write-Error "PrintWindow 调用失败"; exit 1 }

$dir = Split-Path $OutPath -Parent
if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
$bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Output "saved: $OutPath ($w x $h)"
