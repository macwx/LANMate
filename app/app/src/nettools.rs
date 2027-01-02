//! 网卡选择与工具箱：网段扫描、诊断、唤醒、ARP、流量。

use super::state::AppState;
use super::*;

#[derive(Serialize)]
pub(crate) struct NetInterface {
    name: String,
    ip: String,
}

/// 本机可选的网卡及 IPv4 地址（多网卡 / 有 VPN 时供用户指定对外使用的地址）。
#[tauri::command]
pub(crate) fn list_net_interfaces() -> Vec<NetInterface> {
    let mut v: Vec<NetInterface> = lanmate_core::util::net_interfaces()
        .into_iter()
        .map(|(name, ip)| NetInterface {
            name,
            ip: ip.to_string(),
        })
        .collect();
    v.sort_by(|a, b| a.ip.cmp(&b.ip).then(a.name.cmp(&b.name)));
    v
}

/// 当前选定的对外网卡地址（空字符串 = 自动跟随系统默认出站网卡）。
#[tauri::command]
pub(crate) fn get_bind_ip() -> String {
    lanmate_core::load_config()
        .get("bind_ip")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// 选择对外使用的网卡：传本机某块网卡的 IPv4 地址，或传空字符串恢复自动。
#[tauri::command]
pub(crate) fn set_bind_ip(state: State<AppState>, ip: String) -> Result<(), String> {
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

// ---------- 工具箱：网段扫描 / 网络诊断 ----------

/// 扫描本机所在 /24 网段（TCP connect，无需管理员权限），进度经 scan-progress 事件推送。
#[tauri::command]
pub(crate) async fn scan_subnet(app: AppHandle) -> Result<Vec<lanmate_core::ScanHost>, String> {
    let app2 = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let progress: Arc<dyn Fn(usize, usize) + Send + Sync> = Arc::new(move |d, t| {
            let _ = app2.emit(
                "scan-progress",
                serde_json::json!({ "done": d, "total": t }),
            );
        });
        // LanMate的两个端口按当前生效的值算（环境变量可以改），其余是常见的系统服务端口
        let ports = [
            lanmate_core::http_port(),
            lanmate_core::tcp_port(),
            445,
            3389,
            80,
        ];
        lanmate_core::nettools::scan_subnet(&ports, 400, progress)
    })
    .await;
    res.map_err(|e| format!("内部错误：{e}"))
}

#[tauri::command]
pub(crate) async fn net_ping(host: String) -> Result<String, String> {
    if !lanmate_core::nettools::valid_host(&host) {
        return Err("目标地址格式无效".into());
    }
    tauri::async_runtime::spawn_blocking(move || lanmate_core::nettools::run_ping(&host))
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}

/// 路由追踪：逐行经 nettool-line 事件推送（前端实时显示），结束后返回完整文本。
#[tauri::command]
pub(crate) async fn net_tracert(app: AppHandle, host: String) -> Result<String, String> {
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
pub(crate) async fn net_port_check(host: String, port: u16) -> Result<bool, String> {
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
pub(crate) async fn wol_send(mac: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || lanmate_core::nettools::wol_send(&mac))
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}

/// 读取本机 ARP 邻居表（含 OUI 厂商识别）。
#[tauri::command]
pub(crate) async fn arp_table() -> Result<Vec<lanmate_core::nettools::ArpEntry>, String> {
    tauri::async_runtime::spawn_blocking(lanmate_core::nettools::arp_table)
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}

/// 列出对方电脑公开的共享文件夹（Windows 用 net view；其它平台返回空）。
#[tauri::command]
pub(crate) async fn net_smb_shares(
    host: String,
) -> Result<Vec<lanmate_core::nettools::SmbShare>, String> {
    tauri::async_runtime::spawn_blocking(move || lanmate_core::nettools::smb_shares(&host))
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}

/// 各网卡的实时收发速率（字节 / 秒），每 2 秒采样一次。
#[tauri::command]
pub(crate) fn net_traffic() -> Vec<lanmate_core::assets::NetRate> {
    lanmate_core::assets::net_traffic()
}

/// 单次 ping（供持续监控循环调用），返回 RTT 毫秒；超时/失败为 null。
#[tauri::command]
pub(crate) async fn ping_once(host: String) -> Result<Option<u64>, String> {
    if !lanmate_core::nettools::valid_host(&host) {
        return Err("目标地址格式无效".into());
    }
    tauri::async_runtime::spawn_blocking(move || lanmate_core::nettools::ping_once(&host))
        .await
        .map_err(|e| format!("内部错误：{e}"))?
}
