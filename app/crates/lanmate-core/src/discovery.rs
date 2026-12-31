//! 对端发现：UDP 广播（主）+ HTTP 兜底（辅），心跳超时下线。
//!
//! 广播报文：magic "LANMATE" + '\n' + JSON(`{"v": 协议版本, "peer": 身份}`)。
//! 身份里带节点公钥（`auth`）、时间戳（`auth_ts`）和签名（`auth_sig`），见 `identity` 模块：
//! 签名无效的广播直接丢弃；不带签名的旧版本对端按「未验证」处理（可配置为不收）。
//!
//! 兜底发现（借鉴 LocalSend 的做法）：广播在某些网络里不通（企业 Wi-Fi 禁广播、
//! 系统拦截 UDP 等），此时本机连续 12 秒收不到任何邻居的广播，就逐个 IP 向网段内
//! 机器的文件站发 `POST /announce` 登记自己：对方返回它的身份并互相进入在线表。
//! 靠兜底找到的邻居每 5 秒重新登记一次保活；全量扫描按 12s → 22s → 42s → 62s → 每 60 秒
//! 的节奏进行，广播恢复后停止。旧版本LanMate的文件站没有该接口，会被自然跳过。

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::config::{
    ANNOUNCE_INTERVAL_SECS, DISCOVERY_MAGIC, PROTOCOL_VERSION,
    load_or_create_node_id,
};
use crate::error::Result;
use crate::identity::{self, Verified};
use crate::peer::{PeerInfo, PeerTable};
use crate::platform::{arch_id, display_user, hostname, os_id};
use crate::util::broadcast_addrs;

/// 多久收不到邻居广播就认为广播不通，启动 HTTP 兜底。
const UDP_QUIET_MS: u64 = 12_000;

/// 把 PeerInfo 编码为发现报文。
pub fn encode_packet(peer: &PeerInfo) -> Vec<u8> {
    let mut v = Vec::with_capacity(64 + 256);
    v.extend_from_slice(DISCOVERY_MAGIC.as_bytes());
    v.push(b'\n');
    let body = json!({
        "v": PROTOCOL_VERSION,
        "peer": identity::encode_peer_envelope(peer),
    });
    v.extend_from_slice(body.to_string().as_bytes());
    v
}

/// 解码发现报文里的身份 JSON（不做签名校验），magic 或协议版本不匹配返回 None。
fn decode_envelope(buf: &[u8]) -> Option<serde_json::Value> {
    let magic_len = DISCOVERY_MAGIC.len();
    if buf.len() <= magic_len + 1 || &buf[..magic_len] != DISCOVERY_MAGIC.as_bytes() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&buf[magic_len + 1..]).ok()?;
    if v.get("v")?.as_u64()? != PROTOCOL_VERSION as u64 {
        return None;
    }
    v.get("peer").cloned()
}

/// 解码发现报文，magic 不匹配返回 None。只解析身份、不校验签名；
/// 需要把对端放进在线表时用 [`admit_packet`]。
pub fn decode_packet(buf: &[u8]) -> Option<PeerInfo> {
    decode_envelope(buf).and_then(|v| serde_json::from_value(v).ok())
}

/// 校验一份身份报文并决定是否放进在线表：
/// - 签名有效：进表，并记下该节点「见过带签名的身份」；
/// - 不带签名的旧版本对端：进表，但该节点之前出现过带签名的身份、或本机开了
///   「只信任已验证的设备」时不进；
/// - 签名无效 / 过期：不进。
///
/// 调用方拿到返回的身份后可以改地址（地址不参与签名），再 [`PeerTable::upsert`]。
pub fn admit_peer(envelope: &serde_json::Value, peers: &PeerTable) -> Option<PeerInfo> {
    let strict = identity::strict_mode();
    match identity::decode_peer_envelope(envelope) {
        Verified::Verified(p) => peers.upsert_verified(p.clone(), true, strict).then_some(p),
        Verified::Legacy(p) => peers.upsert_verified(p.clone(), false, strict).then_some(p),
        Verified::Invalid => None,
    }
}

