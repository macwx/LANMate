//! 消息与聊天记录：发消息、公告、历史、收件记录、资产查询。

use super::state::{AppState, SendChatResult};
use super::*;

// ---------- commands ----------

#[tauri::command]
pub(crate) fn get_self_info(state: State<AppState>) -> PeerInfo {
    let mut p = state.self_peer.lock().unwrap().clone();
    p.addr = lanmate_core::util::advertised_local_addr().unwrap_or(p.addr);
    p
}

#[tauri::command]
pub(crate) fn get_peers(state: State<AppState>) -> Vec<PeerInfo> {
    state.discovery.snapshot()
}

/// 发送聊天消息：阻塞网络操作放到线程池，同步返回发送结果（送达回执）。
#[tauri::command]
pub(crate) async fn send_chat(
    state: State<'_, AppState>,
    peer_id: String,
    text: String,
) -> Result<SendChatResult, String> {
    let peer = state.discovery.peers.get(&peer_id);
    let self_peer = state.self_peer.lock().unwrap().clone();
    let store = state.store.clone();
    // 这里起不再碰 state：它在 await 之前就已不再被借用
    let text2 = text.clone();
    let res = tauri::async_runtime::spawn_blocking(move || match peer {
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
pub(crate) fn load_history(
    state: State<AppState>,
    peer_id: String,
    limit: Option<i64>,
) -> Vec<lanmate_core::store::ChatRecord> {
    state.store.load_peer(&peer_id, limit.unwrap_or(200))
}

/// 收件箱：最近收到的文件（新的在前；重启后仍保留）。
#[tauri::command]
pub(crate) fn received_list(
    state: State<AppState>,
    limit: Option<i64>,
) -> Vec<lanmate_core::store::ReceivedRecord> {
    state.store.list_received(limit.unwrap_or(200))
}

/// 删除一条收件记录（只删记录，不删文件）。
#[tauri::command]
pub(crate) fn received_forget(state: State<AppState>, id: i64) {
    state.store.forget_received(id);
}

/// 清空收件记录（只删记录，不删文件）。
#[tauri::command]
pub(crate) fn received_clear(state: State<AppState>) {
    state.store.clear_received();
}

// ---------- 资产概览 ----------

/// 本机资产（直读，无网络）。
#[tauri::command]
pub(crate) fn get_local_asset() -> lanmate_core::AssetReport {
    lanmate_core::assets::collect("local".into())
}

/// 拉取对端资产（TCP 请求-响应；阻塞网络操作放线程池）。
#[tauri::command]
pub(crate) async fn query_peer_asset(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<lanmate_core::AssetReport, String> {
    let peer = state.discovery.peers.get(&peer_id);
    let self_peer = state.self_peer.lock().unwrap().clone();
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
pub(crate) async fn send_notice(
    state: State<'_, AppState>,
    peer_id: String,
    text: String,
) -> Result<SendChatResult, String> {
    let peer = state.discovery.peers.get(&peer_id);
    let self_peer = state.self_peer.lock().unwrap().clone();
    let res = tauri::async_runtime::spawn_blocking(move || match peer {
        Some(p) => transport::send_notice(&p, &text, &self_peer.id, &self_peer.user)
            .map(|_| SendChatResult {
                ok: true,
                msg_id: None,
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
    })
    .await;
    res.map_err(|e| format!("内部错误：{e}"))
}
