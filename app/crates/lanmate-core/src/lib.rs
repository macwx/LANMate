//! 蓝莓特 LANMate 协议核心库。
//!
//! 三个通道，端口约定 43110-43119：
//! - UDP 43110：广播发现（announce / 心跳 / 超时下线）
//! - TCP 43111：消息直连（自定义帧协议 LMN1）
//! - TCP 43112：HTTP 文件站（接收方主动拉取 = 接收方确认，支持断点续传）

pub mod assets;
pub mod config;
pub mod discovery;
pub mod error;
pub mod files;
pub mod identity;
pub mod nettools;
pub mod peer;
pub mod platform;
pub mod store;
pub mod tls;
pub mod transport;
pub mod util;

pub use assets::{AssetReport, DiskInfo};
pub use config::{
    app_config_dir, hostname, load_config, load_or_create_node_id, save_config_key,
    DISCOVERY_PORT, HTTP_PORT, PEER_TIMEOUT_SECS, TCP_PORT, http_port, tcp_port, udp_port,
};
pub use discovery::{self_info, decode_packet, encode_packet, DiscoveryHandle};
pub use error::{LanError, Result};
pub use identity::NodeKey;
pub use nettools::ScanHost;
pub use peer::PeerInfo;
pub use platform::{arch_id, os_id};
pub use transport::{Inbound, TransportHandle};

/// 语义化版本比较（x.y.z 数字段）：a 是否严格大于 b。
/// 非数字段按 0 处理，段数不足补 0（"0.8" 与 "0.8.0" 等价）；前导 v 忽略。
pub fn version_gt(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .split('.')
            .map(|seg| seg.trim().parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    let (va, vb) = (parse(a), parse(b));
    let n = va.len().max(vb.len());
    for i in 0..n {
        let sa = va.get(i).copied().unwrap_or(0);
        let sb = vb.get(i).copied().unwrap_or(0);
        if sa != sb {
            return sa > sb;
        }
    }
    false
}

#[cfg(test)]
mod version_tests {
    use super::version_gt;

    #[test]
    fn version_compare_basics() {
        assert!(version_gt("0.8.0", "0.7.3"));
        assert!(version_gt("0.10.0", "0.9.9"), "逐段数字比较，10 > 9");
        assert!(version_gt("1.0", "0.9.9"));
        assert!(!version_gt("0.8.0", "0.8.0"));
        assert!(!version_gt("0.7.3", "0.8.0"));
        assert!(!version_gt("0.8", "0.8.0"), "段数不足补 0，相等");
        assert!(version_gt("v0.9.0", "0.8.1"), "前导 v 忽略");
        assert!(!version_gt("unknown", "0.0.1"), "非数字段按 0");
        assert!(!version_gt("unknown", "unknown"));
    }
}
