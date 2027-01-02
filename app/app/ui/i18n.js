/* 多语言：界面文案的中文字符串 → 英文。
   用法：window.__I18N__.set("zh" | "en")。英文模式下按文本节点查表替换，
   动态生成的内容由 MutationObserver 在插入后翻译；切回中文时恢复原文。
   查不到的中文保持原样（人名、文件名、旧版本发来的消息内容不会被改动）。 */
(function () {
  const DICT = {
    // ---- 导航与标题 ----
    "机器列表": "Machines", "聊天": "Chat", "传输管理": "Transfers", "发送文件": "Send", "传送": "Transfer",
    "软件部署": "Deploy", "文件站": "Files", "资产概览": "Assets", "设备": "Devices", "工具箱": "Tools", "便签": "Notes",
    "设置": "Settings", "托盘": "Tray", "局域网通信管理器": "LAN messenger",
    // ---- 机器列表 ----
    "📢 发公告": "📢 Broadcast", "开始扫描网段": "Scan subnet", "分组管理 ▾": "Groups ▾",
    "新建分组": "New group", "重命名分组": "Rename group", "删除分组…": "Delete group…", "全部分组": "All groups",
    "在线优先": "Online first", "按昵称拼音": "By name", "搜索昵称 / IP / 主机名": "Search name / IP / host",
    "左右拖动调整会话列表宽度": "Drag to resize the session list", "点选左侧机器查看详情": "Select a machine on the left",
    "悬停机器项可快捷发消息 / 传文件": "Hover a machine to send a message or files",
    "发消息": "Send message", "传文件": "Send files", "查看资产": "View assets", "本机": "This PC",
    // ---- 聊天 ----
    "消息": "Messages", "群发": "Mass message", "搜索会话": "Search sessions", "搜索机器": "Search machines",
    "📎 文件": "📎 Files", "😀 表情": "😀 Emoji", "✂ 截图": "✂ Screenshot", "⚡ 短语 ▾": "⚡ Phrases ▾",
    "输入消息，Enter 发送，Shift+Enter 换行": "Type a message. Enter to send, Shift+Enter for a new line",
    "导出": "Export", "下载": "Download", "点击放大": "Click to enlarge", "我": "Me", "系统": "System",
    // ---- 传输 ----
    "进行中": "Active", "已完成": "Done", "失败": "Failed", "清空已完成": "Clear done", "全部暂停": "Pause all",
    "关闭页面不终止任务，后台继续": "Closing this page keeps tasks running",
    "没有进行中的传输": "No active transfers", "没有失败的传输": "No failed transfers",
    "还没有已完成的传输": "No completed transfers yet", "还没有收到过文件": "No received files yet",
    "发送或接收文件时，进度会实时显示在这里": "Progress appears here while files are being sent or received",
    "发送或接收完成的文件会保留在这里，点「打开文件夹」可直达本地文件": "Finished transfers stay here — click Open folder to locate the file",
    "发送失败的任务会出现在这里，可一键重试": "Failed transfers appear here and can be retried in one click",
    "对方发来的文件、浏览器上传的文件都会记录在这里": "Files from others and browser uploads are recorded here",
    "正在传输与已完成的文件记录都在这里 · 关闭页面不中断后台传输": "Active and finished transfers · closing the page will not stop them",
    "发送文件": "Send files",
    "打开文件夹": "Open folder", "打开所在文件夹": "Open folder", "重试": "Retry", "暂停": "Pause", "继续": "Resume",
    "取消": "Cancel", "连接中…": "Connecting…", "已创建下载任务": "Download started", "传输完成": "Transfer complete",
    "已暂停（保留断点，可继续）": "Paused (can be resumed)", "重连中…": "Reconnecting…", "传输失败": "Transfer failed",
    "已取消": "Cancelled", "对方离线，任务排队中": "Peer offline, queued",
    // ---- 批量分发 ----
    "选择文件": "Choose files", "选择内容": "Select content", "选择目标": "Choose targets", "选择设备": "Select devices",
    "发送进度": "Progress", "推送进度": "Progress", "下一步": "Next", "上一步": "Back",
    "附近的设备": "Nearby devices", "可选多个文件": "Multiple files allowed", "整个文件夹自动打包发送": "Folder is zipped automatically",
    "也可以把文件 / 文件夹拖拽到此处": "Or drop files / folders here",
    "开始分发": "Send", "开始发送": "Send", "已选": "Selected", "台": "devices", "浏览选择": "Browse", "尚未选择文件": "No files selected",
    "全部在线机器": "All online machines", "拖拽文件 / 文件夹到此处，或": "Drop files or folders here, or",
    // ---- 发送文件（单页） ----
    "要发送的文件": "Files to send", "支持文件与文件夹": "Files or folders", "发送到": "Send to",
    "点选要发送的设备": "Pick devices", "发送结果": "Results", "选择文件夹": "Choose folder",
    "全选在线": "Select all online", "清空选择": "Clear", "还没有选择文件": "No files selected yet",
    "重试失败项": "Retry failed", "清空并重新开始": "Clear and start over", "发送中…": "Sending…",
    "附近没有发现设备，请确认对方也在运行 LanMate 且在同一网段": "No nearby devices. Make sure LanMate is running on both sides on the same LAN.",
    "已选发送目标": "Target selected", "已清空，可发送下一批": "Cleared — ready for the next batch",
    "关闭页面不终止任务，后台继续": "Tasks keep running after this page is closed",
    // ---- 软件部署 ----
    "改用发送文件": "Use Send files instead", "改用传送": "Use Transfer instead", "1. 安装包": "1. Installer", "选择安装包": "Choose installer",
    "尚未选择安装包（支持 exe、msi）": "No installer selected (exe or msi)",
    "静默安装参数": "Silent install arguments",
    "exe 默认用 /S（Inno Setup 请填 /VERYSILENT /SUPPRESSMSGBOXES）；msi 自动用 /qn，无需填写": "exe uses /S by default (use /VERYSILENT /SUPPRESSMSGBOXES for Inno Setup); msi uses /qn automatically",
    "2. 目标电脑": "2. Target computers", "正在获取在线设备…": "Loading online devices…",
    "3. 部署进度": "3. Progress", "还没有部署任务": "No deployment yet", "开始部署": "Deploy",
    // ---- 文件站 ----
    "复制我的地址": "Copy my address", "我的共享": "My shares", "浏览他人": "Browse others",
    "刷新": "Refresh", "共享文件": "Share files", "停止共享": "Unshare", "暂无共享文件": "No shared files",
    "当前没有其他在线机器": "No other machines online", "对方暂无共享文件": "This machine has no shared files",
    "名称": "Name", "大小": "Size", "操作": "Actions",
    // ---- 资产概览 / 工具箱 / 便签 ----
    "本机信息直读；点击在线机器的「查看资产」实时拉取对方硬件信息": "Local hardware at a glance; click \"View assets\" on an online machine to fetch its details live",
    "本机网络小工具 · 全部本地执行，不上传任何数据": "Local network tools · everything runs on this machine, nothing is uploaded",
    "网段扫描": "Subnet scan", "网络诊断": "Diagnostics", "常用目录": "Quick folders", "远程唤醒": "Wake-on-LAN",
    "ARP 邻居": "ARP neighbors", "Ping 监控": "Ping monitor", "扫描我的网段（/24）": "Scan my subnet (/24)",
    "点击「扫描我的网段」，探测本机所在网段内的存活主机与开放端口": "Click \"Scan my subnet\" to find live hosts and open ports on this subnet",
    "路由追踪": "Traceroute", "端口探测": "Port check", "Ping": "Ping",
    "输入目标地址后选择上方工具，结果将显示在这里。": "Enter a target, then pick a tool above; results appear here.",
    "添加": "Add", "发送唤醒": "Wake up", "刷新 ARP 表": "Refresh ARP table",
    "开始监控": "Start", "停止监控": "Stop", "清空": "Clear",
    "当前延迟": "Current", "最小 / 平均 / 最大": "Min / Avg / Max", "已发": "Sent", "· 丢包": "· loss",
    "本机速记 · 自动保存，仅存本机": "Quick notes · saved automatically on this machine only", "保存": "Save",
    "记点东西…（Ctrl+Enter 保存）": "Write something… (Ctrl+Enter to save)",
    // ---- 设置 ----
    "外观": "Appearance", "本机身份": "Identity", "接收策略": "Receiving", "网络": "Network",
    "安装与自启": "Install & autostart", "关于": "About", "界面主题": "Theme",
    "深色模式适合光线较暗的环境；跟随系统时会随系统的外观自动切换": "Dark is easier on the eyes in low light; \"Follow system\" switches with the OS",
    "浅色": "Light", "深色": "Dark", "跟随系统": "Follow system",
    "昵称": "Name", "其他人看到的名称，必填": "The name others see (required)",
    "在线状态": "Status", "显示给其他人的状态": "Status shown to others", "在线": "Online", "忙碌": "Busy", "离开": "Away",
    "个性签名": "Signature", "显示在机器列表与聊天窗口": "Shown in the machine list and chat window",
    "自动接收发送的文件": "Auto-accept sent files",
    "开启后，对方发送的文件直接保存到接收目录；关闭后需在聊天中逐个点击接收（信任的设备仍自动接收）": "When on, files dispatched by others are saved to the receive folder; when off, each file must be accepted in the chat (trusted devices are still accepted automatically)",
    "不接收文件": "Block incoming files",
    "拒收对方发送的文件和浏览器上传，对方会收到提示；聊天和手动下载不受影响": "Refuse dispatched files and browser uploads; the sender is notified. Chat and manual downloads still work",
    "允许远程部署": "Allow remote deployment",
    "别人可以把安装包部署到这台电脑；关闭时对方发来的安装包只作为普通文件通知，不会自动接收": "Others can deploy installers to this computer; when off, installers sent by others appear as ordinary file notifications",
    "自动运行安装程序": "Run installers automatically",
    "收到部署包后自动静默安装（仅 Windows 的 exe、msi）；关闭时只下载到接收目录，不运行": "Silently install received packages (Windows exe / msi only); when off they are only downloaded",
    "信任的设备": "Trusted devices", "这些设备发来的文件无需确认，直接接收": "Files from these devices are accepted without confirmation",
    "加密传输": "Encrypted transfer",
    "与同样开启了加密的LanMate之间，文件和消息走加密通道；旧版本设备和浏览器访问仍用普通连接": "Files and messages to other LANMate instances with encryption on go through an encrypted channel; older versions and browsers still connect in plain mode",
    "默认保存目录": "Receive folder", "接收文件保存位置": "Where received files are saved", "更改": "Change",
    "发现端口 / 传输端口 / 文件站端口": "Discovery / message / file station ports",
    "修改后需重启应用生效": "Restart the app after changing",
    "安装到本机": "Install on this computer",
    "复制到系统的应用目录，可从桌面或启动器直接打开（无需管理员权限）": "Copy the app to the system applications folder so it shows up on the desktop or launcher (no admin rights needed)",
    "未安装": "Not installed", "安装": "Install", "开机自动启动": "Start at login",
    "登录系统后自动在后台运行（建议安装后开启）": "Run in the background after login (install first)",
    "启动时不显示窗口": "Start without a window",
    "启动后直接驻留托盘，点击托盘图标或按 Alt+Z 呼出主窗口": "Start in the tray; click the tray icon or press Alt+Z to open the window",
    "卸载": "Uninstall", "移除开机自启与安装副本（不影响当前运行的程序）": "Remove autostart and the installed copy (the running app is not affected)",
    "检查更新": "Check for updates", "当前已是最新版本": "You are up to date",
    "自定义更新源": "Custom update source",
    "可选。指向 latest.json（{version, notes, url, sha256}），企业内网可自建更新服务器": "Optional. Points to a latest.json ({version, notes, url, sha256}); enterprises can host their own update server",
    "开源许可": "License", "· 免费使用 · 无广告": "· Free · No ads",
    // ---- 公告 / 短语 ----
    "📢 发布全网公告": "📢 Broadcast notice",
    "公告以置顶横幅展示在对方窗口顶部": "The notice is pinned to the top of every recipient's window",
    "发送公告": "Send notice", "⚡ 管理快捷短语": "⚡ Manage phrases", "语言": "Language",
    // ---- 弹窗 ----
    "收到文件请求": "Incoming files", "保存位置": "Save to", "拒收": "Decline", "全部接收": "Accept all",
    "本次会话内不再询问": "Don't ask again this session", "资产详情": "Asset details", "图片预览": "Image preview",
    "关闭": "Close",
    // ---- 状态栏 ----
    "在线 · 已发现": "Online · found", "传输中": "Transferring", "排队": "Queued",
    // ---- 常用提示（完整句） ----
    "公告内容不能为空": "The notice is empty", "当前没有在线机器，公告未发送": "No machines online; notice not sent",
    "请先在左侧勾选收件人": "Select recipients on the left first", "请先选择一个会话再粘贴图片": "Select a chat before pasting an image",
    "请先选择一个会话再截图": "Select a chat before taking a screenshot", "请先选择一个会话再发表情": "Select a chat before sending an emoji",
    "请先选择一个会话再发送图片": "Select a chat before sending an image", "请先选择一个要导出的会话": "Select a chat to export",
    "请先在左侧选择一个会话，再拖入文件发送": "Select a chat on the left before dropping files",
    "对方已离线，无法发送文件": "Peer is offline; file not sent", "对方已离线，无法发送图片": "Peer is offline; image not sent",
    "对方已离线，无法发表情": "Peer is offline; emoji not sent", "离线，无法发送": "Offline; not sent",
    "发送失败": "Failed to send", "未知原因": "unknown reason", "未知错误": "Unknown error",
    "该文件已在下载中，可在传输管理查看进度": "This file is already downloading; see Transfers for progress",
    "已刷新：当前在线": "Refreshed; online:", "已清空已完成记录": "Cleared completed records",
    "昵称不能为空": "Name cannot be empty", "昵称过长（最多 20 个字符）": "Name is too long (20 characters max)",
    "身份信息已保存": "Profile saved", "设置失败：": "Setting failed: ", "保存失败：": "Save failed: ",
    "操作失败：": "Operation failed: ", "复制失败，请手动输入：": "Copy failed; please type it manually: ",
    "收到浏览器上传的文件": "File uploaded from a browser", "已保存到接收目录": "Saved to the receive folder",
    "收件箱": "Inbox", "浏览器上传": "Browser upload", "还没有收到过文件": "No files received yet",
    "收到的文件会记录在这里，重启后仍保留": "Files you receive are listed here and kept after restart",
    "清空记录": "Clear records", "已清空收件记录": "Inbox records cleared",
    "已删除记录（文件仍保留在接收目录）": "Record removed; the file stays in the receive folder",
    "删除记录": "Remove record",
    "已开启加密传输，几秒内对其他人生效": "Encryption on; takes effect for others within seconds",
    "已关闭加密传输": "Encryption off", "取消信任": "Untrust",
    "已开启：分发的文件自动接收": "On: dispatched files are accepted automatically",
    "已关闭：分发的文件需点击接收，信任的设备仍自动接收": "Off: dispatched files must be accepted manually; trusted devices are still automatic",
    "已开启：不接收对方发来的文件": "On: incoming files are refused", "已关闭：恢复接收文件": "Off: incoming files are accepted again",
    "已开启：启动后不显示窗口，驻留托盘": "On: starts in the tray without a window",
    "已关闭：启动时显示主窗口": "Off: the main window is shown at startup",
    "已开启：别人可以向这台电脑部署软件": "On: others can deploy software to this computer",
    "已关闭：对方发来的安装包只作为普通文件": "Off: installers from others are treated as ordinary files",
    "已开启：收到的部署包会自动静默安装": "On: received packages are installed silently",
    "已关闭：部署包只下载，不运行": "Off: packages are only downloaded, not run",
    "已安装 ✓": "Installed", "安装中…": "Installing…", "安装失败：": "Install failed: ",
    "已安装到「应用程序」文件夹": "Installed to the Applications folder",
    "安装完成，已创建桌面与开始菜单快捷方式": "Installed; desktop and Start menu shortcuts created",
    "已移除开机自启与安装副本": "Autostart and the installed copy were removed",
    "已卸载：快捷方式与开机自启已移除": "Uninstalled; shortcuts and autostart removed", "卸载失败：": "Uninstall failed: ",
    "已开启开机自启": "Start at login enabled", "已关闭开机自启": "Start at login disabled",
    "更新源已保存": "Update source saved", "更新源已清除": "Update source cleared",
    "正在检查更新…": "Checking for updates…", "检查中…": "Checking…", "下载安装包": "Download", "下载页": "Download page",
    "未配置下载地址": "No download address configured", "请求更新失败：": "Update request failed: ",
    "新版本已下载": "New version downloaded", "更新失败：": "Update failed: ",
    "发现新版本": "New version available",
    "正在运行新版本，可在 设置→关于 获取更新": "is running a newer version; update via Settings → About",
    "请先选择安装包": "Choose an installer first", "请先勾选目标电脑": "Select target computers first",
    "部署完成": "Deployment complete", "正在接收部署": "Receiving deployment",
    "已保存到接收目录，未自动运行": "Saved to the receive folder; not run",
    "正在扫描中，请稍候": "Scanning, please wait…", "扫描中…": "Scanning…", "准备扫描…": "Preparing…",
    "扫描失败：": "Scan failed: ", "上一个诊断还在执行，请稍候": "Another diagnostic is still running; please wait",
    "请先输入目标 IP 或主机名": "Enter a target IP or host name first", "正在 Ping": "Pinging",
    "Ping 失败：": "Ping failed: ", "追踪失败：": "Traceroute failed: ",
    "端口必须是 1-65535 的数字": "Port must be a number from 1 to 65535", "探测失败：": "Port check failed: ",
    "已移除常用目录": "Quick folder removed", "移除失败：": "Remove failed: ",
    "请输入文件夹完整路径": "Enter the full path of a folder",
    "该路径不是文件夹（请检查盘符与路径是否正确）": "This path is not a folder (check the drive letter and path)",
    "已添加常用目录": "Quick folder added", "唤醒包已发送": "Wake packet sent", "唤醒包发送失败：": "Wake packet failed: ",
    "请输入目标网卡 MAC 地址": "Enter the target MAC address",
    "监控已停止": "Monitor stopped", "请先输入监控目标 IP": "Enter an IP to monitor first",
    "先写点内容再保存": "Write something first", "便签已保存": "Note saved", "删除失败：": "Delete failed: ",
    "资源加载失败": "Failed to load", "表情": "Emoji", "表情发送失败：": "Emoji failed to ",
    "读取失败：": "Failed to read: ", "未识别": "Unknown", "动态": "Dynamic", "静态": "Static",
    "压缩文件夹失败：": "Failed to zip folder: ", "共享失败：": "Share failed: ", "通知发送失败：": "Notification failed: ",
    "已发送": "Sent", "已共享": "Shared", "已停止共享": "Unshared", "已通知": "Notified", "接收": "Receive",
    "获取对方文件列表失败：": "Failed to read the remote file list: ", "打开失败：": "Open failed: ",
    "选择要发送的文件": "Choose files to send", "选择要发送的文件夹": "Choose a folder to send", "选择要共享的文件": "Choose files to share",
    "选择接收文件保存目录": "Choose the receive folder", "接收目录已更改为：": "Receive folder changed to: ",
    "更改失败：": "Change failed: ", "添加失败：": "Add failed: ", "已添加": "Added", "个文件": "files",
    "暂无共享文件": "No shared files", "刷新中…": "Refreshing…", "刷新设备": "Refresh",
    "短语不能为空": "Phrase cannot be empty", "短语已存在": "Phrase already exists", "保存短语失败：": "Failed to save phrase: ",
    "聊天记录已导出：": "Chat exported to: ", "导出失败：": "Export failed: ", "调起保存对话框失败：": "Save dialog failed: ",
    "已暂停": "Paused", "可续传": "Resumable", "设备不在线": "Device offline", "未加载": "Not loaded", "读取中…": "Loading…",
    "正在拉取对方硬件信息…": "Fetching hardware information…", "查看了你的设备资产信息": "viewed your device assets",
    "计算中…": "Calculating…", "已在下载中": "Already downloading", "重试完成": "Retries finished",
    "已取消任务（已下载部分保留断点）": "Cancelled (partial download kept for resuming)",
    "未找到本地文件，已打开接收目录": "Local file not found; opened the receive folder",
    "已复制到剪贴板": "Copied to clipboard", "已复制日志到剪贴板": "Log copied to clipboard",
    "拖动框选要发送的区域 · 双击发送整屏 · Esc 取消": "Drag to select an area · Double-click for the whole screen · Esc to cancel",
    "在线共享者": "Online sharers", "根目录": "root",
    "局域网": "LAN", "分组": "Group", "测试": "Test", "财务": "Finance", "行政": "Admin", "未分组": "Ungrouped",
    "收到": "Got it", "好的": "OK", "稍等": "One moment", "今天": "Today", "昨天": "Yesterday",
    "聊天记录": "Chat history", "文本文件": "Text file", "图片": "Image", "文件": "File",
    "发送": "Send", "在线": "Online", "离线": "Offline", "台（离线": "(", "台）": "offline)",
    "公告中心": "Notices", "全部公告": "All notices", "已清空公告": "Notices cleared", "清空": "Clear",
    "共享文件夹": "Shared folders", "查看": "View", "打开": "Open", "网卡实时流量": "Network traffic", "每 2 秒采样": "sampled every 2 s",
    "对方没有公开的共享文件夹": "This computer exposes no shared folders", "正在读取…": "Loading…", "还没有收到过公告": "No notices yet", "公告已全部读过": "All notices read", "没有可用的网卡": "No network interfaces", "群发完成": "Mass message sent",
    "删除": "Delete", "编辑": "Edit", "确定": "OK", "是": "Yes", "否": "No", "全部": "All", "无": "None",
    // ---- 互动功能：抖一抖 / 语音消息 / 聊天室 / 投票接龙 / 找电脑 / 收取文件 / 剪贴板接力 / 远程锁屏关机 ----
    "聊天室": "Chat room", "公共聊天室": "Chat room", "投票与接龙": "Polls & sign-ups",
    "📊 发起投票": "📊 New poll", "🔗 发起接龙": "🔗 New sign-up chain", "发起投票": "New poll", "发起接龙": "New sign-up chain",
    "发到公共聊天室，当前在线的同事都能看到；输入 @昵称 可以提醒对方": "Post to the chat room — everyone online sees it. Type @name to mention someone",
    "还没有人说话": "No messages yet", "还没有进行中的投票或接龙": "No polls or sign-up chains yet",
    "🎙 按住说话": "🎙 Hold to talk", "按住说话，松开后发送；按 Esc 取消（最长 60 秒）": "Hold to record, release to send. Esc cancels (60 s max)",
    "👋 抖一抖": "👋 Nudge", "抖一抖：对方的窗口会抖动并响铃": "Nudge: the recipient's window shakes and beeps",
    "互动": "Interactions", "🔔 找电脑": "🔔 Find my computer", "📥 收取文件": "📥 Request files",
    "📋 发剪贴板": "📋 Send clipboard", "☆ 设为我的设备": "☆ Mark as my device", "⭐ 已是我的设备（点击取消）": "⭐ My device (click to remove)",
    "🔒 请求锁屏": "🔒 Request lock", "⏻ 请求关机": "⏻ Request shutdown",
    "你向对方发送了一个抖动": "You nudged them", "这台电脑是": "This computer belongs to",
    "（还没有设置昵称）": "(no nickname set)", "正在找这台电脑 · 点击任意位置关闭": "is looking for this computer · click anywhere to close",
    "收取文件请求": "File request", "选择文件发送": "Pick files to send", "发出收取请求": "Send request",
    "对方会收到提示，由对方选择文件发回给你（文件会出现在你和他的聊天里）。": "The colleague gets a prompt and picks the files to send back to you; they appear in your chat.",
    "要收取的内容，例如：本周工作周报": "What to ask for, e.g. Weekly report", "请选择文件发回": "Please pick the files to send back",
    "请求关闭这台计算机": "Shut down this computer?", "请求关闭这台电脑": "Shut down this computer?", "请求锁定这台电脑": "Lock this computer?",
    "确认关机": "Shut down", "确认锁屏": "Lock",
    "关机前请先保存手头的工作；未保存的内容会丢失。": "Save your work first; unsaved changes will be lost.",
    "锁定后需要输入本机的登录密码才能继续使用。": "You will need this computer's login password to continue.",
    "发起": "Start", "问题，例如：午饭吃什么": "Question, e.g. Where shall we eat?", "每行一个选项": "One option per line",
    "标题，例如：周五团建报名": "Title, e.g. Friday team event sign-up",
    "当前在线的同事都能看到并投票，结果实时统计。": "Everyone online can vote; results are tallied live.",
    "大家依次填上一项，适合报名、分工、报菜名。": "Everyone adds one entry in turn — good for sign-ups and splitting tasks.",
    "我要接龙": "I'm in", "接龙": "Join", "结束": "End", "已结束": "Ended", "点击播放": "Play",
    "写上你的那一项，例如：张三 · 负责订会议室": "Your entry, e.g. Alex · books the meeting room",
    "这是自己发起的投票，等同事来投吧": "This is your own poll — wait for colleagues to vote",
    "你已经投过票了": "You have already voted", "发起人已离线，暂时无法投票": "The organizer is offline; voting is unavailable",
    "发起人已离线，暂时无法接龙": "The organizer is offline; you cannot join now",
    "请先填写问题": "Enter a question first", "请先填写标题": "Enter a title first", "至少写两个选项": "Write at least two options",
    "请先填写内容": "Enter something first", "内容太长，请分几条发送": "Too long — please split it into several messages",
    "请先选择一个会话": "Select a conversation first", "请先选择一个会话再发语音": "Select a conversation before sending voice",
    "群发模式不支持抖一抖": "Nudge is not available in mass-message mode", "群发模式不支持语音": "Voice messages are not available in mass-message mode",
    "当前系统不支持录音": "Recording is not supported on this system", "没有检测到麦克风": "No microphone found",
    "麦克风权限被拒绝，请在弹出的提示里选择允许": "Microphone access was denied — choose Allow in the prompt",
    "请按住「按住说话」不放来录音": "Press and hold \"Hold to talk\" to record",
    "说话时间太短": "The recording is too short", "已取消录音": "Recording cancelled",
    "对方已离线，无法发送语音": "The colleague is offline; voice message not sent", "对方已离线，语音没有发出": "The colleague is offline; voice message not sent",
    "剪贴板里没有文字": "The clipboard has no text", "剪贴板内容太长（最多 2 万字）": "Clipboard text is too long (20,000 characters max)",
    "读取剪贴板失败，请点一下窗口后再试": "Could not read the clipboard — click the window and try again",
    "当前系统不支持读取剪贴板": "Reading the clipboard is not supported on this system",
    "已复制到剪贴板，可以直接粘贴": "Copied to the clipboard — paste anywhere",
    "复制失败，请点一下窗口后再试": "Copy failed — click the window and try again",
    "录音中…松开发送，Esc 取消": "Recording… release to send, Esc to cancel",
    "自动（默认网卡）": "Automatic (default adapter)",
    "选择对外使用的网卡（广播和显示的本机地址）": "Adapter to advertise and show as this computer's address",
    "已恢复自动选择网卡": "Back to automatic adapter selection",
    "这个地址不在本机网卡上（网络可能已经变了）": "That address is not on any of this computer's adapters (the network may have changed)",
    "地址格式不正确": "Invalid address format",
    "🗺 测速": "🗺 Speed test", "测速结果": "Speed test result", "测速正在进行中": "A speed test is already running",
    "手机扫码打开": "Scan with your phone",
    "🖥 大屏模式": "🖥 Big-screen mode", "🖥 关闭大屏模式": "🖥 Close big-screen mode", "🖼 投照片到大屏": "🖼 Send photo to big screen",
    "投到哪台机器的大屏？": "Which computer's big screen?",
    "对方开着「大屏模式」时照片会立即全屏显示；没开的话，对方打开后也能看到最后投来的照片。": "If \"Big-screen mode\" is on there, the photos show full-screen right away; otherwise they appear when it is turned on.",
    "没有在线的同事": "No colleagues online",
    "选择要投到大屏的照片": "Choose photos to send to the big screen",
    "🎨 画板": "🎨 Drawing board", "画板 · 你画我猜": "Drawing board · draw & guess",
    "题目（只有你自己看得到）": "Answer (only you can see it)", "别人猜中会自动庆祝": "guesses are celebrated automatically",
    "清空": "Clear", "猜一猜…（Enter 发送）": "Take a guess… (Enter to send)", "还没有人猜": "No guesses yet",
    "画板没打开：忽略笔画（画板是临时的）": "",
    "测速没有完成：对方没有响应": "Speed test did not finish: no response from the other computer",
    "测速没有完成：下载超时": "Speed test did not finish: the download timed out",
  };

  // 带变量的句式：整句匹配不到时按正则替换（$1 保留原文中的名称、数字等）
  const RULES = [
    [/^在线 (\d+) 人$/, "Online: $1"],
    [/^(.+) 向你发送了一个抖动$/, "$1 nudged you"],
    [/^(.+) 发来一段语音$/, "Voice message from $1"],
    [/^(\d+)″ · 点击播放$/, "$1 s · click to play"],
    [/^(.+) 正在找这台电脑 · 点击任意位置关闭$/, "$1 is looking for this computer · click anywhere to close"],
    [/^向 (.+) 收取文件$/, "Request files from $1"],
    [/^(.+) 向你收取文件$/, "$1 requests files"],
    [/^参加接龙：(.+)$/, "Join: $1"],
    [/^(\d+) 人已投票$/, "$1 voted"], [/^(\d+) 人已接龙$/, "$1 joined"],
    [/^(\d+) 票 · (\d+)%$/, "$1 votes · $2%"],
    [/^(.+) 发起 · (\d+:\d+)$/, "Started by $1 · $2"],
    [/^已让「(.+)」响铃，它的屏幕会显示机主和机器名$/, "\"$1\" is ringing and shows its owner and machine name on screen"],
    [/^已向 (.+) 发出收取请求$/, "File request sent to $1"],
    [/^已向 (.+) 发出关机请求，对方确认后才会执行$/, "Shutdown request sent to $1 — it runs only after they confirm"],
    [/^已向 (.+) 发出锁屏请求，对方确认后才会执行$/, "Lock request sent to $1 — it runs only after they confirm"],
    [/^剪贴板已发到 (.+)，那边可以直接粘贴$/, "Clipboard sent to $1 — paste it there"],
    [/^已收到 (.+) 发来的剪贴板，可以直接粘贴$/, "Clipboard received from $1 — paste anywhere"],
    [/^(.+) 发来了剪贴板文字$/, "Clipboard text from $1"],
    [/^先把 (.+) 设为「我的设备」，再发剪贴板$/, "Mark $1 as \"my device\" before sending the clipboard"],
    [/^已把 (.+) 设为「我的设备」，两边可以直接互发剪贴板$/, "$1 is now one of your devices — clipboards can be sent both ways"],
    [/^已取消：(.+) 不再是「我的设备」$/, "Removed: $1 is no longer one of your devices"],
    [/^● (\d+) 秒$/, "● $1 s"],
    [/^没有送达：(.+)$/, "Not delivered: $1"], [/^抖动没有送达：(.+)$/, "Nudge not delivered: $1"],
    [/^语音发送失败：(.+)$/, "Voice message failed: $1"], [/^语音播放失败：(.+)$/, "Playback failed: $1"],
    [/^执行失败：(.+)$/, "Failed: $1"],
    [/^已切换到网卡 (.+)，对方将看到这个地址$/, "Switched to adapter $1; others will see this address"],
    [/^切换网卡失败：(.+)$/, "Could not switch adapter: $1"],
    [/^(.+) 已离线，无法测速$/, "$1 is offline; the speed test is unavailable"],
    [/^正在请 (.+) 准备测速数据…$/, "Asking $1 to prepare the test data…"],
    [/^无法生成测速数据：(.+)$/, "Could not create the test data: $1"],
    [/^测速没有完成：(.+)$/, "Speed test did not finish: $1"],
    [/^(.+) 投来一张照片$/, "Photo from $1"],
    [/^(.*) · 打开「大屏模式」即可全屏查看$/, "$1 · turn on Big-screen mode to view it full-screen"],
    [/^已把 (\d+) 张照片投到 (.+)$/, "$1 photo(s) sent to the big screen of $2"],
    [/^照片没有投出去：(.+)$/, "Photos were not sent: $1"],
    [/^(.+) 猜对了！$/, "$1 guessed it!"], [/^题目：(.+)$/, "Answer: $1"],
    [/^在线 · 已发现 (\d+) 台（离线 (\d+) 台）$/, "Online · $1 found ($2 offline)"],
    [/^传输中 (\d+) · 排队 (\d+)$/, "Transferring $1 · Queued $2"],
    [/^本机 (.+)$/, "This PC $1"],
    [/^(.+) 发来一条消息$/, "$1 sent a message"],
    [/^(.+) 发来一张图片$/, "$1 sent an image"],
    [/^(.+) 发来文件$/, "$1 sent a file"],
    [/^(.+) 发来安装包$/, "$1 sent an installer"],
    [/^(.+) 发布了公告$/, "$1 posted a notice"],
    [/^「(.+)」等待你接收，点击前往聊天$/, "\"$1\" is waiting for you — click to open the chat"],
    [/^正在自动接收 (.+) 的「(.+)」$/, "Receiving \"$2\" from $1"],
    [/^已拒收「(.+)」（已开启不接收文件）$/, "Rejected \"$1\" (incoming files are blocked)"],
    [/^已拒收 (.+) 发来的「(.+)」$/, "Rejected \"$2\" from $1"],
    [/^对方已共享新版本 (.+)，开始下载…$/, "New version $1 shared; downloading…"],
    [/^群发已提交$/, "Mass message queued"],
    [/^正在发送给 (\d+) 台在线机器$/, "Sending to $1 online machines"],
    [/^发往 (.+) 失败：(.+)$/, "To $1 failed: $2"],
    [/^发送失败：(.+)$/, "Send failed: $1"],
    [/^已送达 (\d+) \/ 离线排队 (\d+)( \/ 失败 (\d+))? · 对方机器将自动接收文件$/, "Delivered $1 / queued offline $2$3 · recipients accept automatically"],
    [/^已添加 (\d+) 项（发送时自动共享）$/, "Added $1 item(s) (shared when sending)"],
    [/^已复制 (.+)，在手机或其它设备的浏览器里打开即可$/, "Copied $1 — open it in a browser on your phone or another device"],
    [/^「(.+)」（(.+)）已保存到接收目录$/, "\"$1\" ($2) saved to the receive folder"],
    [/^本机证书指纹：(.+)$/, "Certificate fingerprint: $1"],
    [/^已刷新：当前在线 (\d+) 台$/, "Refreshed; $1 online"],
    [/^完成：发现 (\d+) 台存活主机，其中 (\d+) 台运行LanMate$/, "Done: $1 hosts found, $2 running LANMate"],
    [/^扫描完成：发现 (\d+) 台存活主机$/, "Scan complete: $1 hosts found"],
    [/^正在追踪到 (.+) 的路由…$/, "Tracing route to $1…"],
    [/^正在探测 (.+)…?$/, "Checking $1…"],
    [/^✅ 端口开放（可连通）$/, "✅ Port open"],
    [/^❌ 端口关闭或不可达$/, "❌ Port closed or unreachable"],
    [/^✅ 唤醒包已发送到 (.+)（UDP 广播）$/, "✅ Wake packet sent to $1 (UDP broadcast)"],
    [/^❌ 发送失败：(.+)$/, "❌ Send failed: $1"],
    [/^昵称已保存为「(.+)」$/, "Name saved as \"$1\""],
    [/^发现新版本 (.+)（当前 (.+)）$/, "New version $1 (current $2)"],
    [/^局域网内 (.+) 可直接获取$/, "Available from $1 on the LAN"],
    [/^局域网内 (.+) 已是新版本$/, "$1 on the LAN already runs it"],
    [/^当前已是最新版本（(.+)）$/, "You are up to date ($1)"],
    [/^已向 (.+) 请求更新，等待共享新版本…$/, "Update requested from $1; waiting for the package…"],
    [/^点击安装 (.+) 并重启应用（旧版本自动备份）$/, "Click to install $1 and restart (the old version is backed up)"],
    [/^部署完成：(.+)$/, "Deployment complete: $1"],
    [/^「(.+)」来自 (.+)$/, "\"$1\" from $2"],
    [/^部署包「(.+)」已保存到接收目录$/, "Package \"$1\" saved to the receive folder"],
    [/^「(.+)」安装完成$/, "\"$1\" installed"],
    [/^已安装「(.+)」$/, "Installed \"$1\""],
    [/^已发送给 (.+)。$/, "Sent to $1."],
    [/^已选 (\d+) 台$/, "$1 selected"],
    [/^\[文件\] /, "[File] "],
    [/^\[图片\]$/, "[Image]"],
    [/^已共享：(.+)$/, "Shared: $1"],
    [/^已复制 (.+) 到剪贴板$/, "Copied $1 to clipboard"],
    [/^(.+) 台成功$/, "$1 delivered"],
    [/^剩余 (.+)$/, "$1 left"],
    [/^对方文件站上未找到「(.+)」（可能已停止共享）$/, "\"$1\" not found on the remote file station (sharing may have stopped)"],
    [/^部分文件未送达$/, "Some files were not delivered"],
    [/^正在发送图片…$/, "Sending image…"],
    [/^图片已群发：(.+)$/, "Image sent: $1"],
    [/^(.+) 正在运行新版本，可在 设置→关于 获取更新$/, "$1 runs a newer version; update via Settings → About"],
    [/^可在 设置→关于 查看更新说明并下载（内网用户可从运行新版本的邻居获取）$/, "See release notes and download in Settings → About (intranet users can get it from a neighbour running the new version)"],
    [/^已更新到 (.+) ✓$/, "Updated to $1"],
    [/^正在群发图片（(\d+) 台）…$/, "Sending image to $1 machines…"],
    [/^，请获取 (.+) 版安装包$/, "; download the $1 installer"],
    [/^（含 (\d+) 个文件夹打包）$/, " ($1 folders zipped)"],
    [/^正在 Ping (.+)…$/, "Pinging $1…"],
    [/^共 (\d+) 项 · (.+)$/, "$1 items · $2"],
    [/^全部公告（(\d+)）$/, "All notices ($1)"],
    [/^全部公告（(\d+)，未读 (\d+)）$/, "All notices ($1, $2 unread)"],
    [/^已送达 (\d+) 台；未送达 (\d+) 台：(.+)$/, "Delivered to $1; not delivered to $2: $3"],
    [/^已送达 (\d+) 台$/, "Delivered to $1"],
    [/^(.+) → 我$/, "$1 → me"],
    [/^我 → (.+)$/, "me → $1"],
  ];

  let lang = 'zh';
  try { lang = localStorage.getItem('lanmate.lang') || 'zh'; } catch (e) { /* 无存储权限 */ }
  const original = new WeakMap();

  function translate(text) {
    const key = text.trim();
    if (!key || !/[\u4e00-\u9fff]/.test(key)) return null;
    if (Object.prototype.hasOwnProperty.call(DICT, key)) return DICT[key];
    for (const [re, out] of RULES) {
      if (re.test(key)) return key.replace(re, out);
    }
    return null;
  }

  function translateTextNode(node) {
    if (!original.has(node)) original.set(node, node.nodeValue);
    const src = original.get(node);
    const out = lang === 'en' ? translate(src) : null;
    const next = out ? src.replace(src.trim(), out) : src;
    if (node.nodeValue !== next) node.nodeValue = next;
  }

  function translateAttributes(root) {
    if (!root.querySelectorAll) return;
    root.querySelectorAll('[placeholder],[title]').forEach(el => {
      ['placeholder', 'title'].forEach(a => {
        const k = 'data-i18n-' + a;
        const cur = el.getAttribute(a);
        if (cur && /[\u4e00-\u9fff]/.test(cur) && !el.hasAttribute(k)) el.setAttribute(k, cur);
        if (!el.hasAttribute(k)) return;
        const src = el.getAttribute(k);
        const out = lang === 'en' ? translate(src) : null;
        const next = out || src;
        if (el.getAttribute(a) !== next) el.setAttribute(a, next);
      });
    });
  }

  function walk(root) {
    if (!root) return;
    const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    let n;
    while ((n = w.nextNode())) translateTextNode(n);
    translateAttributes(root);
  }

  const observer = new MutationObserver(ms => {
    if (lang !== 'en') return;
    for (const m of ms) {
      if (m.type === 'childList') {
        m.addedNodes.forEach(n => { if (n.nodeType === 1) walk(n); else if (n.nodeType === 3) translateTextNode(n); });
      } else if (m.type === 'characterData') {
        translateTextNode(m.target);
      }
    }
  });

  window.__I18N__ = {
    get() { return lang; },
    /* 供拼接文案使用：传入中文，英文界面返回译文，查不到或中文界面原样返回 */
    t(text) { return lang === 'en' ? (translate(text) || text) : text; },
    set(next) {
      lang = next === 'en' ? 'en' : 'zh';
      try { localStorage.setItem('lanmate.lang', lang); } catch (e) { /* ignore */ }
      document.documentElement.lang = lang === 'en' ? 'en' : 'zh-CN';
      observer.disconnect();
      walk(document.body);
      if (lang === 'en') observer.observe(document.body, { childList: true, subtree: true, characterData: true });
    },
  };

  if (lang === 'en') {
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', () => window.__I18N__.set('en'));
    else window.__I18N__.set('en');
  }
})();
