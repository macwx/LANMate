<div align="center">

# 蓝莓特 LANMate

**局域网通信管理器 · 飞秋（FeiQ）的现代开源替代品**

纯 P2P · 无服务器 · 无账号 · 开箱即用

[English](README_EN.md) | 简体中文

[![License](https://img.shields.io/badge/License-MIT-orange.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2B-blue)](https://github.com/macwx/LANMate/releases)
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
| 🔍 自动发现 | UDP 广播，局域网内节点自动互见，无需手动添加 IP |
| 💬 即时消息 | TCP 直连，送达回执，失败明确提示（对方离线/超时）；聊天记录 SQLite 本地持久化，重开不丢；会话列表与聊天区分界可左右拖拽调宽，输入框可上下拖拽调高 |
| 🔄 应用自更新 | 无服务器也能更新：局域网内运行新版本的机器即更新源（NEEDUPD 请求 → 对方共享自己的 exe → 走现有断点续传管线下载 → SHA-256 校验 → 改名置换自动重启，旧版自动备份可回滚）；有外网时自动检查 GitHub Releases；支持自定义 latest.json 更新源（企业内网自建）；新版本横幅提醒每版本每天最多一次 |
| 📁 文件互传 | 内置 HTTP 文件站，支持断点续传、SHA-256 完整性校验、中文文件名；下载全程自动重试（连接/响应头/传输中断一律从断点续传，大文件不怕网络抖动） |
| 🗂️ 文件夹互传 | 把整个文件夹拖进聊天窗，自动打包 zip 后按文件协议发送 |
| 🖼️ 图片消息 | 截图后 Ctrl+V 直接粘贴发送（先挂附件条，随消息一起发出），对方聊天框内直接预览、点击放大；通过「📎 文件」发送的图片（png/jpg/gif/webp/bmp）同样以图片气泡预览 |
| 📢 批量分发 | 一次选文件、勾选多台机器，逐台推送并自动接收（离线机器排队，可重试） |
| ⏯️ 传输管理 | 进度实时显示速度/剩余时间，支持暂停、继续（断点续传）、取消；默认保存目录为「下载\LANMate」，可在设置中更改（持久化） |

### 办公协同

| 功能 | 说明 |
|---|---|
| 📢 全网公告 | 一条公告广播到所有在线机器，对方窗口顶部横幅展示 |
| 👤 状态与签名 | 在线 / 忙碌 / 离开三态 + 个性签名，随广播同步给所有人 |
| ⚡ 快捷短语 | 「收到 / 好的 / 稍等」常用语自定义，聊天输入框一键插入 |
| 📤 聊天导出 | 一键把当前会话导出为文本文件 |
| 📨 群发图片 | 勾选多台机器群发同一张图片，对方各自拉取 |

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
| 💿 安装到本机 | 一键安装到 `%LOCALAPPDATA%\Programs\LANMate`，自动创建桌面与开始菜单快捷方式（免管理员），支持一键卸载 |
| 🚀 开机自启 | 登录 Windows 后自动在托盘运行（设置页可随时开关） |
| 🫥 托盘常驻 | 关闭按钮隐藏到托盘，后台持续收消息；托盘菜单可退出 |
| 🔔 消息通知 | 未聚焦时系统通知 + 任务栏图标闪烁 |
| ⌨️ 全局热键 | `Alt+Z` 随时呼出主窗口 |
| 🪟 现代界面 | Tauri 2 + 自绘标题栏，浅色主题，中文界面 |
| 🔒 隐私安全 | 数据只在两台电脑之间直传，不经过任何第三方；所有持久化数据均在 `%APPDATA%\lanmate` 本地 |

## 技术架构

```
lanMate/
├── app/                        # Cargo workspace
│   ├── crates/
│   │   ├── lanmate-core/       # 协议核心（纯 Rust 库，可独立测试）
│   │   │   ├── discovery.rs    # UDP 43110 广播发现 + 心跳
│   │   │   ├── transport.rs    # TCP 43111 消息（LMN1 帧协议）
│   │   │   ├── files.rs        # HTTP 43112 文件站（Range 续传）
│   │   │   ├── assets.rs       # sysinfo 资产采集
│   │   │   ├── nettools.rs     # 网段扫描 / ping / tracert / 端口探测 / WoL / ARP / OUI 厂商识别
│   │   │   ├── store.rs        # SQLite 聊天记录
│   │   │   └── ...
│   │   └── lanmate-service/    # Windows 服务（预留）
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
- **协议**：UDP 广播发现（2s 心跳，10s 超时下线）→ TCP 自定义帧协议（magic `LMN1` + 长度 + JSON，≤1MiB）→ HTTP 文件站（Range 断点续传）
- **构建链**：`prototype/lanmate-prototype.html` → `tools/build_ui.py`（客户端化 + 56 项静态检查）→ `cargo build --release`

### 端口约定

| 端口 | 协议 | 用途 |
|---|---|---|
| 43110/UDP | 广播 | 节点发现与心跳 |
| 43111/TCP | LMN1 帧 | 文本消息、文件/图片/公告通知 |
| 43112/TCP | HTTP/1.1 | 文件站（上传方提供下载，支持 Range 续传） |

## 快速开始

### 方式一：直接运行（推荐）

1. 从 [Releases](https://github.com/macwx/LANMate/releases) 下载 `lanmate-app.exe`
2. 拷贝到任意 Windows 10+ 电脑，双击运行
3. 首次运行如弹出 Windows 防火墙提示，点 **允许访问**（否则无法被发现）
4. 局域网内的其他电脑做同样操作，列表里就会互相出现

> 系统要求：Windows 10 及以上，自带 WebView2 运行时（Win11 原生自带；Win10 一般已随 Edge 安装）。

### 方式二：从源码构建

```bash
# 前置条件：Rust stable（MSVC 工具链）+ Visual Studio Build Tools 2022
git clone https://github.com/macwx/LANMate.git
cd LANMate/app

# 开发版
cargo run

# 正式版（target/release/lanmate-app.exe，单文件可直接分发）
cargo build --release

# 运行核心库测试（19 项，含发现/消息/文件传输端到端与网络工具单测）
cargo test -p lanmate-core
```

### 双机互传使用流程

1. 两台电脑都运行蓝莓特，左侧列表自动出现对方
2. 点对方头像进入聊天，输入消息回车发送
3. 传文件：聊天中点 📎 选择文件，或直接把文件/文件夹拖进聊天窗
4. 发图片：截图后在输入框 Ctrl+V，对方直接看到图片
5. 通知全体：机器列表页右上角「📢 发公告」

### 运维场景速查

- **发安装包给全机房**：批量分发页 → 拖入文件 → 勾选全部机器 → 分发（对方自动接收，离线的自动排队）
- **巡检某台机器配置**：资产概览页 → 点在线机器的「查看资产」（对方会收到"被查看"提示）
- **排查某 IP 连不上**：工具箱 → 网络诊断 → 输入 IP 依次 Ping / 路由追踪 / 端口探测
- **看看网段里都有谁**：工具箱 → 网段扫描 → 一键扫描，蓝莓特设备会打标
- **远程开机机房电脑**：工具箱 → 远程唤醒 → 输入目标 MAC 发送（目标机需 BIOS 开启 WoL；MAC 可先在 ARP 邻居里查）
- **盯住网关是否稳定**：工具箱 → Ping 监控 → 输入网关 IP 开始，丢包与延迟曲线实时可见

## 测试体系

- **核心库单测**（25 项）：发现/消息/文件站端到端、协议编解码、网段扫描、ping 解码、MAC 解析、magic packet、ARP 解析与 OUI 识别等
- **应用单测**（3 项）：快捷方式 .lnk 生成、注册表读写删、安装状态结构
- **UI 静态检查**（69 项）：构建时校验死引用、空集合防护、功能接线、版本号一致性
- **无头 E2E**（64 项：v0.8 更新链路 1 项 + v0.7 安装专项 9 项 + v0.6 专项 12 项 + v0.5 专项 10 项 + v0.4 专项 9 项 + 回归 23 项）：锁屏可用，通过注入执行器按时间线调用与用户点击完全相同的产品函数，里程碑 trace 同步断言（trace 累积保留全量历史），覆盖双机发现、消息收发、拖拽发送、文件站下载、批量分发、公告、群发图片、导出、网段扫描、便签、WoL、ARP、ping_once、短语按钮接线、图片文件气泡渲染、安装/自启、NEEDUPD 更新链路全流程

## Roadmap

- [x] v0.1 UDP 发现 / 消息 / 文件站 / 机器列表
- [x] v0.2 表情包 + 图片粘贴发送、传输暂停续传、自绘标题栏、更名蓝莓特
- [x] v0.3 系统托盘常驻、消息通知、全局热键、拖拽发送（含文件夹打包）、聊天记录持久化
- [x] v0.4 全网公告、状态与签名、快捷短语、聊天导出、群发图片、资产概览
- [x] v0.5 工具箱（网段扫描 / 网络诊断 / 常用目录）+ 便签
- [x] v0.6 远程唤醒（WoL）/ ARP 邻居与厂商识别 / Ping 持续监控
- [x] v0.7 安装到本机（桌面/开始菜单快捷方式）+ 开机自启 + 一键卸载
- [x] v0.8 应用自更新（局域网 P2P 更新源 + GitHub 检查 + 自定义 latest.json 源 + 自替换重启）
- [x] 图片重启后仍可预览（共享表持久化）+ 聊天页分界拖宽/输入框拖高
- [ ] 软件部署页（远程静默安装，需部署代理）
- [ ] 接收目录持久化 + 收件箱记录
- [ ] 截图直接发送、深色主题、多语言
- [ ] NSIS 安装包 / 自动更新
- [ ] macOS / Linux 支持、传输加密（v2.0 规划）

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
