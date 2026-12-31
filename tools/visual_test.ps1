# LANMate visual E2E: mouse-driven walkthrough of every feature, screenshot each step.
# Single invocation (sandbox kills spawned procs after the call ends).
$ErrorActionPreference = "Continue"
$ROOT  = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$EXE   = "$ROOT\app\target\release\lanmate-app.exe"
$PROBE = "$ROOT\app\target\release\examples\probe_node.exe"
$LOG   = "$ROOT\tools\probe.log"
$RECV  = "$env:APPDATA\lanmate\received"
$CFG   = "$env:APPDATA\lanmate\config.json"
$script:PASS = @(); $script:FAIL = @()
function Check($name,$cond){ if($cond){$script:PASS+=$name;Write-Output "[PASS] $name"}else{$script:FAIL+=$name;Write-Output "[FAIL] $name"} }
function ReadProbeLog { if(Test-Path $LOG){ [System.IO.File]::ReadAllText($LOG, [System.Text.Encoding]::UTF8) } else { "" } }
function ClickTab($hwnd,$startText,$retries=4){
    # precise tab click: Name starts with $startText, excludes other buttons that merely contain it
    for($r=0;$r -lt $retries;$r++){
        $win = Get-AppWin $hwnd
        if($win){
            foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
                $n=$el.Current.Name; if(-not $n){continue}
                if($n.StartsWith($startText) -and $el.Current.ControlType.ProgrammaticName -match "Button"){
                    [V2]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 250
                    $rr=$el.Current.BoundingRectangle
                    if($rr.Width -gt 0){
                        [V2]::SetCursorPos([int]($rr.X+$rr.Width/2),[int]($rr.Y+$rr.Height/2)) | Out-Null
                        Start-Sleep -Milliseconds 150
                        [V2]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[V2]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
                        Start-Sleep -Milliseconds 900
                        return $true
                    }
                }
            }
        }
        Start-Sleep -Milliseconds 1000
    }
    Write-Output "click MISS(tab): $startText"
    return $false
}

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class V2 {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[V2]::SetProcessDPIAware() | Out-Null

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
    $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    # 第一遍只认名称完全相等的元素：置顶公告横幅里含「测试-悟空 发布公告…」的长文本、
    # 会话预览等模糊匹配项不会抢先命中，否则点会话会点到公告上
    foreach($el in $all){
        $n=$el.Current.Name; if(-not $n){continue}
        if($n -eq $text){ return $el }
    }
    $target=$null
    foreach($el in $all){
        $n=$el.Current.Name; if(-not $n){continue}
        if($n -like "*$text*"){
            $isBtn=$el.Current.ControlType.ProgrammaticName -match "Button"
            if($isBtn){$target=$el;break}
            if(-not $target){$target=$el}
        }
    }
    return $target
}
function FindBtn($hwnd,$text){
    $win = Get-AppWin $hwnd
    if(-not $win){ return $null }
    foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
        $n=$el.Current.Name; if(-not $n){continue}
        if($n -like "*$text*" -and $el.Current.ControlType.ProgrammaticName -match "Button"){ return $el }
    }
    return $null
}
function ClickBtn($hwnd,$text,$retries=4){
    for($r=0;$r -lt $retries;$r++){
        $target = FindBtn $hwnd $text
        if($target){
            [V2]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 250
            $rr=$target.Current.BoundingRectangle
            if($rr.Width -gt 0){
                [V2]::SetCursorPos([int]($rr.X+$rr.Width/2),[int]($rr.Y+$rr.Height/2)) | Out-Null
                Start-Sleep -Milliseconds 150
                [V2]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[V2]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
                Start-Sleep -Milliseconds 900
                return $true
            }
        }
        Start-Sleep -Milliseconds 1000
    }
    Write-Output "click MISS(btn): $text"
    return $false
}
function ClickText($hwnd,$text,$retries=3){
    for($r=0;$r -lt $retries;$r++){
        $target = FindByName $hwnd $text
        if($target){
            [V2]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 250
            $rr=$target.Current.BoundingRectangle
            if($rr.Width -gt 0){
                [V2]::SetCursorPos([int]($rr.X+$rr.Width/2),[int]($rr.Y+$rr.Height/2)) | Out-Null
                Start-Sleep -Milliseconds 150
                [V2]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[V2]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
                Start-Sleep -Milliseconds 900
                return $true
            }
        }
        Start-Sleep -Milliseconds 1000
    }
    Write-Output "click MISS: $text"
    return $false
}
function ClickPoint($hwnd,$fx,$fy){
    [V2]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 300
    $r=New-Object V2+RECT; [V2]::GetWindowRect($hwnd,[ref]$r) | Out-Null
    $x=[int]($r.Left+($r.Right-$r.Left)*$fx); $y=[int]($r.Top+($r.Bottom-$r.Top)*$fy)
    [V2]::SetCursorPos($x,$y) | Out-Null; Start-Sleep -Milliseconds 150
    [V2]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[V2]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
}
function ClickAbs($hwnd,$x,$y){
    [V2]::SetForegroundWindow($hwnd) | Out-Null; Start-Sleep -Milliseconds 250
    [V2]::SetCursorPos([int]$x,[int]$y) | Out-Null; Start-Sleep -Milliseconds 150
    [V2]::mouse_event(0x02,0,0,0,[UIntPtr]::Zero);[V2]::mouse_event(0x04,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 900
}
# 点击「名称匹配 $pattern 的元素」正下方 $dy 像素处。
# 会话列表项、文件站共享者这类目标没有按钮语义，按名称找又会撞上置顶公告横幅里的同名字样
# （点「测试-悟空」会点到公告上），所以改以它们上方固定不变的标题为锚点定位。
function ClickBelow($hwnd,$pattern,$dy){
    $win = Get-AppWin $hwnd
    if(-not $win){ return $false }
    foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
        $n=$el.Current.Name; if(-not $n){continue}
        if($n -like $pattern){
            $rr=$el.Current.BoundingRectangle
            if($rr.Width -gt 0){
                ClickAbs $hwnd ([int]($rr.X+$rr.Width/2)) ([int]($rr.Bottom+$dy))
                return $true
            }
        }
    }
    Write-Output "anchor MISS: $pattern"
    return $false
}
function SetChatInput($hwnd,$value){
    $win = Get-AppWin $hwnd
    if(-not $win){ return $false }
    foreach($el in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)){
        if($el.Current.ControlType.ProgrammaticName -match "Edit" -and $el.Current.Name -like "*Enter*"){
            $vp=$null
            if($el.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$vp)){
                $vp.SetValue($value); Start-Sleep -Milliseconds 300; return $true
            }
        }
    }
    return $false
}
$SHOTS="$ROOT\tools\e2e_shots"
New-Item -ItemType Directory -Force -Path $SHOTS | Out-Null
function Shot($name){ powershell -NoProfile -ExecutionPolicy Bypass -File "$ROOT\tools\snap.ps1" -ProcName lanmate-app -OutPath "$SHOTS\$name" 2>&1 | Out-Null }

