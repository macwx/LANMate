#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! 大橘 LANMate 桌面客户端入口。
//!
//! 职责：启动 core 三通道（发现/消息/文件站），用 command + event 桥接前端 UI。

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;

use lanmate_core::files::{FileOffer, OfferTable};
use lanmate_core::peer::PeerInfo;
use lanmate_core::store::Store;
use lanmate_core::transport::Inbound;
use lanmate_core::{
    files, transport, DiscoveryHandle, TransportHandle,
};

mod installer;
mod power;
mod screenshot;
mod wall;
use installer::InstallState;

/// 安装到本机。Windows：复制 exe 并创建桌面/开始菜单快捷方式；macOS：把 .app 复制到「应用程序」。
#[tauri::command]
fn install_app() -> Result<InstallState, String> {
    installer::install_app()
}

/// 卸载：移除开机自启与安装副本（尽力而为）。
#[tauri::command]
fn uninstall_app() -> Result<InstallState, String> {
    installer::uninstall_app()
}

// ---------- 语言 ----------

/// 界面语言：zh（简体中文，默认）/ en（English，试用版）。
#[tauri::command]
fn lang_get() -> String {
    match lanmate_core::config::load_config()
        .get("lang")
        .and_then(|v| v.as_str())
    {
        Some(v @ ("zh" | "en")) => v.to_string(),
        _ => "zh".to_string(),
    }
}

/// 保存界面语言（持久化）。
#[tauri::command]
fn lang_set(lang: String) -> Result<(), String> {
    if !matches!(lang.as_str(), "zh" | "en") {
        return Err("未知的语言".into());
    }
    lanmate_core::save_config_key("lang", serde_json::json!(lang))
        .map_err(|e| format!("写入配置失败: {e}"))
}

// ---------- 界面主题 ----------

/// 读取界面主题：light（浅色）/ dark（深色）/ system（跟随系统，默认）。
#[tauri::command]
fn theme_get() -> String {
    match lanmate_core::config::load_config()
        .get("theme")
        .and_then(|v| v.as_str())
    {
        Some(v @ ("light" | "dark" | "system")) => v.to_string(),
        _ => "system".to_string(),
    }
}

/// 保存界面主题（持久化）。
#[tauri::command]
fn theme_set(theme: String) -> Result<(), String> {
    if !matches!(theme.as_str(), "light" | "dark" | "system") {
        return Err("未知的界面主题".into());
    }
    lanmate_core::save_config_key("theme", serde_json::json!(theme))
        .map_err(|e| format!("写入配置失败: {e}"))
}

// ---------- 软件部署：在本机运行对方推来的安装程序 ----------

/// 运行收到的安装包（静默）。exe 直接执行并带上对方给的参数（默认 /S）；
/// msi 交给 msiexec /i /qn。安装可能要几分钟，结果通过 `deploy-finished` 事件通知前端。
#[tauri::command]
fn deploy_run(app: AppHandle, path: String, args: Option<String>) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("只有 Windows 支持自动运行安装程序".into());
    }
    let p = PathBuf::from(&path);
    if !p.is_file() {
        return Err("安装包不存在".into());
    }
    let is_msi = p
        .extension()
        .map(|e| e.eq_ignore_ascii_case("msi"))
        .unwrap_or(false);
    let args: Vec<String> = args
        .unwrap_or_default()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    let mut cmd = if is_msi {
        let mut c = std::process::Command::new("msiexec");
        c.args(["/i", &path, "/qn", "/norestart"]);
        c
    } else {
        let mut c = std::process::Command::new(&p);
        if args.is_empty() {
            c.arg("/S");
        } else {
            c.args(&args);
        }
        c
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动安装程序失败：{e}"))?;
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    std::thread::spawn(move || {
        // 最长等 30 分钟；超过后不再等待，按“已启动”处理
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30 * 60);
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) => {
                    if std::time::Instant::now() > deadline {
                        break None;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1000));
                }
                Err(_) => break None,
            }
        };
        let (ok, msg) = match status {
            Some(st) if st.success() => (true, "安装程序已正常结束".to_string()),
            Some(st) => (false, format!("安装程序退出码异常：{}", st.code().unwrap_or(-1))),
            None => (true, "安装程序仍在运行（已超过 30 分钟）".to_string()),
        };
        let _ = app.emit(
            "deploy-finished",
            serde_json::json!({ "path": path, "name": name, "ok": ok, "msg": msg }),
        );
    });
    Ok(())
}

// ---------- 加密传输 ----------

/// 加密传输状态。`fingerprint` 是本机证书的 SHA-256 指纹（未开启时为 None）。
#[derive(Serialize, Clone)]
struct TlsInfo {
    enabled: bool,
    fingerprint: Option<String>,
}

#[tauri::command]
fn tls_info(state: State<AppState>) -> TlsInfo {
    let enabled = state.tls.enabled();
    TlsInfo {
        enabled,
        fingerprint: state.tls.fingerprint(),
    }
}

/// 开关加密传输。开启时首次会生成自签名证书；对端通过广播里的指纹校验本机身份，
/// 指纹随下一轮广播（2 秒内）同步给其他人。关闭后恢复全部明文。
#[tauri::command]
fn tls_set(state: State<AppState>, enable: bool) -> Result<TlsInfo, String> {
    if enable {
        state
            .tls
            .enable(&lanmate_core::app_config_dir())
            .map_err(|e| format!("开启加密传输失败：{e}"))?;
    } else {
        state.tls.disable();
    }
    state.self_peer.lock().unwrap().tls = state.tls.fingerprint();
    lanmate_core::save_config_key("tls_enabled", serde_json::json!(enable))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    Ok(TlsInfo {
        enabled: state.tls.enabled(),
        fingerprint: state.tls.fingerprint(),
    })
}

/// 当前安装状态（是否已安装 / 是否开机自启；快捷方式仅 Windows 有）。
#[tauri::command]
fn get_install_state() -> InstallState {
    installer::install_state()
}

/// 开关开机自启。Windows 写注册表 Run 键，macOS 写 LaunchAgent，Linux 写 XDG 自启项。
#[tauri::command]
fn set_autostart(enable: bool) -> Result<(), String> {
    installer::set_autostart(enable)
}

// ---------- 应用自更新 ----------
// 渠道：① 局域网内版本更新的机器（NEEDUPD → FILE| 回包 → 下载）；
//      ② GitHub Releases（有外网时）；③ 自定义 latest.json 更新源（企业内网自建）。
// 安装：仅 Windows 支持应用内替换（改名置换：.old 备份 + .new 就位 + 拉起新进程 + 秒退回滚），
// macOS / Linux 的程序包是 .app / deb / AppImage，需下载对应平台安装包手动安装。

/// 本机应用版本与运行平台（前端检查更新 / 判断能否从局域网邻居获取更新包）。
#[derive(Serialize)]
struct SelfUpdateInfo {
    version: String,
    /// 当前可执行文件路径
    exe_path: String,
    /// "windows" / "macos" / "linux"
    os: String,
    /// "x86_64" / "aarch64"
    arch: String,
}

#[tauri::command]
fn self_update_info() -> SelfUpdateInfo {
    let exe_path = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    SelfUpdateInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        exe_path,
        os: lanmate_core::os_id().into(),
        arch: lanmate_core::arch_id().into(),
    }
}

/// 向局域网内指定机器请求更新（NEEDUPD|我的版本，控制消息不经聊天落库）。
/// 只有 Windows 能接收邻居回传的程序包并在应用内替换。
#[tauri::command]
fn request_update(state: State<AppState>, peer_id: String) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("当前平台请下载对应系统的安装包更新".into());
    }
    let peer = state
        .discovery
        .peers
        .get(&peer_id)
        .ok_or_else(|| "对方已离线".to_string())?;
    let sp = state.self_peer.lock().unwrap().clone();
    if !peer.same_platform(&sp.os, lanmate_core::arch_id()) {
        return Err("对方是其它系统的机器，程序包不通用".into());
    }
    transport::send_chat(
        &peer,
        &format!("NEEDUPD|{}", env!("CARGO_PKG_VERSION")),
        &sp.id,
        &sp.user,
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// 用系统默认浏览器打开更新下载页（仅允许 http(s)）。
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    lanmate_core::platform::open_url(&url).map_err(|e| e.to_string())
}

/// 读取自定义更新源 URL（空串 = 未配置；latest.json 格式 {version, notes, url, sha256}）。
#[tauri::command]
fn get_update_url() -> String {
    lanmate_core::config::load_config()
        .get("update_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .trim_end_matches('/')
        .to_string()
}

/// 保存自定义更新源 URL（空串清除）。
#[tauri::command]
fn set_update_url(url: String) -> Result<(), String> {
    let u = url.trim().trim_end_matches('/').to_string();
    if !u.is_empty() && !u.starts_with("http://") && !u.starts_with("https://") {
        return Err("更新源必须是 http(s) URL".into());
    }
    lanmate_core::config::save_config_key("update_url", serde_json::json!(u))
        .map_err(|e| format!("写入配置失败: {e}"))
}

/// 安装已下载的新版本（仅 Windows）：SHA-256 校验 → 改名置换 → 拉起新进程 → 本进程退出。
#[tauri::command]
fn apply_self_update(new_path: String, expect_sha256: Option<String>) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("当前平台请下载对应系统的安装包更新".into());
    }
    let cur = std::env::current_exe().map_err(|e| format!("定位自身失败: {e}"))?;
    let new_p = PathBuf::from(&new_path);
    if !new_p.is_file() {
        return Err("更新文件不存在（可能下载中断）".into());
    }
    if cur == new_p {
        return Err("更新文件不能是自身".into());
    }
    if let Some(expect) = expect_sha256.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let got = lanmate_core::files::compute_sha256(&new_p).map_err(|e| e.to_string())?;
        if !got.eq_ignore_ascii_case(expect) {
            let _ = std::fs::remove_file(&new_p);
            return Err(format!("SHA-256 校验失败，已删除可疑文件（期望 {expect}，实际 {got}）"));
        }
    }
    stage_and_spawn_update(&cur, &new_p).map_err(|e| e.to_string())
}

