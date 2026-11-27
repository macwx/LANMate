<div align="center">

# LANMate (蓝莓特)

**LAN Communication Manager · A Modern Open-source Alternative to FeiQ**

Pure P2P · No Server · No Account · Ready Out of the Box

English | [简体中文](README.md)

[![License](https://img.shields.io/badge/License-MIT-orange.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2B-blue)](https://github.com/macwx/LANMate/releases)
[![Rust](https://img.shields.io/badge/Core-Rust-DEA584?logo=rust)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/UI-Tauri%202-FFC131?logo=tauri)](https://tauri.app/)

If this project helps you, please give it a **Star** ⭐ to support open source!

</div>

---

## Introduction

**LANMate** (Chinese name: 蓝莓特, a phonetic play on "LANMate") is a communication manager that runs entirely inside your local network. It requires no server, no account registration, and has no admin roles — every computer on the LAN is an equal peer. Install it and computers discover each other automatically, ready for chat and file transfer.

Typical scenarios:

- Fast file distribution and daily communication in computer labs, offices, and classrooms
- Intranet environments with no internet or restricted internet access
- Transferring files directly between machines without uploading anything to the cloud

## Screenshots

| Machine List | Instant Chat | Emoji Panel |
|---|---|---|
| ![Machine List](docs/screenshots/01-devices.png) | ![Instant Chat](docs/screenshots/02-chat.png) | ![Emoji Panel](docs/screenshots/03-emoji.png) |
| **File Station** | **Transfer Manager** | **Settings** |
| ![File Station](docs/screenshots/04-others-files.png) | ![Transfer Manager](docs/screenshots/05-transfers.png) | ![Settings](docs/screenshots/06-settings.png) |

## Features

| Feature | Description |
|---|---|
| 🔍 Auto Discovery | UDP broadcast; peers on the LAN see each other automatically, no manual IP setup |
| 💬 Instant Messaging | Direct TCP connection with delivery receipts; failures are explicitly reported (offline/timeout) |
| 📁 File Transfer | Built-in HTTP file station with resume support, SHA-256 integrity checks, and Unicode filenames |
| 🖼️ Image Messages | Paste screenshots with Ctrl+V to send; the recipient sees the image inline |
| 😀 Emoji Panel | 64 common emojis plus 8 sticker packs (QQ Classic, Tieba, Weibo, etc., 1000+ images); click to send as an image message |
| ⏯️ Transfer Manager | Live speed/ETA display; pause, resume, and cancel supported |
| 🪟 Modern UI | Tauri 2 with a custom title bar, light theme, Chinese interface |
| 🔒 Privacy First | Data flows directly between the two machines, never through any third party |

## Architecture

```
lanMate/
├── app/                        # Cargo workspace
│   ├── crates/
│   │   ├── lanmate-core/       # Protocol core (pure Rust library, independently testable)
│   │   │   ├── discovery.rs    # UDP 43110 broadcast discovery + heartbeat
│   │   │   ├── transport.rs    # TCP 43111 messaging (LMN1 frame protocol)
│   │   │   ├── files.rs        # HTTP 43112 file station (Range resume)
│   │   │   └── ...
│   │   └── lanmate-service/    # Windows service (reserved)
│   └── app/                    # Tauri 2 desktop shell
│       ├── src/main.rs         # Window / command bridge
│       ├── ui/                 # Static frontend (vanilla HTML/JS, no framework)
│       └── capabilities/       # Tauri 2 ACL permission list
├── design/                     # Visual spec / UX spec
├── prototype/                  # Clickable UI prototype
└── tools/                      # UI build script (prototype → client)
```

- **Core**: Rust (stable, std threading model — no tokio; sufficient for LAN scale and compiles fast)
- **UI**: Tauri 2 + WebView2, vanilla HTML/JS static pages
- **Protocol**: UDP broadcast discovery (2s heartbeat, 10s offline timeout) → TCP custom framing (magic `LMN1` + length + JSON, ≤1MiB) → HTTP file station (Range-based resume)

### Port Convention

| Port | Protocol | Purpose |
|---|---|---|
| 43110/UDP | Broadcast | Peer discovery and heartbeat |
| 43111/TCP | LMN1 frame | Text messages, file notifications |
| 43112/TCP | HTTP/1.1 | File station (served by the sender) |

## Getting Started

### Option 1: Run Directly (Recommended)

1. Download `lanmate-app.exe` from [Releases](https://github.com/macwx/LANMate/releases)
2. Copy it to any Windows 10+ machine and double-click to run
3. If Windows Firewall prompts on first run, click **Allow access** (otherwise you cannot be discovered)
4. Repeat on other computers in the LAN — peers will appear in each other's list

> Requirements: Windows 10 or later with the WebView2 runtime (bundled with Win11; usually installed with Edge on Win10).

### Option 2: Build from Source

```bash
# Prerequisites: Rust stable (MSVC toolchain) + Visual Studio Build Tools 2022
git clone https://github.com/macwx/LANMate.git
cd LANMate/app

# Development build
cargo run

# Release build (target/release/lanmate-app.exe, single-file distributable)
cargo build --release

# Run core library tests (14 tests, incl. discovery/messaging/file-transfer e2e)
cargo test -p lanmate-core
```

### Peer-to-peer File Transfer Workflow

1. Run LANMate on both computers; each appears in the other's list automatically
2. Click a peer's avatar to open chat, type a message and press Enter
3. To send files: click 📎 in chat, or share files to the "File Station" for one-click download
4. To send images: take a screenshot and press Ctrl+V in the input box; the recipient sees it inline

## Roadmap

- [x] v0.1 UDP discovery / messaging / file station
- [x] v0.2 Emoji + image paste sending, transfer pause/resume, custom title bar, renamed to LANMate
- [ ] v0.3 Batch deployment (integrating lanDeploy: SMB + WinRM software installation)
- [ ] v0.3 System tray, floating transfer widget
- [ ] v0.4 NSIS installer / auto-update
- [ ] Remote assistance (planned for v2.0)

## Author

**Ma Chaowei** (清如许)

- GitHub: [@macwx](https://github.com/macwx)
- Blog: [www.macw.cc](https://www.macw.cc)

## Acknowledgements

- [Tauri](https://tauri.app/) — lightweight cross-platform desktop framework
- Rust ecosystem crates: [if-addrs](https://crates.io/crates/if-addrs), [sha2](https://crates.io/crates/sha2), and others
- FeiQ — the classic memory of LAN communication tools

## License

This project is open-sourced under the [MIT License](LICENSE). Free to use, no ads.

<div align="center">

If you find this useful, please give it a **Star** ⭐ so more people can see it!

</div>
