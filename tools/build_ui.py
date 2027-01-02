# -*- coding: utf-8 -*-
"""把原型 HTML 构建为客户端 UI（app/ui/index.html）。

客户端化内容：
1.  删除「静态原型说明」横幅
2.  删除顶栏 3 个演示按钮 + 假窗口控制按钮 + 通知铃铛
3.  主窗口铺满整个应用窗口（去除两侧空白）
4.  删除开场演示 setTimeout 代码
5.  品牌副标题去掉「原型」
6.  扫描按钮改为真实「刷新设备」
7.  删除分组管理下拉（V0.1 无分组管理）
8.  聊天工具栏：📎 文件接真实共享、删除表情按钮、新增「发送」按钮
9.  机器详情：删除批量分发/部署软件/资产详情按钮，删除内存/磁盘卡片
10. 批量操作条：删除分发/部署按钮
11. 导航「批量分发/软件部署/资产概览」标记为即将上线（行为拦截在 bridge.js）
12. 传输页按钮接真实（清空已完成 / 打开接收目录）
13. 删除引用已删按钮的 JS 监听（避免脚本报错）
14. 设置模态精简：仅保留昵称（只读）/保存目录/端口/关于
15. 追加 bridge.js（Tauri 桥接层；浏览器直开时 demo 数据仍可预览）

用法：python tools/build_ui.py
"""
import io
import json
import os
import re
VER = json.load(open(os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "app", "app", "tauri.conf.json"), encoding="utf-8"))["version"]

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "prototype", "lanmate-prototype.html")
DST = os.path.join(ROOT, "app", "app", "ui", "index.html")

html = io.open(SRC, encoding="utf-8").read()
n0 = len(html)


def remove_div_block(h, start_idx):
    """从 start_idx（一个 <div ...> 开始标签）起，按括号平衡删除整个 div 块。"""
    depth = 0
    for m in re.finditer(r"<div\b[^>]*>|</div>", h[start_idx:]):
        if m.group(0).startswith("</"):
            depth -= 1
            if depth == 0:
                end = start_idx + m.end()
                return h[:start_idx] + h[end:]
        else:
            depth += 1
    return h


def drop_row(h, marker):
    """删除包含 marker 的整个 <div class="set-row"> 块。"""
    i = h.find(marker)
    if i < 0:
        print("  [WARN] 未找到待删行: %s" % marker)
        return h
    start = h.rfind('<div class="set-row">', 0, i)
    return remove_div_block(h, start)


# 1. 删除静态原型说明横幅
html = re.sub(r'<div class="proto-note"[^>]*>.*?</div>\s*', "", html, flags=re.S)
html = re.sub(r"<div><b>静态原型说明</b>.*?</div>\s*", "", html, flags=re.S)

# 2. 删除顶栏 3 个演示按钮 + 假窗口控制 + 铃铛
html = re.sub(r'\s*<button class="demo-btn"[^>]*>[^<]*</button>', "", html)
html = re.sub(r'\s*<button class="icon-btn" onclick="showToast\(\'原型演示：最小化到任务栏\'\)"[^>]*>.*?</button>', "", html, flags=re.S)
html = re.sub(r'\s*<button class="icon-btn" onclick="showToast\(\'原型演示：关闭到托盘常驻\'\)"[^>]*>.*?</button>', "", html, flags=re.S)
html = re.sub(r'\s*<button class="icon-btn" id="bellBtn".*?</button>', "", html, flags=re.S)
# 删除侧栏左下角原型静态装饰「托盘」假标签（无点击绑定，tray-hint 仅示意）
html, n_tray_hint = re.subn(r'\s*<div class="tray-hint"[^>]*>.*?</div>', "", html, count=1, flags=re.S)
assert n_tray_hint == 1, "侧栏 tray-hint 假标签未匹配"

# 删除悬浮窗演示小组件（触发按钮已删，本体一并删除避免残留引用）
gi = html.find('<div class="float-widget" id="floatWidget"')
if gi > 0:
    html = remove_div_block(html, gi)
# 资产模态（空壳，内容由 bridge.js 实时拉取填充）保留；
# 仅删除原型里写死演示数据的 openAssetModal 假函数（真函数由 bridge.js 提供）
html = re.sub(r'function openAssetModal\(id\)\{.*?\n\}\n\s*', "", html, count=1, flags=re.S)

# 3. 主窗口铺满应用窗口
html = html.replace(
    ".window{width:1000px;height:720px;margin:10px 0 24px;background:var(--bg-panel);"
    "border-radius:10px;box-shadow:0 8px 32px rgba(43,41,38,.18);display:flex;"
    "flex-direction:column;overflow:hidden;position:relative;transition:width .2s ease-out;flex-shrink:0}",
    ".window{width:100vw;height:100vh;margin:0;background:var(--bg-panel);"
    "border-radius:0;box-shadow:none;display:flex;flex-direction:column;"
    "overflow:hidden;position:relative;transition:width .2s ease-out;flex-shrink:0}",
)
html = html.replace("body{font-family:var(--font);font-size:13px;line-height:20px;"
                    "color:var(--text-primary);background:#E9E7E3;display:flex;"
                    "flex-direction:column;align-items:center;overflow:auto}",
                    "body{font-family:var(--font);font-size:13px;line-height:20px;"
                    "color:var(--text-primary);background:var(--bg-panel);display:flex;"
                    "flex-direction:column;align-items:stretch;overflow:auto}")

# 5. 品牌副标题去掉「原型」
html = html.replace("局域网通信管理器 · 原型", "局域网通信管理器")

# 6. 扫描按钮改真实刷新
html = html.replace('<button class="btn btn-secondary" id="scanBtn">开始扫描网段</button>',
                    '<button class="btn btn-secondary" id="scanBtn">刷新设备</button>')

# 7. 删除分组管理下拉整块
gi = html.find('<div class="dropdown" id="groupMenuWrap">')
if gi > 0:
    html = remove_div_block(html, gi)

# 8. 聊天工具栏：真实文件共享 + 表情面板 + 发送按钮
html = html.replace(
    '''<button class="emoji-btn" onclick="showToast('原型演示：选择文件（拖拽到输入区也可发送）')">📎 文件</button>
                <button class="emoji-btn" onclick="showToast('原型演示：表情选择面板')">😀 表情</button>''',
    '''<button class="emoji-btn" onclick="chatShareFile()">📎 文件</button>
                <button class="emoji-btn" onclick="toggleEmojiPanel()">😀 表情</button>''')

# 8b. 聊天工具栏：抖一抖 + 按住说话（语音消息）；逻辑在 bridge.js
html = html.replace(
    '''<button class="emoji-btn" onclick="showToast('原型演示：按住说话，松开后发送语音')">🎙 语音</button>
                <button class="emoji-btn" onclick="showToast('原型演示：抖一抖')">👋 抖一抖</button>''',
    '''<button class="emoji-btn" id="voiceBtn" title="按住说话，松开后发送；按 Esc 取消（最长 60 秒）">🎙 按住说话</button>
                <button class="emoji-btn" id="nudgeBtn" onclick="sendNudge()" title="抖一抖：对方的窗口会抖动并响铃">👋 抖一抖</button>''')

# 8c. 输入框：发送按钮移到编辑区右下角（与 textarea 同行、底对齐）
html = html.replace(
    '              <textarea id="chatInput" rows="2" placeholder="输入消息，Enter 发送，Shift+Enter 换行"></textarea>',
    '''              <div class="chat-editor">
                <textarea id="chatInput" rows="2" placeholder="输入消息，Enter 发送，Shift+Enter 换行"></textarea>
                <button class="btn btn-primary send-btn" id="sendBtn" onclick="sendChatMessage()" title="发送（Enter）" aria-label="发送"><svg class="ic" aria-hidden="true"><use href="#ic-send"/></svg><span>发送</span></button>
              </div>''')

# 9. 机器详情卡片精简
html = html.replace('${m.online?"在线 · 5 分钟前活跃":"离线"}', '${m.online?"在线":"离线"}')
html = html.replace(
    '''    <div class="mini-cards">
      <div class="mini-card"><div class="k">系统版本</div><div class="v">${esc(m.os)}</div></div>
      <div class="mini-card"><div class="k">内存</div><div class="v">${m.mem}</div></div>
      <div class="mini-card" style="grid-column:1/-1"><div class="k">磁盘</div><div class="v">${m.disk}</div></div>
    </div>''',
    '''    <div class="mini-cards">
      <div class="mini-card"><div class="k">系统版本</div><div class="v">${esc(m.os)}</div></div>
      <div class="mini-card"><div class="k">LanMate 版本</div><div class="v">${esc(m.version||"—")}</div></div>
    </div>''')
# 9b. 机器详情卡片：删除"部署软件"占位按钮（批量分发/查看文件站/资产详情均已是真功能）
html = html.replace("""      <button class="btn btn-secondary" onclick="showToast('软件部署开发中：请先用批量分发发送安装包')">部署软件</button>\n""", "")
html = html.replace(
    '<div style="font-size:11px;color:var(--text-tertiary);margin-top:10px">'
    '${m.allowDeploy?"✓ 已允许远程部署":"✕ 未允许远程部署"} · '
    '${m.share?"✓ 已开启文件站":"✕ 未开启文件站"} · 右键菜单（原型静态）含复制 IP / 改分组</div>',
    '<div style="font-size:11px;color:var(--text-tertiary);margin-top:10px">'
    '${m.share?"✓ 已开启文件站 · 对方可浏览并下载":"✕ 未开启文件站"}</div>')