/// 改名置换的纯文件步骤（不含拉起进程，可单测）：
/// 备份 .bak → 新包挪到 .new → 当前 exe 改名 .old → .new 就位。
#[cfg_attr(not(windows), allow(dead_code))]
fn stage_update_files(cur: &std::path::Path, new: &std::path::Path) -> std::io::Result<()> {
    let cur_bak = cur.with_extension("exe.bak");
    let cur_old = cur.with_extension("exe.old");
    let cur_new = cur.with_extension("exe.new");

    // 备份当前版本（运行中的 exe 允许复制，兜底回滚用）
    let _ = std::fs::remove_file(&cur_bak);
    std::fs::copy(cur, &cur_bak)?;

    // 新包先挪到同目录临时名（跨盘 rename 失败则 copy 兜底）
    let _ = std::fs::remove_file(&cur_new);
    if std::fs::rename(new, &cur_new).is_err() {
        std::fs::copy(new, &cur_new)?;
        let _ = std::fs::remove_file(new);
    }

    // 运行中的 exe 允许改名；改名失败说明被占用，中止（原始文件未动）
    let _ = std::fs::remove_file(&cur_old);
    std::fs::rename(cur, &cur_old)?;

    // 新包就位；失败则回滚旧版
    if std::fs::rename(&cur_new, cur).is_err() {
        std::fs::rename(&cur_old, cur)?;
        let _ = std::fs::remove_file(&cur_bak);
        return Err(std::io::Error::other("新版本写入失败，已回滚旧版本"));
    }
    Ok(())
}

/// 完整自更新：文件置换 → 拉起新进程 → 1.5s 存活确认（秒退则回滚）→ 退出旧进程。
#[cfg_attr(not(windows), allow(dead_code))]
fn stage_and_spawn_update(cur: &std::path::Path, new: &std::path::Path) -> std::io::Result<()> {
    let cur_bak = cur.with_extension("exe.bak");
    stage_update_files(cur, new)?;

    // 拉起新版本，1.5s 后确认存活
    let mut child = std::process::Command::new(cur).arg("--self-updated").spawn()?;
    std::thread::sleep(std::time::Duration::from_millis(1500));
    if let Ok(Some(_)) = child.try_wait() {
        // 新版本秒退：挪走新包便于排查，回滚备份并重启旧版本
        let broken = cur.with_extension("exe.broken");
        let _ = std::fs::remove_file(&broken);
        let _ = std::fs::rename(cur, &broken);
        let restored = std::fs::copy(&cur_bak, cur).is_ok();
        if restored {
            let _ = std::process::Command::new(cur).spawn();
        }
        return Err(std::io::Error::other(
            "新版本启动异常，已回滚旧版本（损坏包保留为 .broken）",
        ));
    }

    // 新版本已接管：退出旧进程
    std::process::exit(0);
}

/// 清理上次自更新留下的旧版本（.old / .new / .bak，仅 Windows 会产生）；文件被占用则留待下次。
fn cleanup_update_leftovers() {
    if cfg!(windows) {
        if let Ok(cur) = std::env::current_exe() {
            for ext in ["exe.old", "exe.new", "exe.bak"] {
                let _ = std::fs::remove_file(cur.with_extension(ext));
            }
        }
    }
}

/// 全局应用状态。
struct AppState {
    self_peer: Arc<std::sync::Mutex<PeerInfo>>,
    discovery: DiscoveryHandle,
    #[allow(dead_code)]
    transport: TransportHandle,
    #[allow(dead_code)]
    station: files::StationHandle,
    offers: OfferTable,
    recv_dir: Arc<std::sync::Mutex<PathBuf>>,
    /// 进行中的下载任务：file_id -> 取消标记（防重复发起 + 支持取消）
    downloads: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    /// 粘贴图片分片暂存：session_id -> (文件名, 累计字节)
    paste: Arc<Mutex<HashMap<String, (String, Vec<u8>)>>>,
    /// 聊天消息持久化（SQLite）
    store: Arc<Store>,
    /// 加密传输状态（可在设置里随时开关）
    tls: Arc<lanmate_core::tls::TlsState>,
}

#[derive(Serialize)]
struct SendChatResult {
    ok: bool,
    msg_id: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
struct DownloadDone {
    id: String,
    ok: bool,
    path: Option<String>,
    error: Option<String>,
}

fn make_id(path: &std::path::Path, size: u64) -> String {
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    size.hash(&mut h);
    format!("f-{:016x}", h.finish())
}

// ---------- 共享表持久化（shares.json）：重启后历史图片/文件仍可预览 ----------
// FileOffer.path 带 skip_serializing（防止 /list 泄露本地路径），
// 落盘走独立结构，只在本地 shares.json 中使用。

#[derive(Serialize, Deserialize)]
struct ShareRec {
    id: String,
    name: String,
    size: u64,
    path: String,
}

fn save_shares_to(path: &std::path::Path, offers: &files::OfferTable) {
    let list: Vec<ShareRec> = offers
        .read()
        .unwrap()
        .values()
        .map(|o| ShareRec {
            id: o.id.clone(),
            name: o.name.clone(),
            size: o.size,
            path: o.path.to_string_lossy().into_owned(),
        })
        .collect();
    if let Ok(json) = serde_json::to_string(&list) {
        let _ = std::fs::write(path, json);
    }
}

fn load_shares_from(path: &std::path::Path, offers: &files::OfferTable) {
    let Ok(txt) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(list) = serde_json::from_str::<Vec<ShareRec>>(&txt) else {
        return;
    };
    let mut w = offers.write().unwrap();
    for r in list {
        let p = PathBuf::from(&r.path);
        // 背后文件已不存在的（被清理/移动）跳过，避免 /file 服务报错
        if p.is_file() {
            w.insert(
                r.id.clone(),
                files::FileOffer {
                    id: r.id,
                    name: r.name,
                    size: r.size,
                    path: p,
                },
            );
        }
    }
}

/// 扫描粘贴图片目录，按 make_id（path+size 确定性哈希）重建共享映射。
/// 历史版本共享表未持久化，粘贴图文件一直留在磁盘，这里能把旧 fid 全部救回。
fn restore_paste_shares(offers: &files::OfferTable) {
    let dir = lanmate_core::app_config_dir().join("paste");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut w = offers.write().unwrap();
    for e in rd.flatten() {
        let p = e.path();
        let Ok(meta) = e.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = make_id(&p, meta.len());
        w.entry(id.clone()).or_insert(files::FileOffer {
            id,
            name,
            size: meta.len(),
            path: p,
        });
    }
}

fn shares_json_path() -> PathBuf {
    lanmate_core::app_config_dir().join("shares.json")
}

#[cfg(test)]
mod shares_tests {
    use super::*;

    fn temp_table() -> files::OfferTable {
        files::new_table()
    }

