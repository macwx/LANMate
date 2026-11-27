# 通过 UIAutomation 驱动 LANMate 窗口内的按钮
# 用法: powershell -File ui_drive.ps1 -ClickText "聊天" [-Exact]
param(
    [Parameter(Mandatory=$true)][string]$ClickText,
    [switch]$Exact
)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class UIMouse {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    public const uint LEFTDOWN = 0x02, LEFTUP = 0x04;
}
"@

$proc = Get-Process -Name "lanmate-app" -ErrorAction Stop | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $proc) { Write-Error "未找到 lanmate-app 窗口"; exit 1 }
$hwnd = $proc.MainWindowHandle

$root = [System.Windows.Automation.AutomationElement]::RootElement
$cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NativeWindowHandleProperty, [int]$hwnd)
$win = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
if (-not $win) { Write-Error "UIA 未找到目标窗口"; exit 1 }

# 深度搜索含目标文本的元素（优先可 Invoke 的 button）
$all = $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$target = $null
foreach ($el in $all) {
    $n = $el.Current.Name
    if (-not $n) { continue }
    $match = if ($Exact) { $n -eq $ClickText } else { $n -like "*$ClickText*" }
    if ($match) {
        $isBtn = $el.Current.ControlType.ProgrammaticName -match "Button"
        if ($isBtn) { $target = $el; break }   # button 优先
        if (-not $target) { $target = $el }    # 记住第一个文本匹配
    }
}
if (-not $target) { Write-Error "未找到含文本『$ClickText』的元素"; exit 1 }

[UIMouse]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 400

# 尝试 InvokePattern
$inv = $null
if ($target.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$inv)) {
    $inv.Invoke()
    Write-Output "invoked: $($target.Current.Name) [$($target.Current.ControlType.ProgrammaticName)]"
    Start-Sleep -Milliseconds 800
    exit 0
}

# 回退：鼠标点击元素中心
$r = $target.Current.BoundingRectangle
if ($r.Width -le 0) { Write-Error "目标无有效矩形"; exit 1 }
$cx = [int]($r.X + $r.Width / 2); $cy = [int]($r.Y + $r.Height / 2)
[UIMouse]::SetCursorPos($cx, $cy) | Out-Null
Start-Sleep -Milliseconds 120
[UIMouse]::mouse_event([UIMouse]::LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero)
[UIMouse]::mouse_event([UIMouse]::LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
Write-Output "clicked: $($target.Current.Name) at ($cx,$cy)"
Start-Sleep -Milliseconds 800