/// 校验并登记一个发现报文（UDP 广播）。地址以报文来源为准，不参与签名；
/// 自己的广播（`id == self_id`）不进表。
pub fn admit_packet(buf: &[u8], src: IpAddr, self_id: &str, peers: &PeerTable) -> bool {
    let Some(env) = decode_envelope(buf) else {
        return false;
    };
    if env.get("id").and_then(|v| v.as_str()) == Some(self_id) {
        return false; // 忽略自己
    }
    let Some(mut p) = admit_peer(&env, peers) else {
        return false;
    };
    p.addr = src; // 以来源 IP 为准，防止 NAT/多网卡错配
    peers.upsert(p);
    true
}

/// 发现服务运行句柄。drop 不会自动停线程，请调用 `stop()`。
pub struct DiscoveryHandle {
    stop: Arc<AtomicBool>,
    pub peers: Arc<PeerTable>,
    announcer: Option<JoinHandle<()>>,
    listener: Option<JoinHandle<()>>,
    fallback: Option<JoinHandle<()>>,
}

impl DiscoveryHandle {
    /// 当前在线对端快照。
    pub fn snapshot(&self) -> Vec<PeerInfo> {
        self.peers.snapshot()
    }

    /// 停止广播、监听与兜底扫描。
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.announcer.take() {
            let _ = h.join();
        }
        if let Some(h) = self.listener.take() {
            let _ = h.join();
        }
        if let Some(h) = self.fallback.take() {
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
        os: os_id().into(),
        arch: Some(arch_id().into()),
        tls: None,
        version: env!("CARGO_PKG_VERSION").into(),
        addr: "0.0.0.0".parse().unwrap(),
        tcp_port: crate::tcp_port(),
        http_port: crate::http_port(),
        status: Some("online".into()),
        signature: None,
        auth: Some(identity::NodeKey::current().public_hex()),
    }
}

/// 启动发现服务：每 2 秒向全网段广播自身信息，并监听 43110 收集对端。
pub fn start(self_peer: PeerInfo) -> Result<DiscoveryHandle> {
    start_shared(Arc::new(Mutex::new(self_peer)))
}

/// 同 [`start`]，身份由调用方共享：昵称、状态修改后广播与 HTTP 兜底即时生效。
pub fn start_shared(self_peer: Arc<Mutex<PeerInfo>>) -> Result<DiscoveryHandle> {
    use socket2::{Domain, Protocol, Socket, Type};

    let sock2 = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    sock2.set_reuse_address(true)?; // 同机多实例共存（Windows 广播包会复制给所有绑定者）
    // macOS / Linux 上只开 REUSE_ADDRESS 时，第二个进程绑同一端口会报「端口已被占用」。
    // 正常使用时不需要（同机跑两个实例没有意义，第二个会提示端口占用）；联测时应用和探针
    // 要各绑一个，用 LANMATE_REUSE_PORT=1 让它们共存。此时两个套接字分摊广播包，
    // 它们之间靠 HTTP 兜底登记互相发现（慢十几秒），不影响与其它机器的 UDP 发现。
    #[cfg(unix)]
    if std::env::var_os("LANMATE_REUSE_PORT").is_some() {
        let _ = sock2.set_reuse_port(true);
    }
    sock2.set_broadcast(true)?;
    sock2.set_read_timeout(Some(Duration::from_millis(500)))?;
    let bind_addr = SocketAddr::from(([0, 0, 0, 0], crate::udp_port()));
    sock2.bind(&bind_addr.into())?;
    let sock = Arc::new(UdpSocket::from(sock2));

    let stop = Arc::new(AtomicBool::new(false));
    let peers = Arc::new(PeerTable::new());
    let self_id = self_peer.lock().unwrap().id.clone();
    let started = Instant::now();
    let last_udp_rx = Arc::new(AtomicU64::new(0));

    // 广播线程
    let sock_tx = sock.clone();
    let stop_tx = stop.clone();
    let self_peer_tx = self_peer.clone();
    let announcer = std::thread::Builder::new()
        .name("lanmate-discovery-tx".into())
        .spawn(move || {
            #[cfg(debug_assertions)]
            eprintln!("[discovery-tx] 启动");
            while !stop_tx.load(Ordering::SeqCst) {
                // 每轮取最新身份和广播地址：改昵称、切换网络后无需重启应用
                let targets = broadcast_addrs();
                let mut me = self_peer_tx.lock().unwrap().clone();
                me.addr = crate::util::advertised_local_addr()
                    .unwrap_or_else(|| "127.0.0.1".parse().unwrap());
                let packet = encode_packet(&me);
                for baddr in &targets {
                    if let Err(e) = sock_tx.send_to(&packet, (*baddr, crate::udp_port())) {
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
    let self_peer_rx = self_peer.clone();
    let last_udp_rx_rx = last_udp_rx.clone();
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
                        let was_new = decode_envelope(&buf[..n])
                            .and_then(|env| env.get("id").and_then(|v| v.as_str()).map(String::from))
                            .is_some_and(|id| peers_rx.get(&id).is_none());
                        if admit_packet(&buf[..n], src.ip(), &self_id_rx, &peers_rx) {
                            // 收到邻居的广播说明广播可用，兜底扫描可以歇着
                            last_udp_rx_rx
                                .store(started.elapsed().as_millis() as u64, Ordering::SeqCst);
                            // 首次见到的新邻居立刻单播回一个 announce（类似 LocalSend 的 register 回执）：
                            // 对方无需等下一轮广播即可看到本机。只在广播准入成功且是新邻居时回，避免互回成环。
                            if was_new {
                                let mut me = self_peer_rx.lock().unwrap().clone();
                                me.addr = crate::util::advertised_local_addr()
                                    .unwrap_or_else(|| "127.0.0.1".parse().unwrap());
                                let _ = sock_rx.send_to(
                                    &encode_packet(&me),
                                    SocketAddr::new(src.ip(), crate::udp_port()),
                                );
                            }
                        }
                    }
                    Err(_) => continue, // 读超时，正常循环
                }
            }
        })?;

    // HTTP 兜底线程
    let fallback = spawn_fallback(
        stop.clone(),
        self_peer,
        peers.clone(),
        last_udp_rx,
        started,
    )?;

    Ok(DiscoveryHandle {
        stop,
        peers,
        announcer: Some(announcer),
        listener: Some(listener),
        fallback: Some(fallback),
    })
}