# 10. 批量操作条：删除分发/部署
html = html.replace("""          <button class="btn btn-secondary" onclick="massFromSelect('dispatch')">分发</button>
          <button class="btn btn-secondary" onclick="massFromSelect('deploy')">部署</button>""", "")

# 11. 导航即将上线标记（软件部署已真实现，目前没有占位页）
for pid, label in []:
    html = html.replace(
        '<button class="nav-item" data-page="%s" title="%s">' % (pid, label),
        '<button class="nav-item soon" data-page="%s" title="%s（后续版本上线）">' % (pid, label))
html = html.replace("</style>", ".nav-item.soon{opacity:.4}\n</style>", 1)

# 12. 传输页按钮接真实
html = html.replace("onclick=\"showToast('原型演示：已清空已完成记录')\"", 'onclick="clearDoneTransfers()"')
html = html.replace("onclick=\"showToast('原型演示：打开所在目录')\"", 'onclick="openRecvDir()"')
html = html.replace("""`<button class="btn btn-text btn-sm" onclick="showToast('原型演示：打开文件夹')">打开文件夹</button>
         <button class="btn btn-text btn-sm" onclick="showToast('原型演示：再次发送')">再次发送</button>`);""",
    """`<button class="btn btn-text btn-sm" onclick="openRecvDir()">打开文件夹</button>`);""")
html = html.replace("""acts=`<button class="btn btn-text btn-sm" onclick="showToast('原型演示：传输详情')">详情</button>`;""",
                    'acts="";')
html = html.replace("onclick=\"showToast('原型演示：打开所在文件夹')\"", 'onclick="openRecvDir()"')

# 群发「展开收件人列表」demo 按钮删除
html = html.replace(""" · <button class="btn btn-text" style="height:20px;font-size:12px" onclick="showToast('原型演示：展开收件人列表')">展开收件人列表 ▾</button>""", "")

# 13. 删除引用已删按钮的 JS 监听
html = re.sub(r'\$\("#bellBtn"\)\.addEventListener\([^\n]*\n', "", html)
html = re.sub(r'\$\("#btnNarrow"\)\.addEventListener\("click",function\(\)\{.*?\n\}\);\s*', "", html, flags=re.S)
html = re.sub(r'\$\("#btnFloat"\)\.addEventListener\("click",function\(\)\{.*?\n\}\);\s*', "", html, flags=re.S)
html = re.sub(r'function hideFloatWidget\(\)\{[^}]*\}\s*', "", html)
html = re.sub(r'\$\("#btnConfirm"\)\.addEventListener\([^\n]*\n', "", html)
html = re.sub(r'\$\("#scanBtn"\)\.addEventListener\("click",function\(\)\{.*?\},90\);\s*\}\);\s*', "", html, flags=re.S)

# 13b. 资产概览/软件部署占位化后的死引用清理（否则内联脚本在此 TypeError 中断，
#      后续初始化（含 renderWizard("d") 向导渲染）全部不执行 → 批量分发页空白）
html = re.sub(r'\$\("#assetRefresh"\)\.addEventListener\("click",\(\)=>\{.*?\}\);\s*', "", html, flags=re.S)
html = html.replace('renderWizard("p");\n', "")   # deploy 页已占位，deployBody 不存在，renderWizard("p") 会抛错
# 悬浮窗演示元素已删，传输定时器里的悬浮窗分支必然空引用，整段中和
html = re.sub(r'else\{const el=\$\("#fwBar"\),pct=\$\("#fwPct"\);const t=TRANSFERS\.active\[0\];\s*\n\s*if\(t&&!t\.queued&&\$\("#floatWidget"\)\.classList\.contains\("show"\)\)\{el\.style\.width=t\.pct\+"%";pct\.textContent=Math\.round\(t\.pct\)\+"%"\}\}', 'else{}', html)

# 13c. 软件部署向导 JS 移除（页面已占位化）：renderWizard 只服务 dispatch（单页，无步骤条）
old_rw = '''function renderWizard(prefix){
  if(prefix==="d"){
    const body=document.getElementById("dispatchBody");
    if(body)renderDispatchStep(body);
    return;
  }
  const st=state.p;
  document.getElementById("deploySteps").innerHTML=stepsHTML("p",st);
  renderDeployStep(st.step,document.getElementById("deployBody"));
}'''
assert old_rw in html, "renderWizard 原型模板未匹配，检查 prototype 是否改动"
html = html.replace(old_rw, '''function renderWizard(prefix){
  if(prefix!=="d")return;
  const body=document.getElementById("dispatchBody");
  if(body)renderDispatchStep(body);
}''')
html = re.sub(r'function renderDeployStep\(step,body\)\{.*?\n\}\n(?=function )', "", html, flags=re.S)
html = re.sub(r'function toggleDeploySwitch\(btn\)\{.*?\n\}\n', "", html, flags=re.S)
html = re.sub(r'function runDeployTimer\(\)\{.*?\n\}\n', "", html, flags=re.S)

# 14. 设置模态精简（「接收策略」分组已接真实实现：自动接收分发文件 + 信任的设备，保留）
html = drop_row(html, 's-name">分组')
html = drop_row(html, "启动时最小化到托盘")
html = drop_row(html, "并发传输数")
html = drop_row(html, "断点续传")
html = drop_row(html, "UDP 广播间隔")
html = drop_row(html, "扫描兜底")
# （"检查更新"行已恢复为真实现，不再删除；清理历史 drop_row 时注意勿误删新增 set-row）
# 昵称：真实值由 bridge 填入，V0.1 只读
html = html.replace('<input class="select" style="width:180px" value="大橘">',
                    '<input class="select" style="width:180px" id="setNickname" readonly value="" title="昵称修改将在后续版本支持">')
# 保存目录：接真实选择器（仅改 set-transfer 组内那一处）
gi = html.find('id="set-transfer"')
if gi > 0:
    si = html.find('value="C:\\Downloads"', gi)
    if si > 0:
        html = html[:si] + 'id="setRecvDirInput" value=""' + html[si + len('value="C:\\Downloads"'):]
        si2 = html.find("onclick=\"showToast('原型演示：打开目录选择器')\"", gi)
        if si2 > 0:
            html = html[:si2] + 'onclick="changeRecvDir()"' + html[si2 + len("onclick=\"showToast('原型演示：打开目录选择器')\""):]
# 端口：显示真实端口（只读）
html = html.replace('<input class="pkg-param" style="width:80px" value="9500"><input class="pkg-param" style="width:80px" value="9501"><input class="pkg-param" style="width:80px" value="8899">',
                    '<input class="pkg-param" style="width:80px" value="43110" readonly><input class="pkg-param" style="width:80px" value="43111" readonly><input class="pkg-param" style="width:80px" value="43112" readonly>')
html = html.replace("版本 1.0.0 · Tauri 2 · Windows / macOS / Linux", f"版本 {VER} · Tauri 2 · Windows / macOS / Linux")
# 接收策略：自动接收开关接真实命令（信任设备列表由 bridge.js 渲染）
html = html.replace('onclick="showToast(\'原型演示：切换自动接收\')"', 'onclick="toggleAutoRecv(this)"')
# 「不接收文件」「启动时不显示窗口」两个开关：去掉演示 onclick，由 bridge.js 按 data-bool 绑定真实读写
html = html.replace(' onclick="showToast(\'原型演示：切换不接收文件\')"', "")
html = html.replace(' onclick="showToast(\'原型演示：切换启动时不显示窗口\')"', "")
# 「只信任已验证的设备」开关（v0.18 身份认证）：同上
html = html.replace(' onclick="showToast(\'原型演示：切换只信任已验证的设备\')"', "")
# 部署页的两个开关去掉演示 onclick（由 bridge.js 按 data-bool 绑定）
html = html.replace(' onclick="showToast(\'原型演示：切换允许远程部署\')"', "")
html = html.replace(' onclick="showToast(\'原型演示：切换自动运行安装程序\')"', "")
# 语言下拉框去掉演示 onchange，由 bridge.js 绑定
html = html.replace(' onchange="showToast(\'原型演示：切换语言\')"', "")
# 截图按钮接真实实现（打开全屏选区窗口）
html = html.replace(' onclick="showToast(\'原型演示：框选屏幕区域并发送\')"', ' onclick="startScreenshot()"')
# 界面主题：去掉演示 onchange，由 bridge.js 绑定（浅色 / 深色 / 跟随系统）
html = html.replace(' onchange="showToast(\'原型演示：切换界面主题\')"', "")
# 加密传输开关：去掉演示 onclick，由 bridge.js 绑定（需要生成证书并显示指纹）
html = html.replace(' onclick="showToast(\'原型演示：切换加密传输\')"', "")
# 安装与自启三项接真实命令（后端 installer.rs 早已实现，之前按钮仍是原型 toast）
html = html.replace("onclick=\"showToast('原型演示：安装到本机')\"", 'onclick="doInstallApp()"')
html = html.replace("onclick=\"showToast('原型演示：切换开机自启')\"", 'onclick="toggleAutostart(this)"')
html = html.replace("onclick=\"showToast('原型演示：卸载')\"", 'onclick="doUninstallApp()"')
html = html.replace("onclick=\"showToast('原型演示：更改保存目录')\"", 'onclick="changeRecvDir()"')
# 状态栏与关于页显示真实版本号（bridge.js 用 self_update_info 回填）
html = html.replace(
    '  <div class="statusbar">\n    <span><span class="st-dot on"></span>在线',
    '  <div class="statusbar">\n    <span class="mono" id="stVersion" title="当前版本">v__VER__</span>\n    <span><span class="st-dot on"></span>在线')
