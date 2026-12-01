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

- Fast file distribution and daily communication in computer labs, offices, and server rooms
- Intranet environments with no internet or restricted internet access
- Transferring files directly between machines without uploading anything to the cloud
- Daily ops work: batch file distribution, remote hardware inspection, subnet scanning, network troubleshooting

## Screenshots

| Machine List | Instant Chat | Emoji Panel |
|---|---|---|
| ![Machine List](docs/screenshots/01-devices.png) | ![Instant Chat](docs/screenshots/02-chat.png) | ![Emoji Panel](docs/screenshots/03-emoji.png) |
| **File Station** | **Transfer Manager** | **Settings** |
| ![File Station](docs/screenshots/04-others-files.png) | ![Transfer Manager](docs/screenshots/05-transfers.png) | ![Settings](docs/screenshots/06-settings.png) |

## Features

### Communication & Transfer

| Feature | Description |
|---|---|
| 🔍 Auto Discovery | UDP broadcast; peers on the LAN see each other automatically, no manual IP setup |
| 💬 Instant Messaging | Direct TCP connection with delivery receipts; failures are explicitly reported (offline/timeout). Chat history persists locally in SQLite |
| 📁 File Transfer | Built-in HTTP file station with resume support, SHA-256 integrity checks, and Unicode filenames |
| 🗂️ Folder Transfer | Drag a whole folder into the chat window — it is zipped automatically and sent via the file protocol |
| 🖼️ Image Messages | Paste screenshots with Ctrl+V (attached to the input box first, sent with your message); the recipient sees the image inline with click-to-zoom |
| 📢 Batch Dispatch | Pick files, check multiple machines, push to all — recipients auto-accept; offline machines are queued and can be retried |
| ⏯️ Transfer Manager | Live speed/ETA display; pause, resume (from breakpoint), and cancel supported |

### Office Collaboration

| Feature | Description |
|---|---|
| 📢 Broadcast Notice | Send one notice to all online machines; shown as a pinned banner on each |
| 👤 Status & Signature | Online / Busy / Away status plus a personal signature, synced via broadcast |
| ⚡ Quick Phrases | Customizable "Got it / OK / One moment" snippets, one click to insert |
| 📤 Chat Export | Export the current conversation to a text file |
| 📨 Mass Image Send | Send the same image to multiple checked machines at once |

### Admin Toolkit

| Feature | Description |
|---|---|
| 🖥️ Asset Overview | Local hardware info (OS/CPU/RAM/disks/uptime) read directly; pull any online peer's config on demand — no more walking to the server room |
| 🧰 Subnet Scan | One-click scan of your /24 subnet: live hosts, open ports (445/3389/80, ...), latency, with LANMate machines flagged |
| 🌐 Network Diagnostics | Ping / traceroute / port check in one place with streaming output — no need to open cmd |
| 📂 Quick Folders | Persistent shortcuts to frequently used local folders, one click to open in Explorer |
| ⚡ Wake-on-LAN | Send a magic packet (UDP broadcast on ports 9/7 + directed /24 broadcast) to wake a powered-off machine; accepts colon/hyphen MAC formats, history auto-saved |
| 📇 ARP Neighbors | List the local ARP table (IP ↔ MAC) with built-in OUI vendor lookup (Huawei / H3C / Realtek / Intel / VMware, 48 common prefixes); wake any neighbor with one click |
| 📈 Ping Monitor | Continuous ping of a gateway or key host (2s samples) with a live latency sparkline, min/avg/max stats, loss rate and a red status light after repeated failures |
| 📝 Quick Notes | Local scratch pad with auto-save (Ctrl+Enter to save) |

### Desktop Experience

| Feature | Description |
|---|---|
| 💿 Install locally | One-click install to `%LOCALAPPDATA%\Programs\LANMate` with desktop & Start-menu shortcuts (no admin needed); one-click uninstall |
| 🚀 Launch at startup | Runs in tray after Windows login (toggle in Settings) |
| 🫥 System Tray | The close button hides to tray; messages keep arriving in the background |
| 🔔 Notifications | System notification + taskbar icon flash when unfocused |
| ⌨️ Global Hotkey | `Alt+Z` summons the main window anytime |
| 🪟 Modern UI | Tauri 2 with a custom title bar, light theme, Chinese interface |
| 🔒 Privacy First | Data flows directly between the two machines, never through any third party; all persisted data stays in `%APPDATA%\lanmate` |

## Architecture

```
lanMate/
├── app/                        # Cargo workspace
│   ├── crates/
│   │   ├── lanmate-core/       # Protocol core (pure Rust library, independently testable)
│   │   │   ├── discovery.rs    # UDP 43110 broadcast discovery + heartbeat
│   │   │   ├── transport.rs    # TCP 43111 messaging (LMN1 frame protocol)
│   │   │   ├── files.rs        # HTTP 43112 file station (Range resume)
│   │   │   ├── assets.rs       # sysinfo-based asset collection
│   │   │   ├── nettools.rs     # Subnet scan / ping / traceroute / port check / WoL / ARP / OUI vendor lookup
│   │   │   ├── store.rs        # SQLite chat history
│   │   │   └── ...
│   │   └── lanmate-service/    # Windows service (reserved)
│   └── app/                    # Tauri 2 desktop shell
│       ├── src/main.rs         # Window / command bridge
│       ├── ui/                 # Static frontend (vanilla HTML/JS, no framework)
│       └── capabilities/       # Tauri 2 ACL permission list
├── design/                     # Visual spec / UX spec
├── prototype/                  # Clickable UI prototype
└── tools/                      # UI build script (prototype → client) + E2E test suites
```