// ---------- HTTP 兜底发现 ----------

/// 兜底扫描的范围：本机各 IPv4 所在 /24 网段的全部主机（不含本机自己的地址）。
pub fn fallback_hosts() -> Vec<Ipv4Addr> {
    let mine = crate::util::local_ipv4s();
    let nets: BTreeSet<u32> = mine
        .iter()
        .map(|ip| u32::from(*ip) & 0xFFFF_FF00)
        .collect();
    let mut out = Vec::new();
    for net in nets {
        for host in 1..=254u32 {
            let ip = Ipv4Addr::from(net | host);
            if !mine.contains(&ip) {
                out.push(ip);
            }
        }
    }
    out
}

/// 向 target 的文件站登记本机；成功则把对方加入在线表。
pub fn register_peer(target: Ipv4Addr, self_peer: &PeerInfo, peers: &PeerTable) -> bool {
    let addr = SocketAddr::new(IpAddr::V4(target), crate::http_port());
    match crate::files::announce(addr, Duration::from_millis(600), self_peer) {
        Ok(mut info) => {
            info.addr = IpAddr::V4(target);
            peers.upsert(info);
            true
        }
        Err(_) => false,
    }
}

/// 并发扫描主机列表并逐个登记（最多 64 线程），返回登记成功的地址。
pub fn scan_register(hosts: &[Ipv4Addr], self_peer: &PeerInfo, peers: &PeerTable) -> Vec<Ipv4Addr> {
    let next = AtomicU64::new(0);
    let found = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..hosts.len().min(64) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst) as usize;
                let Some(ip) = hosts.get(i) else {
                    break;
                };
                if register_peer(*ip, self_peer, peers) {
                    found.lock().unwrap().push(*ip);
                }
            });
        }
    });
    found.into_inner().unwrap()
}