html = html.replace(f"版本 {VER} · Tauri 2 · Windows / macOS / Linux",
                    f'<span id="aboutVersion">版本 {VER}</span> · Tauri 2 · Windows / macOS / Linux')
# 文件站：复制地址按钮接真实实现
html = html.replace('onclick="showToast(\'已复制 http://192.168.1.23:8899 到剪贴板\')"', 'onclick="copyStationUrl()"')

# 4b. 掏空全部演示数据常量（运行时数据一律由 bridge.js 注入，杜绝任何原型残留）
html = re.sub(r"const GROUPS = \[.*?\];", 'const GROUPS = ["局域网"];', html, count=1, flags=re.S)
html = re.sub(r"const MACHINES = \[.*?\];", "const MACHINES = [];", html, count=1, flags=re.S)
html = re.sub(r"const SESSIONS = \[.*?\];", "const SESSIONS = [];", html, count=1, flags=re.S)
html = re.sub(r"const TRANSFERS = \{.*?\};",
              "const TRANSFERS = {active:[],done:[],failed:[]};", html, count=1, flags=re.S)
html = re.sub(r"const SHARERS = \[.*?\];", "const SHARERS = [];", html, count=1, flags=re.S)

# 聊天 📎 文件：已在第 8 步直接接 chatShareFile()（此处兜底）
html = html.replace('<button class="emoji-btn" onclick="pickShareFiles()">📎 文件</button>',
                    '<button class="emoji-btn" onclick="chatShareFile()">📎 文件</button>')

# 昵称：可编辑 + 保存按钮（真实持久化，重启广播生效）
html = html.replace(
    '<input class="select" style="width:180px" id="setNickname" readonly value="" title="昵称修改将在后续版本支持">',
    '<input class="select" style="width:180px" id="setNickname" maxlength="20" value="" placeholder="显示给其他人的名称">'
    '<button class="btn btn-secondary btn-sm" onclick="saveNickname()">保存</button>')
# 状态/签名：接真实保存（v0.4）
html = html.replace("onclick=\"showToast('原型演示：保存状态与签名')\"", 'onclick="saveProfile()"')

# 16. 自绘标题栏：去掉系统蓝条（decorations:false），顶栏变拖拽区 + 真实窗口按钮
html = html.replace('<div class="topbar">', '<div class="topbar" data-tauri-drag-region>')
html = html.replace('<div class="brand">', '<div class="brand" data-tauri-drag-region>')
html = html.replace(
    '<button class="icon-btn" id="settingsBtn" title="设置"><svg class="ic"><use href="#ic-gear"/></svg></button>',
    '''<button class="icon-btn" id="themeToggleBtn" title="切换到深色主题"><svg class="ic" aria-hidden="true"><use id="themeIconUse" href="#ic-moon"/></svg></button>
      <span class="winsep"></span>
      <button class="winbtn" id="btnWinMin" title="最小化"><svg width="12" height="12" viewBox="0 0 12 12"><path d="M1.5 6 H10.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg></button>
      <button class="winbtn" id="btnWinMax" title="最大化 / 还原"><svg width="12" height="12" viewBox="0 0 12 12"><rect x="1.8" y="1.8" width="8.4" height="8.4" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/></svg></button>
      <button class="winbtn winbtn-close" id="btnWinClose" title="关闭"><svg width="12" height="12" viewBox="0 0 12 12"><path d="M2 2 L10 10 M10 2 L2 10" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg></button>''')

# 16b. 顶栏不再有设置齿轮（左侧导航已有入口）：删掉原型对 settingsBtn 的监听，避免 TypeError
html = re.sub(r'\$\("#settingsBtn"\)\.addEventListener\([^\n]*\n', "", html)
# 16c. 主题切换图标（太阳 / 月亮）
html = re.sub(
    r'(<symbol id="ic-note"[^\n]*?</symbol>)',
    r'\1\n  <symbol id="ic-sun" viewBox="0 0 24 24"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></symbol>\n  <symbol id="ic-moon" viewBox="0 0 24 24"><path d="M21 12.8A8.5 8.5 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/></symbol>',
    html, count=1)

# 17. 表情面板（内容与行为由 bridge.js 填充；不可写内联 display，否则覆盖 .open 类导致面板打不开）
# 必须放进 .chat-input 内部：面板 CSS 为 bottom:calc(100%+4px) 的 absolute 定位，
# 依赖 .chat-input{position:relative} 作锚点；放外面会相对整个 .chat-right 定位，渲染到视口上方（看不见）
html = html.replace('<div class="chat-input">',
                    '''<div class="chat-input">
              <div id="emojiPanel"></div>''', 1)

# 客户端专属 CSS（自绘标题栏 + 表情面板 + 聊天图片）
html = html.replace("</style>", """
/* ---- 客户端专属（build_ui 注入） ---- */
.topbar{user-select:none}
.winsep{width:1px;height:20px;background:var(--border-default);margin:0 4px}
.winbtn{width:36px;height:32px;display:flex;align-items:center;justify-content:center;border:none;background:transparent;border-radius:6px;cursor:pointer;color:var(--text-secondary)}
.winbtn:hover{background:rgba(0,0,0,.08);color:var(--text-primary)}
.winbtn-close:hover{background:#E5484D;color:#fff}
#emojiPanel{position:absolute;bottom:calc(100% + 4px);left:12px;width:352px;max-height:280px;overflow:auto;background:var(--bg-panel);border:1px solid var(--border-default);border-radius:10px;box-shadow:0 8px 24px rgba(43,41,38,.16);padding:8px;display:none;z-index:80}
#emojiPanel.open{display:block}
#emojiPanel button{font-size:18px;line-height:30px;height:30px;border:none;background:transparent;border-radius:6px;cursor:pointer}
#emojiPanel button:hover{background:rgba(0,0,0,.06)}
.emoji-tabs{display:flex;gap:4px;margin-bottom:6px;flex-wrap:wrap;position:sticky;top:-8px;margin:-8px -8px 6px;padding:8px 8px 6px;background:var(--bg-panel);border-bottom:1px solid var(--border-default);border-radius:10px 10px 0 0}
.emoji-tab{font-size:12px!important;height:24px!important;line-height:24px!important;padding:0 8px!important;border-radius:12px!important;color:var(--text-secondary)}
.emoji-tab.on{background:var(--brand-50)!important;color:var(--brand-700)!important;font-weight:600}
.ep-grid{display:grid;grid-template-columns:repeat(8,1fr);gap:2px}
.ep-imggrid{display:grid;grid-template-columns:repeat(6,1fr);gap:6px}
.ep-imggrid img{width:100%;aspect-ratio:1;object-fit:contain;cursor:pointer;border-radius:8px;background:var(--bg-body)}
.ep-imggrid img:hover{background:var(--brand-50);transform:scale(1.06)}
.chat-input{position:relative}
.img-msg{max-width:280px;max-height:220px;border-radius:10px;display:block;cursor:zoom-in}
.img-fallback{font-size:12px;color:var(--text-tertiary);padding:4px 2px}
/* 抖一抖 + 语音消息 */
html{background:var(--bg-panel)}
.chat-tools{flex-wrap:wrap}
@keyframes lanNudge{0%,100%{transform:translateX(0)}10%,50%,90%{transform:translateX(-9px)}30%,70%{transform:translateX(9px)}}
body.nudge-shake{animation:lanNudge .7s ease-in-out}
#voiceBtn{user-select:none;-webkit-user-select:none;touch-action:none;white-space:nowrap;min-width:104px;text-align:center}
#voiceBtn.rec{background:#FDECEC;color:#C62A2A}
.voice-msg{display:flex;align-items:center;gap:10px;min-width:170px}
.voice-play{width:30px;height:30px;border-radius:50%;border:none;background:var(--brand-500);color:#fff;font-size:12px;cursor:pointer;flex-shrink:0;display:flex;align-items:center;justify-content:center}
.voice-play:hover{background:var(--brand-600)}
.voice-wave{flex:1;height:18px;background:repeating-linear-gradient(90deg,currentColor 0 2px,transparent 2px 5px);opacity:.3;border-radius:2px;min-width:60px}
.voice-msg.playing .voice-wave{opacity:.8;animation:voiceBar .5s ease-in-out infinite alternate}
@keyframes voiceBar{from{transform:scaleX(.55);transform-origin:left}to{transform:scaleX(1);transform-origin:left}}
.voice-dur{font-size:12px;color:inherit;opacity:.75;font-variant-numeric:tabular-nums}
/* 导航多了一项「聊天室」：窗口很矮时侧栏自己滚动，不挤掉底部的「设置」 */
.sidenav{overflow-y:auto}
/* ---- 互动功能（找电脑 / 聊天室 / 投票接龙），样式随 extras.js 一并生效 ---- */
.op-label{font-size:11px;color:var(--text-tertiary);margin:12px 0 6px}
</style>""", 1)

