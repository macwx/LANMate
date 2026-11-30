//! 全局常量与节点身份。

use std::fs;
use std::path::PathBuf;

/// UDP 广播发现端口
pub const DISCOVERY_PORT: u16 = 43110;
/// TCP 消息直连端口
pub const TCP_PORT: u16 = 43111;
/// HTTP 文件站端口
pub const HTTP_PORT: u16 = 43112;
/// 协议版本
pub const PROTOCOL_VERSION: u32 = 1;
/// 对端心跳超时（秒），超过即判定离线
pub const PEER_TIMEOUT_SECS: u64 = 10;
/// announce 广播间隔（秒）
pub const ANNOUNCE_INTERVAL_SECS: u64 = 2;
/// 发现包 magic
pub const DISCOVERY_MAGIC: &str = "LANMATE";
/// 应用配置目录名
pub const APP_DIR: &str = "lanmate";

/// 返回（并按需创建）本应用的配置目录。
pub fn app_config_dir() -> PathBuf {
    let dir = dirs_home().join("AppData").join("Roaming").join(APP_DIR);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn dirs_home() -> PathBuf {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// 读取或创建持久化的节点 ID（跨重启稳定，用于区分自己与对端）。
/// LANMATE_NODE_ID 环境变量可覆盖（探针/多实例联测时避免与真实 app 互认为同一节点）。
pub fn load_or_create_node_id() -> String {
    if let Ok(id) = std::env::var("LANMATE_NODE_ID") {
        let id = id.trim().to_string();
        if !id.is_empty() {
            return id;
        }
    }
    let path = app_config_dir().join("node_id");
    if let Ok(s) = fs::read_to_string(&path) {
        let s = s.trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    let id = format!(
        "{}-{:08x}",
        hostname_fallback(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u32
    );
    let _ = fs::write(&path, &id);
    id
}

/// 主机名（取不到时回退 "pc"）。
pub fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "pc".into())
}

/// 读取 config.json（不存在或损坏时返回空对象）。
pub fn load_config() -> serde_json::Value {
    std::fs::read_to_string(config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

/// 写入一个顶层键（保留其余键）。失败返回 IO 错误。
pub fn save_config_key(key: &str, value: serde_json::Value) -> std::io::Result<()> {
    let mut cfg = load_config();
    cfg[key] = value;
    std::fs::write(config_path(), serde_json::to_string_pretty(&cfg).unwrap())
}

fn config_path() -> PathBuf {
    app_config_dir().join("config.json")
}

fn hostname_fallback() -> String {
    hostname()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}
