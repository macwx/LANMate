//! 蓝莓特 LANMate 后台服务（V1.0 预留壳）。
//!
//! V1.0 的发现/消息/文件站全部内嵌在桌面进程里运行；
//! 本 crate 为后续版本预留：开机自启常驻发现、无人值守文件接收等能力
//! 将以系统服务形式实现（Windows Service / macOS launchd / Linux systemd），
//! 与桌面 UI 通过本机端口互通。

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