# 18. 品牌更名：大橘 → LanMate（LANMate 谐音）
html = html.replace("大橘", "LanMate")


# 19. 关于区：作者信息 + 开源仓库链接（替换原型演示的"开源许可"行）
html = html.replace(
    '''<div style="font-size:11px;color:var(--text-tertiary);padding-top:8px"><a href="javascript:void(0)" style="color:var(--brand-600)" onclick="showToast('原型演示：打开开源许可页面')">开源许可</a> · 免费使用 · 无广告</div>''',
    '''<div style="font-size:12px;color:var(--text-tertiary);padding-top:10px;line-height:2">
              <div>作者：<b style="color:var(--text-primary)">清如许</b></div>
              <div>开源：<a href="https://github.com/macwx/LANMate" target="_blank" style="color:var(--brand-600)">github.com/macwx/LANMate</a> · 觉得好用请点个 Star</div>
              <div>博客：<a href="https://www.macw.cc" target="_blank" style="color:var(--brand-600)">www.macw.cc</a> · MIT 许可 · 免费使用 · 无广告</div>
            </div>''')

# 21. v0.19.0 结构合并：聊天室并入聊天页 Tab、传输管理并入文件站 Tab；设置页扩充

def _replace_section(h, sid, new_inner):
    pat = re.compile(r'(<section class="page"[^>]*id="' + re.escape(sid) + r'"[^>]*>)(.*?)(</section>)', re.S)
    m = pat.search(h)
    assert m, "未找到页面 section: " + sid
    return h[:m.start()] + m.group(1) + "\n" + new_inner + "\n      " + m.group(3) + h[m.end():]


def _pop_section_inner(h, sid):
    pat = re.compile(r'<section class="page"[^>]*id="' + re.escape(sid) + r'"[^>]*>(.*?)</section>', re.S)
    m = pat.search(h)
    assert m, "未找到待合并 section: " + sid
    return h[:m.start()] + h[m.end():], m.group(1)


# 侧栏移除「聊天室」「传输管理」独立入口（功能分别收进聊天页与文件站，DOM 内徽标 id 迁移保留）
for nav_line in [
    '      <button class="nav-item" data-page="room" title="公共聊天室"><svg class="ic"><use href="#ic-user"/></svg><span class="lbl">聊天室</span><span class="nav-badge" id="navBadgeRoom">1</span></button>\n',
    '      <button class="nav-item" data-page="transfers" title="传输管理"><svg class="ic"><use href="#ic-transfer"/></svg><span class="lbl">传输管理</span><span class="nav-badge warn" id="navBadgeTransfer">1</span></button>\n',
]:
    assert nav_line in html, "侧栏导航模板未匹配: " + nav_line[:60]
    html = html.replace(nav_line, "", 1)

# 21a. 聊天室 → 聊天页第三个 Tab（tabs 移到聊天页顶部全宽，选中 room 时隐藏左侧会话列）
html, room_inner = _pop_section_inner(html, "page-room")
room_inner = room_inner.replace("<h2>公共聊天室</h2>", "").strip()
chat_tabs_html = (
    '<div class="chat-tabs">'
    '<button class="chat-tab active" data-ctab="msg">消息</button>'
    '<button class="chat-tab" data-ctab="room">聊天室 <span class="nav-badge" id="navBadgeRoom">0</span></button>'
    '</div>'
)
m_chat = re.search(r'(<section class="page" id="page-chat">)(.*?)(</section>)', html, re.S)
assert m_chat, "未找到 #page-chat"
chat_inner = m_chat.group(2)
old_tabs_m = re.search(r'\s*<div class="chat-tabs">.*?</div>', chat_inner, re.S)
assert old_tabs_m and 'data-ctab="mass"' in old_tabs_m.group(0), "聊天页原 chat-tabs 未匹配"
chat_inner = chat_inner[:old_tabs_m.start()] + chat_inner[old_tabs_m.end():].strip()
# 去掉外层缩进后拼回，末尾 </div> 是 .chat-split 的闭合标签
new_chat_inner = (
    "        " + chat_tabs_html + "\n"
    + chat_inner.rstrip() + "\n"
    '        <div id="chatRoomPane" style="display:none;flex:1;min-height:0;flex-direction:column;padding:12px 20px 14px">\n'
    "          " + room_inner + "\n"
    "        </div>\n"
)
html = _replace_section(html, "page-chat", new_chat_inner)

# 21b. 传输管理 → 文件站第三个 Tab
html, tr_inner = _pop_section_inner(html, "page-transfers")
tr_inner = tr_inner.replace("<h2>传输管理</h2>", "").strip()
fs_others_btn = '<button data-ftab="others">浏览他人 <span class="badge gray" id="fsOnlineCnt">3</span></button>'
assert fs_others_btn in html, "文件站 fsTabs 模板未匹配"
html = html.replace(
    fs_others_btn,
    fs_others_btn + '\n          <button data-ftab="transfers" style="position:relative">传输管理 <span class="nav-badge warn" id="navBadgeTransfer">0</span></button>',
    1,
)
fs_pane = (
    '<div id="fsTransfers" style="display:none;flex:1;min-height:0;flex-direction:column">\n'
    "          " + tr_inner + "\n"
    "        </div>"
)
m_files = re.search(r'(<section class="page" id="page-files">)(.*?)(</section>)', html, re.S)
assert m_files, "未找到 #page-files"
html = _replace_section(html, "page-files", m_files.group(2).strip() + "\n        " + fs_pane)

# 21c. 清理原型假进度定时器与假「全部暂停」监听（真实任务由后端事件驱动，假定时器会篡改进度并误报完成）
html, n_fake = re.subn(r"/\* 进度自动推进 \*/\s*setInterval\(\(\)=>\{.*?\},700\);\s*", "", html, flags=re.S)
assert n_fake == 1, "假进度定时器未匹配删除"
html = re.sub(r'\$\("#pauseAllBtn"\)\.addEventListener\("click",\(\)=>\{.*?\n\}\);\s*', "", html, count=1, flags=re.S)

# 21d. 内联 showPage / renderChat / renderChatRight / updateStatusbar 适配合并后的 Tab
old_show = re.search(r"function showPage\(id\)\{.*?\n\}", html, flags=re.S)
assert old_show and 'p.id==="page-"+id' in old_show.group(0), "showPage 原型函数未匹配"
html = html.replace(old_show.group(0), '''function showPage(id){
  if(id==="room"){id="chat";state.chatTab="room"}
  else if(id==="transfers"){id="files";state.fsTab="transfers"}
  state.page=id;
  $$(".page").forEach(p=>p.classList.toggle("active",p.id==="page-"+id));
  $$(".sidenav .nav-item[data-page]").forEach(n=>n.classList.toggle("active",n.dataset.page===id));
  if(id==="chat")renderChat();
  if(id==="files"){if(typeof renderFileStation==="function")renderFileStation();if(state.fsTab==="transfers")renderTransfers()}
  if(id==="transfers")renderTransfers();
  if(id==="machines")renderMachines();
  if(id==="tools")renderTools();
  if(id==="notes")renderNotes();
  if(id==="dispatch")renderWizard("d");
}''', 1)

sync_chat_fn = '''function syncChatLayout(){
  const room=state.chatTab==="room";
  $$(".chat-tab").forEach(x=>x.classList.toggle("active",x.dataset.ctab===(state.chatTab==="mass"?"msg":state.chatTab)));
  const cs=document.querySelector("#page-chat .chat-split");
  if(cs)cs.style.display=room?"none":"flex";
  const left=document.querySelector("#page-chat .chat-left"),div=$("#chatDivider"),right=document.querySelector("#page-chat .chat-right"),rp=$("#chatRoomPane");
  if(left)left.style.display=room?"none":"";
  if(div)div.style.display=room?"none":"";
  if(right)right.style.display=room?"none":"";
  if(rp)rp.style.display=room?"flex":"none";
}
function renderChat(){
  syncChatLayout();
  const left=$("#chatLeftBody");
  if(state.chatTab==="room"){
    left.innerHTML="";$("#chatLeftFoot").style.display="none";
  }else if(state.chatTab==="msg"){'''
old_rc_all = '''function renderChat(){
  const left=$("#chatLeftBody");
  if(state.chatTab==="msg"){'''
assert old_rc_all in html, "renderChat 开头未匹配"
html = html.replace(old_rc_all, sync_chat_fn, 1)

