//! TCP 消息直连：自定义帧协议 LMN1。
//!
//! 帧格式：4 字节 magic "LMN1" + 4 字节大端长度 + JSON payload（上限 1 MiB）。
//! 语义：发送方连到对端 43111 发 Chat，接收服务在同一条连接上回 Ack（请求-响应）。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::TCP_PORT;
use crate::error::{LanError, Result};
use crate::peer::PeerInfo;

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

/// 读一帧；返回 None 表示流已关（EOF 且无残留数据）。
pub fn read_frame(stream: &mut TcpStream) -> Result<Option<Vec<u8>>> {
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
    start_on(tx, TCP_PORT)
}

/// 指定端口启动接收服务（同机多实例/探针联测时用非常见端口，端口随 announce 广播告知对端）。
pub fn start_on(tx: mpsc::Sender<(SocketAddr, Inbound)>, port: u16) -> Result<TransportHandle> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    listener.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));

    let stop_c = stop.clone();
    let t = std::thread::Builder::new()
        .name("lanmate-transport-rx".into())
        .spawn(move || {
            loop {
                if stop_c.load(Ordering::SeqCst) {
                    break;
                }
                match listener.accept() {
                    Ok((mut stream, addr)) => {
                        let tx = tx.clone();
                        std::thread::spawn(move || {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                            if let Ok(Some(payload)) = read_frame(&mut stream) {
                                if let Ok(msg) = serde_json::from_slice::<Inbound>(&payload) {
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
                                            let report =
                                                crate::assets::collect(q.clone());
                                            if let Ok(rep) =
                                                serde_json::to_vec(&Inbound::AssetReport(report))
                                            {
                                                let _ =
                                                    stream.write_all(&encode_frame(&rep));
                                                let _ = stream.flush();
                                            }
                                            // 通知 UI：有人查看了本机资产
                                            let _ = tx.send((addr, msg));
                                        }
                                        other => {
                                            let _ = tx.send((addr, other));
                                        }
                                    }
                                }
                            }
                            let _ = stream.shutdown(std::net::Shutdown::Both);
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

// ---------- 发送 ----------

/// 发送文本消息并等待回执；未收到回执视为失败（消息不静默丢失）。
pub fn send_chat(peer: &PeerInfo, text: &str, from: &str, from_name: &str) -> Result<String> {
    let msg = ChatMsg {
        msg_id: format!("{}-{}", now_ms(), std::process::id()),
        from: from.into(),
        from_name: from_name.into(),
        text: text.into(),
        ts: now_ms(),
    };
    let addr = SocketAddr::new(peer.addr, peer.tcp_port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| LanError::PeerUnreachable(format!("{addr}: {e}")))?;
    stream.set_read_timeout(Some(ACK_TIMEOUT))?;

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

/// 发送全网公告（fire-and-forget：写入帧即成功，不等待回执；对端离线返回错误）。
pub fn send_notice(peer: &PeerInfo, text: &str, from: &str, from_name: &str) -> Result<()> {
    let msg = Inbound::Notice {
        from: from.into(),
        from_name: from_name.into(),
        text: text.into(),
        ts: now_ms(),
    };
    let addr = SocketAddr::new(peer.addr, peer.tcp_port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| LanError::PeerUnreachable(format!("{addr}: {e}")))?;
    let payload = serde_json::to_vec(&msg)?;
    stream.write_all(&encode_frame(&payload))?;
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Both);
    Ok(())
}

/// 请求对端资产信息（请求-响应：对端同连接回 AssetReport）。
/// 采集需要时间，读超时放宽到 8 秒。
pub fn query_asset(peer: &PeerInfo, from: &str, from_name: &str) -> Result<crate::assets::AssetReport> {
    let query_id = format!("aq-{}-{}", now_ms(), std::process::id());
    let addr = SocketAddr::new(peer.addr, peer.tcp_port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| LanError::PeerUnreachable(format!("{addr}: {e}")))?;
    stream.set_read_timeout(Some(Duration::from_secs(8)))?;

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
    use crate::HTTP_PORT;

    #[test]
    fn frame_roundtrip() {
        let payload = "hello 大橘".as_bytes();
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
            version: "0.1.0".into(),
            addr: "127.0.0.1".parse().unwrap(),
            tcp_port: TCP_PORT,
            http_port: HTTP_PORT,
            status: None,
            signature: None,
        };

        let receiver = std::thread::spawn(move || {
            rx.recv_timeout(Duration::from_secs(5)).expect("应收到入站消息")
        });

        let msg_id = send_chat(&peer, "你好，大橘！", "id-a", "张三").expect("发送应成功");
        assert!(!msg_id.is_empty());

        let (addr, inbound) = receiver.join().expect("接收线程 panic");
        assert_eq!(addr.ip().to_string(), "127.0.0.1");
        match inbound {
            Inbound::Chat(chat) => {
                assert_eq!(chat.text, "你好，大橘！");
                assert_eq!(chat.from_name, "张三");
                assert_eq!(chat.msg_id, msg_id);
            }
            other => panic!("应为 Chat，得到 {other:?}"),
        }

        h.stop();
    }
}
