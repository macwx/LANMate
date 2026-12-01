$ErrorActionPreference = "Continue"
$ROOT  = "C:\Users\46712\WorkBuddy\lanMate"
$EXE   = "$ROOT\app\target\release\lanmate-app.exe"
$PROBE = "$ROOT\app\target\release\examples\probe_node.exe"
$CFG   = "$env:APPDATA\lanmate\config.json"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$rootEl = [System.Windows.Automation.AutomationElement]::RootElement
function WindowText($hwnd){
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NativeWindowHandleProperty, [int]$hwnd)
    $win = $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    if(-not $win){ return "" }
    ($win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
        ForEach-Object { $_.Current.Name }) -join "`n"
}
Get-Process lanmate-app,probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
[System.IO.File]::Delete($CFG)
[System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester" }', (New-Object System.Text.UTF8Encoding($false)))
Start-Process -FilePath $EXE -ArgumentList "--e2e-steps"
Start-Sleep -Milliseconds 2500
$env:PROBE_KEEP_SECS = "900"; $env:PROBE_WAIT_USER = "E2E-Tester"; $env:LANMATE_NODE_ID = "probe-e2e-node"
Start-Process -FilePath $PROBE
[Environment]::SetEnvironmentVariable("PROBE_KEEP_SECS", $null)
[Environment]::SetEnvironmentVariable("PROBE_WAIT_USER", $null)
[Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
$h = [IntPtr]::Zero
for($i=0;$i -lt 30;$i++){
    Start-Sleep -Seconds 1
    $proc = Get-Process lanmate-app -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    if($proc){ $h = $proc.MainWindowHandle; if($h -ne 0){ break } }
}
$ok=$false
for($i=0;$i -lt 150;$i++){ if((WindowText $h) -match "E2E:done"){$ok=$true;break}; Start-Sleep -Seconds 2 }
Write-Output "done-trace: $ok"
$t = WindowText $h
[System.IO.File]::WriteAllText("$ROOT\tools\diag_r2d_text.txt", $t, (New-Object System.Text.UTF8Encoding($false)))
Write-Output ("has phrase: " + ($t -match "E2E测试短语"))
Write-Output ("has undefined-line: " + ($t -match "(?m)^undefined\s*$"))
Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
[System.IO.File]::Delete($CFG)
