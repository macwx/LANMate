//! 全局应用状态与命令间共用的返回结构。

use super::*;

/// 全局应用状态。
pub(crate) struct AppState {
    pub(crate) self_peer: Arc<std::sync::Mutex<PeerInfo>>,
    pub(crate) discovery: DiscoveryHandle,
    #[allow(dead_code)]
    pub(crate) transport: TransportHandle,
    #[allow(dead_code)]
    pub(crate) station: files::StationHandle,
    pub(crate) offers: OfferTable,
    pub(crate) recv_dir: Arc<std::sync::Mutex<PathBuf>>,
    /// 进行中的下载任务：file_id -> 取消标记（防重复发起 + 支持取消）
    pub(crate) downloads: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    /// 粘贴图片分片暂存：session_id -> (文件名, 累计字节)
    pub(crate) paste: Arc<Mutex<HashMap<String, (String, Vec<u8>)>>>,
    /// 聊天消息持久化（SQLite）
    pub(crate) store: Arc<Store>,
    /// 加密传输状态（可在设置里随时开关）
    pub(crate) tls: Arc<lanmate_core::tls::TlsState>,
    /// 经过身份验证的部署流程下载到接收目录的安装包：文件名 → 登记时间。
    /// `deploy_run` 只运行这张表里的文件（见 `deploy` 模块）
    pub(crate) deploy_ok: Mutex<HashMap<String, std::time::Instant>>,
}

#[derive(Serialize)]
pub(crate) struct SendChatResult {
    pub(crate) ok: bool,
    pub(crate) msg_id: Option<String>,
    pub(crate) error: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct DownloadDone {
    pub(crate) id: String,
    pub(crate) ok: bool,
    pub(crate) path: Option<String>,
    pub(crate) error: Option<String>,
}
