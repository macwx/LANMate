# Asset overview feature test: local card + probe asset query full path
$ROOT  = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$EXE   = "$ROOT\app\target\release\lanmate-app.exe"
$PROBE = "$ROOT\app\target\release\examples\probe_node.exe"
$LOG   = "$ROOT\tools\probe.log"
$CFG   = "$env:APPDATA\lanmate\config.json"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class A6 {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
}
"@
[A6]::SetProcessDPIAware() | Out-Null
$rootEl = [System.Windows.Automation.AutomationElement]::RootElement
function Get-AppProc { Get-Process lanmate-app -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
function WindowText($hwnd){
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NativeWindowHandleProperty, [int]$hwnd)
    $win = $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    if(-not $win){ return "" }
    ($win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
        ForEach-Object { $_.Current.Name }) -join "`n"
}
function ClickText($hwnd,$text,$retries=4){
    for($r=0;$r -lt $retries;$r++){
        $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NativeWindowHandleProperty, [int]$hwnd)
        $win = $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
        if($win){
            $target=$null
            foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
                $n=$el.Current.Name; if(-not $n){continue}
                if($n -like "*$text*"){
                    if($el.Current.ControlType.ProgrammaticName -match "Button"){$target=$el;break}
                    if(-not $target){$target=$el}
                }
            }
            if($target){
                [A6]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 250
                $rr=$target.Current.BoundingRectangle
                if($rr.Width -gt 0){
                    [A6]::SetCursorPos([int]($rr.X+$rr.Width/2),[int]($rr.Y+$rr.Height/2)) | Out-Null
                    Start-Sleep -Milliseconds 150
                    [A6]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[A6]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
                    Start-Sleep -Milliseconds 900
                    return $true
                }
            }
        }
        Start-Sleep -Milliseconds 1000
    }
    Write-Output "click MISS: $text"
    return $false
}
$SHOTS="$ROOT\tools\e2e_shots"
Get-Process lanmate-app,probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
[System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester" }', (New-Object System.Text.UTF8Encoding($false)))
Remove-Item Env:LANMATE_NODE_ID -ErrorAction SilentlyContinue
Start-Process -FilePath $EXE
Start-Sleep -Seconds 8
$env:PROBE_KEEP_SECS = "120"
$env:PROBE_WAIT_USER = "E2E-Tester"
$env:LANMATE_NODE_ID = "probe-e2e-node"
Start-Process -FilePath $PROBE
$h = [IntPtr]::Zero
for($i=0;$i -lt 20;$i++){ Start-Sleep -Seconds 1; $p = Get-AppProc; if($p){ $h = $p.MainWindowHandle; if($h -ne [IntPtr]::Zero){ break } } }

# navigate to assets page
ClickText $h "资产概览" | Out-Null
Start-Sleep -Seconds 2
$ok = $false
for($i=0;$i -lt 8;$i++){ $t=WindowText $h; if(($t -match "本机 ·") -and ($t -match "操作系统")){$ok=$true;break}; Start-Sleep -Seconds 1 }
Write-Output "A1 local card renders with real data: $ok"
powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName lanmate-app -OutPath "$SHOTS\v12-assets.png" 2>&1 | Out-Null

# open probe asset modal
ClickText $h "查看资产" | Out-Null
$ok2 = $false
for($i=0;$i -lt 10;$i++){ Start-Sleep -Seconds 1; $t=WindowText $h; if(($t -match "资产详情 · 测试-悟空") -and ($t -match "LanMate 版本")){$ok2=$true;break} }
Write-Output "A2 probe asset modal via AssetQuery/AssetReport: $ok2"
powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName lanmate-app -OutPath "$SHOTS\v13-asset-modal.png" 2>&1 | Out-Null

# close modal, machine detail button check
ClickText $h "资产概览" | Out-Null
Start-Sleep -Milliseconds 800
Get-Process probe_node,lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Remove-Item $CFG -ErrorAction SilentlyContinue
if($ok -and $ok2){ Write-Output "ASSET-TEST: ALL PASS" } else { Write-Output "ASSET-TEST: FAIL" }
