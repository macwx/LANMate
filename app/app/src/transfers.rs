//! 文件传输：从对端文件站下载（进度、取消、收件箱登记）。

use super::state::{AppState, DownloadDone};
use super::*;

#[tauri::command]
pub(crate) fn fetch_peer_files(
    state: State<AppState>,
    peer_id: String,
) -> Result<Vec<FileOffer>, String> {
    let peer = state
        .discovery
        .peers
        .get(&peer_id)
        .ok_or_else(|| "对方已离线".to_string())?;
    let addr = SocketAddr::new(peer.addr, peer.http_port);
    files::fetch_list(addr, peer.tls.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn download_file(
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
        let result = files::download(
            addr,
            &file_id,
            &recv_dir,
            &|r, t| {
                let _ = app2.emit(
                    "download-progress",
                    serde_json::json!({"id": file_id, "received": r, "total": t}),
                );
            },
            Some(&cancel),
            tls.as_deref(),
        );
        {
            // 只清理属于自己的表项：暂停→继续的场景里，旧线程退出时
            // 新线程可能已把表项换成了自己的 flag，误删会导致并发下载同一文件
            let mut m = downloads.lock().unwrap();
            if m.get(&file_id)
                .map(|f| Arc::ptr_eq(f, &cancel))
                .unwrap_or(false)
            {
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
                    inbox.record_received_with_fid(
                        &name,
                        &p.to_string_lossy(),
                        meta.len(),
                        &peer_name,
                        &file_id,
                    );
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
pub(crate) fn cancel_download(state: State<AppState>, file_id: String) {
    if let Some(f) = state.downloads.lock().unwrap().get(&file_id) {
        f.store(true, Ordering::SeqCst);
    }
}
