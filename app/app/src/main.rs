#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! 大橘 LANMate 桌面客户端入口。
//!
//! 职责：启动 core 三通道（发现/消息/文件站），用 command + event 桥接前端 UI。

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::net::SocketAddr;
use std::path::PathBuf;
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
use installer::InstallState;

/// 安装到本机：复制 exe 到用户级安装目录并创建桌面/开始菜单快捷方式。
#[tauri::command]
fn install_app() -> Result<InstallState, String> {
    installer::install_app()
}

/// 卸载：移除快捷方式、自启与安装目录（尽力而为）。
#[tauri::command]
fn uninstall_app() -> Result<InstallState, String> {
    installer::uninstall_app()
}

/// 当前安装状态（快捷方式/自启是否存在）。
#[tauri::command]
fn get_install_state() -> InstallState {
    installer::install_state()
}

/// 开关开机自启（HKCU Run 注册表键）。
#[tauri::command]
fn set_autostart(enable: bool) -> Result<(), String> {
    installer::set_autostart(enable)
}

/// 全局应用状态。
struct AppState {
    self_peer: std::sync::Mutex<PeerInfo>,
    discovery: DiscoveryHandle,
    #[allow(dead_code)]
    transport: TransportHandle,
    #[allow(dead_code)]
    station: files::StationHandle,
    offers: OfferTable,
    recv_dir: std::sync::Mutex<PathBuf>,
    /// 进行中的下载任务：file_id -> 取消标记（防重复发起 + 支持取消）
    downloads: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    /// 粘贴图片分片暂存：session_id -> (文件名, 累计字节)
    paste: Arc<Mutex<HashMap<String, (String, Vec<u8>)>>>,
    /// 聊天消息持久化（SQLite）
    store: Arc<Store>,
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
    p.addr = lanmate_core::util::primary_local_addr().unwrap_or(p.addr);
    p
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
    if out.ok {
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
    Ok(offer)
}

#[tauri::command]
fn offer_remove(state: State<AppState>, id: String) {
    state.offers.write().unwrap().remove(&id);
}

#[tauri::command]
fn fetch_peer_files(state: State<AppState>, peer_id: String) -> Result<Vec<FileOffer>, String> {
    let peer = state
        .discovery
        .peers
        .get(&peer_id)
        .ok_or_else(|| "对方已离线".to_string())?;
    let addr = SocketAddr::new(peer.addr, peer.http_port);
    files::fetch_list(addr).map_err(|e| e.to_string())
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
    let app2 = app.clone();
    let downloads = state.downloads.clone();
    std::thread::spawn(move || {
        let addr = SocketAddr::new(peer.addr, peer.http_port);
        let result = files::download(addr, &file_id, &recv_dir, &|r, t| {
            let _ = app2.emit(
                "download-progress",
                serde_json::json!({"id": file_id, "received": r, "total": t}),
            );
        }, Some(&cancel));
        downloads.lock().unwrap().remove(&file_id);
        let done = match result {
            Ok(p) => DownloadDone {
                id: file_id,
                ok: true,
                path: Some(p.to_string_lossy().into_owned()),
                error: None,
            },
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
    Ok(offer)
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

/// 更改接收目录（本次运行内生效；持久化在后续版本实现）。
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
    Ok(s)
}

/// 用资源管理器打开本地文件夹（传输记录“打开文件夹”按钮）。
#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    let target = if p.is_file() {
        // 文件：explorer /select 定位到该文件
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", p.to_string_lossy()))
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    } else if p.is_dir() {
        p
    } else {
        return Err("路径不存在".into());
    };
    std::process::Command::new("explorer")
        .arg(target.to_string_lossy().into_owned())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 保存昵称（持久化到 config.json；广播名称重启应用后完全生效）。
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

/// 设置在线状态与个性签名（持久化；广播载荷重启应用后对其他人生效）。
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
    if text.starts_with("AUTOPULL|") {
        return "发来了批量分发文件，正在自动接收".into();
    }
    if text.starts_with("FILE|") {
        return "共享了一个文件，点击聊天查看".into();
    }
    if text.starts_with("IMG|") {
        return "发来了一张图片".into();
    }
    let t = text.trim();
    if t.chars().count() > 80 {
        format!("{}…", t.chars().take(80).collect::<String>())
    } else {
        t.to_string()
    }
}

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

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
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
            send_chat,
            load_history,
            offer_list,
            offer_add,
            offer_remove,
            fetch_peer_files,
            download_file,
            recv_dir,
            set_recv_dir,
            open_path,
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
            set_autostart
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
        })
        // 关闭按钮 = 隐藏到托盘（退出走托盘菜单）；拖入文件 → 发给当前聊天会话
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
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
            // 本机身份：昵称 + 在线状态 + 个性签名（广播载荷随 announce 周期发出，
            // 与昵称一致：修改后需重启应用才对其他人生效）
            let (nick, status, sig) = load_profile();
            let mut self_peer = lanmate_core::self_info(nick);
            self_peer.status = Some(status);
            self_peer.signature = sig;

            // 0. 聊天历史库
            let store = Arc::new(
                Store::open(&lanmate_core::app_config_dir().join("chat_history.db"))
                    .map_err(|e| format!("打开聊天历史库失败: {e}"))?,
            );

            // 0.1 全局热键 Alt+Z 呼出主窗口
            app.global_shortcut()
                .register("Alt+Z")
                .map_err(|e| format!("注册全局热键 Alt+Z 失败: {e}"))?;

            // 0.2 托盘图标（左键显示，右键菜单）
            let show_i =
                MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;
            TrayIconBuilder::with_id("main-tray")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("蓝莓特 LANMate")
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
            let discovery = lanmate_core::discovery::start(self_peer.clone())
                .map_err(|e| format!("启动发现服务失败（请检查防火墙/端口 43110 占用）: {e}"))?;

            // 2. TCP 消息服务 → 入站消息推给前端
            let (tx, rx) = mpsc::channel::<(SocketAddr, Inbound)>();
            let transport = transport::start(tx)
                .map_err(|e| format!("启动消息服务失败（端口 43111 占用）: {e}"))?;

            let handle = app.handle().clone();
            let pump_store = store.clone();
            std::thread::Builder::new()
                .name("lanmate-inbox-pump".into())
                .spawn(move || {
                    for (_addr, inbound) in rx {
                        match inbound {
                            Inbound::Chat(chat) => {
                                pump_store.insert(&chat.from, "peer", &chat.text);
                                let _ = handle.emit("chat-inbound", &chat);
                                // 未聚焦/隐藏时：闪任务栏 + 系统通知
                                if let Some(w) = handle.get_webview_window("main") {
                                    let focused = w.is_focused().unwrap_or(true);
                                    let visible = w.is_visible().unwrap_or(true);
                                    if !focused || !visible {
                                        #[cfg(windows)]
                                        flash_window(&w);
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

            // 3. HTTP 文件站（句柄存入 AppState 保活，随进程退出）
            let offers = files::new_table();
            let station = files::start_station(lanmate_core::HTTP_PORT, offers.clone())
                .map_err(|e| format!("启动文件站失败（端口 43112 占用）: {e}"))?;

            // 接收目录
            let recv_dir = lanmate_core::app_config_dir().join("received");
            let _ = std::fs::create_dir_all(&recv_dir);

            app.manage(AppState {
                self_peer: std::sync::Mutex::new(self_peer),
                discovery,
                transport,
                station,
                offers,
                recv_dir: std::sync::Mutex::new(recv_dir),
                downloads: Arc::new(Mutex::new(HashMap::new())),
                paste: Arc::new(Mutex::new(HashMap::new())),
                store,
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("大橘 LANMate 启动失败");
}
