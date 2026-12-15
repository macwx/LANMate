# LANMate 互动功能 E2E（真实窗口 + 鼠标操作）：
#   抖一抖、语音消息、找电脑、公共聊天室、投票、收取文件、剪贴板接力、远程锁屏 / 关机请求。
# 隔离运行：程序改名、端口改用 44110-44115、配置目录和浏览器数据目录各自独立，
# 所以同一台机器上别的联测同时在跑也不会互相干扰（那些脚本按进程名结束程序，找不到这里改过名的程序）。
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

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct NVRECT { public int Left, Top, Right, Bottom; }
public class NV {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out NVRECT r);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int ht, bool repaint);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
}
"@
[NV]::SetProcessDPIAware() | Out-Null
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
function FindByName($hwnd,$text,$exact){
    $win = Get-AppWin $hwnd
    if(-not $win){ return $null }
    foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
        $n=$el.Current.Name; if(-not $n){continue}
        $hit = if($exact){ $n -eq $text } else { $n -like "*$text*" }
        if($hit){
            $rr=$el.Current.BoundingRectangle
            if($rr.Width -gt 0){ return $el }
        }
    }
    return $null
}
function ClickAbs($hwnd,$x,$y){
    [NV]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 250
    [NV]::SetCursorPos([int]$x,[int]$y) | Out-Null; Start-Sleep -Milliseconds 150
    [NV]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[NV]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 900
}
function ClickText($hwnd,$text,$retries=4){
    for($r=0;$r -lt $retries;$r++){
        $target = FindByName $hwnd $text $false
        if($target){
            $rr=$target.Current.BoundingRectangle
            ClickAbs $hwnd ([int]($rr.X+$rr.Width/2)) ([int]($rr.Y+$rr.Height/2))
            return $true
        }
        Start-Sleep -Milliseconds 700
    }
    Write-Output "click MISS: $text"
    return $false
}
function ClickExact($hwnd,$text,$retries=6){
    for($r=0;$r -lt $retries;$r++){
        $target = FindByName $hwnd $text $true
        if($target){
            $rr=$target.Current.BoundingRectangle
            ClickAbs $hwnd ([int]($rr.X+$rr.Width/2)) ([int]($rr.Y+$rr.Height/2))
            return $true
        }
        Start-Sleep -Milliseconds 700
    }
    Write-Output "click MISS(exact): $text"
    return $false
}
function ClickPoint($hwnd,$fx,$fy){
    [NV]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 300
    $r=New-Object NVRECT; [NV]::GetWindowRect($hwnd,[ref]$r) | Out-Null
    ClickAbs $hwnd ([int]($r.Left+($r.Right-$r.Left)*$fx)) ([int]($r.Top+($r.Bottom-$r.Top)*$fy))
}
# 会话列表项没有按钮语义：以它上方固定不变的「搜索会话」输入框为锚点，点其正下方 45 像素处的第一项
function ClickBelow($hwnd,$pattern,$dy){
    $anchor = FindByName $hwnd $pattern $false
    if(-not $anchor){ Write-Output "anchor MISS: $pattern"; return $false }
    $rr=$anchor.Current.BoundingRectangle
    ClickAbs $hwnd ([int]($rr.X+$rr.Width/2)) ([int]($rr.Bottom+$dy))
    return $true
}
function SetText($hwnd,$nameLike,$value){
    $win = Get-AppWin $hwnd
    if(-not $win){ return $false }
    foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
        if($el.Current.ControlType.ProgrammaticName -match "Edit" -and $el.Current.Name -like $nameLike){
            $vp=$null
            if($el.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$vp)){
                $vp.SetValue($value); Start-Sleep -Milliseconds 300; return $true
            }
        }
    }
    return $false
}
function GotoPage($hwnd,$verifyText,$navText,$fx,$fy){
    ClickText $hwnd $navText | Out-Null
    for($i=0;$i -lt 3;$i++){ if((WindowText $hwnd) -match $verifyText){ return $true }; Start-Sleep -Milliseconds 800 }
    Write-Output "nav fallback: $navText"
    ClickPoint $hwnd $fx $fy
    for($i=0;$i -lt 4;$i++){ if((WindowText $hwnd) -match $verifyText){ return $true }; Start-Sleep -Milliseconds 800 }
    return $false
}
$SHOTS="$ROOT\tools\e2e_shots"
New-Item -ItemType Directory -Force -Path $SHOTS | Out-Null
function Shot($name){ powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName $APP_PROC -OutPath "$SHOTS\$name" 2>&1 | Out-Null }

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
function Stop-Both {
    Get-Process $APP_PROC,$PROBE_PROC -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
}
# 应用或探针进程不在了：直接报告中断，不记成一串失败
function Need-Alive($phase){
    if((Get-Process $APP_PROC -ErrorAction SilentlyContinue) -and (Get-Process $PROBE_PROC -ErrorAction SilentlyContinue)){ return }
    Write-Output "INTERRUPTED at $phase : app or probe process disappeared"
    Stop-Both
    exit 3
}
# 启动探针；$extras 为 $true 时让它回发抖动、语音和一组控制消息（延迟 100 秒，等本脚本先把应用 → 探针的方向测完）
function Start-Probe($extras){
    $env:PROBE_KEEP_SECS = "600"; $env:PROBE_WAIT_USER = "E2E-Tester"; $env:LANMATE_NODE_ID = "probe-nv-node"
    $env:PROBE_ROOT = $NV
    $env:PROBE_HTTP_PORT = "44113"; $env:PROBE_TCP_PORT = "44115"
    if($extras){
        $env:PROBE_NUDGE = "1"; $env:PROBE_VOICE = $WAV; $env:PROBE_VOICE_MS = "3000"; $env:PROBE_EXTRA_DELAY = "100"
        $env:PROBE_CTL = "RING;;ROOM|大家好，这是聊天室联测;;FREQ|本周周报;;CLIP|剪贴板接力测试文本;;POWER|lock"
    }
    Start-Process -FilePath $PROBE -WindowStyle Hidden
    foreach($k in "PROBE_KEEP_SECS","PROBE_WAIT_USER","LANMATE_NODE_ID","PROBE_ROOT","PROBE_HTTP_PORT","PROBE_TCP_PORT","PROBE_NUDGE","PROBE_VOICE","PROBE_VOICE_MS","PROBE_EXTRA_DELAY","PROBE_CTL"){ [Environment]::SetEnvironmentVariable($k,$null) }
}
function Start-App {
    [Environment]::SetEnvironmentVariable("LANMATE_NODE_ID", $null)
    Start-Process -FilePath $APP
    Start-Sleep -Milliseconds 2500
    return (Wait-AppWindow)
}
# 发现探针 + 打开与探针的聊天
function Open-ProbeChat($hwnd){
    $seen=$false
    for($i=0;$i -lt 15;$i++){ if((WindowText $hwnd) -match "WK-QA-PROBE"){$seen=$true;break}; Start-Sleep -Seconds 1 }
    if(-not $seen){
        Get-Process $PROBE_PROC -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 1
        Start-Probe $false
        for($i=0;$i -lt 10;$i++){ if((WindowText $hwnd) -match "WK-QA-PROBE"){$seen=$true;break}; Start-Sleep -Seconds 2 }
    }
    [void](GotoPage $hwnd "搜索会话" "聊天" 0.033 0.19)
    [void](PollWin $hwnd "探针测试消息" 20)
    ClickBelow $hwnd "搜索会话" 45 | Out-Null
    return $seen
}

