# LANMate README 截图一条龙：--demo --page=xxx 启动 → 每页一个实例 → PrintWindow 截图
$ErrorActionPreference = "Continue"
$ROOT = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$APP  = "$ROOT\app\target\release\lanmate-app.exe"
$SHOT = "$ROOT\docs\screenshots"
New-Item -ItemType Directory -Path $SHOT -Force | Out-Null

Add-Type @"
using System;
using System.Runtime.InteropServices;
public class WinResize {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int x, int y, int w, int h, bool repaint);
}
"@
[WinResize]::SetProcessDPIAware() | Out-Null

function Snap($name) {
    powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName lanmate-app -OutPath "$SHOT\$name" 2>&1 | Select-String "saved|错误|异常" | ForEach-Object { "  [snap] $_" }
}

$pages = @(
    @{arg="";            file="01-devices.png"},
    @{arg="--page=chat"; file="02-chat.png"},
    @{arg="--page=emoji";file="03-emoji.png"},
    @{arg="--page=files";file="04-others-files.png"},
    @{arg="--page=transfers"; file="05-transfers.png"},
    @{arg="--page=settings";  file="06-settings.png"}
)

foreach ($p in $pages) {
    Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 800
    if ($p.arg) { Start-Process -FilePath $APP -ArgumentList "--demo",$p.arg }
    else        { Start-Process -FilePath $APP -ArgumentList "--demo" }
    Start-Sleep -Seconds 5
    # 加高窗口让底部输入区可见
    $proc = Get-Process lanmate-app -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    if ($proc) { [WinResize]::MoveWindow($proc.MainWindowHandle, 30, 30, 1440, 960, $true) | Out-Null; Start-Sleep -Milliseconds 1200 }
    # 输出页面内 DIAG 诊断（bridge.js 会把 vw/win/chat-input 状态写进标题）
    if ($proc) { Write-Output ("  [diag] {0}: {1}" -f $p.file, $proc.MainWindowTitle) }
    Snap $p.file
}
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Write-Output "=== 截图完成 ==="
Get-ChildItem $SHOT -Filter "0*.png" | ForEach-Object { "{0}  {1}KB" -f $_.Name, [math]::Round($_.Length/1KB) }