    #[test]
    fn shares_roundtrip_and_missing_file_skipped() {
        let dir = std::env::temp_dir().join(format!("lanmate-shares-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let json_path = dir.join("shares.json");

        let real = dir.join("keep.png");
        std::fs::write(&real, b"hello").unwrap();
        let gone = dir.join("gone.png"); // 不创建：模拟背后文件已被清理

        let t = temp_table();
        {
            let mut w = t.write().unwrap();
            for (name, p, size) in [
                ("keep.png", real.clone(), std::fs::metadata(&real).unwrap().len()),
                ("gone.png", gone.clone(), 12345),
            ] {
                let id = make_id(&p, size);
                w.insert(
                    id.clone(),
                    files::FileOffer { id, name: name.into(), size, path: p },
                );
            }
        }
        save_shares_to(&json_path, &t);

        let t2 = temp_table();
        load_shares_from(&json_path, &t2);
        let n = t2.read().unwrap().len();
        assert_eq!(n, 1, "背后文件已删除的共享不应恢复");
        let kept = t2.read().unwrap().values().next().unwrap().clone();
        assert_eq!(kept.name, "keep.png");
        assert!(kept.path.is_file());

        // 再存一次内容应稳定（幂等）
        save_shares_to(&json_path, &t2);
        let t3 = temp_table();
        load_shares_from(&json_path, &t3);
        assert_eq!(t3.read().unwrap().len(), 1);

        let _ = std::fs::remove_file(&json_path);
        let _ = std::fs::remove_file(&real);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn restore_paste_shares_rebuilds_deterministic_fid() {
        let dir = lanmate_core::app_config_dir().join("paste");
        let _ = std::fs::create_dir_all(&dir);
        let probe = dir.join("lanmate-test-paste-{}.png".replace("{}", &std::process::id().to_string()));
        std::fs::write(&probe, b"pngbytes").unwrap();
        let size = std::fs::metadata(&probe).unwrap().len();
        let expect_id = make_id(&probe, size);

        let t = temp_table();
        restore_paste_shares(&t);
        let got = t.read().unwrap().get(&expect_id).cloned();
        assert!(got.is_some(), "paste 目录文件应按确定性 fid 恢复");
        assert_eq!(got.unwrap().path, probe);

        let _ = std::fs::remove_file(&probe);
    }

    #[test]
    #[cfg(windows)]
    fn stage_update_files_swaps_and_keeps_backup() {
        let dir = std::env::temp_dir().join(format!("lanmate-stage-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cur = dir.join("app.exe");
        let new = dir.join("downloaded.exe");
        std::fs::write(&cur, b"OLD-VERSION").unwrap();
        std::fs::write(&new, b"NEW-VERSION").unwrap();

        stage_update_files(&cur, &new).unwrap();

        assert_eq!(std::fs::read(&cur).unwrap(), b"NEW-VERSION", "原路径应为新版本");
        assert_eq!(
            std::fs::read(cur.with_extension("exe.old")).unwrap(),
            b"OLD-VERSION",
            "旧版本应保留为 .old"
        );
        assert_eq!(
            std::fs::read(cur.with_extension("exe.bak")).unwrap(),
            b"OLD-VERSION",
            "回滚备份应保留为 .bak"
        );
        assert!(!new.exists(), "新包应被挪走（.new 已就位为原路径）");
        assert!(!cur.with_extension("exe.new").exists());

        // 清理假 exe，防止残留被误执行
        for f in ["app.exe", "app.exe.old", "app.exe.bak"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
        let _ = std::fs::remove_dir(&dir);
    }
}

/// 读取持久化身份配置：(昵称, 状态, 签名)。
fn load_profile() -> (Option<String>, String, Option<String>) {
    let cfg = lanmate_core::config::load_config();
    let nick = cfg
        .get("nickname")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let status = cfg
        .get("status")
        .and_then(|v| v.as_str())
        .filter(|s| matches!(*s, "online" | "busy" | "away"))
        .unwrap_or("online")
        .to_string();
    let sig = cfg
        .get("signature")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    (nick, status, sig)
}

/// 保存昵称到持久化配置。
fn save_nickname_to_config(nickname: &str) -> std::io::Result<()> {
    lanmate_core::config::save_config_key("nickname", serde_json::json!(nickname))
}

// ---------- commands ----------

#[tauri::command]
fn get_self_info(state: State<AppState>) -> PeerInfo {
    let mut p = state.self_peer.lock().unwrap().clone();
    p.addr = lanmate_core::util::advertised_local_addr().unwrap_or(p.addr);
    p
}

#[derive(Serialize)]
struct NetInterface {
    name: String,
    ip: String,
}

/// 本机可选的网卡及 IPv4 地址（多网卡 / 有 VPN 时供用户指定对外使用的地址）。
#[tauri::command]
fn list_net_interfaces() -> Vec<NetInterface> {
    let mut v: Vec<NetInterface> = lanmate_core::util::net_interfaces()
        .into_iter()
        .map(|(name, ip)| NetInterface { name, ip: ip.to_string() })
        .collect();
    v.sort_by(|a, b| a.ip.cmp(&b.ip).then(a.name.cmp(&b.name)));
    v
}

/// 当前选定的对外网卡地址（空字符串 = 自动跟随系统默认出站网卡）。
#[tauri::command]
fn get_bind_ip() -> String {
    lanmate_core::load_config()
        .get("bind_ip")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// 选择对外使用的网卡：传本机某块网卡的 IPv4 地址，或传空字符串恢复自动。
#[tauri::command]
fn set_bind_ip(state: State<AppState>, ip: String) -> Result<(), String> {
    let ip = ip.trim().to_string();
    if !ip.is_empty() {
        let target: std::net::Ipv4Addr = ip.parse().map_err(|_| "地址格式不正确".to_string())?;
        if !lanmate_core::util::local_ipv4s().contains(&target) {
            return Err("这个地址不在本机网卡上（网络可能已经变了）".into());
        }
    }
    lanmate_core::save_config_key("bind_ip", serde_json::json!(ip))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    if let Some(a) = lanmate_core::util::advertised_local_addr() {
        state.self_peer.lock().unwrap().addr = a;
    }
    Ok(())
}

/// 主窗口配置里的浏览器启动参数。新建的窗口（截图、大屏）必须用同一套：
/// 同一份数据目录下参数不同，WebView2 会拒绝再建一个环境（HRESULT 0x8007139F）。
pub(crate) fn browser_args_of(app: &AppHandle) -> Option<String> {
    app.config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .and_then(|w| w.additional_browser_args.clone())
}

#[tauri::command]
fn get_peers(state: State<AppState>) -> Vec<PeerInfo> {
    state.discovery.snapshot()
}

/// 发送聊天消息：阻塞网络操作放到线程池，同步返回发送结果（送达回执）。
#[tauri::command]
async fn send_chat(
    state: State<'_, AppState>,
    peer_id: String,
    text: String,
) -> Result<SendChatResult, String> {
    let peer = state.discovery.peers.get(&peer_id);
    let self_peer = state.self_peer.lock().unwrap().clone();
    let store = state.store.clone();
    drop(state);
    let text2 = text.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        match peer {
            Some(p) => transport::send_chat(&p, &text, &self_peer.id, &self_peer.user)
                .map(|id| SendChatResult {
                    ok: true,
                    msg_id: Some(id),
                    error: None,
                })
                .unwrap_or_else(|e| SendChatResult {
                    ok: false,
                    msg_id: None,
                    error: Some(e.to_string()),
                }),
            None => SendChatResult {
                ok: false,
                msg_id: None,
                error: Some("对方已离线".into()),
            },
        }
    })
    .await;
    let out = res.map_err(|e| format!("内部错误：{e}"))?;
    // 控制消息（CTL|…）是互动功能的信令，不属于聊天内容，不进聊天记录
    if out.ok && !text2.starts_with("CTL|") {
        store.insert(&peer_id, "me", &text2);
    }
    Ok(out)
}

/// 加载与某对端的最近聊天历史（时间正序）。
#[tauri::command]
fn load_history(
    state: State<AppState>,
    peer_id: String,
    limit: Option<i64>,
) -> Vec<lanmate_core::store::ChatRecord> {
    state.store.load_peer(&peer_id, limit.unwrap_or(200))
}

/// 收件箱：最近收到的文件（新的在前；重启后仍保留）。
#[tauri::command]
fn received_list(
    state: State<AppState>,
    limit: Option<i64>,
) -> Vec<lanmate_core::store::ReceivedRecord> {
    state.store.list_received(limit.unwrap_or(200))
}

/// 删除一条收件记录（只删记录，不删文件）。
#[tauri::command]
fn received_forget(state: State<AppState>, id: i64) {
    state.store.forget_received(id);
}

/// 清空收件记录（只删记录，不删文件）。
#[tauri::command]
fn received_clear(state: State<AppState>) {
    state.store.clear_received();
}

#[tauri::command]
fn offer_list(state: State<AppState>) -> Vec<FileOffer> {
    state.offers.read().unwrap().values().cloned().collect()
}

#[tauri::command]
fn offer_add(state: State<AppState>, path: String) -> Result<FileOffer, String> {
    let p = PathBuf::from(&path);
    let meta = std::fs::metadata(&p).map_err(|e| format!("读取文件失败: {e}"))?;
    if !meta.is_file() {
        return Err("仅支持共享文件（不支持目录）".into());
    }
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "未命名".into());
    let offer = FileOffer {
        id: make_id(&p, meta.len()),
        name,
        size: meta.len(),
        path: p,
    };
    state
        .offers
        .write()
        .unwrap()
        .insert(offer.id.clone(), offer.clone());
    save_shares_to(&shares_json_path(), &state.offers);
    Ok(offer)
}

#[tauri::command]
fn offer_remove(state: State<AppState>, id: String) {
    state.offers.write().unwrap().remove(&id);
    save_shares_to(&shares_json_path(), &state.offers);
}

#[tauri::command]
fn fetch_peer_files(state: State<AppState>, peer_id: String) -> Result<Vec<FileOffer>, String> {
    let peer = state
        .discovery
        .peers
        .get(&peer_id)
        .ok_or_else(|| "对方已离线".to_string())?;
    let addr = SocketAddr::new(peer.addr, peer.http_port);
    files::fetch_list(addr, peer.tls.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn download_file(
    app: AppHandle,
    state: State<AppState>,
    peer_id: String,
    file_id: String,
) {
    // 防重复：同一文件同时只允许一个下载线程（多线程并发追加 .part 会损坏文件、进度乱跳）
    let cancel = {
        let mut map = state.downloads.lock().unwrap();
        if let Some(flag) = map.get(&file_id) {
            if !flag.load(Ordering::SeqCst) {
                let _ = app.emit(
                    "download-done",
                    &DownloadDone {
                        id: file_id,
                        ok: false,
                        path: None,
                        error: Some("该文件已在下载中，请勿重复发起".into()),
                    },
                );
                return;
            }
        }
        let flag = Arc::new(AtomicBool::new(false));
        map.insert(file_id.clone(), flag.clone());
        flag
    };
    let Some(peer) = state.discovery.peers.get(&peer_id) else {
        state.downloads.lock().unwrap().remove(&file_id);
        let _ = app.emit(
            "download-done",
            &DownloadDone {
                id: file_id,
                ok: false,
                path: None,
                error: Some("对方已离线".into()),
            },
        );
        return;
    };
    let recv_dir = state.recv_dir.lock().unwrap().clone();
    // 收件箱：下载完成后登记（发送方昵称随记录保存）
    let inbox = state.store.clone();
    let peer_name = peer.user.clone();
    let app2 = app.clone();
    let downloads = state.downloads.clone();
    std::thread::spawn(move || {
        let addr = SocketAddr::new(peer.addr, peer.http_port);
        let tls = peer.tls.clone();
        let result = files::download(addr, &file_id, &recv_dir, &|r, t| {
            let _ = app2.emit(
                "download-progress",
                serde_json::json!({"id": file_id, "received": r, "total": t}),
            );
        }, Some(&cancel), tls.as_deref());
        {
            // 只清理属于自己的表项：暂停→继续的场景里，旧线程退出时
            // 新线程可能已把表项换成了自己的 flag，误删会导致并发下载同一文件
            let mut m = downloads.lock().unwrap();
            if m.get(&file_id).map(|f| Arc::ptr_eq(f, &cancel)).unwrap_or(false) {
                m.remove(&file_id);
            }
        }
        let done = match result {
            Ok(p) => {
                // 文件已完整落盘才登记收件箱；登记失败不影响下载结果
                if let Ok(meta) = std::fs::metadata(&p) {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    inbox.record_received(&name, &p.to_string_lossy(), meta.len(), &peer_name);
                }
                DownloadDone {
                    id: file_id,
                    ok: true,
                    path: Some(p.to_string_lossy().into_owned()),
                    error: None,
                }
            }
            Err(e) => DownloadDone {
                id: file_id,
                ok: false,
                path: None,
                error: Some(e.to_string()),
            },
        };
        let _ = app.emit("download-done", &done);
    });
}

/// 取消进行中的下载（.part 保留，之后可从断点续传）。
#[tauri::command]
fn cancel_download(state: State<AppState>, file_id: String) {
    if let Some(f) = state.downloads.lock().unwrap().get(&file_id) {
        f.store(true, Ordering::SeqCst);
    }
}

// ---------- 粘贴图片：分片上传 → 存为临时文件 → 共享 ----------

fn sanitize_name(raw: &str) -> String {
    let mut s = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '(' | ')' | '（' | '）' | ' ') {
            s.push(c);
        } else {
            s.push('_');
        }
    }
    let s = s.trim().to_string();
    if s.is_empty() {
        "粘贴图片.png".into()
    } else if !std::path::Path::new(&s).extension().is_some() {
        format!("{s}.png")
    } else {
        s
    }
}

#[tauri::command]
fn img_begin(state: State<AppState>, name: String) -> Result<String, String> {
    let sid = format!(
        "img-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    state
        .paste
        .lock()
        .unwrap()
        .insert(sid.clone(), (sanitize_name(&name), Vec::new()));
    Ok(sid)
}

#[tauri::command]
fn img_chunk(state: State<AppState>, sid: String, b64: String) -> Result<(), String> {
    use base64::Engine;
    let mut map = state.paste.lock().unwrap();
    let entry = map
        .get_mut(&sid)
        .ok_or_else(|| "分片会话不存在或已结束".to_string())?;
    if entry.1.len() > 100 * 1024 * 1024 {
        return Err("图片过大（超过 100MB 上限）".into());
    }
    let data = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("base64 解码失败: {e}"))?;
    entry.1.extend_from_slice(&data);
    Ok(())
}

#[tauri::command]
fn img_finish(state: State<AppState>, sid: String) -> Result<FileOffer, String> {
    let (name, buf) = state
        .paste
        .lock()
        .unwrap()
        .remove(&sid)
        .ok_or_else(|| "分片会话不存在或已结束".to_string())?;
    if buf.is_empty() {
        return Err("图片数据为空".into());
    }
    let dir = lanmate_core::app_config_dir().join("paste");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(&name);
    std::fs::write(&path, &buf).map_err(|e| e.to_string())?;
    let offer = FileOffer {
        id: make_id(&path, buf.len() as u64),
        name,
        size: buf.len() as u64,
        path,
    };
    state
        .offers
        .write()
        .unwrap()
        .insert(offer.id.clone(), offer.clone());
    save_shares_to(&shares_json_path(), &state.offers);
    Ok(offer)
}

// ---------- 两机测速：对方请求时生成一份临时数据供其下载计时，测完两边各自清理 ----------

const SPEED_PROBE_ID: &str = "speed-probe";
const SPEED_PROBE_NAME: &str = "测速数据 16MB.bin";

#[tauri::command]
fn speed_probe_create(state: State<AppState>) -> Result<FileOffer, String> {
    let path = lanmate_core::app_config_dir().join("speed_probe.bin");
    std::fs::write(&path, vec![0u8; 16 * 1024 * 1024]).map_err(|e| e.to_string())?;
    let offer = FileOffer {
        id: SPEED_PROBE_ID.into(),
        name: SPEED_PROBE_NAME.into(),
        size: 16 * 1024 * 1024,
        path,
    };
    state
        .offers
        .write()
        .unwrap()
        .insert(offer.id.clone(), offer.clone());
    Ok(offer)
}

#[tauri::command]
fn speed_probe_remove(state: State<AppState>) {
    if let Some(offer) = state.offers.write().unwrap().remove(SPEED_PROBE_ID) {
        let _ = std::fs::remove_file(offer.path);
    }
}

/// 只允许删除测速产生的临时文件，文件名必须以「测速数据」开头。
fn is_speed_temp_name(name: &str) -> bool {
    name.starts_with("测速数据")
}

#[tauri::command]
fn speed_file_delete(path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    let allowed = p
        .file_name()
        .map(|n| is_speed_temp_name(&n.to_string_lossy()))
        .unwrap_or(false);
    if !allowed {
        return Err("只能删除测速产生的临时文件".into());
    }
    match std::fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod speed_tests {
    use super::is_speed_temp_name;

    #[test]
    fn only_speed_temp_files_may_be_deleted() {
        assert!(is_speed_temp_name("测速数据 16MB.bin"));
        assert!(!is_speed_temp_name("周报.docx"));
        assert!(!is_speed_temp_name("我的测速数据.docx"));
    }
}

/// 把一段文字画成二维码（SVG）：文件站页面上用手机扫一扫，不用手输地址。
#[tauri::command]
fn qr_svg(text: String) -> Result<String, String> {
    use qrcode::render::svg;
    use qrcode::QrCode;
    let code = QrCode::new(text.as_bytes()).map_err(|e| format!("内容太长，无法生成二维码：{e}"))?;
    let mut render = code.render::<svg::Color>();
    render.quiet_zone(true);
    render.module_dimensions(4, 4);
    render.dark_color(svg::Color("#4A2E15"));
    render.light_color(svg::Color("#ffffff"));
    let svg = render.build();
    // 去掉开头的 XML 声明，只留 <svg>…，直接放进页面即可
    let start = svg.find("<svg").unwrap_or(0);
    Ok(svg[start..].to_string())
}

#[cfg(test)]
mod qr_tests {
    #[test]
    fn renders_an_svg_for_a_url() {
        let svg = super::qr_svg("http://192.168.1.5:43112/".into()).unwrap();
        assert!(
            svg.starts_with("<svg") && svg.contains("<rect") && svg.contains("<path") && !svg.contains("<?xml"),
            "应为 SVG 二维码，实际开头：{}",
            &svg[..svg.len().min(240)]
        );
    }

    #[test]
    fn too_long_text_is_an_error_not_a_panic() {
        assert!(super::qr_svg("x".repeat(5000)).is_err());
    }
}

#[tauri::command]
fn recv_dir(state: State<AppState>) -> String {
    state
        .recv_dir
        .lock()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

/// 更改接收目录（持久化到配置，重启后仍生效）。
#[tauri::command]
fn set_recv_dir(state: State<AppState>, path: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    if !p.is_dir() {
        return Err("所选路径不是文件夹".into());
    }
    let abs = p
        .canonicalize()
        .map_err(|e| format!("路径无效: {e}"))?;
    let _ = std::fs::create_dir_all(&abs);
    let s = abs.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    *state.recv_dir.lock().unwrap() = abs;
    let _ = lanmate_core::save_config_key("recv_dir", serde_json::json!(s));
    Ok(s)
}

/// 在接收目录按文件名查找（“打开文件夹”兜底：历史记录缺本地路径时用）。
#[tauri::command]
fn find_received(state: State<AppState>, name: String) -> Option<String> {
    let root = state.recv_dir.lock().unwrap().clone();
    let direct = root.join(&name);
    if direct.is_file() {
        return Some(direct.to_string_lossy().into_owned());
    }
    if let Ok(rd) = std::fs::read_dir(&root) {
        for e in rd.flatten() {
            let p = e.path().join(&name);
            if p.is_file() {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }
    None
}

// ---------- 接收策略：分发文件是否自动接收 / 信任的设备 ----------

/// 接收策略。默认全部自动接收（与旧版一致）；打开「需确认」后，
/// 对方批量分发的文件要手动点击接收，信任的设备除外。
#[derive(Serialize, Clone)]
struct RecvPolicy {
    /// 是否需要逐次确认接收
    pub confirm: bool,
    /// 信任的设备（节点 ID），它们发来的文件直接接收
    pub trusted: Vec<String>,
    /// 「不接收文件」：拒收对方分发的文件和浏览器上传
    pub block: bool,
    /// 允许别人把安装包远程部署到本机
    pub allow_deploy: bool,
    /// 收到部署包后自动静默安装（仅 Windows 的 exe / msi）
    pub deploy_execute: bool,
}

fn load_recv_policy() -> RecvPolicy {
    let cfg = lanmate_core::load_config();
    let confirm = cfg
        .get("dispatch_confirm")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let trusted: Vec<String> = cfg
        .get("trusted_peers")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    RecvPolicy {
        confirm,
        trusted,
        block: lanmate_core::config::incoming_blocked(),
        allow_deploy: lanmate_core::config::bool_setting("allow_deploy"),
        deploy_execute: lanmate_core::config::bool_setting("deploy_execute"),
    }
}

#[tauri::command]
fn recv_policy_get() -> RecvPolicy {
    load_recv_policy()
}

/// 设置是否需要确认接收（持久化）。
#[tauri::command]
fn recv_policy_set(confirm: bool) -> Result<(), String> {
    lanmate_core::save_config_key("dispatch_confirm", serde_json::json!(confirm))
        .map_err(|e| format!("写入配置失败: {e}"))
}

/// 设置页可以直接开关的布尔项（保存在 config.json 顶层）：
/// `start_hidden` 启动时不显示窗口；`block_incoming` 不接收文件。
const BOOL_SETTINGS: [&str; 4] = [
    "start_hidden",
    "block_incoming",
    "allow_deploy",
    "deploy_execute",
];

#[tauri::command]
fn bool_setting_get(key: String) -> Result<bool, String> {
    if !BOOL_SETTINGS.contains(&key.as_str()) {
        return Err("未知的设置项".into());
    }
    Ok(lanmate_core::config::bool_setting(&key))
}

#[tauri::command]
fn bool_setting_set(key: String, value: bool) -> Result<(), String> {
    if !BOOL_SETTINGS.contains(&key.as_str()) {
        return Err("未知的设置项".into());
    }
    lanmate_core::save_config_key(&key, serde_json::json!(value))
        .map_err(|e| format!("写入配置失败: {e}"))
}

/// 把设备加入或移出信任列表，返回更新后的策略。
#[tauri::command]
fn trusted_peer_set(peer_id: String, trusted: bool) -> Result<RecvPolicy, String> {
    let mut policy = load_recv_policy();
    policy.trusted.retain(|id| id != &peer_id);
    if trusted {
        policy.trusted.push(peer_id);
    }
    lanmate_core::save_config_key("trusted_peers", serde_json::json!(policy.trusted))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    Ok(policy)
}

/// 用资源管理器打开本地文件夹（传输记录“打开文件夹”按钮）。
#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    lanmate_core::platform::open_path(Path::new(&path)).map_err(|e| e.to_string())
}

/// 保存昵称（持久化到 config.json；广播每轮取最新身份，其他人数秒内可见）。
#[tauri::command]
fn set_nickname(state: State<AppState>, nickname: String) -> Result<String, String> {
    let nick = nickname.trim();
    if nick.is_empty() {
        return Err("昵称不能为空".into());
    }
    if nick.chars().count() > 20 {
        return Err("昵称过长（最多 20 个字符）".into());
    }
    save_nickname_to_config(nick).map_err(|e| format!("写入配置失败: {e}"))?;
    state.self_peer.lock().unwrap().user = nick.to_string();
    Ok(nick.to_string())
}

// ---------- 资产概览 ----------

/// 本机资产（直读，无网络）。
#[tauri::command]
fn get_local_asset() -> lanmate_core::AssetReport {
    lanmate_core::assets::collect("local".into())
}

/// 拉取对端资产（TCP 请求-响应；阻塞网络操作放线程池）。
#[tauri::command]
async fn query_peer_asset(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<lanmate_core::AssetReport, String> {
    let peer = state.discovery.peers.get(&peer_id);
    let self_peer = state.self_peer.lock().unwrap().clone();
    drop(state);
    let res = tauri::async_runtime::spawn_blocking(move || match peer {
        Some(p) => {
            transport::query_asset(&p, &self_peer.id, &self_peer.user).map_err(|e| e.to_string())
        }
        None => Err("对方已离线".into()),
    })
    .await;
    res.map_err(|e| format!("内部错误：{e}"))?
}

// ---------- 公告广播 / 状态签名 / 快捷短语 / 导出 / 目录打包 ----------

/// 发送全网公告（fire-and-forget，不等待回执；对端离线返回该台失败）。
#[tauri::command]
async fn send_notice(
    state: State<'_, AppState>,
    peer_id: String,
    text: String,
) -> Result<SendChatResult, String> {
    let peer = state.discovery.peers.get(&peer_id);
    let self_peer = state.self_peer.lock().unwrap().clone();
    drop(state);
    let res = tauri::async_runtime::spawn_blocking(move || match peer {
        Some(p) => transport::send_notice(&p, &text, &self_peer.id, &self_peer.user)
            .map(|_| SendChatResult { ok: true, msg_id: None, error: None })
            .unwrap_or_else(|e| SendChatResult {
                ok: false,
                msg_id: None,
                error: Some(e.to_string()),
            }),
        None => SendChatResult {
            ok: false,
            msg_id: None,
            error: Some("对方已离线".into()),
        },
    })
    .await;
    res.map_err(|e| format!("内部错误：{e}"))
}

/// 设置在线状态与个性签名（持久化；随下一轮广播对其他人生效）。
#[tauri::command]
fn set_status(
    state: State<AppState>,
    status: String,
    signature: String,
) -> Result<(), String> {
    let st = match status.as_str() {
        "online" | "busy" | "away" => status.as_str(),
        _ => "online",
    };
    let sig = signature.trim().to_string();
    if sig.chars().count() > 30 {
        return Err("签名过长（最多 30 个字符）".into());
    }
    lanmate_core::config::save_config_key("status", serde_json::json!(st))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    lanmate_core::config::save_config_key("signature", serde_json::json!(sig))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    let mut sp = state.self_peer.lock().unwrap();
    sp.status = Some(st.to_string());
    sp.signature = if sig.is_empty() { None } else { Some(sig) };
    Ok(())
}

/// 快捷回复短语默认集（用户未自定义时使用）。
const DEFAULT_PHRASES: [&str; 4] = ["收到", "好的", "稍等，正在处理", "谢谢"];

#[tauri::command]
fn get_quick_phrases() -> Vec<String> {
    let cfg = lanmate_core::config::load_config();
    let list: Vec<String> = cfg
        .get("quick_phrases")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if list.is_empty() {
        DEFAULT_PHRASES.iter().map(|s| s.to_string()).collect()
    } else {
        list
    }
}

#[tauri::command]
fn set_quick_phrases(list: Vec<String>) -> Result<(), String> {
    let mut cleaned: Vec<String> = Vec::new();
    for s in list {
        let t = s.trim().to_string();
        if t.is_empty() || cleaned.contains(&t) {
            continue;
        }
        if t.chars().count() > 30 {
            return Err("短语过长（最多 30 个字符）".into());
        }
        cleaned.push(t);
        if cleaned.len() >= 20 {
            break;
        }
    }
    lanmate_core::config::save_config_key("quick_phrases", serde_json::json!(cleaned))
        .map_err(|e| format!("写入配置失败: {e}"))
}

/// 导出聊天记录文本到指定路径（UI 模式下保存对话框由前端 dialog 插件完成）。
#[tauri::command]
fn export_chat_text(dest: String, content: String) -> Result<String, String> {
    let p = PathBuf::from(&dest);
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&p, content).map_err(|e| format!("写入失败: {e}"))?;
    Ok(p.to_string_lossy().into_owned())
}

/// 判断路径类型：dir / file / missing。
#[tauri::command]
fn path_kind(path: String) -> String {
    let p = PathBuf::from(&path);
    if p.is_dir() {
        "dir".into()
    } else if p.is_file() {
        "file".into()
    } else {
        "missing".into()
    }
}

// ---------- 工具箱：网段扫描 / 网络诊断 / 常用目录 ----------

/// 扫描本机所在 /24 网段（TCP connect，无需管理员权限），进度经 scan-progress 事件推送。
#[tauri::command]
async fn scan_subnet(app: AppHandle) -> Result<Vec<lanmate_core::ScanHost>, String> {
    let app2 = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let progress: Arc<dyn Fn(usize, usize) + Send + Sync> = Arc::new(move |d, t| {
            let _ = app2.emit(
                "scan-progress",
                serde_json::json!({ "done": d, "total": t }),
            );
        });
        lanmate_core::nettools::scan_subnet(&[43112, 43111, 445, 3389, 80], 400, progress)
    })
    .await;
    res.map_err(|e| format!("内部错误：{e}"))
}

#[tauri::command]
async fn net_ping(host: String) -> Result<String, String> {
    if !lanmate_core::nettools::valid_host(&host) {
        return Err("目标地址格式无效".into());
    }
    tauri::async_runtime::spawn_blocking(move || lanmate_core::nettools::run_ping(&host))
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}

/// 路由追踪：逐行经 nettool-line 事件推送（前端实时显示），结束后返回完整文本。
#[tauri::command]
async fn net_tracert(app: AppHandle, host: String) -> Result<String, String> {
    if !lanmate_core::nettools::valid_host(&host) {
        return Err("目标地址格式无效".into());
    }
    let app2 = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let mut full = String::new();
        lanmate_core::nettools::run_tracert(&host, |line| {
            full.push_str(&line);
            full.push('\n');
            let _ = app2.emit(
                "nettool-line",
                serde_json::json!({ "kind": "tracert", "line": line }),
            );
        })?;
        Ok(full)
    })
    .await;
    res.map_err(|e| format!("内部错误：{e}"))?
}

#[tauri::command]
async fn net_port_check(host: String, port: u16) -> Result<bool, String> {
    if !lanmate_core::nettools::valid_host(&host) {
        return Err("目标地址格式无效".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        lanmate_core::nettools::port_check(&host, port, 2000)
    })
    .await
    .map_err(|e| format!("内部错误：{e}"))?
}

/// 发送 Wake-on-LAN magic packet（UDP 全局 + /24 定向广播，端口 9/7）。
#[tauri::command]
async fn wol_send(mac: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || lanmate_core::nettools::wol_send(&mac))
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}

/// 读取本机 ARP 邻居表（含 OUI 厂商识别）。
#[tauri::command]
async fn arp_table() -> Result<Vec<lanmate_core::nettools::ArpEntry>, String> {
    tauri::async_runtime::spawn_blocking(lanmate_core::nettools::arp_table)
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}

/// 列出对方电脑公开的共享文件夹（Windows 用 net view；其它平台返回空）。
#[tauri::command]
async fn net_smb_shares(host: String) -> Result<Vec<lanmate_core::nettools::SmbShare>, String> {
    tauri::async_runtime::spawn_blocking(move || lanmate_core::nettools::smb_shares(&host))
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}

/// 各网卡的实时收发速率（字节 / 秒），每 2 秒采样一次。
#[tauri::command]
fn net_traffic() -> Vec<lanmate_core::assets::NetRate> {
    lanmate_core::assets::net_traffic()
}

/// 单次 ping（供持续监控循环调用），返回 RTT 毫秒；超时/失败为 null。
#[tauri::command]
async fn ping_once(host: String) -> Result<Option<u64>, String> {
    if !lanmate_core::nettools::valid_host(&host) {
        return Err("目标地址格式无效".into());
    }
    tauri::async_runtime::spawn_blocking(move || lanmate_core::nettools::ping_once(&host))
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}

/// 常用目录快捷入口（持久化到 config.json 的 quick_dirs）。
#[tauri::command]
fn quick_dirs_get() -> Vec<String> {
    lanmate_core::config::load_config()
        .get("quick_dirs")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
fn quick_dirs_set(list: Vec<String>) -> Result<(), String> {
    let mut cleaned: Vec<String> = Vec::new();
    for s in list {
        let t = s.trim().trim_end_matches(['\\', '/']).to_string();
        if t.is_empty() || cleaned.contains(&t) {
            continue;
        }
        if !PathBuf::from(&t).is_dir() {
            return Err(format!("目录不存在：{t}"));
        }
        cleaned.push(t);
        if cleaned.len() >= 20 {
            break;
        }
    }
    lanmate_core::config::save_config_key("quick_dirs", serde_json::json!(cleaned))
        .map_err(|e| format!("写入配置失败: {e}"))
}

// ---------- 便签（本机速记，notes.json 持久化） ----------

#[derive(Serialize, Deserialize, Clone)]
struct Note {
    id: String,
    text: String,
    ts: u64,
}

fn notes_path() -> PathBuf {
    lanmate_core::app_config_dir().join("notes.json")
}

fn load_notes() -> Vec<Note> {
    std::fs::read_to_string(notes_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_notes(notes: &[Note]) -> Result<(), String> {
    let p = notes_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&p, serde_json::to_string_pretty(notes).unwrap())
        .map_err(|e| format!("写入便签失败: {e}"))
}

#[tauri::command]
fn note_list() -> Vec<Note> {
    load_notes()
}

#[tauri::command]
fn note_add(text: String) -> Result<Vec<Note>, String> {
    let t = text.trim().to_string();
    if t.is_empty() {
        return Err("便签内容不能为空".into());
    }
    if t.chars().count() > 2000 {
        return Err("便签过长（最多 2000 字）".into());
    }
    let mut notes = load_notes();
    let ts = transport::now_ms();
    notes.insert(
        0,
        Note {
            id: format!("n-{ts}-{}", notes.len()),
            text: t,
            ts,
        },
    );
    if notes.len() > 200 {
        notes.truncate(200);
    }
    save_notes(&notes)?;
    Ok(notes)
}

#[tauri::command]
fn note_delete(id: String) -> Result<Vec<Note>, String> {
    let mut notes = load_notes();
    notes.retain(|n| n.id != id);
    save_notes(&notes)?;
    Ok(notes)
}

#[derive(Serialize)]
struct ZipResult {
    path: String,
    name: String,
    size: u64,
}

/// 递归收集目录下全部文件（相对路径用 / 分隔，zip 规范）。
fn collect_files(
    root: &std::path::Path,
    dir: &std::path::Path,
    out: &mut Vec<(PathBuf, String)>,
) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("读取目录失败 {}: {e}", dir.display()))?;
    for entry in rd.flatten() {
        let p = entry.path();
        let rel = p
            .strip_prefix(root)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        if p.is_dir() {
            collect_files(root, &p, out)?;
        } else if p.is_file() {
            out.push((p, rel));
        }
    }
    Ok(())
}

/// 把文件夹打包为 zip（存到应用配置目录 zip_temp 下），供既有文件协议发送。
#[tauri::command]
fn zip_folder(path: String) -> Result<ZipResult, String> {
    use std::io::Write;
    let src = PathBuf::from(&path);
    if !src.is_dir() {
        return Err("不是文件夹".into());
    }
    let name = src
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| "路径无效".to_string())?;
    let out_dir = lanmate_core::app_config_dir().join("zip_temp");
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("创建临时目录失败: {e}"))?;
    let out_path = out_dir.join(format!(
        "{}-{}.zip",
        name,
        transport::now_ms()
    ));
    let mut items = Vec::new();
    collect_files(&src, &src, &mut items)?;
    let file = std::fs::File::create(&out_path).map_err(|e| format!("创建压缩包失败: {e}"))?;
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (p, rel) in &items {
        zw.start_file(rel.clone(), opts)
            .map_err(|e| format!("写入 {} 失败: {e}", rel))?;
        let mut f = std::fs::File::open(p).map_err(|e| format!("打开 {} 失败: {e}", p.display()))?;
        std::io::copy(&mut f, &mut zw).map_err(|e| format!("压缩 {} 失败: {e}", rel))?;
    }
    zw.finish()
        .map_err(|e| format!("收尾压缩包失败: {e}"))?
        .flush()
        .map_err(|e| format!("刷新压缩包失败: {e}"))?;
    let size = std::fs::metadata(&out_path).map_err(|e| e.to_string())?.len();
    Ok(ZipResult {
        path: out_path.to_string_lossy().into_owned(),
        name: out_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{name}.zip")),
        size,
    })
}

// ---------- 托盘 / 通知 / 热键 ----------

/// 显示并聚焦主窗口（托盘点击 / 全局热键 / 托盘菜单共用）。
fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// 协议串 → 通知正文（不让 FILE|IMG|AUTOPULL 原始串出现在通知里）。
fn friendly_body(text: &str) -> String {
    let en = lang_get() == "en";
    if text.starts_with("AUTOPULL|") {
        return if en { "sent files, receiving automatically" } else { "发来了批量分发文件，正在自动接收" }.into();
    }
    if text.starts_with("FILE|") {
        return if en { "shared a file — open the chat to see it" } else { "共享了一个文件，点击聊天查看" }.into();
    }
    if text.starts_with("IMG|") {
        return if en { "sent an image" } else { "发来了一张图片" }.into();
    }
    if text == "NUDGE|" {
        return if en { "nudged you" } else { "向你发送了一个抖动" }.into();
    }
    if text.starts_with("VOICE|") {
        return if en { "sent a voice message — open the chat to play it" } else { "发来一段语音，点击聊天播放" }.into();
    }
    let t = text.trim();
    if t.chars().count() > 80 {
        format!("{}…", t.chars().take(80).collect::<String>())
    } else {
        t.to_string()
    }
}

#[cfg(test)]
mod friendly_body_tests {
    use super::friendly_body;