# 群发收进「消息」列表内：入口内聚 + 返回消息列表；修复空会话残留旧头部与假展开收件人按钮
_chat_pairs = [
    ('<div class="search-box" style="margin-bottom:8px;height:28px"><svg class="ic ic-s"><use href="#ic-search"/></svg><input placeholder="搜索会话" oninput="filterSessions(this.value)"></div>', '<div class="search-box" style="margin-bottom:8px;height:28px"><svg class="ic ic-s"><use href="#ic-search"/></svg><input placeholder="搜索会话" oninput="filterSessions(this.value)"></div><button class="btn btn-secondary btn-sm" style="width:100%;margin-bottom:10px" onclick="openChatMass([])">📢 发起群发</button>'),
    ('<div class="search-box" style="margin-bottom:8px;height:28px"><svg class="ic ic-s"><use href="#ic-search"/></svg><input placeholder="搜索机器"></div>', '<button class="btn btn-text btn-sm" style="margin-bottom:4px;padding-left:0" onclick="exitMassMode()">← 返回消息列表</button><div class="search-box" style="margin-bottom:8px;height:28px"><svg class="ic ic-s"><use href="#ic-search"/></svg><input placeholder="搜索机器"></div>'),
    ('    if(!s){stream.innerHTML="";return}', '    if(!s){head.innerHTML="";stream.innerHTML=\'<div class="empty-state">选择左侧会话开始聊天，或点击列表上方的「发起群发」</div>\';return}'),
    ('<div><div class="ch-name">群发</div><div class="ch-sub">已选 <b>${state.massSelected.size}</b> 台</div></div>', '<div style="flex:1;min-width:0"><div class="ch-name">群发</div><div class="ch-sub">已选 <b>${state.massSelected.size}</b> 台 <button class="btn btn-text" style="height:20px;font-size:12px" onclick="toggleMassNames(this)">展开收件人 ▾</button><div id="massNameBox" style="display:none;margin-top:4px;font-size:12px;color:var(--text-secondary);max-height:60px;overflow:auto"></div></div></div>'),
    ('  updateMassFoot();\n  renderChatRight();', '  updateMassFoot();\n  const ci=$("#chatInput");if(ci)ci.placeholder=state.chatTab==="mass"?("群发消息：发送给左侧勾选的 "+state.massSelected.size+" 台机器（未勾选不会发出）"):"输入消息，Enter 发送，Shift+Enter 换行";\n  renderChatRight();'),
]
for _o, _n in _chat_pairs:
    assert html.count(_o) == 1, "聊天内联模板未唯一匹配: " + _o[:60]
    html = html.replace(_o, _n)

rcr_old = '''function renderChatRight(){
  const head=$("#chatHead"),stream=$("#chatStream");'''
rcr_new = '''function renderChatRight(){
  if(state.chatTab==="room"){if(typeof window.roomRefresh==="function")window.roomRefresh();return}
  const head=$("#chatHead"),stream=$("#chatStream");'''
assert rcr_old in html, "renderChatRight 开头未匹配"
html = html.replace(rcr_old, rcr_new, 1)
html = html.replace(
    '''  $("#navBadgeTransfer").textContent=TRANSFERS.failed.length;
  $("#navBadgeTransfer").classList.toggle("show",TRANSFERS.failed.length>0);''',
    '''  const nbt=$("#navBadgeTransfer");if(nbt){nbt.textContent=TRANSFERS.failed.length;nbt.classList.toggle("show",TRANSFERS.failed.length>0)}''',
    1,
)

# 21e. 设置页：默认目录三个操作按钮 + 持久化说明
old_dir_ctrl = '''<div class="s-main"><div class="s-name">默认保存目录</div><div class="s-desc">接收文件保存位置</div></div>
              <div class="s-ctrl" style="display:flex;gap:6px"><input class="pkg-param" style="width:180px" value="C:\\Downloads"><button class="btn btn-secondary btn-sm" onclick="showToast('原型演示：打开目录选择器')">更改</button></div>'''
new_dir_ctrl = '''<div class="s-main"><div class="s-name">默认保存目录</div><div class="s-desc">接收文件的保存位置（保存在配置文件中，重启后仍生效；更改立即应用到新下载）</div></div>
              <div class="s-ctrl" style="display:flex;gap:6px;flex-wrap:wrap"><input class="pkg-param" id="setRecvDirInput" style="width:220px" placeholder="接收目录路径"><button class="btn btn-secondary btn-sm" onclick="changeRecvDir()">选择目录</button><button class="btn btn-secondary btn-sm" onclick="openRecvDir()">打开</button><button class="btn btn-text btn-sm" onclick="resetRecvDir()">恢复默认</button></div>'''
# 上面 id 替换在第 14 步已做过一次：先还原为已替换形态再匹配（或直接匹配带 id 形态）
if old_dir_ctrl not in html:
    old_dir_ctrl = ('<div class="s-main"><div class="s-name">默认保存目录</div><div class="s-desc">接收文件保存位置</div></div>\n'
                    '              <div class="s-ctrl" style="display:flex;gap:6px"><input class="pkg-param" style="width:180px" id="setRecvDirInput" value="">'
                    '<button class="btn btn-secondary btn-sm" onclick="changeRecvDir()">更改</button></div>')
assert old_dir_ctrl in html, "默认保存目录行未匹配"
html = html.replace(old_dir_ctrl, new_dir_ctrl, 1)

# 21f. 软件部署：旧两开关替换为三档下拉
i_allow = html.find('id="setAllowDeploy"')
assert i_allow > 0, "setAllowDeploy 未找到"
allow_start = html.rfind('<div class="set-row">', 0, i_allow)
html = remove_div_block(html, allow_start)
i_exec = html.find('id="deployExecRow"')
assert i_exec > 0, "deployExecRow 未找到"
exec_start = html.rfind('<div class="set-row" id="deployExecRow"', 0, i_exec + 30)
assert exec_start > 0, "deployExecRow div 起点未匹配"
html = remove_div_block(html, exec_start)
deploy_mode_row = '''<div class="set-row" id="deployModeRow">
              <div class="s-ico"><svg class="ic ic-s"><use href="#ic-deploy"/></svg></div>
              <div class="s-main"><div class="s-name">软件部署（对方推送安装包）</div><div class="s-desc">关闭：仅作为普通文件接收，不自动安装；每次询问：下载前先弹窗征求同意；自动安装运行：下载后静默安装（仅限身份已验证的 Windows 对端，谨慎开启）</div></div>
              <div class="s-ctrl"><select class="select" id="setDeployMode" style="width:170px"><option value="off">关闭（当普通文件）</option><option value="ask">每次询问我</option><option value="always">自动安装运行</option></select></div>
            </div>
            '''
html = html[:allow_start] + deploy_mode_row + html[allow_start:]

# 21g. 新增设置分组「截图与快捷键」「界面与菜单」
nav_anchor_install = '<button data-anchor="set-install"><svg class="ic ic-s"><use href="#ic-deploy"/></svg>安装与自启</button>'
assert nav_anchor_install in html, "设置导航 install 锚点未匹配"
html = html.replace(
    nav_anchor_install,
    '<button data-anchor="set-shortcut"><svg class="ic ic-s"><use href="#ic-search"/></svg>快捷键</button>\n'
    '          <button data-anchor="set-nav"><svg class="ic ic-s"><use href="#ic-monitor"/></svg>菜单与界面</button>\n'
    "          " + nav_anchor_install,
    1,
)
nav_group_html = '''<div class="set-group" id="set-shortcut">
            <h4>截图与快捷键</h4>
            <div class="set-row">
              <div class="s-ico"><svg class="ic ic-s"><use href="#ic-folder"/></svg></div>
              <div class="s-main"><div class="s-name">全局截图快捷键</div><div class="s-desc">在任何界面按下即框选截图；点击输入框后按下新组合键立即生效（需含 Ctrl/Alt/Shift，或用 F1-F12 / PrintScreen；不能与 Alt+Z 冲突）</div></div>
              <div class="s-ctrl" style="display:flex;gap:6px;align-items:center">
                <input class="select" id="shotHotkeyInput" readonly style="width:150px" placeholder="点击录入快捷键" value="Alt+Shift+A">
                <button class="btn btn-text btn-sm" onclick="clearShotHotkey()">禁用</button>
                <button class="btn btn-text btn-sm" onclick="resetShotHotkey()">恢复默认</button>
              </div>
            </div>
            <div class="set-row">
              <div class="s-ico"><svg class="ic ic-s"><use href="#ic-monitor"/></svg></div>
              <div class="s-main"><div class="s-name">呼出主窗口</div><div class="s-desc">固定快捷键 Alt+Z（主窗口藏在托盘时按下即可呼出）</div></div>
              <div class="s-ctrl"><span class="mono" style="font-size:13px;color:var(--text-secondary)">Alt+Z</span></div>
            </div>
          </div>
          <div class="set-group" id="set-nav">
            <h4>侧栏菜单显示</h4>
            <div class="set-row" style="align-items:flex-start">
              <div class="s-ico"><svg class="ic ic-s"><use href="#ic-monitor"/></svg></div>
              <div class="s-main" style="flex:1"><div class="s-name">功能入口开关</div><div class="s-desc">关闭后对应图标从左侧菜单隐藏（已接收的文件与功能本身不受影响）；机器列表、聊天（含聊天室）、设置固定显示</div>
                <div id="navToggleBox" style="display:grid;grid-template-columns:repeat(2,minmax(180px,1fr));gap:6px 18px;margin-top:10px">
                  <label style="display:flex;align-items:center;justify-content:space-between;font-size:13px;cursor:pointer">文件站（含传输管理）<button class="switch on" data-nav-visible="files"></button></label>
                  <label style="display:flex;align-items:center;justify-content:space-between;font-size:13px;cursor:pointer">传送<button class="switch on" data-nav-visible="dispatch"></button></label>
                  <label style="display:flex;align-items:center;justify-content:space-between;font-size:13px;cursor:pointer">软件部署<button class="switch on" data-nav-visible="deploy"></button></label>
                  <label style="display:flex;align-items:center;justify-content:space-between;font-size:13px;cursor:pointer">设备<button class="switch on" data-nav-visible="assets"></button></label>
                  <label style="display:flex;align-items:center;justify-content:space-between;font-size:13px;cursor:pointer">工具箱<button class="switch on" data-nav-visible="tools"></button></label>
                  <label style="display:flex;align-items:center;justify-content:space-between;font-size:13px;cursor:pointer">便签<button class="switch on" data-nav-visible="notes"></button></label>
                </div>
              </div>
            </div>
          </div>
          '''
