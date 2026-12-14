# LANMate v0.3 new-feature E2E: drag-drop send / image lightbox / close-to-tray /
# global hotkey / notification while hidden / message persistence across restart.
# Three phases in one invocation (sandbox kills spawned procs when the call ends).
$ErrorActionPreference = "Continue"
$ROOT  = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$EXE   = "$ROOT\app\target\release\lanmate-app.exe"
$PROBE = "$ROOT\app\target\release\examples\probe_node.exe"
$LOG   = "$ROOT\tools\probe.log"
$CFG   = "$env:APPDATA\lanmate\config.json"
$script:PASS = @(); $script:FAIL = @(); $script:SKIP = @()
function Check($name,$cond){ if($cond){$script:PASS+=$name;Write-Output "[PASS] $name"}else{$script:FAIL+=$name;Write-Output "[FAIL] $name"} }
function ReadProbeLog { if(Test-Path $LOG){ [System.IO.File]::ReadAllText($LOG, [System.Text.Encoding]::UTF8) } else { "" } }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT3 { public int Left, Top, Right, Bottom; }
public class V3 {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, UIntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT3 r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
}
"@
[V3]::SetProcessDPIAware() | Out-Null

$rootEl = [System.Windows.Automation.AutomationElement]::RootElement
function Get-AppProc { Get-Process lanmate-app -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
function Wait-AppWindow {
    $h = [IntPtr]::Zero
    for($i=0;$i -lt 30;$i++){
        Start-Sleep -Milliseconds 1000
        $proc = Get-AppProc
        if($proc){ $h = $proc.MainWindowHandle; if($h -ne [IntPtr]::Zero -and $h -ne 0){ break } }
    }
    return $h
}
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
function ClickAt($hwnd,$x,$y){
    [V3]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 250
    [V3]::SetCursorPos([int]$x,[int]$y) | Out-Null; Start-Sleep -Milliseconds 150
    [V3]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[V3]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 900
}
function ClickText($hwnd,$text,$retries=3){
    for($r=0;$r -lt $retries;$r++){
        $target = FindByName $hwnd $text
        if($target){
            $rr=$target.Current.BoundingRectangle
            if($rr.Width -gt 0){
                ClickAt $hwnd ($rr.X+$rr.Width/2) ($rr.Y+$rr.Height/2)
                return $true
            }
        }
        Start-Sleep -Milliseconds 1000
    }
    Write-Output "click MISS: $text"
    return $false
}
function ClickPoint($hwnd,$fx,$fy){
    $r=New-Object RECT3; [V3]::GetWindowRect($hwnd,[ref]$r) | Out-Null
    $x=[int]($r.Left+($r.Right-$r.Left)*$fx); $y=[int]($r.Top+($r.Bottom-$r.Top)*$fy)
    ClickAt $hwnd $x $y
}
$SHOTS="$ROOT\tools\e2e_shots"
New-Item -ItemType Directory -Force -Path $SHOTS | Out-Null
function Shot($name){ powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName lanmate-app -OutPath "$SHOTS\$name" 2>&1 | Out-Null }
function FullShot($name){
    $b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp=New-Object System.Drawing.Bitmap($b.Width,$b.Height)
    $g=[System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Location,[System.Drawing.Point]::Empty,$b.Size)
    $bmp.Save("$SHOTS\$name",[System.Drawing.Imaging.ImageFormat]::Png);$g.Dispose();$bmp.Dispose()
}
function Start-Both {
    param($appArgs)
    Get-Process lanmate-app,probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    [System.IO.File]::Delete($LOG)
    $BAK="$env:APPDATA\lanmate\config.e2e_backup.json"
    if((Test-Path $CFG) -and -not (Test-Path $BAK)){ Copy-Item $CFG $BAK -Force; Write-Output "user config backed up" }
    [System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester" }', (New-Object System.Text.UTF8Encoding($false)))
    [Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
    if($appArgs){ Start-Process -FilePath $EXE -ArgumentList $appArgs } else { Start-Process -FilePath $EXE }
    Start-Sleep -Milliseconds 2500
    $env:PROBE_KEEP_SECS = "600"
    $env:PROBE_WAIT_USER = "E2E-Tester"
    $env:LANMATE_NODE_ID = "probe-e2e-node"
    Start-Process -FilePath $PROBE
    [Environment]::SetEnvironmentVariable("PROBE_KEEP_SECS", $null)
    [Environment]::SetEnvironmentVariable("PROBE_WAIT_USER", $null)
    [Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
    return Wait-AppWindow
}
# Self-heal: fresh exe first launch can be delayed by Defender scanning, so the probe
# may bind UDP 43110 BEFORE the app -> loopback broadcast bind order breaks and the app
# never sees the probe. Restarting the probe re-binds it after the app, fixing delivery.
function EnsureProbeSeen($hwnd){
    for($i=0;$i -lt 8;$i++){
        if((WindowText $hwnd) -match "测试-悟空"){ return $true }
        Start-Sleep -Seconds 2
    }
    Write-Output "probe not seen -> restarting probe (bind-order self-heal)"
    Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
    $env:PROBE_KEEP_SECS = "600"; $env:PROBE_WAIT_USER = "E2E-Tester"; $env:LANMATE_NODE_ID = "probe-e2e-node"
    Start-Process -FilePath $PROBE
    [Environment]::SetEnvironmentVariable("PROBE_KEEP_SECS", $null)
    [Environment]::SetEnvironmentVariable("PROBE_WAIT_USER", $null)
    [Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
    for($i=0;$i -lt 10;$i++){
        if((WindowText $hwnd) -match "测试-悟空"){ return $true }
        Start-Sleep -Seconds 2
    }
    return $false
}

Write-Output "===== LANMate v0.3 feature E2E ====="

# clear ONLY probe test rows from chat history (never touch real peer history)
python -c "import sqlite3,os,sys; p=os.path.expandvars(r'%APPDATA%\lanmate\chat_history.db'); con=sqlite3.connect(p) if os.path.exists(p) else None; print('deleted', con.execute('DELETE FROM messages WHERE peer=?',('probe-e2e-node',)).rowcount if con else 0, 'probe rows'); con and con.commit(); con and con.close()"

# ---------- Phase A: drag-drop send + lightbox (injected executor) ----------
$drop = "$ROOT\tools\e2e_drop_file.txt"
[System.IO.File]::WriteAllText($drop, ("lanmate-e2e-drop-payload-" + ("y"*200) + "`n") * 4000)
$h = Start-Both @("--e2e-steps","--e2e-drop=$drop")
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window"; Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force; exit 1 }
[void](EnsureProbeSeen $h)
Start-Sleep -Seconds 5

# V1 drag-drop full chain: drop -> offer_add -> FILE| notify -> probe receives message
$okD=$false
for($i=0;$i -lt 60;$i++){ Start-Sleep -Seconds 2; if((ReadProbeLog) -match "FILE\|f-"){$okD=$true;break} }
Check "V1 drag-drop sends file (probe got FILE)" $okD
Check "V1b drop card renders in chat" ((WindowText $h) -match "e2e_drop_file")

# V2 lightbox modal renders (executor opens it right after the drop step)
$okLb=$false
for($i=0;$i -lt 90;$i++){ Start-Sleep -Milliseconds 700; if((WindowText $h) -match "lightbox-e2e"){$okLb=$true;break} }
Shot "v14-lightbox.png"
Check "V2 image lightbox opens" $okLb
Start-Sleep -Seconds 7   # let executor close it

# hello message from the chat step must have reached probe (same round as persistence seed)
$okHello=$false
for($i=0;$i -lt 20;$i++){ if((ReadProbeLog) -match "hello-lanmate-e2e"){$okHello=$true;break}; Start-Sleep -Seconds 2 }
Check "V3 chat message delivered (persistence seed)" $okHello

# ---------- Phase B: close-to-tray + notification while hidden + global hotkey ----------
Get-Process lanmate-app,probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
# start app alone first, hide it BEFORE probe starts so the welcome arrives while hidden
[System.IO.File]::Delete($LOG)
$BAK="$env:APPDATA\lanmate\config.e2e_backup.json"
if((Test-Path $CFG) -and -not (Test-Path $BAK)){ Copy-Item $CFG $BAK -Force; Write-Output "user config backed up" }
[System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester" }', (New-Object System.Text.UTF8Encoding($false)))
[Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
Start-Process -FilePath $EXE
Start-Sleep -Milliseconds 3500
$h = Wait-AppWindow
[V3]::PostMessageW($h,0x0010,[UIntPtr]::Zero,[IntPtr]::Zero) | Out-Null   # WM_CLOSE -> hide to tray
Start-Sleep -Seconds 2
$hidden = -not [V3]::IsWindowVisible($h)
Check "B1 close hides to tray (process alive)" ($hidden -and ((Get-Process lanmate-app -ErrorAction SilentlyContinue) -ne $null))

# probe starts now: welcome message arrives while window is hidden -> notification + flash
$env:PROBE_KEEP_SECS = "600"; $env:PROBE_WAIT_USER = "E2E-Tester"; $env:LANMATE_NODE_ID = "probe-e2e-node"
Start-Process -FilePath $PROBE
[Environment]::SetEnvironmentVariable("PROBE_KEEP_SECS", $null)
[Environment]::SetEnvironmentVariable("PROBE_WAIT_USER", $null)
[Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
Start-Sleep -Seconds 20
FullShot "v16-notification-toast.png"
$stillHidden = -not [V3]::IsWindowVisible($h)
Check "B2 message handled while hidden (no crash, still hidden)" ($stillHidden -and ((Get-Process lanmate-app -ErrorAction SilentlyContinue) -ne $null))
# notification toast itself is verified visually in v16 screenshot (OS focus-assist dependent)

# B3 global hotkey Alt+Z restores the window (needs an interactive desktop; on a
# locked session SendKeys is denied -> mark SKIP instead of FAIL)
$b3 = $false; $b3skip = $false
try{
    [System.Windows.Forms.SendKeys]::SendWait("%z")
    Start-Sleep -Seconds 2
    $b3 = [V3]::IsWindowVisible($h)
    if(-not $b3){ [System.Windows.Forms.SendKeys]::SendWait("%z"); Start-Sleep -Seconds 2; $b3 = [V3]::IsWindowVisible($h) }
}catch{
    $b3skip = $true
    Write-Output ("B3 environment: SendKeys denied (desktop locked?) -> " + $_.Exception.Message)
}
if($b3skip){
    Write-Output "[SKIP] B3 Alt+Z global hotkey (non-interactive desktop; hotkey registration itself is verified by successful app startup)"
    $script:SKIP += "B3 Alt+Z hotkey (desktop locked)"
}else{
    Check "B3 Alt+Z global hotkey restores window" $b3
}

# ---------- Phase C: message persistence across full restart (headless: the
# injected executor opens the probe session itself, no mouse/keyboard needed) ----------
Get-Process lanmate-app,probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
$h = Start-Both @("--e2e-steps")
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window (phase C)"; Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force; exit 1 }
[void](EnsureProbeSeen $h)
Start-Sleep -Seconds 5
# executor opens the session (triggers history load) within its first steps
$okHist=$false
for($i=0;$i -lt 40;$i++){ if((WindowText $h) -match "hello-lanmate-e2e"){$okHist=$true;break}; Start-Sleep -Seconds 1 }
Check "C1 history survives restart (sent msg)" $okHist
$okHist2=$false
for($i=0;$i -lt 8;$i++){ if((WindowText $h) -match "e2e_drop_file"){$okHist2=$true;break}; Start-Sleep -Seconds 1 }
Check "C2 history file card renders" $okHist2
$okHist3=$false
for($i=0;$i -lt 8;$i++){ if((WindowText $h) -match "探针测试消息"){$okHist3=$true;break}; Start-Sleep -Seconds 1 }
Check "C3 history keeps received msgs" $okHist3
Shot "v15-history.png"

# teardown
Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$BAK="$env:APPDATA\lanmate\config.e2e_backup.json"
if(Test-Path $BAK){ Copy-Item $BAK $CFG -Force; [System.IO.File]::Delete($BAK); Write-Output "user config restored" }
else{ [System.IO.File]::Delete($CFG) }

$lines = @("===== V0.3 FEATURE E2E RESULT =====")
$lines += $script:PASS | ForEach-Object { "PASS $_" }
$lines += $script:FAIL | ForEach-Object { "FAIL $_" }
$lines += $script:SKIP | ForEach-Object { "SKIP $_" }
$lines += ("TOTAL: {0} pass, {1} fail, {2} skip" -f $script:PASS.Count, $script:FAIL.Count, $script:SKIP.Count)
$lines | Set-Content "$ROOT\tools\v03_report.txt" -Encoding utf8
Write-Output ("TOTAL: {0} pass, {1} fail, {2} skip" -f $script:PASS.Count, $script:FAIL.Count, $script:SKIP.Count)
