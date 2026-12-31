# LANMate headless full regression (no mouse/keyboard needed - works on locked sessions).
# Sync strategy: executor writes "E2E:at-xxx" milestone traces; the script waits for each
# trace then immediately asserts the live window text (no timing races).
$ErrorActionPreference = "Continue"
$ROOT  = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$EXE   = "$ROOT\app\target\release\lanmate-app.exe"
$PROBE = "$ROOT\app\target\release\examples\probe_node.exe"
$LOG   = "$ROOT\tools\probe.log"
$CFG   = "$env:APPDATA\lanmate\config.json"
# 并排运行：设置 LANMATE_ISOLATED=1 时，用改过名的程序副本、独立的端口（45110-45115）、
# 配置目录和接收目录，不和同一台机器上别的联测抢端口、改配置。不设置时行为与原来一致。
$APP_PROC = "lanmate-app"; $PROBE_PROC = "probe_node"
if($env:LANMATE_ISOLATED){
    $APP_PROC = "lanmate-reg-app"; $PROBE_PROC = "lanmate-reg-probe"
    New-Item -ItemType Directory -Force -Path "$ROOT\tools\nv_bin","$ROOT\tools\reg_recv" | Out-Null
    Copy-Item "$ROOT\app\target\release\lanmate-app.exe" "$ROOT\tools\nv_bin\$APP_PROC.exe" -Force
    Copy-Item "$ROOT\app\target\release\examples\probe_node.exe" "$ROOT\tools\nv_bin\$PROBE_PROC.exe" -Force
    $EXE = "$ROOT\tools\nv_bin\$APP_PROC.exe"; $PROBE = "$ROOT\tools\nv_bin\$PROBE_PROC.exe"
    $env:LANMATE_UDP_PORT = "45110"; $env:LANMATE_TCP_PORT = "45111"; $env:LANMATE_HTTP_PORT = "45112"
    $env:LANMATE_CONFIG_DIR = "$ROOT\tools\reg_config"
    $env:WEBVIEW2_USER_DATA_FOLDER = "$ROOT\tools\reg_webview_run_$([DateTime]::UtcNow.Ticks)"
    $env:PROBE_HTTP_PORT = "45113"; $env:PROBE_TCP_PORT = "45115"; $env:PROBE_ROOT = $ROOT
    New-Item -ItemType Directory -Force -Path $env:LANMATE_CONFIG_DIR | Out-Null
    $CFG = "$env:LANMATE_CONFIG_DIR\config.json"
}
# 浏览器数据目录每次都是新的：把旧的清掉，别让磁盘越攒越多
Get-ChildItem "$ROOT	ools" -Directory -Filter "reg_webview_run_*" -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
$script:PASS = @(); $script:FAIL = @()
function Check($name,$cond){ if($cond){$script:PASS+=$name;Write-Output "[PASS] $name"}else{$script:FAIL+=$name;Write-Output "[FAIL] $name"} }
# 收件箱（v0.13 起）会把测试下载的 1.png 记进用户真实的聊天历史库：开跑前和结束后各清一次，只删这一条测试记录
function Clear-E2eInboxRows {
    python -c "import sqlite3,os; p=os.path.join(os.environ.get('LANMATE_CONFIG_DIR') or os.path.expandvars(r'%APPDATA%\lanmate'),'chat_history.db'); con=sqlite3.connect(p) if os.path.exists(p) else None; has=con.execute('SELECT 1 FROM sqlite_master WHERE type LIKE ? AND name=?',('table','received')).fetchone() if con else None; print('deleted', con.execute('DELETE FROM received WHERE name=? OR name LIKE ?',('1.png','1 (%')).rowcount if has else 0, 'inbox test rows'); con and con.commit(); con and con.close()"
}
function ReadProbeLog { if(Test-Path $LOG){ [System.IO.File]::ReadAllText($LOG, [System.Text.Encoding]::UTF8) } else { "" } }
function PollLog($pattern,$tries){ for($i=0;$i -lt $tries;$i++){ if((ReadProbeLog) -match $pattern){ return $true }; Start-Sleep -Seconds 2 } return $false }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class HR {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
}
"@
[HR]::SetProcessDPIAware() | Out-Null
$rootEl = [System.Windows.Automation.AutomationElement]::RootElement
function Get-AppProc { Get-Process $APP_PROC -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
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
function Wait-Trace($hwnd,$trace,$secs=90){
    for($i=0;$i -lt $secs;$i++){
        if((WindowText $hwnd) -match ("E2E:"+$trace)){ return $true }
        Start-Sleep -Milliseconds 1000
    }
    return $false
}
function Assert-At($hwnd,$trace,$pattern,$name){
    if(Wait-Trace $hwnd $trace){
        $ok=$false
        for($i=0;$i -lt 12;$i++){ if((WindowText $hwnd) -match $pattern){$ok=$true;break}; Start-Sleep -Milliseconds 600 }
        if(-not $ok){ Write-Output ("  window text at {0}: {1}" -f $trace, (((WindowText $hwnd) -split "`n" | Select-Object -First 40) -join " | ")) }
        Check $name $ok
    }else{
        Write-Output "trace MISS: $trace (executor never reached it)"
        Check $name $false
    }
}
$SHOTS="$ROOT\tools\e2e_shots"
New-Item -ItemType Directory -Force -Path $SHOTS | Out-Null
function Shot($name){ powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName $APP_PROC -OutPath "$SHOTS\$name" 2>&1 | Out-Null }

Get-Process $APP_PROC,$PROBE_PROC -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
[System.IO.File]::Delete($LOG)
$BAK = if($env:LANMATE_ISOLATED){"$CFG.bak"}else{"$env:APPDATA\lanmate\config.e2e_backup.json"}
if((Test-Path $CFG) -and -not (Test-Path $BAK)){ Copy-Item $CFG $BAK -Force; Write-Output "user config backed up" }
[System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester" }', (New-Object System.Text.UTF8Encoding($false)))
if($env:LANMATE_ISOLATED){ [System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester", "recv_dir": "' + ("$ROOT\tools\reg_recv").Replace('\','\\') + '" }', (New-Object System.Text.UTF8Encoding($false))) }
# clear ONLY probe test rows from chat history
python -c "import sqlite3,os; p=os.path.join(os.environ.get('LANMATE_CONFIG_DIR') or os.path.expandvars(r'%APPDATA%\lanmate'),'chat_history.db'); con=sqlite3.connect(p) if os.path.exists(p) else None; print('deleted', con.execute('DELETE FROM messages WHERE peer=?',('probe-e2e-node',)).rowcount if con else 0, 'probe rows'); con and con.commit(); con and con.close()"
Clear-E2eInboxRows

$dropFile = "$ROOT\tools\e2e_drop_file.txt"
[System.IO.File]::WriteAllText($dropFile, ("lanmate-e2e-drop-payload-" + ("y"*200) + "`n") * 4000)
$dispatchFile = "$ROOT\tools\e2e_dispatch_test.txt"
[System.IO.File]::WriteAllText($dispatchFile, ("lanmate-autopull-payload-" + ("z"*100) + "`n") * 7000)
$exportDest = "$ROOT\tools\e2e_export_reg.txt"
[System.IO.File]::Delete($exportDest)
if(Test-Path "$ROOT\tools\probe_recv"){Get-ChildItem "$ROOT\tools\probe_recv" | ForEach-Object { [System.IO.File]::Delete($_.FullName); if($_.PSIsContainer){ [System.IO.Directory]::Delete($_.FullName, $true) } }}

[Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
Start-Process -FilePath $EXE -ArgumentList "--e2e-steps","--e2e-autodispatch=$dispatchFile","--e2e-drop=$dropFile","--e2e-export=$exportDest"
Start-Sleep -Milliseconds 2500
$env:PROBE_KEEP_SECS = "900"; $env:PROBE_WAIT_USER = "E2E-Tester"; $env:LANMATE_NODE_ID = "probe-e2e-node"
Start-Process -FilePath $PROBE
[Environment]::SetEnvironmentVariable("PROBE_KEEP_SECS", $null)
[Environment]::SetEnvironmentVariable("PROBE_WAIT_USER", $null)
[Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)

$h = [IntPtr]::Zero
for($i=0;$i -lt 30;$i++){
    Start-Sleep -Seconds 1
    $proc = Get-AppProc
    if($proc){ $h = $proc.MainWindowHandle; if($h -ne [IntPtr]::Zero -and $h -ne 0){ break } }
}
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window"; Get-Process $PROBE_PROC -ErrorAction SilentlyContinue | Stop-Process -Force; exit 1 }

# bind-order self-heal (locked desktops cannot click; probe restart alone re-binds)
$seen=$false
for($i=0;$i -lt 8;$i++){ if((WindowText $h) -match "测试-悟空"){$seen=$true;break}; Start-Sleep -Seconds 2 }
if(-not $seen){
    Write-Output "probe not seen -> restarting probe (bind-order self-heal)"
    Get-Process $PROBE_PROC -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
    $env:PROBE_KEEP_SECS = "900"; $env:PROBE_WAIT_USER = "E2E-Tester"; $env:LANMATE_NODE_ID = "probe-e2e-node"
    Start-Process -FilePath $PROBE
    [Environment]::SetEnvironmentVariable("PROBE_KEEP_SECS", $null)
    [Environment]::SetEnvironmentVariable("PROBE_WAIT_USER", $null)
    [Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
    for($i=0;$i -lt 10;$i++){ if((WindowText $h) -match "测试-悟空"){$seen=$true;break}; Start-Sleep -Seconds 2 }
}
Check "R1 peer discovery (probe in machine list)" $seen

# ---- dispatch AUTOPULL chain (executor runs it first) ----
Check "R7b probe auto-receives AUTOPULL" (PollLog "\[pull\] 自动接收完成" 60)
Check "R7c dispatch file on probe disk" (Test-Path "$ROOT\tools\probe_recv\e2e_dispatch_test.txt")
Check "R2a probe->app message loopback verified (ACK)" (PollLog "\[3\] TCP 消息已送达并收到回执" 30)

# ---- chat + paste (trace-synced window assertions) ----
Check "R2b chat msg delivered to probe" (PollLog "hello-lanmate-e2e" 60)
Assert-At $h "at-paste" "hello-lanmate-e2e" "R2c message bubble renders"
Assert-At $h "at-paste" "将随消息一起发送" "R4 paste attach bar renders (Ctrl+V path)"

# ---- emoji panel ----
Assert-At $h "at-emoji" "QQ 经典" "R3 emoji panel opens with QQ pack"

# ---- drag-drop file ----
Check "R4b drag-drop file delivered (probe got FILE)" (PollLog "FILE\|f-[^|]+\|e2e_drop_file\.txt" 60)

# ---- file station / download / transfers / dispatch / settings ----
Assert-At $h "at-fs" "1\.png" "R5 file station shows probe shares"
Assert-At $h "at-download" "传输完成|1\.png" "R6 download completes"
Assert-At $h "at-transfers" "1\.png" "R9 transfers done list contains 1.png"
Check "R9b done record carries local path" (Wait-Trace $h "v82-path:[A-Za-z]:\\" 20)
Check "R20 inbox records the downloaded file with its path" (Wait-Trace $h "inbox-ok" 20)
Assert-At $h "at-dispatch" "已送达" "R7d dispatch page shows delivered"
Assert-At $h "at-settings" "关于" "R8 settings modal renders (about)"
Check "V18a settings has the auth_strict switch" (Wait-Trace $h "v18-strict-switch-present" 20)
Check "V18b switch is off by default" (Wait-Trace $h "v18-strict-switch-off-by-default" 10)
Check "V18c peer identity carries a verified public key" (Wait-Trace $h "v18-peer-verified" 20)
Check "V18d trust is recorded by public key" (Wait-Trace $h "v18-trust-key-ok" 20)
Check "V18e strict mode can be turned on" (Wait-Trace $h "v18-strict-on-ok" 10)
Check "V18f verified peer stays online in strict mode" (Wait-Trace $h "v18-strict-keeps-verified" 20)
Check "V18g strict mode can be turned off" (Wait-Trace $h "v18-strict-off-ok" 10)
Check "V18h untrust clears the list" (Wait-Trace $h "v18-untrust-ok" 10)
Check "V18i remark shows in machine list with original name" (Wait-Trace $h "v18b-remark-ok" 20)
Check "V18j remark is hidden when the key does not match" (Wait-Trace $h "v18b-remark-keycheck-ok" 10)
Check "V18k clearing the remark restores the peer name" (Wait-Trace $h "v18b-remark-clear-ok" 10)
Assert-At $h "at-deploy" "目标电脑" "R19 deploy page renders"
Check "R19b deploy page lists online devices" (Wait-Trace $h "deploy-targets-ok" 20)
Shot "v23-headless-final.png"

# ---- v0.4 additions ride the same run ----
Check "R10 notice broadcast reaches probe" (PollLog "\[notice\] 收到公告（E2E-Tester）" 60)
Check "R11 quick phrase via real send path" (PollLog "E2E测试短语" 60)
Check "R12 mass image send reaches probe" (PollLog "IMG\|f-[^|]+\|[^|]+\.png\|\d+" 60)
$okExp=$false
for($i=0;$i -lt 40;$i++){
    if(Test-Path $exportDest){
        $c=[System.IO.File]::ReadAllText($exportDest, [System.Text.Encoding]::UTF8)
        if(($c -match "LANMate 聊天记录") -and ($c -match "hello-lanmate-e2e")){ $okExp=$true; break }
    }
    Start-Sleep -Seconds 2
}
Check "R13 chat export content correct" $okExp

# ---- v0.7.1 fixes: phrase button wiring + png file renders as image ----
# (v0.7.1 步骤在 v5 扫描/v6/v7 安装之后执行，前面可能耗时 60s+，等待窗口要足够长)
Check "R16 phrase button opens rendered menu" (Wait-Trace $h "v71-phrase-menu-ok" 180)
Check "R17 png file message renders as image bubble" (Wait-Trace $h "v71-imgfile-ok" 60)

# ---- v0.8.0 update chain: probe sends NEEDUPD -> app shares own exe -> probe downloads ----
Check "R18 NEEDUPD update package auto-downloaded to probe" (PollLog "\[upd\] 更新包下载完成：LANMate-[\d.]+\.exe" 90)

# ---- session preview sanity + executor full run ----
# (v0.5 executor 在导出后还有工具箱/便签步骤，聊天页在此期间隐藏，需轮询等待最终状态)
$okR2d=$false
for($i=0;$i -lt 90;$i++){
    $text = WindowText $h
    if(($text -match "E2E测试短语") -and ($text -notmatch "(?m)^undefined\s*$")){$okR2d=$true;break}
    Start-Sleep -Seconds 2
}
Check "R2d session preview not undefined" $okR2d
$okDone=$false
for($i=0;$i -lt 45;$i++){ if((WindowText $h) -match "E2E:done"){$okDone=$true;break}; Start-Sleep -Seconds 2 }
$t2 = WindowText $h
if($t2 -match "E2E:.*ERR"){ Write-Output ("executor trace error: " + (($t2 -split "`n" | Where-Object { $_ -match "E2E:.*ERR" }) -join "; ")) }
Check "R15 executor full run (trace done, no ERR)" ($okDone -and ($t2 -notmatch "E2E:.*ERR"))

# ---- B1 close-to-tray (PostMessage works on locked desktops) ----
Get-Process $PROBE_PROC -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
if((Get-Process $APP_PROC -ErrorAction SilentlyContinue) -ne $null){
    $sig = @"
using System;
using System.Runtime.InteropServices;
public class PMH { [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, UIntPtr w, IntPtr l); }
"@
    Add-Type -TypeDefinition $sig -ErrorAction SilentlyContinue
    [PMH]::PostMessageW($h,0x0010,[UIntPtr]::Zero,[IntPtr]::Zero) | Out-Null
    Start-Sleep -Seconds 2
    $hidden = -not [HR]::IsWindowVisible($h)
    $alive = (Get-Process $APP_PROC -ErrorAction SilentlyContinue) -ne $null
    Check "B1 close hides to tray (process alive)" ($hidden -and $alive)
}else{
    Check "B1 close hides to tray (process alive)" $false
}

# teardown
Get-Process $APP_PROC -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 800
Clear-E2eInboxRows
$BAK = if($env:LANMATE_ISOLATED){"$CFG.bak"}else{"$env:APPDATA\lanmate\config.e2e_backup.json"}
if(Test-Path $BAK){ Copy-Item $BAK $CFG -Force; [System.IO.File]::Delete($BAK); Write-Output "user config restored" }
else{ [System.IO.File]::Delete($CFG) }

$lines = @("===== HEADLESS REGRESSION RESULT =====")
$lines += $script:PASS | ForEach-Object { "PASS $_" }
$lines += $script:FAIL | ForEach-Object { "FAIL $_" }
$lines += ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
$lines | Set-Content "$ROOT\tools\headless_report.txt" -Encoding utf8
Write-Output ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
