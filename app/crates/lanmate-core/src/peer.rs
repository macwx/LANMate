//! 对端信息与在线表。

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::config::PEER_TIMEOUT_SECS;
use crate::error::{LanError, Result};

/// 一个局域网对端（发现包与在线表共用此结构）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PeerInfo {
    /// 持久化节点 ID
    pub id: String,
    /// 设备名（主机名）
    pub device: String,
    /// 用户显示名
    pub user: String,
    /// 操作系统标识，如 "windows"
    pub os: String,
    /// 应用版本
    pub version: String,
    /// 对端主 IP（以发现包来源地址为准）
    pub addr: IpAddr,
    /// TCP 消息端口
    pub tcp_port: u16,
    /// HTTP 文件站端口
    pub http_port: u16,
    /// 在线状态：online / busy(忙碌) / away(离开)；旧版本广播无此字段 → None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// 个性签名（一句短语）；旧版本广播无此字段 → None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

impl PeerInfo {
    /// 列表展示名：用户名（设备名）
    pub fn display_name(&self) -> String {
        format!("{}（{}）", self.user, self.device)
    }

    pub fn to_json(&self) -> Result<Vec<u8>> {
        let mut v = serde_json::to_vec(self)?;
        v.extend_from_slice(b"\n");
        Ok(v)
    }

    pub fn from_json(buf: &[u8]) -> Result<PeerInfo> {
        serde_json::from_slice(buf).map_err(LanError::from)
    }
}

/// 线程安全的在线表。
#[derive(Default)]
pub struct PeerTable {
    inner: std::sync::Mutex<HashMap<String, (PeerInfo, Instant)>>,
}

impl PeerTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// 上线 / 心跳刷新。
    pub fn upsert(&self, peer: PeerInfo) {
        self.inner
            .lock()
            .unwrap()
            .insert(peer.id.clone(), (peer, Instant::now()));
    }

    /// 快照：返回所有未超时的在线对端（按用户名排序）。
    pub fn snapshot(&self) -> Vec<PeerInfo> {
        let timeout = Duration::from_secs(PEER_TIMEOUT_SECS);
        let mut inner = self.inner.lock().unwrap();
        inner.retain(|_, (_, seen)| seen.elapsed() < timeout);
        let mut peers: Vec<PeerInfo> = inner.values().map(|(p, _)| p.clone()).collect();
        peers.sort_by(|a, b| a.user.cmp(&b.user).then(a.device.cmp(&b.device)));
        peers
    }

    /// 按 ID 取在线对端。
    pub fn get(&self, id: &str) -> Option<PeerInfo> {
        self.snapshot().into_iter().find(|p| p.id == id)
    }

    pub fn remove(&self, id: &str) {
        self.inner.lock().unwrap().remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn peer(id: &str) -> PeerInfo {
        PeerInfo {
            id: id.into(),
            device: "PC01".into(),
            user: "张三".into(),
            os: "windows".into(),
            version: "0.1.0".into(),
            addr: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)),
            tcp_port: crate::TCP_PORT,
            http_port: crate::HTTP_PORT,
            status: None,
            signature: None,
        }
    }

    /// 旧版本（无 status/signature 字段）的广播报文必须能被新版解析（向后兼容）。
    #[test]
    fn legacy_announce_without_status_parses() {
        let p = peer("legacy");
        let mut v = serde_json::to_value(&p).unwrap();
        v.as_object_mut().unwrap().remove("status");
        v.as_object_mut().unwrap().remove("signature");
        let back: PeerInfo = serde_json::from_value(v).expect("旧版报文应可解析");
        assert_eq!(back.status, None);
        assert_eq!(back.signature, None);
    }

    #[test]
    fn upsert_snapshot_remove() {
        let t = PeerTable::new();
        t.upsert(peer("a"));
        t.upsert(peer("b"));
        assert_eq!(t.snapshot().len(), 2);
        assert!(t.get("a").is_some());
        t.remove("a");
        assert!(t.get("a").is_none());
    }

    #[test]
    fn peer_json_roundtrip() {
        let p = peer("x");
        let bytes = p.to_json().unwrap();
        let back = PeerInfo::from_json(&bytes).unwrap();
        assert_eq!(p, back);
    }
}
