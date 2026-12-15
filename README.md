<div align="center">

# 蓝莓特 LANMate

**局域网通信管理器 · 飞秋（FeiQ）的现代开源替代品**

纯 P2P · 无服务器 · 无账号 · 开箱即用

[English](README_EN.md) | 简体中文

[![License](https://img.shields.io/badge/License-MIT-orange.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-blue)](https://github.com/macwx/LANMate/releases)
[![Rust](https://img.shields.io/badge/Core-Rust-DEA584?logo=rust)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/UI-Tauri%202-FFC131?logo=tauri)](https://tauri.app/)

如果这个项目对你有帮助，请点一个 **Star** ⭐ 支持开源！

</div>

---

## 简介

**蓝莓特（LANMate）** 是一款运行在局域网内的通信管理器，取名自 LANMate 的谐音。它不依赖任何服务器、不需要注册账号、没有管理员角色——局域网内的每台电脑都是平等的节点，装上就能互相发现、聊天、传文件。

适合的场景：

- 机房 / 办公室 / 实验室里的文件快速分发与日常沟通
- 无外网或外网受限的内网环境
- 不想把文件上传到任何云端，只在本机之间点对点传输
- 运维日常：批量分发文件、看对端硬件配置、扫网段、查网络故障

## 界面预览

| 机器列表 | 即时聊天 | 表情包面板 |
|---|---|---|
| ![机器列表](docs/screenshots/01-devices.png) | ![即时聊天](docs/screenshots/02-chat.png) | ![表情包面板](docs/screenshots/03-emoji.png) |
| **文件站** | **传输管理** | **设置中心** |
| ![文件站](docs/screenshots/04-others-files.png) | ![传输管理](docs/screenshots/05-transfers.png) | ![设置中心](docs/screenshots/06-settings.png) |

## 功能特性

### 通信与传输

| 功能 | 说明 |
|---|---|
| 🔍 自动发现 | UDP 广播，局域网内节点自动互见，无需手动添加 IP；广播被网络屏蔽时（如企业 Wi-Fi）自动改为逐台登记，仍然能互相发现 |
| 💬 即时消息 | TCP 直连，送达回执，失败明确提示（对方离线/超时）；聊天记录 SQLite 本地持久化，重开不丢；会话列表与聊天区分界可左右拖拽调宽，输入框可上下拖拽调高 |
| 🔄 应用自更新 | 无服务器也能更新：局域网内运行新版本的机器即更新源（NEEDUPD 请求 → 对方共享自己的 exe → 走现有断点续传管线下载 → SHA-256 校验 → 改名置换自动重启，旧版自动备份可回滚）；有外网时自动检查 GitHub Releases；支持自定义 latest.json 更新源（企业内网自建，可按平台分别指定安装包）；新版本横幅提醒每版本每天最多一次。应用内自动替换重启仅 Windows 支持，macOS / Linux 检测到新版本后引导下载对应的安装包 |
| 📁 文件互传 | 内置 HTTP 文件站，支持断点续传、SHA-256 完整性校验、中文文件名；下载全程自动重试（连接/响应头/传输中断一律从断点续传，大文件不怕网络抖动） |
| 🗂️ 文件夹互传 | 把整个文件夹拖进聊天窗，自动打包 zip 后按文件协议发送 |
| 🖼️ 图片消息 | 截图后 Ctrl+V 直接粘贴发送（先挂附件条，随消息一起发出），对方聊天框内直接预览、点击放大；通过「📎 文件」发送的图片（png/jpg/gif/webp/bmp）同样以图片气泡预览 |
| 📢 批量分发 | 一次选文件、勾选多台机器，逐台推送并自动接收（离线机器排队，可重试）；接收方可在设置里改为「需确认」，信任的设备仍然自动接收 |
| ⏯️ 传输管理 | 进度实时显示速度/剩余时间，支持暂停、继续（断点续传）、取消；默认保存目录为「下载\LANMate」，可在设置中更改（持久化） |
| 📥 收件箱 | 收到的文件（批量分发、手动下载、浏览器上传）自动登记，重启后仍可在传输管理里找到并打开；可删除记录或清空，不影响文件本身 |
| 🌐 浏览器互传 | 手机、平板或其它电脑不用装软件，用浏览器打开本机地址即可下载共享文件，也能把文件上传到本机的接收目录 |
| 🔐 加密传输 | 可选开启：设备之间用证书指纹互相校验，文件和消息走加密通道；旧版本设备和浏览器访问仍用普通连接，保持互通 |
| 🖥️ 命令行 | `lanmate-cli` 一条命令把文件、文件夹或文字发到局域网里的电脑，可以在脚本和没有桌面的服务器上使用 |
| 🚫 不接收文件 | 一键拒收对方发来的文件和浏览器上传，对方会收到提示；聊天和手动下载不受影响 |
| 💼 便携与静默启动 | 在程序旁放一个 `lanmate.portable` 文件即变成绿色版，数据全部保存在程序目录；开机自启不再弹出窗口，也可以设置启动后只驻留托盘 |
| 🌙 深色主题 | 设置里可选浅色、深色或跟随系统，深色模式适合光线较暗的环境 |
| ✂️ 截图发送 | 点「截图」框选屏幕上的任意区域，自动作为图片挂到输入框，随消息发送（Windows、macOS；Linux 版暂不支持） |
| 📦 软件部署 | 把安装包（exe、msi）推到多台电脑；对方开启「允许远程部署」后自动接收，并自行决定是否静默安装 |
| 🔔 公告中心 | 收到的公告集中查看，横幅显示未读数量，可一键清空 |
| ✅ 群发送达状态 | 群发后逐台统计，在群发记录里显示已送达几台、哪几台未送达及原因 |
| 📁 共享文件夹探测 | 在机器列表选中一台 Windows 电脑，可直接查看并打开对方公开的共享文件夹 |
| 📈 网卡实时流量 | 资产概览页显示本机各网卡的实时上行、下行速率 |

### 办公协同

| 功能 | 说明 |
|---|---|
| 📢 全网公告 | 一条公告广播到所有在线机器，对方窗口顶部横幅展示 |
| 👤 状态与签名 | 在线 / 忙碌 / 离开三态 + 个性签名，随广播同步给所有人 |
| ⚡ 快捷短语 | 「收到 / 好的 / 稍等」常用语自定义，聊天输入框一键插入 |
| 👋 抖一抖 | 让对方的窗口抖动并响铃，叫人比发消息更快；同一个人 5 秒内只能抖一次，不会被连续骚扰 |
| 🎙 语音消息 | 按住「按住说话」说话，松开即发送（最长 60 秒，按 Esc 取消）；对方在气泡里点一下就能播放。麦克风只在按住按钮时使用 |
| 💬 公共聊天室 | 当前在线的同事共用一个频道，不经过任何服务器；输入 @昵称 可以提醒对方 |
| 📊 投票与接龙 | 在聊天室里发起投票或接龙，发起人实时统计、结果同步给所有人；新上线的同事也能看到进行中的投票 |
| 📤 聊天导出 | 一键把当前会话导出为文本文件 |
| 📨 群发图片 | 勾选多台机器群发同一张图片，对方各自拉取 |

### 互动与远程协助

| 功能 | 说明 |
|---|---|
| 🔔 找电脑 | 让对方的屏幕整屏显示机主和机器名并响铃，在一堆相同的机器里快速找到哪台是谁的 |
| 📥 收取文件 | 向同事发出收取请求（如「本周周报」），对方选好文件后会发回到你的聊天里 |
| 📋 剪贴板接力 | 把自己的几台电脑互相标记为「我的设备」后，一键把剪贴板里的文字发到另一台，那边直接粘贴 |
| 🔒 远程锁屏 / 关机请求 | 向同事发出锁屏或关机请求，对方点确认后才会执行，不会被远程强制关机 |
| 🗺 两机测速 | 测出两台电脑之间实际的文件传输速度（下载 16 MB 计时），判断慢在网线、交换机还是 Wi-Fi；测完自动清理临时数据 |
| 🖥 大屏模式 | 接电视或投影的电脑打开全屏窗口：聊天室的消息变成弹幕飘过，同事投来的照片全屏展示；按 Esc 或点右上角 ✕ 退出 |
| 🎨 画板（你画我猜） | 在聊天室打开共享画板，大家能一起画、一起猜；画的人在本地私密输入题目，谁猜中全场自动庆祝 |
| 📱 手机扫码取文件 | 文件站页面把浏览器地址画成二维码，手机扫一下就能打开传输页，不用手输地址 |

### 管理员小工具

| 功能 | 说明 |
|---|---|
| 🖥️ 资产概览 | 本机硬件信息直读（系统/CPU/内存/磁盘/开机时长）；在线机器一键实时拉取对方配置，机房巡检不用再跑过去看 |
| 🧰 网段扫描 | 一键扫描本机所在 /24 网段，列出存活主机、开放端口（445/3389/80 等）与延迟，自动识别哪些机器运行着蓝莓特 |
| 🌐 网络诊断 | Ping / 路由追踪 / 端口探测 三合一，结果实时流式显示，排查网络问题不用开 cmd |
| 📂 常用目录 | 常用文件夹快捷入口，一键在资源管理器打开，持久化保存 |
| ⚡ 远程唤醒（WoL） | 输入 MAC 一键发送 magic packet（UDP 广播端口 9/7 + 本机 /24 定向广播），唤醒已关机的机房电脑；支持冒号 / 连字符 MAC，历史记录自动保存 |
| 📇 ARP 邻居 | 读取本机 ARP 表列出 IP ↔ MAC，内置 OUI 库自动识别厂商（华为 / H3C / Realtek / Intel / VMware 等 48 种常见前缀），邻居可一键发送唤醒包 |
| 📈 Ping 监控 | 对网关 / 关键 IP 持续 ping（每 2 秒采样），延迟曲线实时绘制，统计最小 / 平均 / 最大与丢包率，连续失败状态灯变红 |
| 📝 便签 | 本机速记小本本，自动保存，随手记巡检事项、待办（Ctrl+Enter 快速保存） |

### 桌面体验

| 功能 | 说明 |
|---|---|
| 💿 安装到本机 | Windows：一键安装到 `%LOCALAPPDATA%\Programs\LANMate`，自动创建桌面与开始菜单快捷方式（免管理员）；macOS：把应用复制到「应用程序」文件夹；均支持一键卸载 |
| 🚀 开机自启 | 登录系统后自动在后台运行（设置页可随时开关；Windows 写注册表 Run 键，macOS 写 LaunchAgent，Linux 写 XDG 自启项） |
| 🫥 托盘常驻 | 关闭按钮隐藏到托盘，后台持续收消息；托盘菜单可退出（Linux 上托盘依赖桌面环境，关闭即退出） |
| 🔔 消息通知 | 未聚焦时系统通知，任务栏图标闪烁（Windows）或 Dock 图标跳动（macOS） |
| ⌨️ 全局热键 | `Alt+Z` 随时呼出主窗口 |
| 🪟 现代界面 | Tauri 2 + 自绘标题栏，浅色主题，中文界面 |
| 🔒 隐私安全 | 数据只在两台电脑之间直传，不经过任何第三方；所有持久化数据均保存在本机用户目录（Windows `%APPDATA%\lanmate`，macOS `~/Library/Application Support/lanmate`，Linux `~/.config/lanmate`） |

## 技术架构

```
lanMate/
├── app/                        # Cargo workspace
│   ├── crates/
│   │   ├── lanmate-core/       # 协议核心（纯 Rust 库，可独立测试）
│   │   │   ├── discovery.rs    # UDP 广播发现 + HTTP 兜底 + 心跳
│   │   │   ├── transport.rs    # TCP 43111 消息（LMN1 帧协议）
│   │   │   ├── files.rs        # HTTP 43112 文件站（Range 续传）
│   │   │   ├── assets.rs       # sysinfo 资产采集
│   │   │   ├── nettools.rs     # 网段扫描 / ping / tracert / 端口探测 / WoL / ARP / OUI 厂商识别
│   │   │   ├── store.rs        # SQLite 聊天记录
│   │   │   └── ...
│   │   └── lanmate-service/    # 后台服务（预留）
│   └── app/                    # Tauri 2 桌面壳
│       ├── src/main.rs         # 窗口/命令桥接
│       ├── ui/                 # 静态前端（原生 HTML/JS，无框架）
│       └── capabilities/       # Tauri 2 ACL 权限清单
├── design/                     # 视觉规范 / 体验规范
├── prototype/                  # 可点击 UI 原型
└── tools/                      # UI 构建脚本（原型 → 客户端）+ E2E 测试套件
```

- **核心**：Rust（stable，std 线程模型，未引入 tokio——局域网规模下够用且编译快）
- **界面**：Tauri 2 + WebView2，前端为原生 HTML/JS 静态页面（编译期嵌入 exe，单文件分发）
- **协议**：UDP 广播发现（2s 心跳，10s 超时下线；连续 12 秒收不到邻居广播时，改为向网段内每台机器的文件站登记，双方互相上线）→ TCP 自定义帧协议（magic `LMN1` + 长度 + JSON，≤1MiB）→ HTTP 文件站（Range 断点续传）
- **构建链**：`prototype/lanmate-prototype.html` → `tools/build_ui.py`（客户端化 + 88 项静态检查）→ `cargo build --release`

### 端口约定

| 端口 | 协议 | 用途 |
|---|---|---|
| 43110/UDP | 广播 | 节点发现与心跳 |
| 43111/TCP | LMN1 帧 | 文本消息、文件/图片/公告通知 |
| 43112/TCP | HTTP/1.1 | 文件站（上传方提供下载，支持 Range 续传） |

## 快速开始

### 方式一：下载安装包

安装包由 GitHub Actions 自动构建，在 [Releases](https://github.com/macwx/LANMate/releases) 按系统选择，也可以用包管理器安装：

```sh
brew install --cask macwx/tap/lanmate        # macOS（Homebrew）
```

```powershell
scoop bucket add lanmate https://github.com/macwx/scoop-bucket
scoop install lanmate                        # Windows（Scoop，安装免安装版）
winget install macwx.LANMate                 # Windows（winget，合并请求审核中）
```

各平台的安装包如下：

| 系统 | 下载 | 使用方式 |
|---|---|---|
| Windows 10 及以上 | `lanmate-app.exe`（免安装）或 `LANMate_<版本>_x64-setup.exe` | 免安装版拷到任意电脑双击即用；也可在 设置 → 安装到本机 创建快捷方式 |
| macOS 10.15 及以上 | Apple 芯片：`LANMate_<版本>_aarch64.dmg`；Intel：`LANMate_<版本>_x64.dmg` | 打开 dmg，把应用拖进「应用程序」 |
| Linux x86_64 / arm64 | `LANMate_<版本>_amd64.deb`、`LANMate_<版本>_arm64.deb`，或同名 `.AppImage` | `sudo apt install ./LANMate_<版本>_xxx.deb`；AppImage 加可执行权限后直接运行 |

各系统之间可以直接互发消息和文件。首次运行需要放行两项系统授权，否则发现不了其它电脑：

- **Windows**：防火墙提示点 **允许访问**
- **macOS**：应用没有经过 Apple 公证，首次打开请右键点应用选「打开」，或在「系统设置 → 隐私与安全性」里点 **仍要打开**；系统询问是否允许访问本地网络时选 **允许**
- **Linux**：GNOME 桌面默认不显示托盘图标，需要的话启用 AppIndicator 扩展

关闭按钮的行为因系统而异：Windows / macOS 隐藏到托盘（退出用托盘菜单）；Linux 的托盘不一定可用，关闭即退出。应用内一键更新（下载后自动替换并重启）同样只在 Windows 提供，macOS / Linux 检测到新版本后会引导下载对应的安装包。

### 方式二：从源码构建

```bash
# 前置条件：Rust stable，以及各平台的构建依赖
#   Windows：MSVC 工具链 + Visual Studio Build Tools 2022
#   macOS：Xcode Command Line Tools（xcode-select --install）
#   Linux（Debian / Ubuntu）：
#     sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev build-essential pkg-config
git clone https://github.com/macwx/LANMate.git
cd LANMate/app

# 开发版
cargo run

# 正式版（target/release/lanmate-app，Windows 为 lanmate-app.exe；单文件可直接运行）
cargo build --release

# 核心库测试（47 项，含发现/消息/文件传输/兜底登记/浏览器上传/加密传输端到端、聊天历史与收件记录、网络工具单测）
cargo test -p lanmate-core

# 打安装包（.dmg / .deb / .AppImage / NSIS 安装器），与 GitHub Actions 用的是同一份配置
npm install -g @tauri-apps/cli@^2
cd app && tauri build
# 命令行工具 lanmate-cli（可选）
cargo build --release -p lanmate-cli
```

Linux 的包名只接受英文，本地打 Linux 安装包时加上 `--config '{"productName":"LANMate"}'`。

### 双机互传使用流程

1. 两台电脑都运行蓝莓特，左侧列表自动出现对方
2. 点对方头像进入聊天，输入消息回车发送
3. 传文件：聊天中点 📎 选择文件，或直接把文件/文件夹拖进聊天窗
4. 发图片：截图后在输入框 Ctrl+V（macOS 为 ⌘V），对方直接看到图片
5. 通知全体：机器列表页右上角「📢 发公告」

### 运维场景速查

- **发安装包给全机房**：批量分发页 → 拖入文件 → 勾选全部机器 → 分发（对方自动接收，离线的自动排队）
- **巡检某台机器配置**：资产概览页 → 点在线机器的「查看资产」（对方会收到"被查看"提示）
- **排查某 IP 连不上**：工具箱 → 网络诊断 → 输入 IP 依次 Ping / 路由追踪 / 端口探测
- **看看网段里都有谁**：工具箱 → 网段扫描 → 一键扫描，蓝莓特设备会打标
- **远程开机机房电脑**：工具箱 → 远程唤醒 → 输入目标 MAC 发送（目标机需 BIOS 开启 WoL；MAC 可先在 ARP 邻居里查）
- **盯住网关是否稳定**：工具箱 → Ping 监控 → 输入网关 IP 开始，丢包与延迟曲线实时可见

## 命令行工具

`lanmate-cli` 用在终端、脚本和没有桌面的服务器上，把文件或文字发到局域网里运行蓝莓特的电脑；对方电脑上的效果与「批量分发」一致，默认自动接收。

```bash
lanmate-cli devices                              # 列出在线设备
lanmate-cli send --to 张三 报告.pdf ./照片        # 发送文件；文件夹会打包成 zip
lanmate-cli send --to 192.168.1.20 a.txt         # 不知道昵称时可以直接写地址
lanmate-cli text --to 张三 "今晚八点开会"          # 发送一段文字，出现在对方的聊天里
```

Linux 和 macOS 的版本从 Release 下载后需要先加上可执行权限：`chmod +x lanmate-cli-*`。

## 测试体系

- **核心库单测**（49 项）：发现/消息/文件站/兜底登记/浏览器上传/加密传输端到端、聊天历史与收件记录、协议编解码、网段扫描、各平台 ping 参数与 ARP 输出解析、MAC 解析、magic packet、OUI 识别、对端平台兼容判定等
- **应用单测**（17 项）：快捷方式 .lnk 生成、注册表读写删、安装状态结构、.app 包路径推导、macOS / Linux 自启文件内容、目录整包复制、共享表持久化、自更新文件置换
- **UI 静态检查**（88 项）：构建时校验死引用、空集合防护、功能接线、版本号一致性
- **无头 E2E**（28 项）：锁屏可用，通过注入执行器按时间线调用与用户点击完全相同的产品函数，里程碑 trace 同步断言（trace 累积保留全量历史），覆盖双机发现、消息收发、拖拽发送、文件站下载、收件箱登记、批量分发、公告、群发图片、导出、网段扫描、便签、WoL、ARP、ping_once、短语按钮接线、图片文件气泡渲染、软件部署页、安装/自启、NEEDUPD 更新链路全流程
- **互动功能无人值守 E2E**（35 项，`tools/test_interactive_headless.ps1`）：抖一抖、语音消息、聊天室、投票与接龙、找电脑、收取文件、剪贴板、锁屏请求、两机测速、手机二维码、大屏弹幕与照片墙、共享画板、聊天记录恢复；用独立的端口、配置目录和程序名运行，和其它联测可同时进行

## Roadmap

- [x] v0.1 UDP 发现 / 消息 / 文件站 / 机器列表
- [x] v0.2 表情包 + 图片粘贴发送、传输暂停续传、自绘标题栏、更名蓝莓特
- [x] v0.3 系统托盘常驻、消息通知、全局热键、拖拽发送（含文件夹打包）、聊天记录持久化
- [x] v0.4 全网公告、状态与签名、快捷短语、聊天导出、群发图片、资产概览
- [x] v0.5 工具箱（网段扫描 / 网络诊断 / 常用目录）+ 便签
- [x] v0.6 远程唤醒（WoL）/ ARP 邻居与厂商识别 / Ping 持续监控
- [x] v0.7 安装到本机（桌面/开始菜单快捷方式）+ 开机自启 + 一键卸载
- [x] v0.8 应用自更新（局域网 P2P 更新源 + GitHub 检查 + 自定义 latest.json 源 + 自替换重启）
- [x] v0.9 macOS（Intel / Apple 芯片）与 Linux（x86_64 / arm64）支持、广播不通时的兜底发现、接收策略（需确认 / 信任设备）、昵称与状态修改即时同步
- [x] 图片重启后仍可预览（共享表持久化）+ 聊天页分界拖宽/输入框拖高
- [x] v0.13 接收目录可更改并持久化 + 收件箱记录
- [x] NSIS 安装包，以及 macOS .dmg、Linux .deb / .AppImage（GitHub Actions 五平台自动构建）
- [x] macOS（Intel / Apple 芯片）与 Linux（x86_64 / arm64）支持
- [x] v0.10 浏览器互传、命令行工具、加密传输（可选）、不接收文件、便携模式与静默启动
- [x] v0.11 深色主题、截图发送、软件部署页
- [x] v0.12 公告中心、群发送达状态、共享文件夹探测、网卡实时流量
- [x] 抖一抖、语音消息、公共聊天室、投票与接龙、找电脑、收取文件、剪贴板接力、远程锁屏 / 关机请求、两机测速、手机扫码取文件、大屏模式（弹幕 + 照片墙）、共享画板
- [ ] macOS 公证签名、手机端（Android / iOS）、mDNS 服务发现（需要外部条件）

## 作者

**马超伟**（清如许）

- GitHub：[@macwx](https://github.com/macwx)
- 博客：[www.macw.cc](https://www.macw.cc)

## 致谢

- [Tauri](https://tauri.app/) — 轻量跨平台桌面框架
- [if-addrs](https://crates.io/crates/if-addrs)、[sha2](https://crates.io/crates/sha2)、[sysinfo](https://crates.io/crates/sysinfo)、[rusqlite](https://crates.io/crates/rusqlite) 等 Rust 生态库
- 飞秋（FeiQ）— 内网通信工具的经典记忆

## License

本项目基于 [MIT License](LICENSE) 开源，免费使用，无广告。

<div align="center">

如果觉得有用，请点个 **Star** ⭐ 让更多人看到！

</div>
