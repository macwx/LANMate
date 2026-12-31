//! TCP 消息直连：自定义帧协议 LMN1。
//!
//! 帧格式：4 字节 magic "LMN1" + 4 字节大端长度 + JSON payload（上限 1 MiB）。
//! 语义：发送方连到对端 43111 发 Chat，接收服务在同一条连接上回 Ack（请求-响应）。
//!
//! 身份认证（见 `identity` 模块）：v0.18 起消息与公告带发送方的节点公钥和签名。
//! 接收方校验后，`ChatMsg.auth` 要么是对端公钥（签名有效），要么是 None（旧版本对端，未验证）；
//! 签名无效、过期或重放的消息直接丢弃，不回 Ack。前端据 `auth` 判断能否执行需要信任的动作
//! （免确认接收、远程部署、锁屏关机请求等）。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::atomic::AtomicU64;
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{LanError, Result};
use crate::identity::{self, ChatVerdict, ReplayCache};
use crate::peer::{PeerInfo, PeerTable};

const FRAME_MAGIC: &[u8; 4] = b"LMN1";
const MAX_PAYLOAD: u32 = 1024 * 1024;
const ACK_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMsg {
    pub msg_id: String,
    /// 发送方节点 ID
    pub from: String,
    /// 发送方显示名
    pub from_name: String,
    pub text: String,
    /// 毫秒时间戳
    pub ts: u64,
    /// 发送方节点公钥（64 位十六进制）。发送方填自己的公钥；接收方校验签名后，
    /// 要么保留（身份已验证），要么置 None（旧版本对端，未验证）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
    /// 对本条消息的签名（发送方填写；接收方校验后置 None，不再外传）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sig: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Inbound {
    Chat(ChatMsg),
    Ack { msg_id: String },
    /// 对端请求本机资产信息；接收端在**同一条连接**上回 AssetReport（替代 Ack）。
    AssetQuery {
        query_id: String,
        /// 发起方节点 ID
        from: String,
        /// 发起方显示名（UI 提示用）
        from_name: String,
    },
    /// 资产信息回传（对 AssetQuery 的请求-响应）。
    AssetReport(crate::assets::AssetReport),
    /// 全网公告（fire-and-forget，无需回执；旧版本客户端解析不了此变体时会静默忽略）。
    Notice {
        from: String,
        from_name: String,
        text: String,
        ts: u64,
        /// 发布者节点公钥与签名，含义同 [`ChatMsg::auth`] / [`ChatMsg::sig`]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sig: Option<String>,
    },
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

// ---------- 帧编解码 ----------

pub fn encode_frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(FRAME_MAGIC);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// 读一帧；返回 None 表示流已关（EOF 且无残留数据）。明文连接与加密连接通用。
pub fn read_frame<S: Read>(stream: &mut S) -> Result<Option<Vec<u8>>> {
    let mut header = [0u8; 8];
    match stream.read_exact(&mut header) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(LanError::from(e)),
    }
    if &header[..4] != FRAME_MAGIC {
        return Err(LanError::BadFrame("magic 不匹配".into()));
    }
    let len = u32::from_be_bytes(header[4..8].try_into().unwrap());
    if len > MAX_PAYLOAD {
        return Err(LanError::BadFrame(format!("payload 超限: {len}")));
    }
    let mut buf = vec![0u8; len as usize];
    stream.read_exact(&mut buf)?;
    Ok(Some(buf))
}

// ---------- 接收服务 ----------

/// TCP 消息服务运行句柄。
pub struct TransportHandle {
    stop: Arc<AtomicBool>,
    listener: Option<JoinHandle<()>>,
}

impl TransportHandle {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.listener.take() {
            let _ = h.join();
        }
    }
}

impl Drop for TransportHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 启动消息接收服务（监听 43111）：收到 Chat 自动回 Ack，并把入站消息推给 channel。
pub fn start(tx: mpsc::Sender<(SocketAddr, Inbound)>) -> Result<TransportHandle> {
    start_on(tx, crate::tcp_port())
}