grp_install_marker = '<div class="set-group" id="set-install"'
gi_pos = html.find(grp_install_marker)
assert gi_pos > 0, "set-install 分组未找到"
html = html[:gi_pos] + nav_group_html + "          " + html[gi_pos:]

# 21h. 部署确认弹窗（插在主内联 <script> 之前，确保不在 TAIL 截断处之外）
ask_modal = '''  <div class="modal-mask" id="deployAskModal">
    <div class="modal" style="max-width:460px">
      <div class="modal-head"><svg class="ic ic-s" style="color:var(--brand-500)"><use href="#ic-deploy"/></svg>软件部署确认<button class="icon-btn" style="margin-left:auto" title="收起（稍后从横幅打开）" onclick="deployAskChoice('minimize')"><svg class="ic ic-s"><use href="#ic-x"/></svg></button></div>
      <div style="padding:14px 20px 6px" id="deployAskBody"></div>
      <div style="display:flex;gap:8px;justify-content:flex-end;padding:12px 20px 16px;flex-wrap:wrap">
        <button class="btn btn-text btn-sm" style="color:var(--danger)" onclick="deployAskChoice('reject')">拒绝</button>
        <button class="btn btn-text btn-sm" onclick="deployAskChoice('minimize')">收起</button>
        <button class="btn btn-secondary btn-sm" onclick="deployAskChoice('save')">仅保存文件</button>
        <button class="btn btn-primary btn-sm" onclick="deployAskChoice('install')">允许并安装</button>
      </div>
    </div>
  </div>
'''
main_script_pos = html.rfind("<script>", 0, html.find("function showPage(id){"))
assert main_script_pos > 0, "主内联 script 起点未找到"
html = html[:main_script_pos] + ask_modal + "  " + html[main_script_pos:]

# 21i. 合并后的样式补丁
html = html.replace("</style>", """
/* ---- v0.19.0：聊天室 / 传输合并与设置扩展 ---- */
#page-chat>.chat-tabs{height:38px;flex-shrink:0;padding:0 10px}
#page-chat>.chat-tabs .chat-tab{flex:0 0 auto;padding:0 20px;position:relative}
#chatRoomPane .page-head{margin-bottom:10px}
#fsTransfers .page-head{margin-bottom:12px}
#navToggleBox label{cursor:pointer;padding:4px 0}
#shotHotkeyInput{cursor:pointer;text-align:center}
</style>""", 1)


# 4+15. 删除开场演示块，补全尾部并挂 bridge.js

# 20. 表情包清单：扫描 ui/emoji 目录生成 manifest，注入为 window.__EMOJI_MANIFEST__
#     （tieba 目录只收 png 清晰版，跳过同编号 jpg 缩略图；文件名按自然数字排序）
def _nat_key(name):
    return [int(t) if t.isdigit() else t for t in re.split(r"(\d+)", name)]

emoji_dir = os.path.join(os.path.dirname(DST), "emoji")
manifest = {}
if os.path.isdir(emoji_dir):
    for pack in sorted(os.listdir(emoji_dir)):
        pd = os.path.join(emoji_dir, pack)
        if not os.path.isdir(pd):
            continue
        if pack == "tieba":
            files = [f for f in os.listdir(pd) if f.lower().endswith(".png")]
        else:
            files = [f for f in os.listdir(pd)
                     if f.lower().endswith((".png", ".jpg", ".gif"))]
        manifest[pack] = sorted(files, key=_nat_key)

MANIFEST_JS = '<script>window.__EMOJI_MANIFEST__=' + json.dumps(manifest, ensure_ascii=False) + ';</script>'
# 多语言脚本必须先于 bridge.js 加载：bridge 启动时会调用 window.__I18N__.set(配置里的语言)，
# 顺序反了的话这一步可能赶在 i18n.js 执行之前，界面语言就不能按配置恢复
TAIL = ('</script>\n' + MANIFEST_JS + '\n<script src="i18n.js"></script>\n<script src="bridge.js"></script>\n<script src="extras.js"></script>\n</body>\n</html>\n')
demo_start = html.find("/* 开场演示")
if demo_start > 0:
    html = html[:demo_start].rstrip() + "\n" + TAIL
else:
    html = re.sub(r"</script>\s*(</body>\s*</html>\s*)?$", TAIL, html, count=1)

# 21h. 机器详情卡原型残留修复与孤儿函数清理；版本占位符回填
_o_dep_fake = r"""<button class="btn btn-secondary" onclick="showToast('软件部署开发中：请先用发送文件发送安装包')">部署软件</button>"""
_n_dep_real = r"""<button class="btn btn-secondary" onclick="openDeployForPeer('${m.id}')">部署软件</button>"""
assert html.count(_o_dep_fake) == 1, "详情卡假部署按钮未匹配"
html = html.replace(_o_dep_fake, _n_dep_real)
assert html.count("prefillWizard('dispatch','${m.id}')") == 1, "详情卡发送文件死参数未匹配"
html = html.replace("prefillWizard('dispatch','${m.id}')", "prefillWizard('d','${m.id}')")
html, _n_fs1 = re.subn(r'function fsEnter\(i\)\{[^\n]*\n[^\n]*\n', '', html, count=1)
html, _n_fs2 = re.subn(r'function fsJump\(p\)\{[^\n]*\n', '', html, count=1)
assert _n_fs1 == 1 and _n_fs2 == 1, "孤儿 fsEnter/fsJump 未匹配"
html = html.replace("__VER__", VER)

# 21k. 侧栏默认关部署说明、AI 模型设置组与 AI 弹窗（全部在写盘前执行）
_nav_inst_anchor = '<button data-anchor="set-install"><svg class="ic ic-s"><use href="#ic-deploy"/></svg>安装与自启</button>'
assert html.count(_nav_inst_anchor) == 1, "安装与自启导航锚点未唯一匹配"
html = html.replace(_nav_inst_anchor,
    '<button data-anchor="set-ai"><svg class="ic ic-s"><use href="#ic-gauge"/></svg>AI 助手</button>\n          ' + _nav_inst_anchor, 1)

