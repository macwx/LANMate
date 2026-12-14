# LANMate v0.4 new-feature E2E: notice broadcast / status+signature / quick phrases /
# chat export / mass image send / folder drag-drop (auto zip).
# One phase (injected executor) + one restart round for persistence of identity config.
$ErrorActionPreference = "Continue"
$ROOT  = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$EXE   = "$ROOT\app\target\release\lanmate-app.exe"
$PROBE = "$ROOT\app\target\release\examples\probe_node.exe"
$LOG   = "$ROOT\tools\probe.log"
$CFG   = "$env:APPDATA\lanmate\config.json"
$script:PASS = @(); $script:FAIL = @()
function Check($name,$cond){ if($cond){$script:PASS+=$name;Write-Output "[PASS] $name"}else{$script:FAIL+=$name;Write-Output "[FAIL] $name"} }
function ReadProbeLog { if(Test-Path $LOG){ [System.IO.File]::ReadAllText($LOG, [System.Text.Encoding]::UTF8) } else { "" } }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT4 { public int Left, Top, Right, Bottom; }
public class V4 {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT4 r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
}
"@
[V4]::SetProcessDPIAware() | Out-Null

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
function ClickAt($hwnd,$x,$y){
    [V4]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 250
    [V4]::SetCursorPos([int]$x,[int]$y) | Out-Null; Start-Sleep -Milliseconds 150
    [V4]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[V4]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 900
}
function ClickText($hwnd,$text,$retries=3){
    for($r=0;$r -lt $retries;$r++){
        $win = Get-AppWin $hwnd
        if($win){
            foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
                $n=$el.Current.Name; if(-not $n){continue}
                if($n -like "*$text*"){
                    $rr=$el.Current.BoundingRectangle
                    if($rr.Width -gt 0){ ClickAt $hwnd ($rr.X+$rr.Width/2) ($rr.Y+$rr.Height/2); return $true }
                }
            }
        }
        Start-Sleep -Milliseconds 1000
    }
    Write-Output "click MISS: $text"
    return $false
}
function ClickPoint($hwnd,$fx,$fy){
    $r=New-Object RECT4; [V4]::GetWindowRect($hwnd,[ref]$r) | Out-Null
    $x=[int]($r.Left+($r.Right-$r.Left)*$fx); $y=[int]($r.Top+($r.Bottom-$r.Top)*$fy)
    ClickAt $hwnd $x $y
}
$SHOTS="$ROOT\tools\e2e_shots"
New-Item -ItemType Directory -Force -Path $SHOTS | Out-Null
function Shot($name){ powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName lanmate-app -OutPath "$SHOTS\$name" 2>&1 | Out-Null }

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
    $env:PROBE_KEEP_SECS = "900"
    $env:PROBE_WAIT_USER = "E2E-Tester"
    $env:LANMATE_NODE_ID = "probe-e2e-node"
    Start-Process -FilePath $PROBE
    [Environment]::SetEnvironmentVariable("PROBE_KEEP_SECS", $null)
    [Environment]::SetEnvironmentVariable("PROBE_WAIT_USER", $null)
    [Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
    return Wait-AppWindow
}
# Bind-order self-heal: fresh exe launch can be delayed by Defender; probe may bind UDP
# BEFORE the app -> loopback broadcast breaks. Restarting probe re-binds it after the app.
function EnsureProbeSeen($hwnd){
    for($i=0;$i -lt 8;$i++){
        if((WindowText $hwnd) -match "测试-悟空"){ return $true }
        Start-Sleep -Seconds 2
    }
    Write-Output "probe not seen -> restarting probe (bind-order self-heal)"
    Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
    $env:PROBE_KEEP_SECS = "900"; $env:PROBE_WAIT_USER = "E2E-Tester"; $env:LANMATE_NODE_ID = "probe-e2e-node"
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

Write-Output "===== LANMate v0.4 feature E2E ====="

# clear ONLY probe test rows from chat history (never touch real peer history)
python -c "import sqlite3,os; p=os.path.expandvars(r'%APPDATA%\lanmate\chat_history.db'); con=sqlite3.connect(p) if os.path.exists(p) else None; print('deleted', con.execute('DELETE FROM messages WHERE peer=?',('probe-e2e-node',)).rowcount if con else 0, 'probe rows'); con and con.commit(); con and con.close()"

# fixtures: drop dir with nested content; export dest
$dropDir = "$ROOT\tools\e2e_drop_dir"
Remove-Item $dropDir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$dropDir\nested" | Out-Null
[System.IO.File]::WriteAllText("$dropDir\readme.txt", "lanmate folder transfer e2e")
[System.IO.File]::WriteAllText("$dropDir\nested\deep.txt", "nested file content")
$exportDest = "$ROOT\tools\e2e_export.txt"
[System.IO.File]::Delete($exportDest)

$h = Start-Both @("--e2e-steps","--e2e-drop=$dropDir","--e2e-export=$exportDest")
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window"; Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force; exit 1 }
[void](EnsureProbeSeen $h)
Start-Sleep -Seconds 5

# N1 folder drag-drop: dir -> zip -> FILE| -> probe receives (zip name in log)
$okDir=$false
for($i=0;$i -lt 60;$i++){ Start-Sleep -Seconds 2; if((ReadProbeLog) -match "FILE\|f-[^|]+\|e2e_drop_dir[^\s]*\.zip"){$okDir=$true;break} }
Check "N1 folder drop auto-zips and sends (probe got FILE zip)" $okDir
Check "N1b zip card renders in chat" ((WindowText $h) -match "\.zip")

# N2 notice broadcast: app -> probe (executor step) AND probe -> app (startup notice)
$okNoticeOut=$false
for($i=0;$i -lt 40;$i++){ if((ReadProbeLog) -match "\[notice\] 收到公告（E2E-Tester）：E2E 公告广播测试"){$okNoticeOut=$true;break}; Start-Sleep -Seconds 2 }
Check "N2 app notice reaches probe" $okNoticeOut
$okNoticeIn=$false
for($i=0;$i -lt 15;$i++){ if((WindowText $h) -match "发布公告"){$okNoticeIn=$true;break}; Start-Sleep -Seconds 1 }
Check "N2b probe notice renders pinned bar in app" $okNoticeIn
Shot "v18-notice-bar.png"

# N3 quick phrase saved config + sent to probe via real send path
$okPhrase=$false
for($i=0;$i -lt 40;$i++){ if((ReadProbeLog) -match "E2E测试短语"){$okPhrase=$true;break}; Start-Sleep -Seconds 2 }
Check "N3 quick phrase sent via real path" $okPhrase

# N4 mass image: executor mass-mode IMG pipeline (attach bar renames the file to "截图 ...")
$okImg=$false
for($i=0;$i -lt 40;$i++){ if((ReadProbeLog) -match "IMG\|f-[^|]+\|[^|]+\.png\|\d+"){$okImg=$true;break}; Start-Sleep -Seconds 2 }
Check "N4 mass image send (probe got IMG)" $okImg

# N5 chat export: file written with expected content
$okExp=$false
for($i=0;$i -lt 30;$i++){
    if(Test-Path $exportDest){
        $c=[System.IO.File]::ReadAllText($exportDest, [System.Text.Encoding]::UTF8)
        if(($c -match "LANMate 聊天记录") -and ($c -match "hello-lanmate-e2e")){ $okExp=$true; break }
    }
    Start-Sleep -Seconds 2
}
Check "N5 chat export file content correct" $okExp

# N6 identity config persisted (status+signature written by executor)
$okCfg=$false
for($i=0;$i -lt 20;$i++){
    if(Test-Path $CFG){
        $c=[System.IO.File]::ReadAllText($CFG, [System.Text.Encoding]::UTF8)
        if(($c -match "E2E签名测试") -and ($c -match "busy") -and ($c -match "E2E测试短语")){ $okCfg=$true; break }
    }
    Start-Sleep -Seconds 2
}
Check "N6 status/signature/phrases persisted to config" $okCfg

# N7 executor full-run trace (trace div holds the LAST milestone, "done" = all steps passed;
# export itself is asserted by N5 file content)
$okTrace=$false
for($i=0;$i -lt 45;$i++){ if((WindowText $h) -match "E2E:done"){$okTrace=$true;break}; Start-Sleep -Seconds 2 }
$traceTxt = WindowText $h
if($traceTxt -match "E2E:.*ERR"){ Write-Output ("executor trace error: " + (($traceTxt -split "`n" | Where-Object { $_ -match "E2E:.*ERR" }) -join "; ")) }
Check "N7 executor completed all v0.4 steps" ($okTrace -and ($traceTxt -notmatch "E2E:.*ERR"))
Shot "v19-v04-final.png"

# teardown
Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$BAK="$env:APPDATA\lanmate\config.e2e_backup.json"
if(Test-Path $BAK){ Copy-Item $BAK $CFG -Force; [System.IO.File]::Delete($BAK); Write-Output "user config restored" }
else{ [System.IO.File]::Delete($CFG) }

$lines = @("===== V0.4 FEATURE E2E RESULT =====")
$lines += $script:PASS | ForEach-Object { "PASS $_" }
$lines += $script:FAIL | ForEach-Object { "FAIL $_" }
$lines += ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
$lines | Set-Content "$ROOT\tools\v04_report.txt" -Encoding utf8
Write-Output ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
