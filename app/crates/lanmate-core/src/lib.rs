//! 大橘 LANMate 协议核心库。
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
pub mod nettools;
pub mod peer;
pub mod store;
pub mod transport;
pub mod util;

pub use assets::{AssetReport, DiskInfo};
pub use config::{
    app_config_dir, hostname, load_or_create_node_id, DISCOVERY_PORT, HTTP_PORT,
    PEER_TIMEOUT_SECS, TCP_PORT,
};
pub use discovery::{self_info, decode_packet, encode_packet, DiscoveryHandle};
pub use error::{LanError, Result};
pub use nettools::ScanHost;
pub use peer::PeerInfo;
pub use transport::{Inbound, TransportHandle};
