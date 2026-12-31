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
    /// 操作系统标识："windows" / "macos" / "linux"
    pub os: String,
    /// CPU 架构："x86_64" / "aarch64"；旧版本广播无此字段 → None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    /// 开启了加密传输时为本机证书的 SHA-256 指纹；对端据此走加密通道并校验。
    /// 未开启或旧版本 → None（对端按明文连接）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<String>,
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
    /// 节点公钥（Ed25519，64 位十六进制）：v0.18 起随身份公布，报文带对应私钥的签名。
    /// 旧版本广播无此字段 → None（身份未经验证，按「旧版本对端」处理）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
}

impl PeerInfo {
    /// 列表展示名：用户名（设备名）
    pub fn display_name(&self) -> String {
        format!("{}（{}）", self.user, self.device)
    }

    /// 身份是否经过验证：出现在在线表里的对端只要带了公钥，签名就已经校验通过
    /// （验不过的报文进不了在线表）。
    pub fn verified(&self) -> bool {
        self.auth.is_some()
    }

    /// 是否与本机同一平台（系统一致，架构一致或对端未上报架构）。
    /// 用于判断能否把本机程序包共享给对端更新。
    pub fn same_platform(&self, os: &str, arch: &str) -> bool {
        self.os == os && self.arch.as_deref().map(|a| a == arch).unwrap_or(true)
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
    /// 出现过带签名身份的节点：ID → 公钥。之后同一 ID 发来的不带签名、或换了一把公钥的
    /// 报文一律拒绝，防止把签名剥掉、伪装成旧版本对端来冒充（见 `identity` 模块文档）。
    /// 只在本次运行内有效：节点重装后密钥变了，重启本机应用即可重新认识它。
    pinned: std::sync::Mutex<HashMap<String, String>>,
}

impl PeerTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// 上线 / 心跳刷新。`verified` 表示这份身份的签名已经校验通过。
    ///
    /// 未验证的身份在下面两种情况下不进表，返回 false：
    /// - 该节点 ID 之前出现过带签名的身份，这次不带签名或换了公钥（降级 / 冒充）；
    /// - 未验证且 `strict` 为 true（本机开了「只信任已验证的设备」）。
    pub fn upsert_verified(&self, peer: PeerInfo, verified: bool, strict: bool) -> bool {
        // 「已验证」必须以带公钥为前提，防止调用方把没签名的身份当已验证的登记进来
        if verified && peer.auth.is_none() {
            return false;
        }
        let mut pinned = self.pinned.lock().unwrap();
        let key = peer.auth.clone().unwrap_or_default();
        if verified {
            match pinned.get(&peer.id) {
                Some(seen) if *seen != key => return false,
                _ => {
                    pinned.insert(peer.id.clone(), key);
                }
            }
        } else if strict || pinned.contains_key(&peer.id) {
            return false;
        }
        drop(pinned);
        self.inner
            .lock()
            .unwrap()
            .insert(peer.id.clone(), (peer, Instant::now()));
        true
    }

    /// 上线 / 心跳刷新（不校验签名；`identity` 模块说明的攻击面仍由调用方负责）。
    pub fn upsert(&self, peer: PeerInfo) {
        let verified = peer.verified();
        self.upsert_verified(peer, verified, false);
    }

    /// 某节点 ID 是否出现过带签名的身份。
    pub fn is_pinned(&self, id: &str) -> bool {
        self.pinned.lock().unwrap().contains_key(id)
    }

    /// 某个公钥是否属于在线对端。
    pub fn has_key(&self, public_hex: &str) -> bool {
        self.snapshot().iter().any(|p| p.auth.as_deref() == Some(public_hex))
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
            arch: Some("x86_64".into()),
            tls: None,
            version: "0.1.0".into(),
            addr: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)),
            tcp_port: crate::TCP_PORT,
            http_port: crate::HTTP_PORT,
            status: None,
            signature: None,
            auth: None,
        }
    }

    /// 旧版本（无 arch/status/signature 字段）的广播报文必须能被新版解析（向后兼容）。
    #[test]
    fn legacy_announce_without_optional_fields_parses() {
        let p = peer("legacy");
        let mut v = serde_json::to_value(&p).unwrap();
        let obj = v.as_object_mut().unwrap();
        obj.remove("arch");
        obj.remove("status");
        obj.remove("signature");
        obj.remove("auth");
        let back: PeerInfo = serde_json::from_value(v).expect("旧版报文应可解析");
        assert_eq!(back.arch, None);
        assert_eq!(back.status, None);
        assert_eq!(back.signature, None);
        assert_eq!(back.auth, None);
        let json = String::from_utf8(back.to_json().unwrap()).unwrap();
        assert!(!json.contains("\"arch\""), "未上报的架构不序列化");
    }

    #[test]
    fn same_platform_gates_os_and_arch() {
        let mut p = peer("x");
        assert!(p.same_platform("windows", "x86_64"));
        assert!(!p.same_platform("macos", "x86_64"), "系统不同不可共享程序包");
        assert!(!p.same_platform("windows", "aarch64"), "架构不同不可共享程序包");
        p.arch = None; // 旧版本对端未上报架构：按同架构处理
        assert!(p.same_platform("windows", "aarch64"));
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

    /// 见过带签名身份的节点，之后不带签名的报文被拒绝；别的节点不受影响。
    #[test]
    fn verified_peer_cannot_downgrade_to_legacy() {
        let t = PeerTable::new();
        let mut p = peer("a");
        p.auth = Some("11".repeat(32));
        assert!(t.upsert_verified(p.clone(), true, false));
        assert!(t.is_pinned("a"));
        // 同一 ID 剥掉签名再来：拒绝
        p.auth = None;
        assert!(!t.upsert_verified(p.clone(), false, false));
        assert!(t.get("a").unwrap().auth.is_some(), "在线表里仍是之前验证过的身份");

        // 严格模式：未验证的身份一律不进表
        // 同一 ID 换一把公钥（攻击者用自己的密钥冒充）：拒绝
        p.auth = Some("22".repeat(32));
        assert!(!t.upsert_verified(p.clone(), true, false));
        assert_eq!(t.get("a").unwrap().auth, Some("11".repeat(32)), "在线表里不被换掉的公钥覆盖");

        // 没有公钥却声称「已验证」：一律拒绝
        let mut q = peer("b");
        q.auth = None;
        assert!(!t.upsert_verified(q.clone(), true, false));
        assert!(!t.upsert_verified(q.clone(), true, true));
        assert!(t.upsert_verified(q, false, false));
        // 严格模式：未验证的身份一律不进表
        let mut q = peer("b2");
        q.auth = None;
        assert!(!t.upsert_verified(q, false, true));
        // 没开严格模式：旧版本对端照常进表
        assert!(t.upsert_verified(peer("c"), false, false));
        assert!(t.has_key(&"11".repeat(32)));
        assert!(!t.has_key("22".repeat(32).as_str()));
    }
}
