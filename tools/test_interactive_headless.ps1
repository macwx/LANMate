# LANMate 互动功能 E2E · 无人值守版（锁屏时也能跑，不需要鼠标和键盘）。
# 覆盖：抖一抖、语音消息、找电脑、公共聊天室、投票、收取文件、我的设备、远程锁屏 / 关机请求、聊天记录恢复。
# 应用带 --e2e-interactive 启动：页面直接调用与点击相同的产品函数，进度写到窗口里供这里读取；
# 探针回发抖动、语音和一组控制消息。隔离运行：程序改名、端口 44110-44115、配置与浏览器数据各用独立目录。
# 鼠标版（需要桌面没锁屏）见 test_interactive.ps1。
$ErrorActionPreference = "Continue"
$ROOT  = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$BIN   = "$ROOT\tools\nv_bin"
$APP   = "$BIN\lanmate-nv-app.exe"
$PROBE = "$BIN\probe-nv.exe"
$APP_PROC = "lanmate-nv-app"; $PROBE_PROC = "probe-nv"
$NV    = "$ROOT\tools\nv_home"          # 探针的「仓库根目录」：日志和接收目录都写在这下面
$LOG   = "$NV\tools\probe.log"
$RECV  = "$NV\tools\probe_recv"
$CFGDIR= "$ROOT\tools\nv_config"        # 应用的配置目录（昵称、聊天记录都在这里，不碰用户真实的配置）
$RECVDIR = "$ROOT\tools\nv_recv"
$WAV   = "$ROOT\tools\nv_voice_sample.wav"
$script:PASS = @(); $script:FAIL = @()
function Check($name,$cond){ if($cond){$script:PASS+=$name;Write-Output "[PASS] $name"}else{$script:FAIL+=$name;Write-Output "[FAIL] $name"} }
function ReadProbeLog { if(Test-Path $LOG){ [System.IO.File]::ReadAllText($LOG, [System.Text.Encoding]::UTF8) } else { "" } }
function PollLog($pattern,$tries){ for($i=0;$i -lt $tries;$i++){ if((ReadProbeLog) -match $pattern){ return $true }; Start-Sleep -Seconds 1 }; return $false }
function PollWin($hwnd,$pattern,$tries){ for($i=0;$i -lt $tries;$i++){ if((WindowText $hwnd) -match $pattern){ return $true }; Start-Sleep -Milliseconds 500 }; return $false }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$rootEl = [System.Windows.Automation.AutomationElement]::RootElement
function Get-AppProc { Get-Process $APP_PROC -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
function Wait-AppWindow {
    $h = [IntPtr]::Zero
    for($i=0;$i -lt 30;$i++){
        Start-Sleep -Milliseconds 1000
        $proc = Get-AppProc
        if($proc){ $h = $proc.MainWindowHandle; if($h -ne [IntPtr]::Zero -and $h -ne 0){ break } }
    }
    return $h
}
function WindowText($hwnd){
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NativeWindowHandleProperty, [int]$hwnd)
    $win = $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    if(-not $win){ return "" }
    ($win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
        ForEach-Object { $_.Current.Name }) -join "`n"
}
# 大屏模式是一个独立的全屏窗口：按进程号找出属于本应用、标题含「大屏模式」的那个窗口
function Get-WallWin {
    $proc = Get-Process $APP_PROC -ErrorAction SilentlyContinue | Select-Object -First 1
    if(-not $proc){ return $null }
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty, [int]$proc.Id)
    foreach($w in $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, $cond)){
        if($w.Current.Name -like "*大屏模式*" -or $w.Current.Name -like "*Big-screen*"){ return $w }
    }
    return $null
}
function WallText {
    $w = Get-WallWin
    if(-not $w){ return "" }
    ($w.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
        ForEach-Object { $_.Current.Name }) -join "`n"
}
function Stop-Both {
    Get-Process $APP_PROC,$PROBE_PROC -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
}
function Start-App {
    [Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
    Start-Process -FilePath $APP -ArgumentList "--e2e-interactive"
    Start-Sleep -Milliseconds 2500
    return (Wait-AppWindow)
}
# 启动探针（命令行程序，隐藏它的控制台窗口，免得挡住应用）；$extras 为 $true 时回发抖动、语音和一组控制消息
function Start-Probe($extras){
    $env:PROBE_KEEP_SECS = "600"; $env:PROBE_WAIT_USER = "E2E-Tester"; $env:LANMATE_NODE_ID = "probe-nv-node"
    $env:PROBE_ROOT = $NV
    $env:PROBE_HTTP_PORT = "44113"; $env:PROBE_TCP_PORT = "44115"
    if($extras){
        $env:PROBE_NUDGE = "1"; $env:PROBE_VOICE = $WAV; $env:PROBE_VOICE_MS = "3000"; $env:PROBE_EXTRA_DELAY = "40"
        $env:PROBE_CTL = "RING;;ROOM|大家好，这是聊天室联测;;FREQ|本周周报;;CLIP|剪贴板接力测试文本;;POWER|lock;;WALLIMG|probe-wall.png|{base};;DRAW|S|probe-1|1|1|1000,1000;9000,9000;;DRAW|E|probe-1;;DRAW|G|苹果"
    }
    Start-Process -FilePath $PROBE -WindowStyle Hidden
    foreach($k in "PROBE_KEEP_SECS","PROBE_WAIT_USER","LANMATE_NODE_ID","PROBE_ROOT","PROBE_HTTP_PORT","PROBE_TCP_PORT","PROBE_NUDGE","PROBE_VOICE","PROBE_VOICE_MS","PROBE_EXTRA_DELAY","PROBE_CTL"){ [Environment]::SetEnvironmentVariable($k,$null) }
}
# 生成一段 1.5 秒 440Hz 的单声道 WAV，作为探针发给应用的语音
function New-ToneWav($path){
    $rate=16000; $n=[int]($rate*1.5); $bytes=New-Object byte[] (44+$n*2)
    [Array]::Copy([System.Text.Encoding]::ASCII.GetBytes("RIFF"),0,$bytes,0,4)
    [BitConverter]::GetBytes([uint32](36+$n*2)).CopyTo($bytes,4)
    [Array]::Copy([System.Text.Encoding]::ASCII.GetBytes("WAVEfmt "),0,$bytes,8,8)
    [BitConverter]::GetBytes([uint32]16).CopyTo($bytes,16); [BitConverter]::GetBytes([uint16]1).CopyTo($bytes,20)
    [BitConverter]::GetBytes([uint16]1).CopyTo($bytes,22); [BitConverter]::GetBytes([uint32]$rate).CopyTo($bytes,24)
    [BitConverter]::GetBytes([uint32]($rate*2)).CopyTo($bytes,28); [BitConverter]::GetBytes([uint16]2).CopyTo($bytes,32)
    [BitConverter]::GetBytes([uint16]16).CopyTo($bytes,34)
    [Array]::Copy([System.Text.Encoding]::ASCII.GetBytes("data"),0,$bytes,36,4)
    [BitConverter]::GetBytes([uint32]($n*2)).CopyTo($bytes,40)
    for($i=0;$i -lt $n;$i++){
        $v=[int16](12000*[Math]::Sin(2*[Math]::PI*440*$i/$rate))
        $bytes[44+$i*2]=$v -band 0xFF; $bytes[45+$i*2]=($v -shr 8) -band 0xFF
    }
    [System.IO.File]::WriteAllBytes($path,$bytes)
}

Write-Output "===== LANMate interactive features E2E (headless) ====="
Stop-Both
New-Item -ItemType Directory -Force -Path $BIN,$NV\tools,$RECVDIR | Out-Null
# 程序放在 tools\nv_bin：先运行 build_interactive_test_bin.ps1 生成（带模拟麦克风的测试版，并已改好名字）
foreach($f in $APP,$PROBE){ if(-not (Test-Path $f)){ Write-Output "FATAL: $f not found - run tools\build_interactive_test_bin.ps1 first"; exit 1 } }
if(Test-Path $CFGDIR){ Remove-Item $CFGDIR -Recurse -Force -ErrorAction SilentlyContinue }
Get-ChildItem $RECV -ErrorAction SilentlyContinue | ForEach-Object { [System.IO.File]::Delete($_.FullName) }
[System.IO.File]::Delete($LOG)
New-Item -ItemType Directory -Force -Path $CFGDIR | Out-Null
[System.IO.File]::WriteAllText("$CFGDIR\config.json", '{ "nickname": "E2E-Tester", "recv_dir": "' + $RECVDIR.Replace('\','\\') + '" }', (New-Object System.Text.UTF8Encoding($false)))
New-ToneWav $WAV
# 隔离环境：端口、配置目录、浏览器数据目录各用各的；麦克风用系统自带的模拟设备（锁屏时真实麦克风不可用）
$env:LANMATE_UDP_PORT = "44110"; $env:LANMATE_TCP_PORT = "44111"; $env:LANMATE_HTTP_PORT = "44112"
$env:LANMATE_CONFIG_DIR = $CFGDIR
# 浏览器数据目录每次都用全新的：应用退出后浏览器进程还会残留一会儿，复用旧目录会连到带着旧参数的进程上
Get-ChildItem "$ROOT\tools" -Directory -Filter "nv_webview_run_*" -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
$env:WEBVIEW2_USER_DATA_FOLDER = "$ROOT\tools\nv_webview_run_$([DateTime]::UtcNow.Ticks)"
[Environment]::SetEnvironmentVariable("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--use-fake-ui-for-media-stream --use-fake-device-for-media-stream")

$h = Start-App
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window"; Stop-Both; exit 1 }
Start-Probe $true

# ---- 应用 → 探针 ----
Check "H1 app found the probe" (PollWin $h "E2E:iv-peer" 40)
Check "H2 chat with the probe opened" (PollWin $h "E2E:iv-chat:ok" 20)
Check "H3 nudge reaches probe (NUDGE|)" (PollLog "NUDGE\|" 15)
Check "H4 own nudge line is shown" (PollWin $h "E2E:iv-nudge:true" 10)
Check "H5 voice message reaches probe and is downloaded" (PollLog "\[voice\] 自动接收完成" 40)
$vf = Get-ChildItem $RECV -Filter "*.webm" -ErrorAction SilentlyContinue | Select-Object -First 1
$valid=$false
if($vf -and $vf.Length -gt 1000){
    $head = [System.IO.File]::ReadAllBytes($vf.FullName)[0..3]
    $valid = ($head[0] -eq 0x1A -and $head[1] -eq 0x45 -and $head[2] -eq 0xDF -and $head[3] -eq 0xA3)
}
Check "H6 recorded voice file is a real webm audio" $valid
Check "H7 voice bubble is shown" (PollWin $h "E2E:iv-voice:true" 15)
Check "H8 machine can be marked / unmarked as my device" ((PollWin $h "E2E:iv-mydev:true" 15) -and (PollWin $h "E2E:iv-mydev-off:true" 10))
Check "H9 find-my-computer request reaches probe (CTL|RING)" (PollLog "CTL\|RING" 15)
Check "H10 file request reaches probe (CTL|FREQ|)" (PollLog "CTL\|FREQ\|联测收取请求" 15)
Check "H11 lock and shutdown requests reach probe" ((PollLog "CTL\|POWER\|lock" 10) -and (PollLog "CTL\|POWER\|off" 10))
Check "H24 speed test request reaches probe (CTL|SPEED)" (PollLog "\[in\] 收到消息：CTL\|SPEED\s" 30)
Check "H25 app downloads the test data and reports a measured speed" (PollWin $h "E2E:iv-speed:[0-9]+\.[0-9]" 90)
Check "H26 temporary speed data is cleaned up on both sides" ((PollLog "\[speed\] 测速结束" 30) -and (-not (Get-ChildItem $RECVDIR -Filter "测速数据*" -ErrorAction SilentlyContinue)))
Check "H27 file station shows a QR code for the browser address" (PollWin $h "E2E:iv-qr:true" 20)

# ---- 大屏模式：独立的全屏窗口，聊天室消息变成弹幕，照片全屏展示 ----
$wallOpened = PollWin $h "E2E:iv-wall-open:true" 20
Start-Sleep -Seconds 2
$wallName = ""
$wv = Get-WallWin
if($wv){ $wallName = $wv.Current.Name }
Check "H28 big-screen window opens as a separate full-screen window" ($wallOpened -and ($wallName -ne ""))
Check "H12 room message reaches probe (CTL|ROOM|)" (PollLog "CTL\|ROOM\|房间消息联测" 15)
Check "H13 poll is broadcast to probe" (PollLog "CTL\|POLL\|.*午饭吃什么" 15)
Check "H14 probe vote returns to the organizer" (PollLog "\[ctl\] 已投票" 30)
Check "H15 poll tally is updated to 1 vote and re-broadcast" ((PollLog '\[ctl\] 收到投票/接龙：.*"n":1' 20) -and (PollWin $h "E2E:iv-tally" 20))
Check "H23 sign-up chain is broadcast and the organizer adds a participant's entry" ((PollLog "CTL\|POLL\|.*周五团建报名" 15) -and (PollLog "\[ctl\] 已接龙" 30) -and (PollWin $h "E2E:iv-chain-joined" 40))

# ---- 探针 → 应用（探针启动 40 秒后依次发来） ----
Check "H16 find-my-computer overlay names this machine" (PollWin $h "E2E:iv-ring:true" 150)
Check "H17 room message from probe is shown" (PollWin $h "E2E:iv-room-in" 40)
Check "H18 file request from probe asks what to send" (PollWin $h "E2E:iv-freq:true" 40)
Check "H19 clipboard text from probe asks before overwriting" (PollWin $h "E2E:iv-clip" 40)
Check "H20 lock request from probe asks for confirmation and can be declined" (PollWin $h "E2E:iv-power:true" 40)
# 大屏窗口是独立窗口：直接读它的文字（弹幕留在「最新消息」里，照片下面有说明）
$okDm=$false
for($i=0;$i -lt 160;$i++){ if((WallText) -match "大家好，这是聊天室联测"){$okDm=$true;break}; Start-Sleep -Milliseconds 500 }
Check "H29 room message floats across the big screen as danmaku" $okDm
$okImg=$false
for($i=0;$i -lt 160;$i++){ if((WallText) -match "probe-wall\.png"){$okImg=$true;break}; Start-Sleep -Milliseconds 500 }
Check "H30 photo sent to the big screen is loaded and shown" ($okImg -and (PollLog "WALLIMG\|probe-wall" 10))
Check "H21 all inbound interactions handled" (PollWin $h "E2E:iv-done|E2E:iv-end:" 120)
Check "H33 drawing board opens with a canvas" (PollWin $h "E2E:iv-board:true" 30)
Check "H34 stroke from the probe is rendered on the board" ((PollLog "DRAW\|S\|probe-1" 20) -and (PollWin $h "E2E:iv-draw-side:" 90))
Check "H35 a correct guess is celebrated on every board" ((PollLog "DRAW\|G\|苹果" 20) -and (PollWin $h "E2E:iv-draw-right:苹果" 60))
Check "H36 local network interfaces can be listed" (PollWin $h "E2E:iv-nic-list:true" 20)
Check "H37 choosing an adapter changes the advertised local address" (PollWin $h "E2E:iv-nic-set:true" 20)
Check "H31 big-screen window closes on request" (PollWin $h "E2E:iv-wall-closed:true" 120)
Start-Sleep -Seconds 2
Check "H32 big-screen window is gone after closing" ((Get-WallWin) -eq $null)

# ---- 重启后：聊天记录里的抖动与语音应恢复 ----
# （探针每次启动都会清空自己的日志，重启前先把进度和日志留存下来）
Copy-Item $LOG "$NV\tools\probe-first.log" -Force
$trace1 = ((WindowText $h) -split "`n" | Where-Object { $_ -match "E2E:" }) -join " || "
Write-Output ("TRACE(first run): " + $trace1)
Stop-Both
$h = Start-App
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window after restart"; Stop-Both; exit 1 }
Start-Probe $false
Check "H22 nudge and voice bubbles restored from history after restart" (PollWin $h "E2E:iv-history:nudge-ok/voice-ok" 60)

# ---- teardown ----
$traceLines = ((WindowText $h) -split "`n" | Where-Object { $_ -match "E2E:" }) -join " || "
Write-Output ("TRACE: " + $traceLines)
Stop-Both
foreach($k in "LANMATE_UDP_PORT","LANMATE_TCP_PORT","LANMATE_HTTP_PORT","LANMATE_CONFIG_DIR","WEBVIEW2_USER_DATA_FOLDER","WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"){ [Environment]::SetEnvironmentVariable($k,$null) }
[System.IO.File]::Delete($WAV)

$lines = @("===== INTERACTIVE FEATURES E2E (headless) RESULT =====")
$lines += $script:PASS | ForEach-Object { "PASS $_" }
$lines += $script:FAIL | ForEach-Object { "FAIL $_" }
$lines += ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
$lines | Set-Content "$ROOT\tools\interactive_report.txt" -Encoding utf8
Write-Output ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
