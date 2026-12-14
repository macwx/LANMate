# LANMate E2E full-feature test: probe as peer, UIA drives the app UI, asserts on
# window text / probe log / filesystem. Single invocation (sandbox kills procs after).
$ErrorActionPreference = "Continue"
$ROOT  = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$EXE   = "$ROOT\app\target\release\lanmate-app.exe"
$PROBE = "$ROOT\app\target\release\examples\probe_node.exe"
$LOG   = "$ROOT\tools\probe.log"
$RECV  = "$env:APPDATA\lanmate\received"
$CFG   = "$env:APPDATA\lanmate\config.json"
$REPORT= "$ROOT\tools\e2e_report.txt"
$script:PASS = @(); $script:FAIL = @()
function Check($name,$cond){ if($cond){$script:PASS+=$name;Write-Output "[PASS] $name"}else{$script:FAIL+=$name;Write-Output "[FAIL] $name"} }
function ReadProbeLog { if(Test-Path $LOG){ Get-Content $LOG -Raw } else { "" } }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class E2 {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[E2]::SetProcessDPIAware() | Out-Null

$rootEl = [System.Windows.Automation.AutomationElement]::RootElement
function Get-AppProc { Get-Process lanmate-app -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
function Get-AppWin($hwnd){
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NativeWindowHandleProperty, [int]$hwnd)
    $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
}
function WindowText($hwnd){
    $win = Get-AppWin $hwnd
    if(-not $win){ return "" }
    ($win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
        ForEach-Object { $_.Current.Name }) -join "`n"
}
function FindByName($hwnd,$text){
    $win = Get-AppWin $hwnd
    if(-not $win){ return $null }
    $target=$null
    foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
        $n=$el.Current.Name; if(-not $n){continue}
        if($n -like "*$text*"){
            $isBtn=$el.Current.ControlType.ProgrammaticName -match "Button"
            if($isBtn){$target=$el;break}
            if(-not $target){$target=$el}
        }
    }
    return $target
}
function ClickText($hwnd,$text,$retries=3){
    for($r=0;$r -lt $retries;$r++){
        $target = FindByName $hwnd $text
        if($target){
            [E2]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 250
            $rr=$target.Current.BoundingRectangle
            if($rr.Width -gt 0){
                # mouse click first - WebView2 buttons do not always fire JS on UIA Invoke
                [E2]::SetCursorPos([int]($rr.X+$rr.Width/2),[int]($rr.Y+$rr.Height/2)) | Out-Null
                Start-Sleep -Milliseconds 150
                [E2]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[E2]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
                Start-Sleep -Milliseconds 800
                return $true
            }
            $inv=$null
            if($target.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern,[ref]$inv)){ try{$inv.Invoke()}catch{} }
            Start-Sleep -Milliseconds 800
            return $true
        }
        Start-Sleep -Milliseconds 1000
    }
    Write-Output "click MISS: $text"
    return $false
}
function ClickPoint($hwnd,$fx,$fy){
    [E2]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 300
    $r=New-Object E2+RECT; [E2]::GetWindowRect($hwnd,[ref]$r) | Out-Null
    $x=[int]($r.Left+($r.Right-$r.Left)*$fx); $y=[int]($r.Top+($r.Bottom-$r.Top)*$fy)
    [E2]::SetCursorPos($x,$y) | Out-Null; Start-Sleep -Milliseconds 150
    [E2]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[E2]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
}
$SHOTS="$ROOT\tools\e2e_shots"
New-Item -ItemType Directory -Force -Path $SHOTS | Out-Null
function Shot($name){ powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName lanmate-app -OutPath "$SHOTS\$name" 2>&1 | Out-Null }