- **Core**: Rust (stable, std threading model — no tokio; sufficient for LAN scale and compiles fast)
- **UI**: Tauri 2 + WebView2, vanilla HTML/JS static pages (embedded into the exe at compile time — single-file distribution)
- **Protocol**: UDP broadcast discovery (2s heartbeat, 10s offline timeout) → TCP custom framing (magic `LMN1` + length + JSON, ≤1MiB) → HTTP file station (Range-based resume)
- **Build pipeline**: `prototype/lanmate-prototype.html` → `tools/build_ui.py` (clientification + 69 static checks) → `cargo build --release`

### Port Convention

| Port | Protocol | Purpose |
|---|---|---|
| 43110/UDP | Broadcast | Peer discovery and heartbeat |
| 43111/TCP | LMN1 frame | Text messages, file/image/notice delivery |
| 43112/TCP | HTTP/1.1 | File station (served by the sender, Range resume supported) |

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

# Run core library tests (19 tests, incl. discovery/messaging/file-transfer e2e and network tools)
cargo test -p lanmate-core
```

### Peer-to-peer Usage Workflow

1. Run LANMate on both computers; each appears in the other's list automatically
2. Click a peer's avatar to open chat, type a message and press Enter
3. To send files: click 📎 in chat, or drag a file/folder straight into the chat window
4. To send images: take a screenshot and press Ctrl+V in the input box; the recipient sees it inline
5. To reach everyone: click "📢 Notice" on the machine list page

### Ops Quick Reference

- **Push an installer to the whole lab**: Dispatch page → drop files → check all machines → dispatch (auto-accept on the other end; offline machines queued)
- **Inspect a machine's hardware**: Asset Overview → "View assets" on an online machine (the peer gets notified)
- **Troubleshoot an unreachable IP**: Toolbox → Network Diagnostics → enter the IP, then Ping / Traceroute / Port check
- **See who is on the subnet**: Toolbox → Subnet Scan → one click; LANMate machines are flagged
- **Wake a lab machine remotely**: Toolbox → Wake-on-LAN → enter the target MAC (WoL must be enabled in BIOS; look the MAC up in ARP Neighbors first)
- **Watch the gateway's stability**: Toolbox → Ping Monitor → enter the gateway IP and start; loss and latency curves update live

## Test Suite

- **Core unit tests** (25): discovery/messaging/file-station e2e, protocol codecs, subnet scanning, ping decoding, MAC parsing, magic packet, ARP parsing & OUI lookup, etc.
- **App unit tests** (3): shortcut (.lnk) creation, registry write/read/delete, install-state shape
- **UI static checks** (69): dead references, empty-collection guards, feature wiring, version consistency
- **Headless E2E** (61 total: v0.7 install: 9 + v0.6: 12 + v0.5: 10 + v0.4: 9 + regression: 21): works on locked screens; an injected executor drives the exact same product functions a user would click, with milestone-trace assertions covering dual-machine discovery, messaging, drag-drop send, file station download, batch dispatch, notices, mass image send, export, subnet scan, notes, WoL, ARP, ping_once and install/autostart end-to-end

## Roadmap

- [x] v0.1 UDP discovery / messaging / file station / machine list
- [x] v0.2 Emoji + image paste sending, transfer pause/resume, custom title bar, renamed to LANMate
- [x] v0.3 System tray, notifications, global hotkey, drag-drop send (folder auto-zip), chat history persistence
- [x] v0.4 Broadcast notices, status & signature, quick phrases, chat export, mass image send, asset overview
- [x] v0.5 Toolbox (subnet scan / network diagnostics / quick folders) + quick notes
- [x] v0.6 Wake-on-LAN / ARP neighbors with vendor lookup / continuous ping monitor
- [x] v0.7 Local install (desktop & Start-menu shortcuts) + launch at startup + one-click uninstall
- [ ] Software deployment page (remote silent install, needs a deployment agent)
- [ ] Persistent receive directory + inbox history
- [ ] Direct screenshot sending, dark theme, i18n
- [ ] NSIS installer / auto-update
- [ ] macOS / Linux support, encrypted transfer (planned for v2.0)

## Author

**Ma Chaowei** (清如许)

- GitHub: [@macwx](https://github.com/macwx)
- Blog: [www.macw.cc](https://www.macw.cc)

## Acknowledgements

- [Tauri](https://tauri.app/) — lightweight cross-platform desktop framework
- Rust ecosystem crates: [if-addrs](https://crates.io/crates/if-addrs), [sha2](https://crates.io/crates/sha2), [sysinfo](https://crates.io/crates/sysinfo), [rusqlite](https://crates.io/crates/rusqlite), and others
- FeiQ — the classic memory of LAN communication tools

## License

This project is open-sourced under the [MIT License](LICENSE). Free to use, no ads.

<div align="center">

If you find this useful, please give it a **Star** ⭐ so more people can see it!

</div>