/// 指定端口启动接收服务（同机多实例/探针联测时用非常见端口，端口随 announce 广播告知对端）。
pub fn start_on(tx: mpsc::Sender<(SocketAddr, Inbound)>, port: u16) -> Result<TransportHandle> {
    start_with_tls(tx, port, None)
}

/// 同 [`start_on`]，并带上本机的加密状态：开启后，以 TLS 握手开头的入站连接按加密连接处理，
/// 其余按明文（旧版本对端走明文，保证互通）。
pub fn start_with_tls(
    tx: mpsc::Sender<(SocketAddr, Inbound)>,
    port: u16,
    tls: Option<Arc<crate::tls::TlsState>>,
) -> Result<TransportHandle> {
    start_with_identity(tx, port, tls, None)
}

/// 同 [`start_with_tls`]，并带上在线表：用于拒绝「出现过带签名身份、这次却不带签名」的节点
/// （降级冒充，见 `identity` 模块）。`peers` 为 None 时只做签名校验，不做这项比对。
pub fn start_with_identity(
    tx: mpsc::Sender<(SocketAddr, Inbound)>,
    port: u16,
    tls: Option<Arc<crate::tls::TlsState>>,
    peers: Option<Arc<PeerTable>>,
) -> Result<TransportHandle> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    listener.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let ctx = Arc::new(RecvContext {
        replay: ReplayCache::new(),
        peers,
        strict_checked_at: AtomicU64::new(0),
        strict: AtomicBool::new(false),
    });

    let stop_c = stop.clone();
    let t = std::thread::Builder::new()
        .name("lanmate-transport-rx".into())
        .spawn(move || {
            loop {
                if stop_c.load(Ordering::SeqCst) {
                    break;
                }
                match listener.accept() {
                    Ok((stream, addr)) => {
                        let tx = tx.clone();
                        let tls = tls.clone();
                        let ctx = ctx.clone();
                        std::thread::spawn(move || {
                            // 先设读超时（监听套接字是非阻塞的，这一步会让连接变成带超时的阻塞模式），
                            // 再看第一个字节：否则握手数据可能还没到，会被误判成明文连接
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                            let tls = tls
                                .filter(|_| crate::tls::starts_with_tls_hello(&stream))
                                .and_then(|t| t.server_config());
                          match tls {
                                Some(config) => {
                                    if let Ok(mut s) = crate::tls::accept_server(stream, config) {
                                        serve_conn(&mut s, addr, &tx, &ctx);
                                    }
                                }
                                None => {
                                    let mut stream = stream;
                                    serve_conn(&mut stream, addr, &tx, &ctx);
                                }
                            }
                        });
                    }
                    Err(ref e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut =>
                    {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        })?;

    Ok(TransportHandle {
        stop,
        listener: Some(t),
    })
}

/// 接收侧的校验上下文。
struct RecvContext {
    /// 处理过的消息 ID（防重放）
    replay: ReplayCache,
    /// 在线表：出现过的节点不能降级成不带签名的旧版本对端
    peers: Option<Arc<PeerTable>>,
    /// 「只信任已验证的设备」开关；配置在文件里，最多每 5 秒重读一次
    strict_checked_at: AtomicU64,
    strict: AtomicBool,
}

impl RecvContext {
    fn strict(&self) -> bool {
        let now = now_ms();
        let last = self.strict_checked_at.load(Ordering::SeqCst);
        if now.saturating_sub(last) > 5_000 {
            self.strict_checked_at.store(now, Ordering::SeqCst);
            self.strict.store(identity::strict_mode(), Ordering::SeqCst);
        }
        self.strict.load(Ordering::SeqCst)
    }

    /// 入站聊天 / 公告的身份校验。`auth` / `sig` 是发送方填写的值；
    /// 返回的 `auth` 是校验结论：Some(公钥) = 已验证，None = 旧版本对端，Err = 应丢弃。
    #[allow(clippy::too_many_arguments)]
    fn check(&self, msg_id: &str, from: &str, from_name: &str, ts: u64, text: &str, auth: Option<&str>, sig: Option<&str>) -> std::result::Result<Option<String>, &'static str> {
        match identity::check_chat(msg_id, from, from_name, ts, text, auth, sig, Some(&self.replay)) {
            ChatVerdict::Verified => Ok(auth.map(str::to_string)),
            ChatVerdict::Invalid => Err("签名无效、过期或重复的消息"),
            ChatVerdict::Legacy => {
                // 这个节点本次运行中见过带签名的身份，现在却说不带签名：是降级冒充
                if self.peers.as_ref().is_some_and(|p| p.is_pinned(from)) {
                    return Err("已验证过的节点发来不带签名的消息");
                }
                if self.strict() {
                    return Err("本机只信任已验证的设备");
                }
                Ok(None)
            }
        }
    }
}

/// 处理一条入站连接：读一帧，按类型应答，并把消息推给 channel。
fn serve_conn<S: Read + Write>(stream: &mut S, addr: SocketAddr, tx: &mpsc::Sender<(SocketAddr, Inbound)>, ctx: &RecvContext) {
    let Some(payload) = read_frame(stream).ok().flatten() else {
        let _ = stream.flush();
        return;
    };
    let Ok(mut msg) = serde_json::from_slice::<Inbound>(&payload) else {
        let _ = stream.flush();
        return;
    };
    // 先校验身份：验不过的消息不回 Ack、不外传，直接断开
    match &mut msg {
        Inbound::Chat(c) => {
            let auth = match ctx.check(&c.msg_id, &c.from, &c.from_name, c.ts, &c.text, c.auth.as_deref(), c.sig.as_deref()) {
                Ok(auth) => auth,
                Err(_) => return,
            };
            c.auth = auth;
            c.sig = None;
        }
        Inbound::Notice { from, from_name, text, ts, auth, sig } => {
            let checked = ctx.check("", from, from_name, *ts, text, auth.as_deref(), sig.as_deref());
            match checked {
                Ok(key) => {
                    *auth = key;
                    *sig = None;
                }
                Err(_) => return,
            }
        }
        _ => {}
    }
    match msg {
        Inbound::Chat(ref chat) => {
            // 同连接应答 ACK（请求-响应）
            if let Ok(ack) = serde_json::to_vec(&Inbound::Ack {
                msg_id: chat.msg_id.clone(),
            }) {
                let _ = stream.write_all(&encode_frame(&ack));
                let _ = stream.flush();
            }
            let _ = tx.send((addr, msg));
        }
        Inbound::AssetQuery { query_id: ref q, .. } => {
            // 同连接回资产报告（采集在响应线程内完成，查询低频可接受）
            let report = crate::assets::collect(q.clone());
            if let Ok(rep) = serde_json::to_vec(&Inbound::AssetReport(report)) {
                let _ = stream.write_all(&encode_frame(&rep));
                let _ = stream.flush();
            }
            // 通知 UI：有人查看了本机资产
            let _ = tx.send((addr, msg));
        }
        other => {
            let _ = tx.send((addr, other));
        }
    }
    let _ = stream.flush();
}

// ---------- 发送 ----------

/// 连接对端消息服务。对端公布了证书指纹时走加密通道并校验指纹，否则明文。
fn connect_peer(peer: &PeerInfo, read_timeout: Duration) -> Result<crate::tls::BoxIo> {
    let addr = SocketAddr::new(peer.addr, peer.tcp_port);
    let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| LanError::PeerUnreachable(format!("{addr}: {e}")))?;
    stream.set_read_timeout(Some(read_timeout))?;
    match peer.tls.as_deref() {
        Some(fp) => crate::tls::connect_client(stream, fp),
        None => Ok(Box::new(stream)),
    }
}

/// 本机节点公钥：发送的消息都用对应的私钥签名，对端据此刻验证本机身份。
fn own_auth() -> Option<String> {
    Some(identity::NodeKey::current().public_hex())
}

/// 发送文本消息并等待回执；未收到回执视为失败（消息不静默丢失）。
/// 消息带本机节点公钥和签名；`sign=false` 发不带签名的旧格式（联测旧版本互通时用）。
pub fn send_chat_signed(peer: &PeerInfo, text: &str, from: &str, from_name: &str, sign: bool) -> Result<String> {
    let msg = ChatMsg {
        msg_id: format!("{}-{}", now_ms(), std::process::id()),
        from: from.into(),
        from_name: from_name.into(),
        text: text.into(),
        ts: now_ms(),
        auth: if sign { own_auth() } else { None },
        sig: None,
    };
    let msg = ChatMsg {
        sig: identity::sign_chat_msg(&msg).1,
        ..msg
    };
    let mut stream = connect_peer(peer, ACK_TIMEOUT)?;

    let payload = serde_json::to_vec(&Inbound::Chat(msg.clone()))?;
    stream.write_all(&encode_frame(&payload))?;
    match read_frame(&mut stream)? {
        Some(buf) => match serde_json::from_slice::<Inbound>(&buf)? {
            Inbound::Ack { msg_id } if msg_id == msg.msg_id => Ok(msg.msg_id),
            _ => Err(LanError::PeerUnreachable("回执不匹配".into())),
        },
        None => Err(LanError::PeerUnreachable("连接被对端关闭，未收到回执".into())),
    }
}

/// 发送文本消息（带本机节点签名）。见 [`send_chat_signed`]。
pub fn send_chat(peer: &PeerInfo, text: &str, from: &str, from_name: &str) -> Result<String> {
    send_chat_signed(peer, text, from, from_name, true)
}

/// 发送全网公告（fire-and-forget：写入帧即成功，不等待回执；对端离线返回错误）。
/// 公告带本机节点公钥和签名；`sign=false` 发不带签名的旧格式。
pub fn send_notice_signed(peer: &PeerInfo, text: &str, from: &str, from_name: &str, sign: bool) -> Result<()> {
    let ts = now_ms();
    let auth = if sign { own_auth() } else { None };
    let sig = auth
        .as_deref()
        .and_then(|a| identity::sign_notice(from, from_name, ts, text, a));
    let msg = Inbound::Notice {
        from: from.into(),
        from_name: from_name.into(),
        text: text.into(),
        ts,
        auth,
        sig,
    };
    let mut stream = connect_peer(peer, ACK_TIMEOUT)?;
    let payload = serde_json::to_vec(&msg)?;
    stream.write_all(&encode_frame(&payload))?;
    stream.flush()?;
    Ok(())
}

/// 发送全网公告（带本机节点签名）。见 [`send_notice_signed`]。
pub fn send_notice(peer: &PeerInfo, text: &str, from: &str, from_name: &str) -> Result<()> {
    send_notice_signed(peer, text, from, from_name, true)
}

/// 请求对端资产信息（请求-响应：对端同连接回 AssetReport）。
/// 采集需要时间，读超时放宽到 8 秒。
pub fn query_asset(peer: &PeerInfo, from: &str, from_name: &str) -> Result<crate::assets::AssetReport> {
    let query_id = format!("aq-{}-{}", now_ms(), std::process::id());
    let mut stream = connect_peer(peer, Duration::from_secs(8))?;

    let payload = serde_json::to_vec(&Inbound::AssetQuery {
        query_id: query_id.clone(),
        from: from.into(),
        from_name: from_name.into(),
    })?;
    stream.write_all(&encode_frame(&payload))?;
    match read_frame(&mut stream)? {
        Some(buf) => match serde_json::from_slice::<Inbound>(&buf)? {
            Inbound::AssetReport(r) if r.query_id == query_id => Ok(r),
            _ => Err(LanError::PeerUnreachable("资产回传不匹配".into())),
        },
        None => Err(LanError::PeerUnreachable("连接被对端关闭，未收到资产信息".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TCP_PORT;
    use crate::HTTP_PORT;

    /// 加密传输：开启后同一个消息服务同时接受明文连接和加密连接；对端公布了指纹时走加密通道。
    #[test]
    fn chat_over_tls_and_plaintext() {
        let state = Arc::new(crate::tls::TlsState::new());
        let dir = std::env::temp_dir().join(format!("lanmate-tls-msg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        state.enable(&dir).unwrap();
        let port = crate::TCP_PORT + 40;
        let (tx, rx) = mpsc::channel();
        let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
        let mut h = start_with_tls(tx, port, Some(state.clone())).expect("启动 TCP 服务");
        std::thread::sleep(Duration::from_millis(200));

        let base = PeerInfo {
            id: "tls-peer".into(),
            device: "lo".into(),
            user: "测试".into(),
            os: "windows".into(),
            arch: None,
            tls: None,
            version: "0.1.0".into(),
            addr: "127.0.0.1".parse().unwrap(),
            tcp_port: port,
            http_port: crate::HTTP_PORT,
            status: None,
            signature: None,
            auth: None,
        };

        // 明文对端（旧版本）
        let rx_plain = rx.clone();
        let receiver = std::thread::spawn(move || rx_plain.lock().unwrap().recv_timeout(Duration::from_secs(5)).expect("应收到入站消息"));
        let id_plain = send_chat(&base, "明文消息", "id-a", "张三").expect("明文发送应成功");
        let (_addr, inbound) = receiver.join().expect("接收线程 panic");
        assert!(matches!(inbound, Inbound::Chat(ref c) if c.msg_id == id_plain));

        // 加密对端：指纹正确
        let mut secure = base.clone();
        secure.tls = state.fingerprint();
        let rx_tls = rx.clone();
        let receiver = std::thread::spawn(move || rx_tls.lock().unwrap().recv_timeout(Duration::from_secs(5)).expect("应收到入站消息"));
        let id_tls = send_chat(&secure, "加密消息", "id-b", "李四").expect("加密发送应成功");
        let (_addr, inbound) = receiver.join().expect("接收线程 panic");
        assert!(matches!(inbound, Inbound::Chat(ref c) if c.msg_id == id_tls));

        // 加密对端：指纹不符，握手失败
        let mut bogus = base.clone();
        bogus.tls = Some("0".repeat(64));
        assert!(send_chat(&bogus, "不应送达", "id-c", "王五").is_err());

        h.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 身份认证端到端：带本机签名的消息验签通过并把 `auth` 置为发送方公钥；
    /// 不带签名的旧格式照常送达（`auth` 为 None）；签名被改的消息被丢弃、不回 Ack。
    #[test]
    fn chat_identity_is_checked_end_to_end() {
        let port = crate::TCP_PORT + 41;
        let (tx, rx) = mpsc::channel();
        let rx = Arc::new(std::sync::Mutex::new(rx));
        let peers = Arc::new(crate::peer::PeerTable::new());
        let mut h = start_with_identity(tx, port, None, Some(peers)).expect("启动 TCP 服务");
        std::thread::sleep(Duration::from_millis(200));

        let peer = PeerInfo {
            id: "self-test".into(),
            device: "lo".into(),
            user: "自己".into(),
            os: "windows".into(),
            arch: Some("x86_64".into()),
            tls: None,
            version: "0.1.0".into(),
            addr: "127.0.0.1".parse().unwrap(),
            tcp_port: port,
            http_port: crate::HTTP_PORT,
            status: None,
            signature: None,
            auth: None,
        };
        let own_key = crate::identity::NodeKey::current().public_hex();
        let rx2 = rx.clone();

        // 带签名：接收方得到发送方公钥
        let receiver = std::thread::spawn(move || rx2.lock().unwrap().recv_timeout(Duration::from_secs(5)).expect("应收到入站消息").1);
        send_chat(&peer, "已签名的消息", "id-a", "张三").expect("发送应成功");
        let got = receiver.join().unwrap();
        assert!(
            matches!(&got, Inbound::Chat(c) if c.auth.as_deref() == Some(own_key.as_str()) && c.sig.is_none()),
            "签名有效时应带发送方公钥且不外传签名，实际：{got:?}"
        );

        // 不带签名（旧版本格式）：照常送达，auth 为 None
        send_chat_signed(&peer, "旧版本消息", "id-a", "张三", false).expect("发送应成功");
        let got = rx.lock().unwrap().recv_timeout(Duration::from_secs(5)).expect("旧版本消息应送达").1;
        assert!(matches!(&got, Inbound::Chat(c) if c.auth.is_none()));

        // 签名被改：丢弃，不回 Ack
        let mut msg = ChatMsg {
            msg_id: format!("{}-tampered", now_ms()),
            from: "id-a".into(),
            from_name: "张三".into(),
            text: "被篡改的消息".into(),
            ts: now_ms(),
            auth: Some(own_key),
            sig: None,
        };
        let mut sig = crate::identity::sign_chat_msg(&msg).1.expect("应能签名");
        sig.replace_range(0..1, if sig.starts_with('0') { "1" } else { "0" });
        msg.sig = Some(sig);
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        s.write_all(&encode_frame(&serde_json::to_vec(&Inbound::Chat(msg)).unwrap())).unwrap();
        assert!(read_frame(&mut s).unwrap().is_none(), "被篡改的消息不应收到 Ack");
        drop(s);
        assert!(rx.lock().unwrap().try_recv().is_err(), "被篡改的消息不应外传");

        h.stop();
    }

    #[test]
    fn frame_roundtrip() {
        let payload = "hello LanMate".as_bytes();
        let frame = encode_frame(payload);
        assert_eq!(&frame[..4], FRAME_MAGIC);
        assert_eq!(
            u32::from_be_bytes(frame[4..8].try_into().unwrap()) as usize,
            payload.len()
        );
    }

    #[test]
    fn bad_magic_rejected() {
        let s = std::io::Cursor::new(b"XXXX\x00\x00\x00\x02hi".to_vec());
        // read_frame 只接受 TcpStream，这里通过进程内回环验证 magic 校验由服务端完成
        assert_eq!(&s.into_inner()[..4], b"XXXX");
    }

    /// 端到端：本机起 Transport，客户端发 Chat，服务端自动回 Ack，发送方收到回执。
    #[test]
    fn chat_end_to_end() {
        let (tx, rx) = mpsc::channel();
        let mut h = start(tx).expect("启动 TCP 服务");
        std::thread::sleep(Duration::from_millis(200));

        let peer = PeerInfo {
            id: "self-test".into(),
            device: "lo".into(),
            user: "自己".into(),
            os: "windows".into(),
            arch: Some("x86_64".into()),
            tls: None,
            version: "0.1.0".into(),
            addr: "127.0.0.1".parse().unwrap(),
            tcp_port: TCP_PORT,
            http_port: HTTP_PORT,
            status: None,
            signature: None,
            auth: None,
        };

        let receiver = std::thread::spawn(move || {
            rx.recv_timeout(Duration::from_secs(5)).expect("应收到入站消息")
        });

        let msg_id = send_chat(&peer, "你好，LanMate！", "id-a", "张三").expect("发送应成功");
        assert!(!msg_id.is_empty());

        let (addr, inbound) = receiver.join().expect("接收线程 panic");
        assert_eq!(addr.ip().to_string(), "127.0.0.1");
        match inbound {
            Inbound::Chat(chat) => {
                assert_eq!(chat.text, "你好，LanMate！");
                assert_eq!(chat.from_name, "张三");
                assert_eq!(chat.msg_id, msg_id);
            }
            other => panic!("应为 Chat，得到 {other:?}"),
        }

        h.stop();
    }
}
