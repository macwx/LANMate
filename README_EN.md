<div align="center">

# LanMate

**LAN Communication Manager · A Modern Open-source Alternative to FeiQ**

Pure P2P · No Server · No Account · Ready Out of the Box

English | [简体中文](README.md) | [Website](https://lanmate.macw.cc)

[![License](https://img.shields.io/badge/License-MIT-orange.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-blue)](https://github.com/macwx/LANMate/releases)
[![Rust](https://img.shields.io/badge/Core-Rust-DEA584?logo=rust)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/UI-Tauri%202-FFC131?logo=tauri)](https://tauri.app/)

<img src="docs/promo/lanmate-poster-16x9.png" alt="LANMate LAN Communication Manager" width="820">

If this project helps you, please give it a **Star** ⭐ to support open source!

</div>

---

## Introduction

**LanMate** is a communication manager that runs entirely inside your local network. It requires no server, no account registration, and has no admin roles — every computer on the LAN is an equal peer. Install it and computers discover each other automatically, ready for chat and file transfer.

Website: [lanmate.macw.cc](https://lanmate.macw.cc) — browse all features and screenshots, and download installers directly.

Typical scenarios:

- Fast file distribution and daily communication in computer labs, offices, and server rooms
- Intranet environments with no internet or restricted internet access
- Transferring files directly between machines without uploading anything to the cloud
- Daily ops work: batch file distribution, remote hardware inspection, subnet scanning, network troubleshooting
- Lightweight office collaboration: nudge to get attention, hold-to-talk voice, a shared chat room with polls, big-screen danmaku for events, draw & guess, find my computer, collecting files, speed test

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
| 🔍 Auto Discovery | UDP broadcast; peers on the LAN see each other automatically, no manual IP setup. If broadcast is blocked (e.g. by corporate Wi-Fi), peers fall back to registering with each machine directly |
| 💬 Instant Messaging | Direct TCP connection with delivery receipts; failures are explicitly reported (offline/timeout). Chat history persists locally in SQLite |
| 📁 File Transfer | Dedicated HTTP file station separate from chat frames (≤1MiB): 64-bit u64 sizes/offsets (no 2GB/4GB cap), constant-memory streaming with 64 KiB buffers on both send (seek + chunked read) and receive (.part append), HTTP Range (206) resume with `.part.fid` ownership markers, automatic retry-from-offset (up to 100 consecutive no-progress retries), pause/cancel, optional chunked SHA-256 verification before atomic rename, non-overwriting filenames, and path-traversal protection. Browser uploads are likewise streamed to `.part` before rename |
| 🗂️ Folder Transfer | Drag a folder into chat or the send page to pack it in a background thread with Store (no recompression) and Zip64 enabled (files >4GB inside a folder pack fine), streaming 256 KiB chunks with `zip-progress` events, `.part`-then-rename and orphan temp cleanup, then send over the resumable HTTP pipeline; receivers get a standard `.zip` file (not auto-extracted) |
| 🖼️ Image Messages | Paste screenshots with Ctrl+V (attached to the input box first, sent with your message); the recipient sees the image inline with click-to-zoom |
| 📢 Batch Dispatch | Pick files, check multiple machines, push to all — recipients auto-accept; offline machines are queued and can be retried. Recipients can switch to "ask first" in Settings; trusted devices still auto-accept |
| ⏯️ Transfer Manager | Live speed/ETA display; pause, resume (from breakpoint), and cancel supported |
| 🛡 Node identity authentication | Since v0.18 every device holds a key and signs messages, notices and discovery packets: packets impersonating someone else are dropped, replayed packets count once, and trusted devices are recorded by public key (a node ID can be forged, a private key cannot). Older versions keep working (shown as unverified; they cannot become trusted devices or deploy software). A "verified devices only" switch is in Settings. Details in [docs/SECURITY.md](docs/SECURITY.md) |
| 📝 Device remarks | Give any device on your LAN a name of your own (✎ in the machine list or the chat header). It is stored only on your computer and never sent to the other side; it survives renames and IP changes, is cleared automatically when the device is reinstalled or its identity changes, and can be removed one by one in Settings |
| 📥 Inbox | Every file you receive (batch dispatch, manual downloads, browser uploads) is listed under Transfers → Inbox and kept after restart; open its location, remove a record or clear them all without deleting the files |
| 🌐 Browser Transfer | Phones, tablets and other computers need no app: open this computer's address in a browser to download shared files or upload files into its receive folder |
| 🔐 Encrypted Transfer | Optional: devices verify each other by certificate fingerprint and exchange files and messages over an encrypted channel; older versions and browsers still connect in plain mode |
| 🖥️ Command Line | `lanmate-cli` sends files, folders or a text message to a computer on the LAN from a terminal, script or headless server |
| 🚫 Block Incoming Files | Refuse files sent by others and browser uploads with one switch; the sender is told, chat and manual downloads keep working |
| 💼 Portable & Silent Start | Launch at startup without opening a window and stay in the tray; configuration and chat history live in the standard OS application data directory |
| 🌙 Dark Theme | Choose light, dark or follow the system in Settings |
| ✂️ Screenshot Sending | Click "Screenshot", drag over any screen region; it is attached to the input as an image (Windows and macOS; not available in the Linux build) |
| 📦 Software Deployment | Push installers (exe, msi) to several computers; recipients enable "Allow remote deployment" and decide themselves whether to install silently |
| 🔔 Notice Center | All received notices in one place with an unread count on the banner; clear them with one click |
| ✅ Mass Message Delivery | After a mass message, the record lists how many devices received it and which failed, with reasons |
| 📁 Shared Folder Discovery | Select a Windows machine to see and open its shared folders |
| 📈 Network Traffic | Live upload and download rates per network interface on the Assets page |

### Office Collaboration

| Feature | Description |
|---|---|
| 📢 Broadcast Notice | Send one notice to all online machines; shown as a pinned banner on each |
| 👤 Status & Signature | Online / Busy / Away status plus a personal signature, synced via broadcast |
| ⚡ Quick Phrases | Customizable "Got it / OK / One moment" snippets, one click to insert |
| 👋 Nudge | Shake the recipient's window with a sound — faster than typing when you need attention; each person can nudge only once every 5 seconds |
| 🎙 Voice Messages | Hold "Hold to talk" to record, release to send (up to 60 seconds, Esc to cancel); the recipient plays it right inside the chat bubble. The microphone is used only while the button is held |
| 💬 Shared Chat Room | One channel for everyone currently online, with no server in between; type @name to get someone's attention |
| 📊 Polls & Sign-up Chains | Start a poll or a sign-up chain in the chat room; the organizer tallies live and the result is synced to everyone, including colleagues who come online later |
| 📤 Chat Export | Export the current conversation to a text file |
| 📨 Mass Image Send | Send the same image to multiple checked machines at once |

### Interaction & Remote Assistance

| Feature | Description |
|---|---|
| 🔔 Find My Computer | The other screen shows the owner's name and machine name full-screen and beeps — find the right machine among identical ones |
| 📥 Request Files | Ask a colleague for files (e.g. "weekly report"); they pick the files and get them back to you in the chat |
| 📋 Clipboard Relay | Mark your own computers as "my devices", then send the clipboard text to another one with a click and paste it there |
| 🔒 Remote Lock / Shutdown Request | Send a lock or shutdown request; it only runs after the colleague confirms, so nobody can be shut down remotely |
| 🗺 Speed Test | Measure the real file-transfer speed between two computers (timed 16 MB download) to tell whether the bottleneck is the cable, the switch or the Wi-Fi; temporary data is removed afterwards |
| 🖥 Big-screen Mode | A computer on a TV or projector opens a full-screen view: chat-room messages float across as danmaku and photos from colleagues show full screen; Esc or the ✕ in the corner to exit |
| 🎨 Drawing Board (draw & guess) | Open a shared board in the chat room to draw and guess together; the artist types the answer privately and a correct guess is celebrated on every board |
| 📱 QR Code for Phones | The Files page draws its browser address as a QR code — scan it with a phone instead of typing the address |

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
| 💿 Install locally | Windows: one-click install to `%LOCALAPPDATA%\Programs\LANMate` with desktop & Start-menu shortcuts (no admin needed); macOS: copies the app into `/Applications`; one-click uninstall |
| 🚀 Launch at startup | Runs in the background after login (toggle in Settings; registry Run key on Windows, LaunchAgent on macOS, XDG autostart entry on Linux) |
| 🫥 System Tray | The close button hides to tray; messages keep arriving in the background (on Linux the window closes and the app exits, since trays are not reliably available) |
| 🔔 Notifications | System notification, plus taskbar flash (Windows) or Dock bounce (macOS) when unfocused |
| ⌨️ Global Hotkey | `Alt+Z` summons the main window anytime |
| 🧭 Adapter Selection | With several adapters (Ethernet / Wi-Fi / VPN), pick at the top-right of the Machines page which local address LANMate advertises and shows; "Automatic" follows the system's default route. The current address is shown live in the bottom-right corner |
| 🪟 Modern UI | Tauri 2 with a custom title bar, Chinese / English UI, light and dark themes |
| 🔒 Privacy First | Data flows directly between the two machines, never through any third party; all persisted data stays in the local user directory (`%APPDATA%\lanmate` on Windows, `~/Library/Application Support/lanmate` on macOS, `~/.config/lanmate` on Linux); the microphone is used only while you hold "Hold to talk" |

## Architecture

```
lanMate/
├── app/                        # Cargo workspace
│   ├── crates/
│   │   ├── lanmate-core/       # Protocol core (pure Rust library, independently testable)
│   │   │   ├── discovery.rs    # UDP broadcast discovery + HTTP fallback + heartbeat
│   │   │   ├── transport.rs    # TCP 43111 messaging (LMN1 frame protocol)
│   │   │   ├── identity.rs     # Node identity (Ed25519 keys, packet signing & verification, replay protection)
│   │   │   ├── files.rs        # HTTP 43112 file station (Range resume)
│   │   │   ├── assets.rs       # sysinfo-based asset collection
│   │   │   ├── nettools.rs     # Subnet scan / ping / traceroute / port check / WoL / ARP / OUI vendor lookup
│   │   │   ├── store.rs        # SQLite chat history
│   │   │   └── ...
│   │   └── lanmate-service/    # Background service (reserved)
│   └── app/                    # Tauri 2 desktop shell
│       ├── src/                # Command bridge, split by feature: settings / messaging / transfers / shares /
│       │                        # nettools / update / deploy (wall.rs big screen, power.rs lock/shutdown, screenshot.rs capture)
│       ├── ui/                 # Static frontend (vanilla HTML/JS, no framework; extras.js interactive features, wall.html big screen)
│       └── capabilities/       # Tauri 2 ACL permission list
├── design/                     # Visual spec / UX spec
├── prototype/                  # Clickable UI prototype
└── tools/                      # UI build script (prototype → client) + E2E test suites
```

- **Core**: Rust (stable, std threading model — no tokio; sufficient for LAN scale and compiles fast)
- **UI**: Tauri 2 + WebView2, vanilla HTML/JS static pages (embedded into the exe at compile time — single-file distribution)
- **Protocol**: UDP broadcast discovery (2s heartbeat, 10s offline timeout; if no neighbour broadcast is heard for 12 seconds, the app registers with each machine's file station in the subnet so both sides come online) → TCP custom framing (magic `LMN1` + length + JSON, ≤1MiB) → HTTP file station (64 KiB streaming chunks, u64 lengths and Range resume, `.part.fid` ownership & optional SHA-256 checks — not bound by the 1MiB chat frame cap)
- **Build pipeline**: `prototype/lanmate-prototype.html` → `tools/build_ui.py` (clientification + 95 static checks) → `cargo build --release`

### Port Convention

| Port | Protocol | Purpose |
|---|---|---|
| 43110/UDP | Broadcast | Peer discovery and heartbeat |
| 43111/TCP | LMN1 frame | Text messages, files / images / voice / notices, interaction signalling (TLS once encrypted transfer is on) |
| 43112/TCP | HTTP/1.1 | File station (served by the sender, Range resume supported; also the browser transfer page, TLS once encrypted transfer is on) |

## Getting Started

### Option 1: Download

Installers are built by GitHub Actions. Download directly from the website [lanmate.macw.cc](https://lanmate.macw.cc/#download) or pick the one for your OS on the [Releases](https://github.com/macwx/LANMate/releases) page, or use a package manager:

```sh
brew install --cask macwx/tap/lanmate        # macOS (Homebrew)
```

```powershell
scoop bucket add lanmate https://github.com/macwx/scoop-bucket
scoop install lanmate                        # Windows (Scoop, installs the portable exe)
winget install macwx.LANMate                 # Windows (winget, pull request pending)
```

The installers per platform:

| OS | Download | How to use |
|---|---|---|
| Windows 10+ | `LANMate_<version>_x64-setup.exe` (NSIS installer) | Run the installer to install for the current user (default `%LOCALAPPDATA%\LanMate`, no admin rights required) with desktop and Start Menu shortcuts |
| macOS 10.15+ | Apple silicon: `LANMate_<version>_aarch64.dmg`; Intel: `LANMate_<version>_x64.dmg` | Open the dmg and drag the app to Applications |
| Linux x86_64 / arm64 | `LANMate_<version>_amd64.deb`, `LANMate_<version>_arm64.deb` | `sudo apt install ./LANMate_<version>_xxx.deb` |

Machines on different systems can message each other and exchange files directly. Two system prompts must be allowed on first run, otherwise peers cannot be discovered:

- **Windows**: click **Allow access** in the firewall prompt. If the installer reports that **WebView2** is missing (common on freshly installed Windows 10, Windows Server and machines without internet access): the UI relies on Microsoft's Edge WebView2 runtime, which the installer downloads during setup by default, so setup fails offline. Download Microsoft's **WebView2 Runtime "Evergreen Standalone Installer"** (the offline package, x64 or x86) on a machine with internet, copy it over, run it once, then install LANMate.
- **macOS**: the app is not notarized by Apple (it only carries an ad-hoc code signature, which macOS 15+ needs to identify the app for local-network access; unsigned builds can receive but cannot send); right-click it and choose **Open** the first time (or click **Open Anyway** in System Settings → Privacy & Security); choose **Allow** when asked for local-network access (if no prompt appears, enable LANMate in System Settings → Privacy & Security → Local Network, delete stale entries for it if present, then reopen the app)
- **Linux**: GNOME hides tray icons by default; enable the AppIndicator extension if you want one

The close button hides the window to the tray on Windows / macOS (quit from the tray menu); on Linux it quits the app. In-app update with automatic replacement and restart is Windows-only; on macOS / Linux a new version leads you to the matching installer.

### Option 2: Build from Source

```bash
# Prerequisites: Rust stable, plus per-platform build dependencies
#   Windows: MSVC toolchain + Visual Studio Build Tools 2022
#   macOS: Xcode Command Line Tools (xcode-select --install)
#   Linux (Debian / Ubuntu):
#     sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev build-essential pkg-config
git clone https://github.com/macwx/LANMate.git
cd LANMate/app

# Development build
cargo run

# Release binary (target/release/lanmate-app; use tauri build for distributable installers)
cargo build --release

# Run core library tests (66 tests, incl. discovery/messaging/file transfer/fallback registration/browser upload/encrypted transfer e2e, chat history & inbox records, and network tools)
cargo test -p lanmate-core

# Build installers (.dmg / .deb / NSIS) with the same configuration GitHub Actions uses
npm install -g @tauri-apps/cli@^2
cd app && tauri build
# Command line tool lanmate-cli (optional)
cargo build --release -p lanmate-cli
```

Linux package names must be ASCII; add `--config '{"productName":"LANMate"}'` when bundling for Linux locally.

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

## Interaction Quick Reference

- **Nudge**: click "👋 Nudge" in the chat window — the other window shakes and beeps (once every 5 seconds)
- **Hold to talk**: hold "🎙 Hold to talk", release to send, Esc to cancel (hold Space when the button is focused)
- **Find my computer**: select a machine → "🔔 Find my computer" — its screen shows the owner and machine name full screen and beeps
- **Chat room**: "Chat room" in the sidebar — one channel for everyone online; messages are not saved into anyone's one-to-one history
- **Polls & sign-up chains**: "📊 New poll" / "🔗 New sign-up chain" in the chat-room header; the organizer tallies live and syncs the result to everyone
- **Big-screen mode**: on the PC connected to a TV or projector click "🖥 Big-screen mode" — chat-room messages float across as danmaku; "🖼 Send photo to big screen" casts photos; Esc exits
- **Drawing board (draw & guess)**: "🎨 Drawing board" — the artist types the answer privately, others guess, a correct guess is celebrated on every board
- **Request files**: "📥 Request files" on the machine card — the colleague picks the files and they arrive in your chat
- **Clipboard relay**: mark a machine as "my device" then click "📋 Send clipboard" — paste directly on the other side
- **Remote lock / shutdown**: "🔒 Request lock" / "⏻ Request shutdown" — it runs only after the colleague confirms
- **Speed test**: "🗺 Speed test" — measures the real transfer speed between two computers and cleans up afterwards
- **Phone via QR code**: scan the QR code on the Files page — download or upload in the phone browser without installing anything

## Command Line Tool

`lanmate-cli` sends files or a text message to a computer on the LAN running LANMate, from a terminal, a script or a headless server. On the recipient it behaves like "Batch Dispatch": files are accepted automatically by default.

```bash
lanmate-cli devices                              # list online devices
lanmate-cli send --to "Alice" report.pdf ./photos   # send files; folders are zipped
lanmate-cli send --to 192.168.1.20 a.txt         # an IP address works when the alias is unknown
lanmate-cli text --to "Alice" "Meeting at 8"     # send a text message to the recipient's chat
```

On Linux and macOS, make the downloaded CLI executable first: `chmod +x lanmate-cli-*`.

## Test Suite

- **Core unit tests** (66): discovery/messaging/file-station/fallback-registration/browser-upload/encrypted-transfer e2e, node identity authentication (key stability, tampered/replayed/downgraded packets rejected, concurrent first run), chat history & inbox records, protocol codecs, subnet scanning, ping decoding, MAC parsing, magic packet, ARP parsing & OUI lookup, etc.
- **App unit tests** (19 on Windows, 15 elsewhere): shortcut (.lnk) creation, device remark storage, registry write/read/delete, install state, .app bundle path, macOS / Linux autostart files, folder copy, share table persistence, self-update file replacement, deploy package name matching
- **UI static checks** (98): dead references, empty-collection guards, feature wiring, version consistency
- **Headless E2E** (28): works on locked screens; an injected executor drives the exact same product functions a user would click, with milestone-trace assertions covering dual-machine discovery, messaging, drag-drop send, file station download, inbox records, batch dispatch, notices, mass image send, export, subnet scan, notes, WoL, ARP, ping_once, the software deployment page, install/autostart and the NEEDUPD update flow end-to-end
- **Headless regression on macOS / Linux** (`tools/e2e_run.py`): the same in-page executor and probe, with assertions mirroring the two Windows scripts; the app is started with `--e2e-trace-file=<path>` so the page writes its trace and visible text to a file for the script to read (other platforms have no UI Automation). Run `cargo build -p lanmate-app && cargo build -p lanmate-core --example probe_node`, then `python3 tools/e2e_run.py all`
- **Interactive features E2E, unattended** (37 checks, `tools/test_interactive_headless.ps1`): nudge, voice messages, chat room, polls and sign-up chains, find my computer, file requests, clipboard, lock requests, speed test, phone QR code, big-screen danmaku and photo wall, drawing board, adapter selection, chat-history restore; run `tools/build_interactive_test_bin.ps1` first to build the test binaries, then it runs on its own ports, config directory and process names alongside other test runs

## Roadmap

- [x] v0.1 UDP discovery / messaging / file station / machine list
- [x] v0.2 Emoji + image paste sending, transfer pause/resume, custom title bar, renamed to LANMate
- [x] v0.3 System tray, notifications, global hotkey, drag-drop send (folder auto-zip), chat history persistence
- [x] v0.4 Broadcast notices, status & signature, quick phrases, chat export, mass image send, asset overview
- [x] v0.5 Toolbox (subnet scan / network diagnostics / quick folders) + quick notes
- [x] v0.6 Wake-on-LAN / ARP neighbors with vendor lookup / continuous ping monitor
- [x] v0.7 Local install (desktop & Start-menu shortcuts) + launch at startup + one-click uninstall
- [x] v0.8 Self-update (LAN P2P update source + GitHub check + custom latest.json source + self-replace and restart)
- [x] v0.9 macOS (Intel / Apple silicon) and Linux (x86_64 / arm64) support, discovery fallback when broadcast is blocked, receive policy (ask first / trusted devices), live nickname and status sync, images survive restarts, resizable session list and input box
- [x] v0.10 Browser transfer, command line tool, optional encrypted transfer, block incoming files, portable mode and silent start
- [x] v0.11 Dark theme, screenshot sending, software deployment page, English UI
- [x] v0.12 Notice center, mass message delivery status, shared folder discovery, network traffic
- [x] v0.13 Configurable, persisted receive folder + inbox history
- [x] v0.14 Nudge, voice messages, shared chat room, polls & sign-up chains, find my computer, request files, clipboard relay, remote lock / shutdown requests, speed test, phone QR code, big-screen mode (danmaku + photo wall)
- [x] v0.15 Shared drawing board (draw & guess)
- [x] v0.16 Screenshot window fix, recording and interaction polish
- [x] v0.17 Adapter selection (pick the advertised address with multiple adapters / VPN), live local address in the status bar
- [x] v0.18 Node identity authentication (an Ed25519 key per device; messages, notices and discovery packets are signed; trusted devices are recorded by public key; optional "verified devices only" mode), main.rs split into feature modules, clippy and desktop unit tests added to CI
- [x] v0.18 Device remarks (give devices on your LAN a name only you see, stored locally by node ID; cleared automatically when a device's key changes)
- [x] v0.17.1 Ad-hoc code signing for macOS builds (fixes local-network permission not applying on macOS 15+, where the app could receive but not send), plus a CI signing gate
- [x] NSIS installer, plus macOS .dmg and Linux .deb (installers only, built automatically on five targets by GitHub Actions)

- [ ] macOS notarized signing (Developer ID + notarization, requires an Apple Developer account), mobile apps (Android / iOS), mDNS discovery (need external prerequisites)

## Author

**清如许**

- GitHub: [@macwx](https://github.com/macwx)
- Blog: [www.macw.cc](https://www.macw.cc)
- Website: [lanmate.macw.cc](https://lanmate.macw.cc)

## Cloud Hosting (Referral)

<a href="https://curl.qcloud.com/eCsWLplz"><img src="docs/promo/tencent-cloud-promo.png" alt="Tencent Cloud promotions" width="980"></a>

The author's blog, API gateway and file services all run on Tencent Cloud. If you need cloud servers, object storage, CDN or SMS in mainland China, use the link below — you pay the same price, and the project receives a small referral commission that helps cover server and domain costs:/n/n👉 [https://curl.qcloud.com/eCsWLplz](https://curl.qcloud.com/eCsWLplz)

## Acknowledgements

- [Tauri](https://tauri.app/) — lightweight cross-platform desktop framework
- [ed25519-dalek](https://crates.io/crates/ed25519-dalek) — signature scheme behind node identity authentication
- Rust ecosystem crates: [if-addrs](https://crates.io/crates/if-addrs), [sha2](https://crates.io/crates/sha2), [sysinfo](https://crates.io/crates/sysinfo), [rusqlite](https://crates.io/crates/rusqlite), [qrcode](https://crates.io/crates/qrcode), and others
- FeiQ — the classic memory of LAN communication tools

## Third-party assets

The sticker images under `app/app/ui/emoji/` (`qq`, `huai`, `tieba`, `weibo`, `xiaoren` and other folders) come from
sticker packs circulated online. They remain the property of their respective authors and are **not** covered by this
project's MIT license; they are used only inside the built-in sticker panel. If you are the author of one of them and want
it removed, contact the author and it will be dropped in the next release.

## Security

LANMate is built for networks where the people on the LAN are basically trusted. What it does and does not protect
against, and the risks of remote deployment and self-update, are described in [docs/SECURITY.md](docs/SECURITY.md)
(Chinese).

## License

This project is open-sourced under the [MIT License](LICENSE). Free to use, no ads.

<div align="center">

If you find this useful, please give it a **Star** ⭐ so more people can see it!

</div>
