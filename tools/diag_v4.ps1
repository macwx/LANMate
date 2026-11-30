# diag: run executor and dump the full e2eTrace div content
$ErrorActionPreference = "Continue"
$ROOT  = "C:\Users\46712\WorkBuddy\lanMate"
$EXE   = "$ROOT\app\target\release\lanmate-app.exe"
$PROBE = "$ROOT\app\target\release\examples\probe_node.exe"
$LOG   = "$ROOT\tools\probe.log"
$CFG   = "$env:APPDATA\lanmate\config.json"

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class D9 { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }
"@
[D9]::SetProcessDPIAware() | Out-Null
$rootEl = [System.Windows.Automation.AutomationElement]::RootElement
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

Get-Process lanmate-app,probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
Remove-Item $LOG -ErrorAction SilentlyContinue
[System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester" }', (New-Object System.Text.UTF8Encoding($false)))
Remove-Item Env:LANMATE_NODE_ID -ErrorAction SilentlyContinue
$dropDir = "$ROOT\tools\e2e_drop_dir"
$exportDest = "$ROOT\tools\e2e_export2.txt"
Start-Process -FilePath $EXE -ArgumentList "--e2e-steps","--e2e-drop=$dropDir","--e2e-export=$exportDest"
Start-Sleep -Milliseconds 2500
$env:PROBE_KEEP_SECS = "900"; $env:PROBE_WAIT_USER = "E2E-Tester"; $env:LANMATE_NODE_ID = "probe-e2e-node"
Start-Process -FilePath $PROBE
Remove-Item Env:PROBE_KEEP_SECS -ErrorAction SilentlyContinue
Remove-Item Env:PROBE_WAIT_USER -ErrorAction SilentlyContinue
Remove-Item Env:LANMATE_NODE_ID -ErrorAction SilentlyContinue

$h = [IntPtr]::Zero
for($i=0;$i -lt 30;$i++){
    Start-Sleep -Seconds 1
    $proc = Get-Process lanmate-app -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    if($proc){ $h = $proc.MainWindowHandle; if($h -ne [IntPtr]::Zero -and $h -ne 0){ break } }
}

# dump all E2E: trace lines as they appear
for($i=0;$i -lt 75;$i++){
    Start-Sleep -Seconds 2
    $t = WindowText $h
    $lines = ($t -split "`n" | Where-Object { $_ -match "^E2E:" }) -join " | "
    if($lines){ Write-Output ("t+{0,3}s {1}" -f (($i+1)*2), $lines) }
    if($t -match "E2E:(done|ERR)"){ break }
}

Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Remove-Item $CFG -ErrorAction SilentlyContinue
Write-Output "diag finished"
