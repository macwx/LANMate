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

## 界面预览

| 机器列表 | 即时聊天 | 表情包面板 |
|---|---|---|
| ![机器列表](docs/screenshots/01-devices.png) | ![即时聊天](docs/screenshots/02-chat.png) | ![表情包面板](docs/screenshots/03-emoji.png) |
| **文件站** | **传输管理** | **设置中心** |
| ![文件站](docs/screenshots/04-others-files.png) | ![传输管理](docs/screenshots/05-transfers.png) | ![设置中心](docs/screenshots/06-settings.png) |

## 功能特性

| 功能 | 说明 |
|---|---|
| 🔍 自动发现 | UDP 广播，局域网内节点自动互见，无需手动添加 IP |
| 💬 即时消息 | TCP 直连，送达回执，失败明确提示（对方离线/超时） |
| 📁 文件互传 | 内置 HTTP 文件站，支持断点续传、SHA-256 完整性校验、中文文件名 |
| 🖼️ 图片消息 | 截图后 Ctrl+V 直接粘贴发送，对方聊天框内直接预览 |
| 😀 表情面板 | 64 个常用 Emoji + 8 个系列表情包（QQ 经典 / 贴吧 / 微博等 1000+ 张），点击即以图片消息发送 |
| ⏯️ 传输管理 | 传输进度实时显示速度/剩余时间，支持暂停、继续、取消 |
| 🪟 现代界面 | Tauri 2 + 自绘标题栏，浅色主题，中文界面 |
| 🔒 隐私安全 | 数据只在两台电脑之间直传，不经过任何第三方 |

## 技术架构

```
lanMate/
├── app/                        # Cargo workspace
│   ├── crates/
│   │   ├── lanmate-core/       # 协议核心（纯 Rust 库，可独立测试）
│   │   │   ├── discovery.rs    # UDP 43110 广播发现 + 心跳
│   │   │   ├── transport.rs    # TCP 43111 消息（LMN1 帧协议）
│   │   │   ├── files.rs        # HTTP 43112 文件站（Range 续传）
│   │   │   └── ...
│   │   └── lanmate-service/    # Windows 服务（预留）
│   └── app/                    # Tauri 2 桌面壳
│       ├── src/main.rs         # 窗口/命令桥接
│       ├── ui/                 # 静态前端（原生 HTML/JS，无框架）
│       └── capabilities/       # Tauri 2 ACL 权限清单
├── design/                     # 视觉规范 / 体验规范
├── prototype/                  # 可点击 UI 原型
└── tools/                      # UI 构建脚本（原型 → 客户端）
```

- **核心**：Rust（stable，std 线程模型，未引入 tokio——局域网规模下够用且编译快）
- **界面**：Tauri 2 + WebView2，前端为原生 HTML/JS 静态页面
- **协议**：UDP 广播发现（2s 心跳，10s 超时下线）→ TCP 自定义帧协议（magic `LMN1` + 长度 + JSON，≤1MiB）→ HTTP 文件站（Range 断点续传）

### 端口约定

| 端口 | 协议 | 用途 |
|---|---|---|
| 43110/UDP | 广播 | 节点发现与心跳 |
| 43111/TCP | LMN1 帧 | 文本消息、文件通知 |
| 43112/TCP | HTTP/1.1 | 文件站（上传方提供下载） |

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

# 运行核心库测试（14 项，含发现/消息/文件传输端到端）
cargo test -p lanmate-core
```

### 双机互传使用流程

1. 两台电脑都运行蓝莓特，左侧列表自动出现对方
2. 点对方头像进入聊天，输入消息回车发送
3. 传文件：聊天中点 📎 选择文件，或把文件共享到「文件站」后对方一键下载
4. 发图片：截图后在输入框 Ctrl+V，对方直接看到图片

## Roadmap

- [x] v0.1 UDP 发现 / 消息 / 文件站
- [x] v0.2 表情 + 图片粘贴发送、传输暂停续传、自绘标题栏、更名蓝莓特
- [ ] v0.3 批量分发（接入 lanDeploy 能力：SMB + WinRM 批量装软件）
- [ ] v0.3 系统托盘常驻、传输悬浮窗
- [ ] v0.4 NSIS 安装包 / 自动更新
- [ ] 远程协助（v2.0 规划）

## 作者

**马超伟**（清如许）

- GitHub：[@macwx](https://github.com/macwx)
- 博客：[www.macw.cc](https://www.macw.cc)

## 致谢

- [Tauri](https://tauri.app/) — 轻量跨平台桌面框架
- [if-addrs](https://crates.io/crates/if-addrs)、[sha2](https://crates.io/crates/sha2) 等 Rust 生态库
- 飞秋（FeiQ）— 内网通信工具的经典记忆

## License

本项目基于 [MIT License](LICENSE) 开源，免费使用，无广告。

<div align="center">

如果觉得有用，请点个 **Star** ⭐ 让更多人看到！

</div>
