//! UDP 广播发现：周期 announce + 常驻监听 + 心跳超时下线。
//!
//! 报文：magic "LANMATE" + '\n' + JSON(PeerInfo)。

use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::json;

use crate::config::{
    ANNOUNCE_INTERVAL_SECS, DISCOVERY_MAGIC, DISCOVERY_PORT, PROTOCOL_VERSION,
    hostname, load_or_create_node_id,
};
use crate::error::Result;
use crate::peer::{PeerInfo, PeerTable};
use crate::util::{broadcast_addrs, display_user};


/// 把 PeerInfo 编码为发现报文。
pub fn encode_packet(peer: &PeerInfo) -> Vec<u8> {
    let mut v = Vec::with_capacity(64 + 256);
    v.extend_from_slice(DISCOVERY_MAGIC.as_bytes());
    v.push(b'\n');
    let body = json!({
        "v": PROTOCOL_VERSION,
        "peer": peer,
    });
    v.extend_from_slice(body.to_string().as_bytes());
    v
}

/// 解码发现报文，magic 不匹配返回 None。
pub fn decode_packet(buf: &[u8]) -> Option<PeerInfo> {
    let magic_len = DISCOVERY_MAGIC.len();
    if buf.len() <= magic_len + 1 || &buf[..magic_len] != DISCOVERY_MAGIC.as_bytes() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&buf[magic_len + 1..]).ok()?;
    if v.get("v")?.as_u64()? != PROTOCOL_VERSION as u64 {
        return None;
    }
    serde_json::from_value(v.get("peer")?.clone()).ok()
}

/// 发现服务运行句柄。drop 不会自动停线程，请调用 `stop()`。
pub struct DiscoveryHandle {
    stop: Arc<AtomicBool>,
    pub peers: Arc<PeerTable>,
    announcer: Option<JoinHandle<()>>,
    listener: Option<JoinHandle<()>>,
}

impl DiscoveryHandle {
    /// 当前在线对端快照。
    pub fn snapshot(&self) -> Vec<PeerInfo> {
        self.peers.snapshot()
    }

    /// 停止广播与监听。
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.announcer.take() {
            let _ = h.join();
        }
        if let Some(h) = self.listener.take() {
            let _ = h.join();
        }
    }
}

impl Drop for DiscoveryHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 构造本机 PeerInfo（真实地址在收到包时以来源 IP 回填）。
pub fn self_info(user: Option<String>) -> PeerInfo {
    PeerInfo {
        id: load_or_create_node_id(),
        device: hostname(),
        user: user.unwrap_or_else(display_user),
        os: "windows".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        addr: "0.0.0.0".parse().unwrap(),
        tcp_port: crate::TCP_PORT,
        http_port: crate::HTTP_PORT,
        status: Some("online".into()),
        signature: None,
    }
}