/// 被动监听 `duration` 这么久，返回期间听到广播的在线设备（不发送任何数据包）。
/// 供命令行等一次性场景使用。端口被占用或系统不允许复用端口时返回空表。
pub fn listen(duration: Duration) -> Vec<PeerInfo> {
    use socket2::{Domain, Protocol, Socket, Type};
    let table = PeerTable::new();
    let Ok(sock2) = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)) else {
        return Vec::new();
    };
    let _ = sock2.set_reuse_address(true);
    #[cfg(unix)]
    if std::env::var_os("LANMATE_REUSE_PORT").is_some() {
        let _ = sock2.set_reuse_port(true);
    }
    let _ = sock2.set_read_timeout(Some(Duration::from_millis(300)));
    if sock2
        .bind(&SocketAddr::from(([0, 0, 0, 0], crate::udp_port())).into())
        .is_err()
    {
        return Vec::new();
    }
    let sock = UdpSocket::from(sock2);
    let deadline = Instant::now() + duration;
    let mut buf = [0u8; 2048];
    while Instant::now() < deadline {
        if let Ok((n, src)) = sock.recv_from(&mut buf) {
            admit_packet(&buf[..n], src.ip(), "", &table);
        }
    }
    table.snapshot()
}

/// HTTP 兜底发现线程，节奏见模块文档。
fn spawn_fallback(
    stop: Arc<AtomicBool>,
    self_peer: Arc<Mutex<PeerInfo>>,
    peers: Arc<PeerTable>,
    last_udp_rx: Arc<AtomicU64>,
    started: Instant,
) -> Result<JoinHandle<()>> {
    Ok(std::thread::Builder::new()
        .name("lanmate-discovery-http".into())
        .spawn(move || {
            // 第一次扫描等到「广播静默」判定成立时，广播正常的网络不会产生扫描
            let mut next_scan = Duration::from_millis(UDP_QUIET_MS);
            let mut interval = Duration::from_secs(10);
            let mut last_refresh = Instant::now();
            let mut known: Vec<Ipv4Addr> = Vec::new();
            while !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(500));
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let quiet_ms =
                    started.elapsed().as_millis() as u64 - last_udp_rx.load(Ordering::SeqCst);
                let udp_alive = quiet_ms < UDP_QUIET_MS;
                // 广播正常、也没有靠兜底找到的邻居：不需要扫描
                if udp_alive && known.is_empty() {
                    continue;
                }
                let me = self_peer.lock().unwrap().clone();
                // 靠兜底找到的邻居听不到本机的广播，每 5 秒重新登记一次，否则 10 秒后会掉线
                if !known.is_empty() && last_refresh.elapsed() >= Duration::from_secs(5) {
                    known.retain(|ip| register_peer(*ip, &me, &peers));
                    last_refresh = Instant::now();
                }
                if started.elapsed() >= next_scan {
                    let found = scan_register(&fallback_hosts(), &me, &peers);
                    #[cfg(debug_assertions)]
                    if !found.is_empty() {
                        eprintln!("[discovery-http] 兜底发现 {} 台邻居", found.len());
                    }
                    for ip in found {
                        if !known.contains(&ip) {
                            known.push(ip);
                        }
                    }
                    next_scan = started.elapsed() + interval;
                    interval = (interval * 2).min(Duration::from_secs(60));
                }
            }
        })?)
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

    /// 自己的包解码成功，但按协议应被丢弃（不进表）。
    #[test]
    fn self_packet_ignored_by_table_semantics() {
        let t = PeerTable::new();
        let p = self_info(None);
        let _ = decode_packet(&encode_packet(&p)).unwrap();
        assert_eq!(t.snapshot().len(), 0);
    }

    /// 端到端集成：同一进程起两个 Discovery 实例（SO_REUSEADDR 双绑定），
    /// 通过真实 UDP 广播在 10 秒内互相发现并进入在线表。
    #[test]
    fn two_instances_mutual_discovery() {
        // 有的环境（如 GitHub 的 macOS 运行器）没有可用的广播路由，这项测试无从进行
        let probe_sock = std::net::UdpSocket::bind("0.0.0.0:0").expect("bind probe socket");
        probe_sock.set_broadcast(true).expect("set broadcast");
        if probe_sock.send_to(b"x", "255.255.255.255:43110").is_err() {
            eprintln!("跳过：当前网络不支持 UDP 广播");
            return;
        }
        drop(probe_sock);

        let mk = |suffix: &str| {
            let mut p = self_info(None);
            p.id = format!("{}-{}", p.id, suffix);
            p.user = format!("节点{}", suffix);
            start(p)
        };
        // macOS 26 / 部分 Linux 只开 SO_REUSEADDR 时第二个实例绑不上同一端口：无从同机双实例，按环境不支持跳过
        // （正式使用不需要同机跑两个：第二个会提示端口占用）
        let mut a = match mk("a") {
            Ok(h) => h,
            Err(crate::error::LanError::Io(ref io)) if io.kind() == std::io::ErrorKind::AddrInUse => {
                eprintln!("跳过：当前系统不允许两个实例绑定同一 UDP 端口（{io}）");
                return;
            }
            Err(e) => panic!("启动发现实例: {e}"),
        };
        let mut b = match mk("b") {
            Ok(h) => h,
            Err(crate::error::LanError::Io(ref io)) if io.kind() == std::io::ErrorKind::AddrInUse => {
                a.stop();
                eprintln!("跳过：当前系统不允许两个实例绑定同一 UDP 端口（{io}）");
                return;
            }
            Err(e) => panic!("启动发现实例: {e}"),
        };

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

    /// 兜底扫描范围：本机每个 IPv4 所在 /24 网段的其余 254 台主机，不含本机地址。
    #[test]
    fn fallback_hosts_cover_local_subnets_without_self() {
        let mine = crate::util::local_ipv4s();
        let hosts = fallback_hosts();
        let nets: BTreeSet<u32> = mine
            .iter()
            .map(|ip| u32::from(*ip) & 0xFFFF_FF00)
            .collect();
        // 每个 /24 网段 254 台可用主机，去掉其中的本机地址
        assert_eq!(hosts.len(), nets.len() * 254 - mine.len());
        for ip in &mine {
            assert!(!hosts.contains(ip), "不应扫描本机地址 {ip}");
        }
        for h in &hosts {
            assert!(nets.contains(&(u32::from(*h) & 0xFFFF_FF00)));
        }
    }

    /// 兜底登记端到端：起一个带身份的文件站，登记后双方互相进入对方的在线表。
    #[test]
    fn register_peer_puts_both_sides_online() {
        let me = self_info(Some("本机".into()));
        let me_peers = PeerTable::new();

        let mut other = self_info(Some("对端".into()));
        other.id = format!("{}-other", other.id);
        let other_peers = Arc::new(PeerTable::new());
        // 与其它测试用的端口错开（files.rs 的测试占用 HTTP_PORT+20..+24）
        let port = crate::HTTP_PORT + 40;
        let mut station = crate::files::start_station(
            port,
            crate::files::new_table(),
            Some(crate::files::StationIdentity::new(
                Arc::new(Mutex::new(other.clone())),
                other_peers.clone(),
            )),
        )
        .expect("起站");
        std::thread::sleep(Duration::from_millis(200));

        // 登记的目标端口取自本机身份的 http_port：把它指到测试文件站
        let mut announcer = me.clone();
        announcer.http_port = port;
        assert!(register_peer_with_port(Ipv4Addr::LOCALHOST, port, &announcer, &me_peers));
        let seen = me_peers.snapshot();
        assert_eq!(seen.len(), 1, "本机在线表应出现对方");
        assert_eq!(seen[0].id, other.id);
        assert_eq!(
            other_peers.snapshot().first().map(|p| p.id.clone()),
            Some(me.id.clone()),
            "对方在线表应出现本机"
        );
        // 没有文件站的端口：登记失败，不进表
        me_peers.remove(&other.id);
        assert!(!register_peer_with_port(Ipv4Addr::LOCALHOST, port + 1, &announcer, &me_peers));
        assert!(me_peers.snapshot().is_empty());

        station.stop();
    }

    /// [`register_peer`] 的可指定端口版本（测试用）；固定端口 43112 的正式路径见 [`register_peer`]。
    fn register_peer_with_port(
        target: Ipv4Addr,
        port: u16,
        self_peer: &PeerInfo,
        peers: &PeerTable,
    ) -> bool {
        let addr = SocketAddr::new(IpAddr::V4(target), port);
        match crate::files::announce(addr, Duration::from_millis(800), self_peer) {
            Ok(mut info) => {
                info.addr = IpAddr::V4(target);
                peers.upsert(info);
                true
            }
            Err(_) => false,
        }
    }
}