Write-Output "===== LANMate interactive features E2E ====="
Stop-Both
New-Item -ItemType Directory -Force -Path $BIN,$NV\tools,$RECVDIR | Out-Null
Copy-Item "$ROOT\app\target\release\lanmate-app.exe" $APP -Force
Copy-Item "$ROOT\app\target\release\examples\probe_node.exe" $PROBE -Force
if(Test-Path $CFGDIR){ Remove-Item $CFGDIR -Recurse -Force -ErrorAction SilentlyContinue }
Get-ChildItem $RECV -ErrorAction SilentlyContinue | ForEach-Object { [System.IO.File]::Delete($_.FullName) }
[System.IO.File]::Delete($LOG)
New-Item -ItemType Directory -Force -Path $CFGDIR | Out-Null
[System.IO.File]::WriteAllText("$CFGDIR\config.json", '{ "nickname": "E2E-Tester", "recv_dir": "' + $RECVDIR.Replace('\','\\') + '" }', (New-Object System.Text.UTF8Encoding($false)))
New-ToneWav $WAV
# 隔离环境：端口、配置目录、浏览器数据目录各用各的；麦克风权限自动同意（仍然使用真实麦克风）
$env:LANMATE_UDP_PORT = "44110"; $env:LANMATE_TCP_PORT = "44111"; $env:LANMATE_HTTP_PORT = "44112"
$env:LANMATE_CONFIG_DIR = $CFGDIR
$env:WEBVIEW2_USER_DATA_FOLDER = "$ROOT\tools\nv_webview"
[Environment]::SetEnvironmentVariable("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--use-fake-ui-for-media-stream")

$h = Start-App
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window"; Stop-Both; exit 1 }
# 窗口放到屏幕左上角并缩到最小尺寸，减少和别的测试窗口重叠；系统缩放不是 100% 时要按缩放换算
$scale = [NV]::GetDpiForWindow($h)/96.0
[NV]::MoveWindow($h,0,0,[int](960*$scale),[int](640*$scale),$true) | Out-Null
Start-Probe $true

# ---- A. 聊天：抖一抖 + 按住说话 ----
Check "A1 probe discovered by app" (Open-ProbeChat $h)
Check "A2 chat with probe opened" ((WindowText $h) -match "按住说话")
Need-Alive "chat"
ClickText $h "抖一抖" | Out-Null
Check "A3 nudge reaches probe (NUDGE|)" (PollLog "NUDGE\|" 10)
Check "A4 own nudge line renders in chat" (PollWin $h "你向对方发送了一个抖动" 10)
$recTxt = ""
$btn = FindByName $h "按住说话" $false
if($btn){
    [NV]::SetForegroundWindow($h) | Out-Null; Start-Sleep -Milliseconds 300
    $rr=$btn.Current.BoundingRectangle
    [NV]::SetCursorPos([int]($rr.X+$rr.Width/2),[int]($rr.Y+$rr.Height/2)) | Out-Null; Start-Sleep -Milliseconds 200
    [NV]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 600
    $recTxt = WindowText $h
    [NV]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 800
}
Check "A5 hold-to-talk shows recording state" ($recTxt -match "录音中")
Check "A6 voice message reaches probe and is downloaded" (PollLog "\[voice\] 自动接收完成" 30)
$vf = Get-ChildItem $RECV -Filter "*.webm" -ErrorAction SilentlyContinue | Select-Object -First 1
$valid=$false
if($vf -and $vf.Length -gt 1000){
    $head = [System.IO.File]::ReadAllBytes($vf.FullName)[0..3]
    $valid = ($head[0] -eq 0x1A -and $head[1] -eq 0x45 -and $head[2] -eq 0xDF -and $head[3] -eq 0xA3)
}
Check "A7 recorded voice file is a real webm audio" $valid
Check "A8 own voice bubble renders with duration" (PollWin $h "2″" 10)
Need-Alive "voice"

# ---- B. 机器详情卡片：找电脑 / 我的设备 / 剪贴板 / 收取文件 / 锁屏与关机请求 ----
[void](GotoPage $h "机器列表" "机器列表" 0.033 0.09)
[void](PollWin $h "WK-QA-PROBE" 20)
ClickText $h "WK-QA-PROBE" | Out-Null        # 机器行的副标题（IP · 主机名），点它选中这台机器
[void](PollWin $h "找电脑" 10)
ClickText $h "找电脑" | Out-Null
Check "B1 find-my-computer request reaches probe (CTL|RING)" (PollLog "CTL\|RING" 10)
ClickText $h "设为我的设备" | Out-Null
Check "B2 machine can be marked as my device" (PollWin $h "已是我的设备" 10)
Set-Clipboard -Value "nv剪贴板发送测试"
ClickText $h "发剪贴板" | Out-Null
Check "B3 clipboard text sent to probe (CTL|CLIP|)" (PollLog "CTL\|CLIP\|nv剪贴板发送测试" 10)
ClickText $h "收取文件" | Out-Null
$typed = SetText $h "*本周工作周报*" "联测收取请求"
ClickExact $h "发出收取请求" | Out-Null
Check "B4 file request reaches probe (CTL|FREQ|)" ($typed -and (PollLog "CTL\|FREQ\|联测收取请求" 10))
ClickText $h "请求锁屏" | Out-Null
Check "B5 lock request reaches probe (CTL|POWER|lock)" (PollLog "CTL\|POWER\|lock" 10)
ClickText $h "请求关机" | Out-Null
Check "B6 shutdown request reaches probe (CTL|POWER|off)" (PollLog "CTL\|POWER\|off" 10)
Need-Alive "machine-card"

# ---- C. 公共聊天室 + 投票 ----
[void](GotoPage $h "投票与接龙" "聊天室" 0.033 0.25)
$roomTyped = SetText $h "*发到公共聊天室*" "房间消息联测"
ClickExact $h "发送" | Out-Null
Check "C1 room message reaches probe (CTL|ROOM|)" ($roomTyped -and (PollLog "CTL\|ROOM\|房间消息联测" 10))
ClickText $h "发起投票" | Out-Null
[void](SetText $h "*午饭吃什么*" "午饭吃什么")
[void](SetText $h "*每行一个选项*" "面条`r`n饺子")
ClickExact $h "发起" | Out-Null
Check "C2 poll is broadcast to probe" (PollLog "CTL\|POLL\|.*午饭吃什么" 10)
Check "C3 probe vote returns to the organizer" (PollLog "CTL\|VOTE\|k[0-9a-z]+\|0" 20)
Check "C4 poll tally updates to 1 vote" (PollLog '\[ctl\] 收到投票/接龙：.*"n":1' 20)
Check "C5 poll card shows the live result" (PollWin $h "1 票" 10)
Shot "v40-room-poll.png"
Need-Alive "room"

# ---- D. 探针 → 应用：找电脑 / 聊天室 / 收取文件 / 剪贴板 / 锁屏请求 ----
Check "D1 find-my-computer overlay shows this machine" (PollWin $h "这台电脑是" 120)
[void](PollWin $h "E2E-Tester" 4)
ClickPoint $h 0.5 0.5 | Out-Null           # 点击任意位置关闭整屏提示
Check "D2 overlay closes on click" (-not (PollWin $h "这台电脑是" 3))
Check "D3 room message from probe renders" (PollWin $h "大家好，这是聊天室联测" 30)
Check "D4 file request from probe shows its content" (PollWin $h "(?s)向你收取文件.*本周周报" 30)
ClickExact $h "忽略" | Out-Null
Check "D5 clipboard banner from probe appears" (PollWin $h "发来了剪贴板文字" 30)
ClickText $h "发来了剪贴板文字" | Out-Null
Start-Sleep -Milliseconds 800
$clip = ""
try{ $clip = [string](Get-Clipboard -Raw) }catch{ $clip = "" }
Check "D6 clicking the banner puts the text on the clipboard" ($clip -match "剪贴板接力测试文本")
Check "D7 lock request from probe asks for confirmation" (PollWin $h "请求锁定这台电脑" 30)
ClickExact $h "取消" | Out-Null
Check "D8 declining keeps the app running" ((-not (PollWin $h "请求锁定这台电脑" 3)) -and ((Get-Process $APP_PROC -ErrorAction SilentlyContinue) -ne $null))
Shot "v41-interactive-inbound.png"
Need-Alive "inbound"

# ---- E. 重启后：抖动与语音应从聊天记录里恢复 ----
Stop-Both
$h = Start-App
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window after restart"; Stop-Both; exit 1 }
Start-Probe $false
[void](Open-ProbeChat $h)
Start-Sleep -Seconds 2
$text2 = WindowText $h
Check "E1 nudge lines restored from history" (($text2 -match "你向对方发送了一个抖动") -and ($text2 -match "向你发送了一个抖动"))
Check "E2 voice bubbles restored from history" (($text2 -match "2″") -and ($text2 -match "3″"))
Shot "v42-interactive-history.png"

# ---- teardown ----
Stop-Both
foreach($k in "LANMATE_UDP_PORT","LANMATE_TCP_PORT","LANMATE_HTTP_PORT","LANMATE_CONFIG_DIR","WEBVIEW2_USER_DATA_FOLDER","WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"){ [Environment]::SetEnvironmentVariable($k,$null) }
[System.IO.File]::Delete($WAV)

$lines = @("===== INTERACTIVE FEATURES E2E RESULT =====")
$lines += $script:PASS | ForEach-Object { "PASS $_" }
$lines += $script:FAIL | ForEach-Object { "FAIL $_" }
$lines += ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
$lines | Set-Content "$ROOT\tools\interactive_report.txt" -Encoding utf8
Write-Output ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