    #[test]
    fn protocol_strings_become_readable_notice() {
        assert!(matches!(friendly_body("NUDGE|").as_str(), "向你发送了一个抖动" | "nudged you"));
        let voice = friendly_body("VOICE|f-1|语音_19_30_00.webm|20480|3200");
        assert!(voice.contains("语音") || voice.contains("voice message"));
        let image = friendly_body("IMG|f-1|a.png|10");
        assert!(image.contains("图片") || image.contains("image"));
        assert_eq!(friendly_body("  你好  "), "你好");
    }
}

/// 抖一抖的冷却时间：同一发送方在此期间的重复抖动直接丢弃，不进聊天也不提醒。
const NUDGE_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(5);

/// 未聚焦/隐藏时闪任务栏图标（FlashWindowEx）。
#[cfg(windows)]
fn flash_window(w: &tauri::WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FlashWindowEx, FLASHWINFO, FLASHW_ALL, FLASHW_TIMERNOFG,
    };
    if let Ok(hwnd) = w.hwnd() {
        let mut fi = FLASHWINFO {
            cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
            hwnd: hwnd.0 as _,
            dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
            uCount: 5,
            dwTimeout: 0,
        };
        unsafe {
            FlashWindowEx(&mut fi);
        }
    }
}

/// 默认接收目录：便携模式在程序目录的 data/received，否则「下载目录\LANMate」。
fn default_recv_dir() -> PathBuf {
    if let Some(data) = lanmate_core::platform::portable_dir() {
        return data.join("received");
    }
    dirs::download_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")))
        .join("LANMate")
}

