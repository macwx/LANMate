# LANMate v0.5 feature E2E: subnet scan / net diag (ping+port) / quick dirs / notes.
# One headless phase (injected executor) asserting per-feature trace milestones.
$ErrorActionPreference = "Continue"
$ROOT  = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$EXE   = "$ROOT\app\target\release\lanmate-app.exe"
$PROBE = "$ROOT\app\target\release\examples\probe_node.exe"
$LOG   = "$ROOT\tools\probe.log"
$CFG   = "$env:APPDATA\lanmate\config.json"
$NOTES = "$env:APPDATA\lanmate\notes.json"
$script:PASS = @(); $script:FAIL = @()
function Check($name,$cond){ if($cond){$script:PASS+=$name;Write-Output "[PASS] $name"}else{$script:FAIL+=$name;Write-Output "[FAIL] $name"} }
function ReadProbeLog { if(Test-Path $LOG){ [System.IO.File]::ReadAllText($LOG, [System.Text.Encoding]::UTF8) } else { "" } }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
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
# poll until WindowText matches pattern (UIA tree walk itself takes ~0.5-1s per call)
function Wait-Trace($hwnd,$pattern,$tries){
    for($i=0;$i -lt $tries;$i++){
        $t = WindowText $hwnd
        if($t -match $pattern){ return $true }
        Start-Sleep -Milliseconds 800
    }
    return $false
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
    $env:PROBE_KEEP_SECS = "900"
    $env:PROBE_WAIT_USER = "E2E-Tester"
    $env:LANMATE_NODE_ID = "probe-e2e-node"
    Start-Process -FilePath $PROBE
    [Environment]::SetEnvironmentVariable("PROBE_KEEP_SECS", $null)
    [Environment]::SetEnvironmentVariable("PROBE_WAIT_USER", $null)
    [Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
    return Wait-AppWindow
}
function EnsureProbeSeen($hwnd){
    for($i=0;$i -lt 8;$i++){
        if((WindowText $hwnd) -match "测试-悟空"){ return $true }
        Start-Sleep -Seconds 2
    }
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

Write-Output "===== LANMate v0.5 feature E2E ====="

# clean E2E leftovers from previous runs (keep real data intact)
if(Test-Path $NOTES){
    try{
        $j = Get-Content $NOTES -Raw -Encoding utf8 | ConvertFrom-Json
        $kept = @($j | Where-Object { $_.text -ne "E2E便签测试" })
        if($kept.Count -ne @($j).Count){
            [System.IO.File]::WriteAllText($NOTES, ($kept | ConvertTo-Json), (New-Object System.Text.UTF8Encoding($false)))
            Write-Output "removed stale E2E notes"
        }
    }catch{ Write-Output "notes.json parse skip" }
}

$h = Start-Both @("--e2e-steps")
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window"; Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force; exit 1 }
[void](EnsureProbeSeen $h)

# T0 executor reached tools page (implies all v0.4 steps before it also completed)
Check "T0 executor reached tools page" (Wait-Trace $h "E2E:at-tools" 240)

# T1 ping loopback via real system ping (GBK-decoded output contains TTL)
Check "T1 net_ping 127.0.0.1 returns TTL output" (Wait-Trace $h "E2E:v5-ping-ok" 20)

# T2 port check: own file station port 43112 must be open
Check "T2 net_port_check 43112 open" (Wait-Trace $h "E2E:v5-port-ok" 20)

# T3 quick dirs: add C:\Windows via real config persistence
Check "T3 quick_dirs set+get persisted" (Wait-Trace $h "E2E:v5-dirs-ok" 20)
$okCfg=$false
for($i=0;$i -lt 15;$i++){
    if(Test-Path $CFG){
        $c=[System.IO.File]::ReadAllText($CFG, [System.Text.Encoding]::UTF8)
        if($c -match "quick_dirs" -and $c -match "C:\\\\Windows"){ $okCfg=$true; break }
    }
    Start-Sleep -Seconds 2
}
Check "T3b quick_dirs written to config.json" $okCfg

# T4 subnet scan: own IP found with lanmate flag (up to 4 min for slow NICs)
Check "T4 subnet scan detects self as LANMate host" (Wait-Trace $h "E2E:v5-scan-ok" 120)

# T5 notes: add -> render -> delete via real notes.json
Check "T5a note added and rendered" (Wait-Trace $h "E2E:at-notes" 20)
Check "T5b note deleted (cleanup verified)" (Wait-Trace $h "E2E:v5-notes-ok" 20)

# T6 notes.json / config leftovers cleaned by executor
$okClean=$true
if(Test-Path $NOTES){
    try{
        $c=[System.IO.File]::ReadAllText($NOTES, [System.Text.Encoding]::UTF8)
        if($c -match "E2E便签测试"){ $okClean=$false }
    }catch{}
}
Check "T6 notes.json has no E2E leftovers" $okClean

# T7 executor full run: last milestone done, no ERR in trace
$okDone = Wait-Trace $h "E2E:done" 60
$traceTxt = WindowText $h
if($traceTxt -match "E2E:.*ERR"){ Write-Output ("executor trace error: " + (($traceTxt -split "`n" | Where-Object { $_ -match "E2E:.*ERR" }) -join "; ")) }
Check "T7 executor completed all steps" ($okDone -and ($traceTxt -notmatch "E2E:.*ERR"))

# teardown
Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$BAK="$env:APPDATA\lanmate\config.e2e_backup.json"
if(Test-Path $BAK){ Copy-Item $BAK $CFG -Force; [System.IO.File]::Delete($BAK); Write-Output "user config restored" }
else{ [System.IO.File]::Delete($CFG) }

$lines = @("===== V0.5 FEATURE E2E RESULT =====")
$lines += $script:PASS | ForEach-Object { "PASS $_" }
$lines += $script:FAIL | ForEach-Object { "FAIL $_" }
$lines += ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
$lines | Set-Content "$ROOT\tools\v05_report.txt" -Encoding utf8
Write-Output ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