_ai_grp = r"""<div class="set-group" id="set-ai">
            <h4>AI 助手</h4>
            <div style="margin:4px 0 14px;padding:22px 16px;border:1px dashed var(--border-default);border-radius:12px;text-align:center;background:var(--bg-tertiary,rgba(128,128,128,.06))">
              <div style="font-size:26px;line-height:1">🚧</div>
              <div style="font-size:14px;font-weight:600;margin-top:8px">AI 助手 · 待开发</div>
              <div style="font-size:12px;color:var(--text-tertiary);margin-top:6px;line-height:1.6">独立 AI 功能正在规划中，敬请期待。当前已上线聊天页 AI 能力（总结聊天 / 润色草稿 / 回复建议），下方为该能力的模型接入配置。</div>
            </div>
            <div class="set-row">
              <div class="s-ico"><svg class="ic ic-s"><use href="#ic-gauge"/></svg></div>
              <div class="s-main"><div class="s-name">启用 AI 模型接入</div><div class="s-desc">使用 OpenAI 兼容接口，支持公网网关（如 new-api / DeepSeek）或内网自建模型（Ollama / vLLM，http 内网地址亦可，数据不出内网）</div></div>
              <div class="s-ctrl"><button class="switch" id="setAiEnabled"></button></div>
            </div>
            <div class="set-row">
              <div class="s-ico"><svg class="ic ic-s"><use href="#ic-link"/></svg></div>
              <div class="s-main"><div class="s-name">接口地址（Base URL）</div><div class="s-desc">填到 /v1 或完整 /v1/chat/completions 均可，例如 https://api.macw.cc/v1</div></div>
              <div class="s-ctrl"><input class="pkg-param" id="setAiBase" style="width:270px" placeholder="https://api.macw.cc/v1"></div>
            </div>
            <div class="set-row">
              <div class="s-ico"><svg class="ic ic-s"><use href="#ic-deploy"/></svg></div>
              <div class="s-main"><div class="s-name">模型名称</div><div class="s-desc">填写服务商提供的模型 ID</div></div>
              <div class="s-ctrl"><input class="pkg-param" id="setAiModel" style="width:270px" placeholder="例如 deepseek-chat / qwen2.5-32b-instruct"></div>
            </div>
            <div class="set-row">
              <div class="s-ico"><svg class="ic ic-s"><use href="#ic-shield"/></svg></div>
              <div class="s-main"><div class="s-name">API Key</div><div class="s-desc">仅保存在本机配置文件，仅在你点击 AI 功能时用于请求模型</div></div>
              <div class="s-ctrl"><input class="pkg-param" type="password" id="setAiKey" style="width:270px" placeholder="sk-..." autocomplete="off"></div>
            </div>
            <div class="set-row">
              <div class="s-ico"><svg class="ic ic-s"><use href="#ic-tools"/></svg></div>
              <div class="s-main"><div class="s-name">保存与连通性测试</div><div class="s-desc">隐私说明：只有当你主动点击聊天里的「AI」按钮并选择功能时，才把选中的文字发给模型；绝不自动上传聊天记录或文件</div></div>
              <div class="s-ctrl" style="display:flex;gap:8px"><button class="btn btn-secondary btn-sm" onclick="saveAiConfig(false)">保存配置</button><button class="btn btn-primary btn-sm" id="btnAiTest" onclick="testAiConfig()">测试连接</button></div>
            </div>
            <div id="aiTestOut" style="font-size:12px;line-height:1.5;padding:2px 0 8px 48px;word-break:break-all;color:var(--text-tertiary)"></div>
          </div>
          """
_inst_grp_anchor = '<div class="set-group" id="set-install"'
assert html.count(_inst_grp_anchor) == 1, "set-install 分组锚点未唯一匹配"
html = html.replace(_inst_grp_anchor, _ai_grp + "          " + _inst_grp_anchor, 1)

_qm_anchor = '<div class="dropdown" id="quickMenuWrap"'
assert html.count(_qm_anchor) == 1, "快捷短语下拉锚点未唯一匹配"
html = html.replace(_qm_anchor, '<button class="emoji-btn" title="AI 总结聊天 / 润色草稿 / 回复建议" onclick="openAiPanel()">🤖 AI</button>\n                ' + _qm_anchor, 1)

_ai_modal = r"""  <div class="modal-mask" id="aiModal">
    <div class="modal" style="max-width:620px;width:min(92vw,620px)">
      <div class="modal-head"><svg class="ic ic-s" style="color:var(--brand-500)"><use href="#ic-gauge"/></svg>AI 助手<button class="icon-btn" style="margin-left:auto" title="关闭" onclick="closeAiModal()"><svg class="ic ic-s"><use href="#ic-x"/></svg></button></div>
      <div style="padding:12px 20px 8px;display:flex;gap:8px;flex-wrap:wrap;border-bottom:1px solid var(--border-default)">
        <button class="btn btn-secondary btn-sm" onclick="aiRun('summary')">📝 总结最近聊天</button>
        <button class="btn btn-secondary btn-sm" onclick="aiRun('polish')">✨ 润色输入框草稿</button>
        <button class="btn btn-secondary btn-sm" onclick="aiRun('reply')">💬 给我 3 条回复建议</button>
      </div>
      <div id="aiResult" style="margin:14px 20px;padding:12px 14px;background:var(--bg-tertiary,rgba(128,128,128,.08));border-radius:8px;font-size:13px;line-height:1.7;max-height:42vh;overflow:auto;white-space:pre-wrap;word-break:break-word">选择一个功能生成结果。</div>
      <div id="aiActionBar" style="display:flex;gap:8px;justify-content:flex-end;padding:0 20px 16px;flex-wrap:wrap"></div>
    </div>
  </div>
"""
_msp = html.rfind("<script>", 0, html.find("function showPage(id){"))
assert _msp > 0, "主内联 script 起点二次定位失败"
html = html[:_msp] + _ai_modal + "  " + html[_msp:]

io.open(DST, "w", encoding="utf-8").write(html)

# 静态死引用检查：所有 $("#id") 必须对应存在的 id，否则内联脚本会中途 TypeError 中断初始化
_js = "\n".join(s for s in re.findall(r'<script[^>]*>(.*?)</script>', html, re.S) if "bridge.js" not in s[:50])
_ids = set(re.findall(r'id="([^"]+)"', html))
_dead = sorted({m.group(1) for m in re.finditer(r'\$\("#([A-Za-z0-9_-]+)"\)', _js) if m.group(1) not in _ids})
# 桥接层内容（外链文件，用于桥接功能检查）
bridge_path = os.path.join(os.path.dirname(DST), "bridge.js")
js = io.open(bridge_path, encoding="utf-8").read() if os.path.isfile(bridge_path) else ""