/// 是否静默启动（不显示主窗口，驻留托盘）：启动参数带 `--hidden`，或打开了「启动时不显示窗口」。
fn start_hidden() -> bool {
    std::env::args().any(|a| a == "--hidden")
        || lanmate_core::config::bool_setting("start_hidden")
}

/// 关闭按钮的行为。Windows / macOS：隐藏到托盘（退出走托盘菜单）；
/// Linux 的托盘图标依赖桌面环境扩展（如 GNOME 默认不显示），隐藏后可能找不回窗口，所以关闭即退出。
const HIDE_ON_CLOSE: bool = !cfg!(target_os = "linux");

/// macOS：窗口未聚焦时让 Dock 图标跳动一下，提示有新消息。
fn bounce_dock(w: &tauri::WebviewWindow) {
    if cfg!(target_os = "macos") {
        let _ = w.request_user_attention(Some(tauri::UserAttentionType::Informational));
    }
}

/// 响应邻居的更新请求（NEEDUPD|对方版本，仅 Windows 有此能力）：
/// 对方版本比自己的旧、且与本机同为 Windows 程序包平台时，把自己的 exe 共享进文件站并按 FILE| 协议回包，
/// 对方走现有下载管线拉取（断点续传/进度/校验全复用）。
#[cfg(windows)]
fn respond_update_request(handle: &AppHandle, chat: &lanmate_core::transport::ChatMsg) {
    let Some(their_ver) = chat.text.strip_prefix("NEEDUPD|") else {
        return;
    };
    let my_ver = env!("CARGO_PKG_VERSION");
    if !lanmate_core::version_gt(my_ver, their_ver.trim()) {
        return;
    }
    let Some(st) = handle.try_state::<AppState>() else {
        return;
    };
    // 只把程序包共享给同平台的机器：macOS / Linux 或不同架构的邻居用不了本机的 exe
    let same_platform = st
        .discovery
        .peers
        .get(&chat.from)
        .map(|p| p.same_platform(lanmate_core::os_id(), lanmate_core::arch_id()))
        .unwrap_or(false);
    if !same_platform {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Ok(meta) = std::fs::metadata(&exe) else {
        return;
    };
    let name = format!("LANMate-{my_ver}.exe");
    let offer = files::FileOffer {
        id: make_id(&exe, meta.len()),
        name: name.clone(),
        size: meta.len(),
        path: exe,
    };
    let fresh = st
        .offers
        .write()
        .unwrap()
        .insert(offer.id.clone(), offer.clone())
        .is_none();
    if fresh {
        save_shares_to(&shares_json_path(), &st.offers);
    }
    let Some(peer) = st.discovery.peers.get(&chat.from) else {
        return;
    };
    let sp = st.self_peer.lock().unwrap().clone();
    let _ = transport::send_chat(
        &peer,
        &format!("FILE|{}|{}|{}", offer.id, offer.name, offer.size),
        &sp.id,
        &sp.user,
    );
}

fn main() {
    cleanup_update_leftovers();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        // 「按住说话」需要麦克风：页面只在本机用户按下按钮时才会申请，这里直接放行，
        // 不依赖各平台表现不一致的权限弹窗（Windows 的浏览器弹窗、Linux 的桌面门户）
        .on_permission_request(|_, kind| match kind {
            tauri::webview::PermissionKind::Microphone => tauri::webview::PermissionResponse::Allow,
            _ => tauri::webview::PermissionResponse::Default,
        })
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        show_main(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_self_info,
            get_peers,
            list_net_interfaces,
            get_bind_ip,
            set_bind_ip,
            send_chat,
            load_history,
            offer_list,
            offer_add,
            offer_remove,
            fetch_peer_files,
            download_file,
            recv_dir,
            set_recv_dir,
            recv_policy_get,
            recv_policy_set,
            trusted_peer_set,
            bool_setting_get,
            bool_setting_set,
            tls_info,
            tls_set,
            lang_get,
            lang_set,
            theme_get,
            theme_set,
            screenshot::screen_capture,
            deploy_run,
            screenshot::open_screenshot_window,
            open_path,
            find_received,
            received_list,
            received_forget,
            received_clear,
            set_nickname,
            cancel_download,
            img_begin,
            img_chunk,
            img_finish,
            get_local_asset,
            query_peer_asset,
            send_notice,
            set_status,
            get_quick_phrases,
            set_quick_phrases,
            export_chat_text,
            path_kind,
            zip_folder,
            scan_subnet,
            net_ping,
            net_tracert,
            net_port_check,
            net_smb_shares,
            net_traffic,
            wol_send,
            arp_table,
            ping_once,
            quick_dirs_get,
            quick_dirs_set,
            note_list,
            note_add,
            note_delete,
            install_app,
            uninstall_app,
            get_install_state,
            set_autostart,
            self_update_info,
            request_update,
            apply_self_update,
            get_update_url,
            set_update_url,
            open_url,
            power::lock_screen,
            power::power_off,
            speed_probe_create,
            speed_probe_remove,
            speed_file_delete,
            qr_svg,
            wall::wall_open,
            wall::wall_is_open,
            wall::wall_close
        ])
        // 演示模式：--demo [--page=xxx] 启动参数 → 页面加载后注入（README 截图用）
        // E2E：--e2e-autodispatch=path1|path2 → 注入自动分发任务（无需对话框，供自动化测试）
        .on_page_load(|webview, _payload| {
            let args: Vec<String> = std::env::args().collect();
            if args.iter().any(|a| a == "--demo") {
                let page = args
                    .iter()
                    .find(|a| a.starts_with("--page="))
                    .map(|a| a[7..].to_string())
                    .unwrap_or_else(|| "machines".into());
                let _ = webview.eval(&format!(
                    "window.__DEMO_MODE__=true;window.__DEMO_PAGE__='{}'",
                    page
                ));
            }
            if let Some(a) = args.iter().find(|a| a.starts_with("--e2e-autodispatch=")) {
                let paths = a[19..].replace('\\', "\\\\").replace('\'', "\\'");
                let _ = webview.eval(&format!(
                    "window.__E2E_DISPATCH__='{}'",
                    paths
                ));
            }
            if let Some(a) = args.iter().find(|a| a.starts_with("--e2e-drop=")) {
                let path = a[11..].replace('\\', "\\\\").replace('\'', "\\'");
                let _ = webview.eval(&format!("window.__E2E_DROP__='{}'", path));
            }
            if let Some(a) = args.iter().find(|a| a.starts_with("--e2e-export=")) {
                let path = a[13..].replace('\\', "\\\\").replace('\'', "\\'");
                let _ = webview.eval(&format!("window.__E2E_EXPORT__='{}'", path));
            }
            if args.iter().any(|a| a == "--e2e-steps") {
                let _ = webview.eval("window.__E2E_STEPS__=true");
            }
            // 互动功能联测（抖一抖 / 语音 / 聊天室 / 投票 / 收费文件 / 找电脑 / 锁屏请求 / 大屏）：锁屏时鼠标点不了窗口，
            // 由页面直接调用与点击相同的产品函数（实现在 extras.js）
            if args.iter().any(|a| a == "--e2e-interactive") {
                let _ = webview.eval("window.__E2E_INTERACTIVE__=true");
            }
            if args.iter().any(|a| a == "--self-updated") {
                let _ = webview.eval("window.__SELF_UPDATED__=true");
            }
        })
        // 关闭按钮：Windows / macOS 隐藏到托盘（退出走托盘菜单），Linux 关闭即退出；拖入文件 → 发给当前聊天会话
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                if HIDE_ON_CLOSE {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            WindowEvent::DragDrop(dde) => {
                if let tauri::DragDropEvent::Drop { paths, .. } = dde {
                    if !paths.is_empty() {
                        let list: Vec<String> = paths
                            .iter()
                            .map(|p| p.to_string_lossy().into_owned())
                            .collect();
                        let _ = window
                            .app_handle()
                            .emit("drag-drop-file", serde_json::json!({ "paths": list }));
                    }
                }
            }
            _ => {}
        })
        .setup(|app| {
            // 本机身份：昵称 + 在线状态 + 个性签名。身份由发现服务、文件站共享，
            // 修改后随下一轮广播（2 秒内）同步给其他人，无需重启
            let (nick, status, sig) = load_profile();
            let mut self_peer = lanmate_core::self_info(nick);
            self_peer.status = Some(status);
            self_peer.signature = sig;
            let self_peer = Arc::new(std::sync::Mutex::new(self_peer));

            // 0. 聊天历史库
            let store = Arc::new(
                Store::open(&lanmate_core::app_config_dir().join("chat_history.db"))
                    .map_err(|e| format!("打开聊天历史库失败: {e}"))?,
            );

            // 0.1 全局热键 Alt+Z 呼出主窗口（被别的程序占用时不影响启动，只是这个快捷键用不了）
            if let Err(e) = app.global_shortcut().register("Alt+Z") {
                eprintln!("注册全局热键 Alt+Z 失败（可能已被其它程序占用）: {e}");
            }

            // 0.2 托盘图标（左键显示，右键菜单）
            let en = lang_get() == "en";
            let show_i = MenuItem::with_id(
                app,
                "show",
                if en { "Show window" } else { "显示主窗口" },
                true,
                None::<&str>,
            )?;
            let quit_i = MenuItem::with_id(
                app,
                "quit",
                if en { "Quit" } else { "退出" },
                true,
                None::<&str>,
            )?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;
            TrayIconBuilder::with_id("main-tray")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("LanMate")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "show" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)
                .map_err(|e| format!("创建托盘图标失败: {e}"))?;

            // 1. UDP 发现
            let discovery = lanmate_core::discovery::start_shared(self_peer.clone())
                .map_err(|e| format!("启动发现服务失败（请检查防火墙/端口 43110 占用）: {e}"))?;
            let peers_watch = discovery.peers.clone();

            // 2. TCP 消息服务 → 入站消息推给前端
            let (tx, rx) = mpsc::channel::<(SocketAddr, Inbound)>();
            // 加密传输：设置里打开过就加载证书开启（文件站与消息服务同时生效）
            let tls = Arc::new(lanmate_core::tls::TlsState::new());
            if lanmate_core::config::bool_setting("tls_enabled") {
                if let Err(e) = tls.enable(&lanmate_core::app_config_dir()) {
                    eprintln!("开启加密传输失败: {e}");
                }
                self_peer.lock().unwrap().tls = tls.fingerprint();
            }
            let transport = transport::start_with_tls(tx, lanmate_core::tcp_port(), Some(tls.clone()))
                .map_err(|e| format!("启动消息服务失败（端口 43111 占用）: {e}"))?;

            let handle = app.handle().clone();
            let pump_store = store.clone();
            std::thread::Builder::new()
                .name("lanmate-inbox-pump".into())
                .spawn(move || {
                    let mut nudge_at: HashMap<String, std::time::Instant> = HashMap::new();
                    for (_addr, inbound) in rx {
                        match inbound {
                            Inbound::Chat(chat) => {
                                // 更新请求控制消息（NEEDUPD|对方版本）：不落库、不进聊天。
                                // 仅 Windows 响应：其它平台的程序包无法在应用内替换。
                                #[cfg(windows)]
                                if chat.text.starts_with("NEEDUPD|") {
                                    respond_update_request(&handle, &chat);
                                    continue;
                                }
                                // 软件部署控制消息：不落库、不进聊天
                                if chat.text.starts_with("DEPLOY|") {
                                    let _ = handle.emit("deploy-inbound", &chat);
                                    continue;
                                }
                                if chat.text.starts_with("DEPLOY-RESULT|") {
                                    let _ = handle.emit("deploy-result", &chat);
                                    continue;
                                }
                                // 控制消息（CTL|…）：找电脑、公共聊天室、投票、收取文件、剪贴板接力、
                                // 远程锁屏关机等互动功能的信令。不进聊天记录，单独转发给前端；
                                // 送达回执仍由消息服务在同一条连接上自动应答。
                                if let Some(ctl) = chat.text.strip_prefix("CTL|") {
                                    // 「找电脑」：窗口藏在托盘里也要亮出来，否则对方看不到屏幕提示
                                    if ctl == "RING" {
                                        show_main(&handle);
                                    }
                                    let _ = handle.emit(
                                        "ctl-inbound",
                                        &serde_json::json!({
                                            "from": chat.from,
                                            "from_name": chat.from_name,
                                            "text": ctl,
                                        }),
                                    );
                                    continue;
                                }
                                if chat.text == "NUDGE|" {
                                    let now = std::time::Instant::now();
                                    let spammed = nudge_at
                                        .get(&chat.from)
                                        .is_some_and(|t| now.duration_since(*t) < NUDGE_COOLDOWN);
                                    nudge_at.insert(chat.from.clone(), now);
                                    if spammed {
                                        continue;
                                    }
                                }
                                pump_store.insert(&chat.from, "peer", &chat.text);
                                let _ = handle.emit("chat-inbound", &chat);
                                // 未聚焦/隐藏时：闪任务栏（Windows）/ 跳动 Dock 图标（macOS）+ 系统通知
                                if let Some(w) = handle.get_webview_window("main") {
                                    let focused = w.is_focused().unwrap_or(true);
                                    let visible = w.is_visible().unwrap_or(true);
                                    if !focused || !visible {
                                        #[cfg(windows)]
                                        flash_window(&w);
                                        bounce_dock(&w);
                                        let _ = handle.notification().builder()
                                            .title(&chat.from_name)
                                            .body(&friendly_body(&chat.text))
                                            .show();
                                    }
                                }
                            }
                            Inbound::AssetQuery { from_name, .. } => {
                                let _ = handle.emit(
                                    "asset-query-inbound",
                                    &serde_json::json!({ "from_name": from_name }),
                                );
                            }
                            n @ Inbound::Notice { .. } => {
                                let _ = handle.emit("notice-inbound", &n);
                            }
                            _ => {}
                        }
                    }
                })
                .map_err(|e| format!("启动消息泵失败: {e}"))?;

            // 3. 接收目录：配置里存过就用配置值；便携模式默认在程序目录下；
            // 否则默认「用户的下载目录\LANMate」（不藏进 AppData，用户能直接找到下载的文件）
            let recv_dir: Arc<std::sync::Mutex<PathBuf>> =
                Arc::new(std::sync::Mutex::new(match lanmate_core::load_config()
                    .get("recv_dir")
                    .and_then(|v| v.as_str())
                {
                    Some(p) if !p.is_empty() => PathBuf::from(p),
                    _ => default_recv_dir(),
                }));
            let _ = std::fs::create_dir_all(&*recv_dir.lock().unwrap());

            // 4. HTTP 文件站：共享文件、身份接口（/info、/announce，供兜底发现使用），
            //    以及给手机等设备用的浏览器页面（下载共享文件、上传到接收目录）
            let offers = files::new_table();
            let mut identity =
                files::StationIdentity::new(self_peer.clone(), discovery.peers.clone());
            identity.tls = Some(tls.clone());
            identity.upload_dir = Some(recv_dir.clone());
            {
                let handle = app.handle().clone();
                let upload_inbox = store.clone();
                identity.on_upload = Some(Arc::new(move |path, size| {
                    // 收件箱登记：浏览器上传没有发送方昵称，记为空串
                    upload_inbox.record_received(
                        &path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        &path.to_string_lossy(),
                        size,
                        "",
                    );
                    let _ = handle.emit(
                        "browser-upload",
                        serde_json::json!({
                            "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                            "size": size,
                            "dir": path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
                        }),
                    );
                }));
            }
            let station = files::start_station(lanmate_core::http_port(), offers.clone(), Some(identity))
                .map_err(|e| format!("启动文件站失败（端口 43112 占用）: {e}"))?;

            // 恢复共享表：shares.json + 粘贴图片目录重建（重启后历史图片仍可预览）
            load_shares_from(&shares_json_path(), &offers);
            restore_paste_shares(&offers);

            app.manage(AppState {
                self_peer,
                discovery,
                transport,
                station,
                offers,
                recv_dir,
                downloads: Arc::new(Mutex::new(HashMap::new())),
                paste: Arc::new(Mutex::new(HashMap::new())),
                store,
                tls,
            });

            // 截图选区窗口的预抓屏缓存（先抓屏再开窗，避免截到窗口自己）
            app.manage(screenshot::ShotCache::default());
            // 对端列表变化时推事件给前端立即刷新（前端 2s 轮询仅作兜底）
            {
                let handle = app.handle().clone();
                let watch = peers_watch.clone();
                std::thread::spawn(move || {
                    let mut last: Vec<String> = Vec::new();
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        let sig: Vec<String> = watch
                            .snapshot()
                            .iter()
                            .map(|p| {
                                format!(
                                    "{}|{}|{}|{}",
                                    p.id,
                                    p.user,
                                    p.addr,
                                    p.status.clone().unwrap_or_default()
                                )
                            })
                            .collect();
                        if sig != last {
                            last = sig;
                            let _ = handle.emit("peers-changed", ());
                        }
                    }
                });
            }


            // 静默启动：开机自启带 --hidden，或在设置里打开了「启动时不显示窗口」。
            // Linux 关闭即退出、托盘不一定可用，隐藏后可能找不回窗口，所以不处理。
            if start_hidden() && HIDE_ON_CLOSE {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            Ok(())
        })
        .build({
            // 便携模式（程序旁有 lanmate.portable）：WebView 缓存等由 Tauri 管理的目录
            // 也放进程序目录下的 data，整个程序目录可以随 U 盘带走
            let mut context = tauri::generate_context!();
            if lanmate_core::platform::portable_dir().is_some() {
                context.config_mut().app.app_directories_override =
                    Some(tauri::utils::config::AppDirectoriesOverride::Root("data".into()));
            }
            context
        })
        .expect("大橘 LANMate 启动失败")
        .run(|app, event| {
            // macOS：关闭按钮只是隐藏窗口，点击 Dock 图标时把主窗口调回前台
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main(app);
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = (app, event);
            }
        });
}
