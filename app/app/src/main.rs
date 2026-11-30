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

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use lanmate_core::files::{FileOffer, OfferTable};
use lanmate_core::peer::PeerInfo;
use lanmate_core::transport::Inbound;
use lanmate_core::{
    files, transport, DiscoveryHandle, TransportHandle,
};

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

/// 读取持久化配置（config.json 中的 nickname 字段）。
fn load_saved_nickname() -> Option<String> {
    let path = lanmate_core::app_config_dir().join("config.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("nickname")?.as_str().map(|s| s.to_string()))
        .filter(|s| !s.trim().is_empty())
}

/// 保存昵称到持久化配置。
fn save_nickname_to_config(nickname: &str) -> std::io::Result<()> {
    let path = lanmate_core::app_config_dir().join("config.json");
    let mut cfg: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    cfg["nickname"] = serde_json::json!(nickname);
    std::fs::write(path, serde_json::to_string_pretty(&cfg).unwrap())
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
    drop(state);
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
    res.map_err(|e| format!("内部错误：{e}"))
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

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_self_info,
            get_peers,
            send_chat,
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
            query_peer_asset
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
            if args.iter().any(|a| a == "--e2e-steps") {
                let _ = webview.eval("window.__E2E_STEPS__=true");
            }
        })
        .setup(|app| {
            let self_peer = lanmate_core::self_info(load_saved_nickname());

            // 1. UDP 发现
            let discovery = lanmate_core::discovery::start(self_peer.clone())
                .map_err(|e| format!("启动发现服务失败（请检查防火墙/端口 43110 占用）: {e}"))?;

            // 2. TCP 消息服务 → 入站消息推给前端
            let (tx, rx) = mpsc::channel::<(SocketAddr, Inbound)>();
            let transport = transport::start(tx)
                .map_err(|e| format!("启动消息服务失败（端口 43111 占用）: {e}"))?;

            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("lanmate-inbox-pump".into())
                .spawn(move || {
                    for (_addr, inbound) in rx {
                        match inbound {
                            Inbound::Chat(chat) => {
                                let _ = handle.emit("chat-inbound", &chat);
                            }
                            Inbound::AssetQuery { from_name, .. } => {
                                let _ = handle.emit(
                                    "asset-query-inbound",
                                    &serde_json::json!({ "from_name": from_name }),
                                );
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
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("大橘 LANMate 启动失败");
}