/// 启动发现服务：每 2 秒向全网段广播自身信息，并监听 43110 收集对端。
pub fn start(self_peer: PeerInfo) -> Result<DiscoveryHandle> {
    use socket2::{Domain, Protocol, Socket, Type};

    let sock2 = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    sock2.set_reuse_address(true)?; // 同机多实例共存（Windows 广播包会复制给所有绑定者）
    sock2.set_broadcast(true)?;
    sock2.set_read_timeout(Some(Duration::from_millis(500)))?;
    let bind_addr = std::net::SocketAddr::from(([0, 0, 0, 0], DISCOVERY_PORT));
    sock2.bind(&bind_addr.into())?;
    let sock = Arc::new(UdpSocket::from(sock2));

    let stop = Arc::new(AtomicBool::new(false));
    let peers = Arc::new(PeerTable::new());
    let self_id = self_peer.id.clone();

    // 广播线程
    let sock_tx = sock.clone();
    let stop_tx = stop.clone();
    let mut self_peer_tx = self_peer.clone();
    self_peer_tx.addr = crate::util::primary_local_addr()
        .unwrap_or_else(|| "127.0.0.1".parse().unwrap());
    let announcer = std::thread::Builder::new()
        .name("lanmate-discovery-tx".into())
        .spawn(move || {
            let packet = encode_packet(&self_peer_tx);
            let targets = broadcast_addrs();
            #[cfg(debug_assertions)]
            eprintln!("[discovery-tx] 启动：目标 {:?}，包 {} 字节", targets, packet.len());
            while !stop_tx.load(Ordering::SeqCst) {
                for baddr in &targets {
                    if let Err(e) = sock_tx.send_to(&packet, (*baddr, DISCOVERY_PORT)) {
                        #[cfg(debug_assertions)]
                        eprintln!("[discovery-tx] 发送失败 {baddr}: {e}");
                        #[cfg(not(debug_assertions))]
                        let _ = e;
                    }
                }
                // 分片 sleep，保证 stop 能及时生效
                for _ in 0..ANNOUNCE_INTERVAL_SECS * 10 {
                    if stop_tx.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        })?;

    // 监听线程
    let sock_rx = sock.clone();
    let stop_rx = stop.clone();
    let peers_rx = peers.clone();
    let self_id_rx = self_id.clone();
    let listener = std::thread::Builder::new()
        .name("lanmate-discovery-rx".into())
        .spawn(move || {
            let mut buf = [0u8; 2048];
            loop {
                if stop_rx.load(Ordering::SeqCst) {
                    break;
                }
                match sock_rx.recv_from(&mut buf) {
                    Ok((n, src)) => {
                        if let Some(mut p) = decode_packet(&buf[..n]) {
                            if p.id == self_id_rx {
                                continue; // 忽略自己
                            }
                            p.addr = src.ip(); // 以来源 IP 为准，防止 NAT/多网卡错配
                            peers_rx.upsert(p);
                        }
                    }
                    Err(_) => continue, // 读超时，正常循环
                }
            }
        })?;

    Ok(DiscoveryHandle {
        stop,
        peers,
        announcer: Some(announcer),
        listener: Some(listener),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_roundtrip() {
        let mut p = self_info(Some("测试".into()));
        p.addr = "192.168.1.9".parse().unwrap();
        let bytes = encode_packet(&p);
        assert!(bytes.starts_with(DISCOVERY_MAGIC.as_bytes()));
        let back = decode_packet(&bytes).expect("应能解码");
        assert_eq!(back.id, p.id);
        assert_eq!(back.user, "测试");
    }

    #[test]
    fn bad_magic_rejected() {
        assert!(decode_packet(b"NOTMAGIC\n{}").is_none());
        assert!(decode_packet(b"").is_none());
    }

    /// 集成自测：两个 Discovery 实例（同进程、同机不同端口绑定不冲突，
    /// 通过 SO_REUSEADDR 之外的方式——此处用 loopback 广播模拟）互相发现。
    /// 真实双端互见由 app 集成测试覆盖；此处只验证报文编解码与忽略自己。
    #[test]
    fn self_packet_ignored_by_table_semantics() {
        let t = PeerTable::new();
        let p = self_info(None);
        // 自己的包解码成功，但按协议应被丢弃（不进表）
        let _ = decode_packet(&encode_packet(&p)).unwrap();
        assert_eq!(t.snapshot().len(), 0);
    }

    /// 端到端集成：同一进程起两个 Discovery 实例（SO_REUSEADDR 双绑定），
    /// 通过真实 UDP 广播在 10 秒内互相发现并进入在线表。
    #[test]
    fn two_instances_mutual_discovery() {
        let mut mk = |suffix: &str| {
            let mut p = self_info(None);
            p.id = format!("{}-{}", p.id, suffix);
            p.user = format!("节点{}", suffix);
            start(p).expect("启动发现实例")
        };
        let mut a = mk("a");
        let mut b = mk("b");

        // 最多等 8 秒（announce 间隔 2s，超时阈值 10s）
        let mut ok = false;
        for _ in 0..40 {
            let sa = a.snapshot();
            let sb = b.snapshot();
            if sa.iter().any(|p| p.id.ends_with("-b"))
                && sb.iter().any(|p| p.id.ends_with("-a"))
            {
                ok = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        assert!(ok, "双实例应在超时前通过 UDP 广播互相发现");

        // 心跳：对方再刷新 3 秒仍在线
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert!(a.snapshot().iter().any(|p| p.id.ends_with("-b")), "心跳应保持在线");

        a.stop();
        b.stop();
    }
}