Write-Output "===== LANMate E2E full-feature test ====="
# ---------- 0. setup ----------
Get-Process lanmate-app,probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
Remove-Item $LOG -ErrorAction SilentlyContinue
Remove-Item "$ROOT\tools\probe_recv\*" -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$ROOT\tools\probe_recv" | Out-Null
$origCfg = $null; if(Test-Path $CFG){ $origCfg = Get-Content $CFG -Raw }
[System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester" }', (New-Object System.Text.UTF8Encoding($false)))
$df = "$ROOT\tools\e2e_dispatch_test.txt"
[System.IO.File]::WriteAllText($df, ("lanmate-e2e-dispatch-payload-" + ("x"*200) + "`n") * 9000)

# ---------- 1. start app (with e2e auto-dispatch), then probe ----------
Remove-Item Env:PROBE_KEEP_SECS -ErrorAction SilentlyContinue
Remove-Item Env:PROBE_WAIT_USER -ErrorAction SilentlyContinue
Remove-Item Env:LANMATE_NODE_ID -ErrorAction SilentlyContinue
Start-Process -FilePath $EXE -ArgumentList "--e2e-autodispatch=$df"
Start-Sleep -Milliseconds 2500
$env:PROBE_KEEP_SECS = "260"
$env:PROBE_WAIT_USER = "E2E-Tester"
$env:LANMATE_NODE_ID = "probe-e2e-node"
Start-Process -FilePath $PROBE
$h = [IntPtr]::Zero
for($i=0;$i -lt 30;$i++){
    Start-Sleep -Milliseconds 1000
    $proc = Get-AppProc
    if($proc){ $h = $proc.MainWindowHandle; if($h -ne [IntPtr]::Zero -and $h -ne 0){ break } }
}
if($h -eq [IntPtr]::Zero -or $h -eq 0){
    Write-Output "FATAL: lanmate-app window not found"
    Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    exit 1
}
Start-Sleep -Seconds 7
$text = WindowText $h
Check "F1 discovery (UDP broadcast)" ($text -match "WK-QA-PROBE")

# ---------- 2. chat send ----------
ClickText $h "聊天" | Out-Null; Start-Sleep -Milliseconds 800
$text = WindowText $h
Check "F2a probe msg arrives (session list)" ($text -match "探针测试消息")
ClickText $h "测试-悟空" | Out-Null; Start-Sleep -Milliseconds 800
$win = Get-AppWin $h
$okInput=$false
foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
    if($el.Current.ControlType.ProgrammaticName -match "Edit" -and $el.Current.Name -like "*Enter*"){
        $vp=$null
        if($el.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$vp)){
            $vp.SetValue("hello-lanmate-e2e"); $okInput=$true
        }
        break
    }
}
ClickText $h "发送" | Out-Null
$okLog=$false
for($i=0;$i -lt 8;$i++){
    Start-Sleep -Seconds 2
    if((ReadProbeLog) -match "hello-lanmate-e2e"){ $okLog=$true; break }
}
Shot "02-chat-sent.png"
Check "F2b msg delivered to probe (TCP+ack)" ($okLog -and $okInput)
$text = WindowText $h
Check "F2c message bubble renders" ($text -match "hello-lanmate-e2e")
Check "F2d session preview not undefined" ($text -notmatch "s-prev-undefined" -and ($text -match "hello-lanmate-e2e"))

# ---------- 3. file station browse + download ----------
ClickText $h "文件站" | Out-Null; Start-Sleep -Milliseconds 1000
ClickText $h "浏览他人" | Out-Null; Start-Sleep -Milliseconds 800
ClickText $h "测试-悟空" | Out-Null; Start-Sleep -Milliseconds 1200
Shot "03-fs-others.png"
$text = WindowText $h
Check "F5a file station browse others" ($text -match "1\.png")
$recvBefore = Test-Path "$RECV\1.png"
ClickText $h "下载" | Out-Null
$okRecv=$false
for($i=0;$i -lt 6;$i++){
    Start-Sleep -Seconds 2
    if(Test-Path "$RECV\1.png"){ $okRecv=$true; break }
}
Shot "04-transfers.png"
Check "F6 file download lands on disk" ((-not $recvBefore) -and $okRecv)

# ---------- 4. batch dispatch (auto via --e2e-autodispatch; AUTOPULL on probe) ----------
$okPull=$false
for($i=0;$i -lt 15;$i++){
    Start-Sleep -Seconds 2
    if((ReadProbeLog) -match "\[pull\] 自动接收完成"){ $okPull=$true; break }
}
Check "F7c probe auto-receives (AUTOPULL protocol)" $okPull
Check "F7d dispatch file verified on probe side" (Test-Path "$ROOT\tools\probe_recv\e2e_dispatch_test.txt")
ClickText $h "批量分发" | Out-Null; Start-Sleep -Milliseconds 1200
Shot "07-dispatch-progress.png"
$text = WindowText $h
Check "F7e dispatch progress shows delivered" ($text -match "已送达")

# ---------- 5. settings modal ----------
ClickText $h "设置" | Out-Null; Start-Sleep -Milliseconds 1000
Shot "08-settings.png"
$win = Get-AppWin $h
$nickVal=""
foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
    if($el.Current.ControlType.ProgrammaticName -match "Edit"){
        $vp=$null
        if($el.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$vp)){
            $v=$vp.Value
            if($v -eq "E2E-Tester"){ $nickVal=$v; break }
        }
    }
}
$text = WindowText $h
Check "F8 settings (nickname value / ports / about)" (($nickVal -eq "E2E-Tester") -and ($text -match "关于"))
ClickPoint $h 0.03 0.5
Start-Sleep -Milliseconds 600

# ---------- 6. transfers page (done tab) ----------
ClickText $h "传输管理" | Out-Null; Start-Sleep -Milliseconds 800
ClickText $h "已完成" | Out-Null; Start-Sleep -Milliseconds 800
$text = WindowText $h
Check "F9 transfer manager (done records)" ($text -match "1\.png")

# ---------- teardown ----------
Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
if($null -ne $origCfg){ [System.IO.File]::WriteAllText($CFG, $origCfg, (New-Object System.Text.UTF8Encoding($false))) } else { Remove-Item $CFG -ErrorAction SilentlyContinue }

# ---------- report ----------
$lines = @("===== E2E RESULT =====")
$lines += $script:PASS | ForEach-Object { "PASS $_" }
$lines += $script:FAIL | ForEach-Object { "FAIL $_" }
$lines += ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
$lines | Set-Content $REPORT -Encoding utf8
Write-Output ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