Write-Output "===== LANMate visual E2E ====="
# ---------- setup ----------
Get-Process lanmate-app,probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
Remove-Item $LOG -ErrorAction SilentlyContinue
Remove-Item "$ROOT\tools\probe_recv\*" -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$ROOT\tools\probe_recv" | Out-Null
$origCfg = $null; if(Test-Path $CFG){ $origCfg = Get-Content $CFG -Raw }
# 接收目录指到测试目录（v0.8.2 起默认接收目录是「下载\LANMate」，不指定的话 F6 会去用户的下载目录里找文件）
New-Item -ItemType Directory -Force -Path $RECV | Out-Null
[System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester", "recv_dir": "' + $RECV.Replace('\','\\') + '" }', (New-Object System.Text.UTF8Encoding($false)))
$df = "$ROOT\tools\e2e_dispatch_test.txt"
[System.IO.File]::WriteAllText($df, ("lanmate-e2e-dispatch-payload-" + ("x"*200) + "`n") * 9000)

# ---------- start app + probe ----------
Remove-Item Env:PROBE_KEEP_SECS -ErrorAction SilentlyContinue
Remove-Item Env:PROBE_WAIT_USER -ErrorAction SilentlyContinue
Remove-Item Env:LANMATE_NODE_ID -ErrorAction SilentlyContinue
Start-Process -FilePath $EXE
Start-Sleep -Milliseconds 2500
$env:PROBE_KEEP_SECS = "600"
$env:PROBE_WAIT_USER = "E2E-Tester"
$env:LANMATE_NODE_ID = "probe-e2e-node"
Start-Process -FilePath $PROBE
$h = [IntPtr]::Zero
for($i=0;$i -lt 30;$i++){
    Start-Sleep -Milliseconds 1000
    $proc = Get-AppProc
    if($proc){ $h = $proc.MainWindowHandle; if($h -ne [IntPtr]::Zero -and $h -ne 0){ break } }
}
if($h -eq [IntPtr]::Zero -or $h -eq 0){ Write-Output "FATAL: no app window"; Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force; exit 1 }
Start-Sleep -Seconds 5

# F1 devices page (poll: discovery takes a few seconds)
$found=$false
for($i=0;$i -lt 15;$i++){ $text=WindowText $h; if($text -match "WK-QA-PROBE"){$found=$true;break}; Start-Sleep -Seconds 1 }
Shot "v01-devices.png"
Check "F1 machine discovery" $found

# F2 chat send (navigate with verify + coordinate fallback; nav badge can shift UIA hit point)
function GotoPage($hwnd,$verifyText,$navText,$fx,$fy){
    ClickText $hwnd $navText | Out-Null
    for($i=0;$i -lt 3;$i++){ $t=WindowText $hwnd; if($t -match $verifyText){ return $true }; Start-Sleep -Milliseconds 800 }
    Write-Output "nav fallback: $navText"
    ClickPoint $hwnd $fx $fy
    for($i=0;$i -lt 4;$i++){ $t=WindowText $hwnd; if($t -match $verifyText){ return $true }; Start-Sleep -Milliseconds 800 }
    return $false
}
$inChat = GotoPage $h "搜索会话" "聊天" 0.033 0.19
$found=$false
for($i=0;$i -lt 10;$i++){ $text=WindowText $h; if($text -match "探针测试消息"){$found=$true;break}; Start-Sleep -Seconds 1 }
Check "F2a probe msg in session list" ($found -and $inChat)
# 打开 probe 会话（搜索框正下方的第一个会话项）
ClickBelow $h "搜索会话" 45 | Out-Null; Start-Sleep -Milliseconds 800
$okInput = SetChatInput $h "hello-lanmate-e2e"
$btnOk = ClickText $h "发送"
if(-not $btnOk){ [System.Windows.Forms.SendKeys]::SendWait("{ENTER}") }
$okLog=$false
for($i=0;$i -lt 10;$i++){ Start-Sleep -Seconds 2; if((ReadProbeLog) -match "hello-lanmate-e2e"){ $okLog=$true; break } }
Shot "v02-chat.png"
Check "F2b msg delivered to probe" ($okLog -and $okInput)
$okBubble=$false
for($i=0;$i -lt 6;$i++){ $text=WindowText $h; if($text -match "hello-lanmate-e2e"){$okBubble=$true;break}; Start-Sleep -Seconds 1 }
Check "F2c message bubble renders" $okBubble
$text = WindowText $h
Check "F2d session preview not undefined" (($text -match "hello-lanmate-e2e") -and ($text -notmatch "(?m)^undefined\s*$"))

# F3 emoji panel (click with verify + coordinate fallback)
ClickText $h "表情" | Out-Null
$okEmoji=$false
for($i=0;$i -lt 3;$i++){ $text=WindowText $h; if(($text -match "QQ 经典") -or ($text -match "狗头")){$okEmoji=$true;break}; Start-Sleep -Milliseconds 800 }
if(-not $okEmoji){
    ClickPoint $h 0.39 0.91
    for($i=0;$i -lt 4;$i++){ $text=WindowText $h; if(($text -match "QQ 经典") -or ($text -match "狗头")){$okEmoji=$true;break}; Start-Sleep -Milliseconds 800 }
}
Shot "v03-emoji.png"
Check "F3 emoji panel opens" $okEmoji
ClickPoint $h 0.39 0.91
Start-Sleep -Milliseconds 500

# F4 paste image -> attachment strip
$src = Get-ChildItem "$ROOT\app\app\ui\emoji\qqPng\*.png" | Select-Object -First 1
$img=[System.Drawing.Image]::FromFile($src.FullName); $bmp=New-Object System.Drawing.Bitmap($img); $img.Dispose()
[System.Windows.Forms.Clipboard]::SetImage($bmp)
ClickPoint $h 0.55 0.93
Start-Sleep -Milliseconds 400
[System.Windows.Forms.SendKeys]::SendWait("^v")
Start-Sleep -Seconds 2
Shot "v04-paste-attach.png"
$text = WindowText $h
Check "F4 paste attaches to input (not sent)" (($text -match "将随消息一起发送") -and ($text -notmatch "正在发送图片"))
ClickText $h "✕" | Out-Null; Start-Sleep -Milliseconds 600

# F5 file station browse
ClickText $h "文件站" | Out-Null; Start-Sleep -Milliseconds 1000
ClickText $h "浏览他人" | Out-Null; Start-Sleep -Milliseconds 800
ClickBelow $h "在线共享者*" 48 | Out-Null   # 共享者列表里的 probe（标题「在线共享者（n）」正下方）
$okTree=$false
for($i=0;$i -lt 8;$i++){ Start-Sleep -Seconds 1; $text=WindowText $h; if($text -match "1\.png"){$okTree=$true;break} }
Shot "v05-fs-others.png"
Check "F5 browse others shared tree" $okTree

# F6 download (button-only click, retried rounds)
Remove-Item "$RECV\1.png" -Force -ErrorAction SilentlyContinue
$okRecv=$false
for($r=0;$r -lt 3 -and -not $okRecv;$r++){
    ClickBtn $h "下载" | Out-Null
    for($i=0;$i -lt 5;$i++){ Start-Sleep -Seconds 2; if(Test-Path "$RECV\1.png"){$okRecv=$true;break} }
}
Shot "v06-transfers.png"
Check "F6 download lands on disk" $okRecv

# F7a dispatch wizard renders (file-dialog interaction needs manual desktop verification in sandbox)
ClickText $h "发送文件" | Out-Null; Start-Sleep -Milliseconds 1200
Shot "v07-dispatch-step1.png"
$text = WindowText $h
Check "F7a dispatch wizard renders" (($text -match "文件夹") -and ($text -match "拖拽") -and ($text -match "发送文件"))

# F8 settings modal (poll for modal-only text; nickname value read is best-effort)
ClickText $h "设置" | Out-Null; Start-Sleep -Milliseconds 1500
Shot "v10-settings.png"
$okModal=$false
for($i=0;$i -lt 8;$i++){ $text=WindowText $h; if(($text -match "本机身份") -and ($text -match "默认保存目录")){$okModal=$true;break}; Start-Sleep -Seconds 1 }
Check "F8 settings modal (nickname/about)" $okModal
ClickPoint $h 0.03 0.5
Start-Sleep -Milliseconds 600

# F9 transfers manager (precise "已完成" tab click; must NOT hit "清空已完成")
ClickText $h "传输管理" | Out-Null; Start-Sleep -Milliseconds 800
ClickTab $h "已完成" | Out-Null
$okTr=$false
for($i=0;$i -lt 6;$i++){ $text=WindowText $h; if($text -match "1\.png"){$okTr=$true;break}; Start-Sleep -Seconds 1 }
Shot "v11-transfers.png"
Check "F9 transfers manager (done records)" $okTr

# ---------- round 2: F7b-F7d full AUTOPULL delivery via injected executor ----------
# Same product code path as the UI (addDispatchPaths/startDispatch), avoids the sandbox
# COM limitation where the native file dialog cannot open.
# NOTE: probe MUST be restarted with the app — Windows delivers loopback broadcast only
# to the most recent binder preceding the sender, so a new app never sees an old probe.
Get-Process lanmate-app,probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
Remove-Item $LOG -ErrorAction SilentlyContinue
[System.IO.File]::WriteAllText($CFG, '{ "nickname": "E2E-Tester" }', (New-Object System.Text.UTF8Encoding($false)))
Remove-Item Env:LANMATE_NODE_ID -ErrorAction SilentlyContinue
Start-Process -FilePath $EXE -ArgumentList "--e2e-steps","--e2e-autodispatch=$df"
Start-Sleep -Milliseconds 2500
$env:PROBE_KEEP_SECS = "300"
$env:PROBE_WAIT_USER = "E2E-Tester"
$env:LANMATE_NODE_ID = "probe-e2e-node"
Start-Process -FilePath $PROBE
Start-Sleep -Seconds 10
$h2 = [IntPtr]::Zero
$proc2 = Get-AppProc
if($proc2){ $h2 = $proc2.MainWindowHandle }
$okPull=$false
for($i=0;$i -lt 30;$i++){ Start-Sleep -Seconds 2; if((ReadProbeLog) -match "\[pull\] 自动接收完成"){$okPull=$true;break} }
Check "F7b probe auto-receives (AUTOPULL)" $okPull
Check "F7c file verified on probe side" (Test-Path "$ROOT\tools\probe_recv\e2e_dispatch_test.txt")
$okDelivered=$false
if($h2 -ne [IntPtr]::Zero -and $h2 -ne 0){
    for($i=0;$i -lt 15;$i++){ $text=WindowText $h2; if($text -match "已送达"){$okDelivered=$true;break}; Start-Sleep -Seconds 2 }
}
Shot "v09-dispatch-progress.png"
Check "F7d progress page shows delivered" $okDelivered

# teardown
Get-Process probe_node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Process lanmate-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
if($null -ne $origCfg){ [System.IO.File]::WriteAllText($CFG, $origCfg, (New-Object System.Text.UTF8Encoding($false))) } else { Remove-Item $CFG -ErrorAction SilentlyContinue }

$lines = @("===== VISUAL E2E RESULT =====")
$lines += $script:PASS | ForEach-Object { "PASS $_" }
$lines += $script:FAIL | ForEach-Object { "FAIL $_" }
$lines += ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
$lines | Set-Content "$ROOT\tools\e2e_report.txt" -Encoding utf8
Write-Output ("TOTAL: {0} pass, {1} fail" -f $script:PASS.Count, $script:FAIL.Count)
