# LANMate v0.7 feature E2E: install_app / uninstall / autostart.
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

Write-Output "===== LANMate v0.7 feature E2E ====="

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

# T0 executor reaches install state (implies all v0.4/v0.5/v0.6 steps before it also completed)
Check "T0 executor reached install phase" (Wait-Trace $h "E2E:at-v7-state" 240)

# T1 install: exe copied to LOCALAPPDATA + desktop & start-menu shortcuts created
Check "T1a install_app created install + both shortcuts" (Wait-Trace $h "E2E:v7-install-ok" 30)

# cross-verify on the real filesystem (do not trust trace alone)
$installExe = "$env:LOCALAPPDATA\Programs\LANMate\lanmate-app.exe"
$desktopLnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "蓝莓特 LANMate.lnk"
$startLnk   = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\蓝莓特 LANMate.lnk"
Check "T1b installed exe exists on disk" (Test-Path $installExe)
Check "T1c desktop shortcut exists on disk" (Test-Path $desktopLnk)
Check "T1d start-menu shortcut exists on disk" (Test-Path $startLnk)

# T2 autostart on
Check "T2a set_autostart(true) reflected in state" (Wait-Trace $h "E2E:v7-autostart-ok" 20)
$runVal = (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "LANMate" -ErrorAction SilentlyContinue).LANMate
Check "T2b registry Run key written and points to installed exe" ($runVal -and ($runVal -like "*Programs*LANMate*lanmate-app.exe*"))

# T3 restore: autostart back to original state
Check "T3 autostart restored to pre-test state" (Wait-Trace $h "E2E:v7-restore-ok" 20)

# T4 executor full run: last milestone done, no ERR in trace
$okDone = Wait-Trace $h "E2E:done" 30
$traceTxt = WindowText $h
if($traceTxt -match "E2E:.*ERR"){ Write-Output ("executor trace error: " + (($traceTxt -split "`n" | Where-Object { $_ -match "E2E:.*ERR" }) -join "; ")) }
Check "T4 executor completed all steps" ($okDone -and ($traceTxt -notmatch "E2E:.*ERR"))

# teardown (keep the install in place — it is the desired end state for the user)
Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$BAK="$env:APPDATA\lanmate\config.e2e_backup.json"
if(Test-Path $BAK){ Copy-Item $BAK $CFG -Force; [System.IO.File]::Delete($BAK); Write-Output "user config restored" }
else{ [System.IO.File]::Delete($CFG) }

$lines = @("===== V0.7 FEATURE E2E RESULT =====")
$lines += $script:PASS | ForEach-Object { "PASS $_" }
$lines += $script:FAIL | ForEach-Object { "FAIL $_" }
$lines += ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
$lines | Set-Content "$ROOT\tools\v07_report.txt" -Encoding utf8
Write-Output ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