checks = {
    "无死元素引用": not _dead,
    "说明横幅已删": "静态原型说明" not in html,
    "原型字样已清": "· 原型" not in html,
    "演示按钮已删": "demo-btn id" not in html and 'class="demo-btn"' not in html,
    "窗口已铺满": "width:100vw;height:100vh" in html,
    "开场演示已删": "开场演示" not in html,
    "发送按钮在输入框右下": 'id="sendBtn"' in html and 'chat-editor' in html and 'onclick="sendChatMessage()"' in html,
    "分组管理已删": "groupMenuWrap" not in html,
    "资产详情已接真实现": "openAssetModal('${m.id}')" in html,
    "资产模态已保留": 'id="assetModal"' in html and "assetModalBody" in html,
    "资产页已实现": 'id="assetBody"' in html and "资产概览功能开发中" not in html,
    "内存磁盘假数据已删": "m.mem" not in html and "m.disk" not in html,
    "导航无占位": html.count("nav-item soon") == 0 and 'id="deployTargets"' in html,
    "假窗口按钮已删": "最小化到任务栏" not in html,
    "铃铛监听已删": "bellBtn" not in html,
    "窄窗悬浮监听已删": "btnNarrow" not in html and "btnFloat" not in html and "hideFloatWidget" not in html,
    "假扫描已删": "扫描中…（" not in html,
    "桥接层已接": "bridge.js" in html,
    "作者信息已加": "清如许" in html and "github.com/macwx/LANMate" in html,
    "开源许可演示已删": "打开开源许可页面" not in html,
    "表情面板内联样式已删": 'id="emojiPanel" style' not in html,
    "表情包清单已注入": "__EMOJI_MANIFEST__" in html and '"qq"' in html,
    "表情包资源已就位": os.path.isdir(os.path.join(os.path.dirname(DST), "emoji", "qq")),
    "设置项已精简": "并发传输数" not in html,
    "真实端口已填": 'value="43110" readonly' in html,
    "演示数据已掏空": "设计部-张伟" not in html and "const MACHINES = [];" in html and "const SESSIONS = [];" in html,
    "昵称可保存": "saveNickname()" in html,
    "聊天文件已接": "chatShareFile()" in html,
    "已更名LanMate": "大橘" not in html and "LanMate" in html,
    "自绘标题栏": "data-tauri-drag-region" in html and "btnWinClose" in html,
    "表情面板已加": 'onclick="toggleEmojiPanel()"' in html and 'id="emojiPanel"' in html,
    "图片消息样式": "img-msg" in html,
    "图片灯箱已加": 'id="imgLightbox"' in html and "closeLightbox()" in html,
    "传输记录真打开按钮": "原型演示：打开文件夹" not in html,
    "拖拽发送已接": "__handleDroppedFiles" in js and "drag-drop-file" in js,
    "历史持久化已接": "load_history" in js and "loadHistoryInto" in js,
    "空会话预览已防护": '(!last?"":' in html and 'last?last.time:""' in html,
    "群发空会话已防护": "(mass?mass.messages:[])" in html,
    "openChatWith已接历史": "_openChatWith" in js,
    "公告模态已加": 'id="noticeModal"' in html and "openNoticeModal()" in html and "sendNotice()" in html,
    "公告横幅已加": 'id="noticeBar"' in html and "renderNoticeBar" in js,
    "公告入口已加": 'onclick="openNoticeModal()"' in html,
    "快捷短语已加": 'id="quickMenuWrap"' in html and "toggleQuickMenu" in js and "insertQuickPhrase" in js,
    "短语按钮已接线": 'onclick="toggleQuickMenu(event)"' in html,
    "文件消息图片扩展名升级": 'isImg' in js and 'IMG|":"FILE|' in js,
    "短语管理已加": 'id="quickModal"' in html and "qmAdd()" in html and "set_quick_phrases" in js,
    "签名设置已加": 'id="setStatus"' in html and 'id="setSignature"' in html and 'onclick="saveProfile()"' in html,
    "导出入口已加": "exportChat()" in html and "export_chat_text" in js,
    "状态签名展示": "m.status" in html and "m.sig" in html,
    "目录打包已接": "zip_folder" in js and "path_kind" in js,
    "工具箱页已加": 'id="page-tools"' in html and 'id="btnSubnetScan"' in html and 'id="ndOutput"' in html,
    "便签页已加": 'id="page-notes"' in html and 'id="notesList"' in html and 'id="noteInput"' in html,
    "导航已加工具箱便签": 'data-page="tools"' in html and 'data-page="notes"' in html,
    "网段扫描已接线": "scan_subnet" in js and "startSubnetScan" in js and "scan-progress" in js,
    "网络诊断已接线": "net_ping" in js and "net_tracert" in js and "net_port_check" in js and "nettool-line" in js,
    "便签已接线": "note_list" in js and "noteAdd" in js and "note_delete" in js,
    "唤醒页已加": 'id="toolsWol"' in html and 'id="wolMac"' in html and 'id="btnWolSend"' in html,
    "唤醒已接线": "wol_send" in js and "wolSendMac" in js and "wol_history" in js,
    "ARP页已加": 'id="toolsArp"' in html and 'id="arpList"' in html and 'id="btnArpRefresh"' in html,
    "ARP已接线": "arp_table" in js and "arpRefresh" in js,
    "Ping监控页已加": 'id="toolsPingmon"' in html and 'id="pmChart"' in html and 'id="btnPmToggle"' in html,
    "Ping监控已接线": "ping_once" in js and "pmToggle" in js and "pmDraw" in js,
    "版本号与配置一致": f"版本 {VER}" in html,
    "收件箱页签已加": 'data-ttab="inbox"' in html and 'id="cntInbox"' in html,
    "收件箱已接线": "received_list" in js and "refreshInbox" in js and "received_forget" in js and "received_clear" in js and "openInboxPath" in js,
    "接收策略已接": "toggleAutoRecv(this)" in html and 'id="trustedPeers"' in html,
    "布尔开关已接": 'data-bool="block_incoming"' in html and 'data-bool="start_hidden"' in html and "原型演示：切换不接收文件" not in html,
    "身份认证开关已接": 'data-bool="auth_strict"' in html and "原型演示：切换只信任已验证的设备" not in html,
    "公告中心已接": 'id="noticeCenterModal"' in html and "clearNotices()" in html,
    "多语言已接": 'src="i18n.js"' in html and 'id="setLang"' in html and "原型演示：切换语言" not in html,
    "多语言先于桥接层加载": 'src="i18n.js"' in html and 'src="bridge.js"' in html and html.index('src="i18n.js"') < html.index('src="bridge.js"'),
    "截图按钮已接": "startScreenshot()" in html and "原型演示：框选屏幕区域并发送" not in html,
    "主题设置已接": 'id="setTheme"' in html and "原型演示：切换界面主题" not in html and "data-theme=\"dark\"]" in html,
    "加密开关已接": 'id="setTls"' in html and 'id="tlsFp"' in html and "原型演示：切换加密传输" not in html,
    "浏览器地址已接": "copyStationUrl()" in html and 'id="browserUrl"' in html and "192.168.1.23:8899" not in html,
    "传输行文字槽位固定宽": ".tr-line2 .t-rate{min-width:88px}" in html and "tr-txt" in js,
    "检查更新已接线": 'id="updStateTxt"' in html and "checkForUpdate" in js and "apply_nsis_update" in js and "installer_url" in js,
    "Windows无绿色自替换调用": "apply_self_update" not in js and "downloadPortableUpdate" not in js,
    "详情卡无假部署与死参数": "软件部署开发中" not in html and "prefillWizard('dispatch'" not in html,
    "更新源已接线": 'id="setUpdateUrl"' in html and "get_update_url" in js and "set_update_url" in js,
    "更新提醒已接线": "lanUpdateNotify" in js and "updNotifyOnce" in js and "__SELF_UPDATED__" in js,
    "输入框顶边可拖高": 'id="chatResizer"' in html and "resize:none" in html and "chat-resizer" in html,
    "短语菜单向上展开": "bottom:calc(100% + 8px)" in html,
    "顶栏改主题切换": 'id="themeToggleBtn"' in html and 'id="settingsBtn"' not in html and 'id="navSettings"' in html,
    "安装三项接真实": 'onclick="doInstallApp()"' in html and 'onclick="toggleAutostart(this)"' in html and 'onclick="doUninstallApp()"' in html,
    "版本号已展示": 'id="stVersion"' in html and 'id="aboutVersion"' in html,
    "发送页已改造": 'id="page-dispatch"' in html and "send-tile" in html and "addDispatchFolder" in html,
    "发送页单页化": 'id="dispatchSteps"' not in html and "dp-devs" in html and "toggleDispatchTarget" in html and "开始发送" in html,
    "会话列表宽度可拖拽": 'id="chatDivider"' in html and "pointerdown" in html,
    "扫描表含主机名列": "主机名" in html and "r.name" in js,
    "短语默认值兜底": "收到" in js and "set_quick_phrases" in js,
    "文件站徽标实更新": "fc.textContent=sharerPeers.length" in js,
    "安装命令已接线": "install_app" in js and "doInstallApp" in js,
    "卸载已接线": "uninstall_app" in js and "doUninstallApp" in js,
    "自启已接线": "set_autostart" in js and "toggleAutostart" in js,
    "设置页安装区块": "set-install" in html and "installStateTxt" in html and "setAutostart" in html,
    "抖一抖已接线": 'onclick="sendNudge()"' in html and "sendNudge" in js and "NUDGE|" in js,
    "语音按钮已加": 'id="voiceBtn"' in html and 'id="nudgeBtn"' in html,
    "语音已接线": "voiceStart" in js and "VOICE|" in js and "MediaRecorder" in js,
    "语音消息样式": "voice-msg" in html and "lanNudge" in html,
    "聊天室并入聊天页": 'data-ctab="room"' in html and 'id="chatRoomPane"' in html and 'data-page="room"' not in html and 'id="page-room"' not in html and 'id="navBadgeRoom"' in html and 'id="roomStream"' in html,
    "传输并入文件站": 'data-ftab="transfers"' in html and 'id="fsTransfers"' in html and 'data-page="transfers"' not in html and 'id="page-transfers"' not in html and 'id="navBadgeTransfer"' in html and 'id="transferList"' in html,
    "静态DOM id唯一": not [k for k, v in __import__("collections").Counter(re.findall(r'id="([A-Za-z0-9_-]+)"', html)).items() if v > 1],
    "无假进度定时器": "进度自动推进" not in html and "t.pct=Math.min" not in html,
    "设置快捷键与菜单组": 'id="set-shortcut"' in html and 'id="set-nav"' in html and 'id="shotHotkeyInput"' in html and 'data-nav-visible="notes"' in html,
    "部署三档下拉已加": 'id="setDeployMode"' in html and 'data-bool="allow_deploy"' not in html and 'id="deployExecRow"' not in html,
    "部署确认弹窗已加": 'id="deployAskModal"' in html and "deployAskChoice('install')" in html and "deployAskChoice('reject')" in html,
    "接收目录三按钮": 'id="setRecvDirInput"' in html and 'onclick="changeRecvDir()"' in html and 'onclick="openRecvDir()"' in html and 'onclick="resetRecvDir()"' in html,
    "互动功能入口已加": "findMachine('${m.id}')" in html and "requestFiles('${m.id}')" in html and "speedTest('${m.id}')" in html,
    "互动脚本已挂": 'src="extras.js"' in html
    and os.path.isfile(os.path.join(os.path.dirname(DST), "extras.js")),
    "网卡选择已加": 'id="nicSel"' in html and "list_net_interfaces" in js and "set_bind_ip" in js,
    "本机地址实时显示": 'id="stSelfIp"' in html and "updateSelfIp" in js and "本机 192.168.1.23" not in html,
    "群发收进消息列表": 'data-ctab="mass"' not in html and "exitMassMode" in html and "发起群发" in html,
    "设备命名已统一": '<span class="lbl">设备</span>' in html and '<h2>设备</h2>' in html and '>设备<button class="switch on" data-nav-visible="assets">' in html,
    "传送命名已统一": '<span class="lbl">传送</span>' in html and '<h2>传送</h2>' in html and '>传送<button class="switch on" data-nav-visible="dispatch">' in html,
    "工具箱无常用目录残留": 'data-ttab="dirs"' not in html and 'id="toolsDirs"' not in html and "quickDir" not in js and "quick_dirs_get" not in js,
    "无左下角假托盘标签": 'class="tray-hint"' not in html,
    "AI 助手已接入": 'id="set-ai"' in html and 'id="aiModal"' in html and "ai_chat" in js and "openAiPanel" in html,
}
print("index.html 构建完成: %d -> %d 字符" % (n0, len(html)))
fails = 0
for k, v in checks.items():
    print(("  [OK]   " if v else "  [FAIL] ") + k)
    fails += 0 if v else 1
# 残留的原型演示 toast（应仅剩“即将上线”页面内部的）
left = re.findall(r"原型演示：[^'\")]+", html)
print("残留原型演示 toast: %d 处" % len(left))
for x in sorted(set(left)):
    print("   -", x)
