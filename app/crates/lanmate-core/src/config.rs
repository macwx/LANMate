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

/// 三个端口都可以用环境变量覆盖（LANMATE_UDP_PORT / LANMATE_TCP_PORT / LANMATE_HTTP_PORT）：
/// 同一台机器上同时跑两套联测时各用一套端口，互不干扰。没有设置或写得不对就用默认值。
fn port_from(env_key: &str, default: u16) -> u16 {
    std::env::var(env_key)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .filter(|p| *p != 0)
        .unwrap_or(default)
}

pub fn udp_port() -> u16 {
    port_from("LANMATE_UDP_PORT", DISCOVERY_PORT)
}

pub fn tcp_port() -> u16 {
    port_from("LANMATE_TCP_PORT", TCP_PORT)
}

pub fn http_port() -> u16 {
    port_from("LANMATE_HTTP_PORT", HTTP_PORT)
}

/// 返回（并按需创建）本应用的配置目录，各平台位置见 [`crate::platform::app_config_dir`]。
pub fn app_config_dir() -> PathBuf {
    crate::platform::app_config_dir()
}

#[cfg(test)]
mod port_tests {
    use super::port_from;

    #[test]
    fn unset_or_invalid_port_falls_back_to_default() {
        assert_eq!(port_from("LANMATE_NO_SUCH_PORT_VARIABLE", 43110), 43110);
        std::env::set_var("LANMATE_TEST_PORT_VARIABLE", "not-a-port");
        assert_eq!(port_from("LANMATE_TEST_PORT_VARIABLE", 7), 7);
        std::env::set_var("LANMATE_TEST_PORT_VARIABLE", "0");
        assert_eq!(port_from("LANMATE_TEST_PORT_VARIABLE", 7), 7);
        std::env::set_var("LANMATE_TEST_PORT_VARIABLE", " 45678 ");
        assert_eq!(port_from("LANMATE_TEST_PORT_VARIABLE", 7), 45678);
        std::env::remove_var("LANMATE_TEST_PORT_VARIABLE");
    }

    /// 原子写：已有文件被整体替换，不会留下半截内容，也不留临时文件。
    #[test]
    fn atomic_write_replaces_whole_file_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("lanmate-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("settings.json");
        std::fs::write(&f, "{\"old\": true}").unwrap();
        super::write_atomically(&f, b"{\"new\": true}").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"{\"new\": true}");
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 1, "不应留下临时文件：{left:?}");
        // 目录不存在：报错而不是 panic
        assert!(super::write_atomically(&dir.join("nope/other.json"), b"x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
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

/// 主机名（各平台取法见 [`crate::platform::hostname`]）。
pub fn hostname() -> String {
    crate::platform::hostname()
}

/// 读取 config.json（不存在或损坏时返回空对象）。
pub fn load_config() -> serde_json::Value {
    std::fs::read_to_string(config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

/// 写入一个顶层键（保留其余键）。失败返回 IO 错误。
///
/// 先写同目录的临时文件再改名：直接覆盖写到一半断电 / 被杀进程会留下半截 JSON，
/// 重启后昵称、接收目录、信任列表这些设置就全丢了。
pub fn save_config_key(key: &str, value: serde_json::Value) -> std::io::Result<()> {
    let mut cfg = load_config();
    cfg[key] = value;
    let path = config_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_atomically(&path, serde_json::to_string_pretty(&cfg).unwrap_or_else(|_| "{}".into()).as_bytes())
}

/// 先写 `路径.tmp-进程号`，再改名覆盖目标：任一时刻目标文件要么是旧内容、要么是新内容。
/// 目标所在目录必须存在。
pub fn write_atomically(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let tmp = path.with_file_name(format!("{name}.tmp-{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    // std::fs::rename 在各个平台上都会整体替换已存在的目标（同一分区内是原子的）。
    // 改名失败就清掉临时文件：这时目标里还是完整的旧内容，最多少了这一次修改
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// 读取一个布尔配置项（不存在或不是布尔值时为 false）。
pub fn bool_setting(key: &str) -> bool {
    load_config()
        .get(key)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// 设置里选定的对外网卡地址；未选或格式不对时为 None（按默认出站网卡）。
pub fn bind_ip() -> Option<std::net::Ipv4Addr> {
    load_config()
        .get("bind_ip")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .and_then(|s| s.parse().ok())
}

/// 「不接收文件」开关（config.json 的 `block_incoming`，默认关闭）。
/// 打开后，对方批量分发的文件和浏览器上传都不接收。
pub fn incoming_blocked() -> bool {
    bool_setting("block_incoming")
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
