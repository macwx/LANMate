//! HTTP 文件站：接收方主动拉取（拉取即确认），支持 Range 断点续传。
//!
//! 路由：
//! - GET /list        → 在架文件列表 JSON（不含本地路径）
//! - GET /file/{id}   → 下载文件，支持 `Range: bytes=S-` / `bytes=S-E`
//! - GET /info        → 本机身份 JSON（供兜底发现识别对方是不是蓝莓特）
//! - POST /announce   → 登记对端（请求体为对端身份 JSON），响应为本机身份。
//!                      广播不通时，双方靠这一个请求互相进入在线表。

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{LanError, Result};
use crate::peer::PeerInfo;
use crate::peer::PeerTable;

/// 一个在架共享文件（对端可见的元数据，绝不暴露本地路径）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileOffer {
    pub id: String,
    pub name: String,
    pub size: u64,
    /// 服务端本地路径（只在本机内部使用；/list 与 /file 响应中不返回）
    #[serde(skip_serializing, default)]
    pub path: PathBuf,
}

/// 在架表：id -> offer。线程安全。
pub type OfferTable = Arc<RwLock<BTreeMap<String, FileOffer>>>;

pub fn new_table() -> OfferTable {
    Arc::new(RwLock::new(BTreeMap::new()))
}

// ---------- 百分号编解码 ----------

pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------- 服务端 ----------

/// 文件站运行句柄。
pub struct StationHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl StationHandle {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for StationHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 文件站对外提供的身份信息：`/info` 返回本机身份，`/announce` 把对端登记进在线表。
#[derive(Clone)]
pub struct StationIdentity {
    /// 本机身份（昵称、状态等修改后即时生效，不必重启）
    pub self_peer: Arc<Mutex<PeerInfo>>,
    pub peers: Arc<PeerTable>,
}

impl StationIdentity {
    /// 对外披露的本机身份：地址由对端按连接来源记录，文件站端口填实际监听端口。
    fn info(&self, port: u16) -> PeerInfo {
        let mut me = self.self_peer.lock().unwrap().clone();
        me.addr = IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED);
        me.http_port = port;
        me
    }
}

/// 启动 HTTP 文件站（监听 0.0.0.0:port）。`identity` 为 None 时不提供 /info 与 /announce。
pub fn start_station(port: u16, offers: OfferTable, identity: Option<StationIdentity>) -> Result<StationHandle> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    listener.set_nonblocking(true)?;
    let actual_port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));

    let stop_c = stop.clone();
    let t = std::thread::Builder::new()
        .name("lanmate-filestation".into())
        .spawn(move || loop {
            if stop_c.load(Ordering::SeqCst) {
                break;
            }
            match listener.accept() {
                Ok((stream, peer)) => {
                    let offers = offers.clone();
                    let identity = identity.clone();
                    std::thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                        let _ = handle_conn(stream, peer.ip(), actual_port, &offers, identity.as_ref());
                    });
                }
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        })?;

    Ok(StationHandle {
        stop,
        thread: Some(t),
    })
}

struct HttpRequest {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    /// 请求体（目前只有 POST /announce 的 JSON，上限 32 KiB）
    body: Vec<u8>,
}

const MAX_REQUEST_BODY: usize = 32 * 1024;

fn read_request(stream: &mut TcpStream) -> Result<HttpRequest> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    let end = b"\r\n\r\n";
    let head_end = loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(LanError::BadFrame("连接提前关闭".into()));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == end) {
            break pos;
        }
        if buf.len() > 16 * 1024 {
            return Err(LanError::BadFrame("请求头过大".into()));
        }
    };
    let text = String::from_utf8_lossy(&buf[..head_end]);
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    // 请求体可能随请求头同批到达，也可能要再读：按 Content-Length 补齐
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    if content_len > MAX_REQUEST_BODY {
        return Err(LanError::BadFrame("请求体过大".into()));
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < content_len {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(LanError::BadFrame("请求体未读完即断开".into()));
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_len);
    Ok(HttpRequest {
        method,
        path,
        headers,
        body,
    })
}

fn parse_range(header: &str, size: u64) -> std::result::Result<(u64, u64), &'static str> {
    // 支持 bytes=S- 与 bytes=S-E
    let spec = header
        .strip_prefix("bytes=")
        .ok_or("仅支持 bytes 单位")?;
    let (s, e) = spec.split_once('-').ok_or("Range 格式错误")?;
    let start: u64 = s.trim().parse().map_err(|_| "Range 起始非法")?;
    if start >= size {
        return Err("起始超出文件大小");
    }
    let end = if e.trim().is_empty() {
        size - 1
    } else {
        let end: u64 = e.trim().parse().map_err(|_| "Range 结束非法")?;
        end.min(size - 1)
    };
    Ok((start, end))
}

fn http_error(stream: &mut TcpStream, code: u16, msg: &str, extra: Option<String>) -> std::io::Result<()> {
    let reason = match code {
        404 => "Not Found",
        410 => "Gone",
        416 => "Range Not Satisfiable",
        405 => "Method Not Allowed",
        _ => "Bad Request",
    };
    let mut resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n",
        msg.len()
    );
    if let Some(e) = extra {
        resp.push_str(&e);
    }
    resp.push_str("Connection: close\r\n\r\n");
    stream.write_all(resp.as_bytes())?;
    stream.write_all(msg.as_bytes())
}

fn json_response(stream: &mut TcpStream, value: &PeerInfo) -> Result<()> {
    let body = serde_json::to_vec(value)?;
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&body)?;
    Ok(())
}

fn handle_conn(
    mut stream: TcpStream,
    src: IpAddr,
    port: u16,
    offers: &OfferTable,
    identity: Option<&StationIdentity>,
) -> Result<()> {
    let req = match read_request(&mut stream) {
        Ok(r) => r,
        Err(_) => return Ok(()), // 对端主动断开等，静默
    };
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/list") => {
            let list: Vec<FileOffer> = offers.read().unwrap().values().cloned().collect();
            let body = serde_json::to_vec(&list)?;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes())?;
            stream.write_all(&body)?;
        }
        ("GET", "/info") if identity.is_some() => {
            json_response(&mut stream, &identity.unwrap().info(port))?;
        }
        ("POST", "/announce") if identity.is_some() => {
            let id = identity.unwrap();
            let Ok(mut peer) = serde_json::from_slice::<PeerInfo>(&req.body) else {
                return http_error(&mut stream, 400, "登记报文无法解析", None).map_err(LanError::from);
            };
            // 自己（多网卡回环扫描到自己）不进在线表；地址以连接来源为准，防多网卡错配
            if peer.id != id.self_peer.lock().unwrap().id {
                peer.addr = src;
                id.peers.upsert(peer);
            }
            json_response(&mut stream, &id.info(port))?;
        }
        ("GET", p) if p.starts_with("/file/") => {
            let id = percent_decode(p.trim_start_matches("/file/"));
            let offer = offers.read().unwrap().get(&id).cloned();
            let Some(offer) = offer else {
                return http_error(&mut stream, 404, "文件不存在或已下架", None)
                    .map_err(LanError::from);
            };
            serve_file(&mut stream, &offer, req.headers.get("range").map(|s| s.as_str()))?;
        }
        (_, "/list") => {
            http_error(&mut stream, 405, "仅支持 GET", None)?;
        }
        (_, p) if p.starts_with("/file/") => {
            http_error(&mut stream, 405, "仅支持 GET", None)?;
        }
        _ => http_error(&mut stream, 404, "未知路径", None)?,
    }
    Ok(())
}

fn serve_file(stream: &mut TcpStream, offer: &FileOffer, range: Option<&str>) -> Result<()> {
    // 源文件打不开（被移动/删除）时回规范 410，而不是裸断连——
    // 否则客户端只会看到"响应头未完成即断开"这种不知所云的错误
    let mut file = match std::fs::File::open(&offer.path) {
        Ok(f) => f,
        Err(_) => {
            return http_error(
                stream,
                410,
                "文件已不可用（共享方本地文件已被移动或删除）",
                None,
            )
            .map_err(LanError::from);
        }
    };
    let size = offer.size;
    let (status, start, end) = match range {
        Some(r) => match parse_range(r, size) {
            Ok((s, e)) => ("206 Partial Content", s, e),
            Err(msg) => {
                let extra = format!("Content-Range: bytes */{size}\r\n");
                return http_error(stream, 416, msg, Some(extra)).map_err(LanError::from);
            }
        },
        None => ("200 OK", 0, size - 1),
    };
    let content_len = end - start + 1;
    use std::io::Seek;
    if start > 0 {
        file.seek(std::io::SeekFrom::Start(start))?;
    }

    let disposition = format!(
        "attachment; filename*=UTF-8''{}",
        percent_encode(&offer.name)
    );
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Length: {content_len}\r\nAccept-Ranges: bytes\r\nContent-Disposition: {disposition}\r\nConnection: close\r\n"
    );
    if status.starts_with("206") {
        head.push_str(&format!("Content-Range: bytes {start}-{end}/{size}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;

    let mut remaining = content_len;
    let mut buf = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = file.read(&mut buf[..want])?;
        if n == 0 {
            break; // 文件被外部截断等情况
        }
        stream.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    stream.flush()?;
    Ok(())
}

// ---------- 客户端 ----------

fn connect_http(addr: SocketAddr) -> Result<TcpStream> {
    TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| LanError::PeerUnreachable(format!("{addr}: {e}")))
}

/// `drain_full=true`（小响应如 /list）按 Content-Length 读完再返回；
/// `drain_full=false`（/file 大文件流式下载）只返回首段已到数据，剩余由调用方继续读流。
fn parse_response(
    stream: &mut TcpStream,
    drain_full: bool,
) -> Result<(u16, BTreeMap<String, String>, Vec<u8>)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 512];
    let end = b"\r\n\r\n";
    let head_end_pos = loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(LanError::BadFrame("响应头未完成即断开".into()));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == end) {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return Err(LanError::BadFrame("响应头过大".into()));
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end_pos]).into_owned();
    let mut lines = head.lines();
    let status: u16 = lines
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| LanError::BadFrame("状态行非法".into()))?;
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    let mut body = buf[head_end_pos + 4..].to_vec();
    // 头与体可能分段到达：drain_full 时按 Content-Length（或 close 读到 EOF）补齐
    if drain_full {
        let content_len = headers
            .get("content-length")
            .and_then(|v| v.parse::<usize>().ok());
        match content_len {
            Some(want) => {
                while body.len() < want {
                    let n = stream.read(&mut chunk)?;
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&chunk[..n]);
                }
            }
            None => {
                loop {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => body.extend_from_slice(&chunk[..n]),
                    }
                }
            }
        }
    }
    Ok((status, headers, body))
}

/// 拉取在架列表。
pub fn fetch_list(addr: SocketAddr) -> Result<Vec<FileOffer>> {
    let mut s = connect_http(addr)?;
    let req = format!("GET /list HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", addr);
    s.write_all(req.as_bytes())?;
    let (status, _, body) = parse_response(&mut s, true)?;
    if status != 200 {
        return Err(LanError::BadFrame(format!("/list 返回 {status}")));
    }
    Ok(serde_json::from_slice(&body)?)
}

/// 兜底发现：向对端文件站登记本机（POST /announce），对端会把本机加入它的在线表，
/// 响应体是对端的身份。旧版本蓝莓特的文件站没有这个接口，返回 404，按失败处理即可。
pub fn announce(addr: SocketAddr, timeout: Duration, self_peer: &PeerInfo) -> Result<PeerInfo> {
    let mut s = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| LanError::PeerUnreachable(format!("{addr}: {e}")))?;
    s.set_read_timeout(Some(Duration::from_millis(1500)))?;
    s.set_write_timeout(Some(Duration::from_millis(1500)))?;
    let body = serde_json::to_vec(self_peer)?;
    let req = format!(
        "POST /announce HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(req.as_bytes())?;
    s.write_all(&body)?;
    let (status, _, resp) = parse_response(&mut s, true)?;
    if status != 200 {
        return Err(LanError::BadFrame(format!("/announce 返回 {status}")));
    }
    Ok(serde_json::from_slice(&resp)?)
}

/// 下载（带断点续传 + 取消）。目标文件为 `dest_dir/name`，下载中写入 `name.part`。
/// `progress(received_total, size_total)` 每 256KB 回调一次；
/// `cancel` 为 Some 时可在任意阶段取消（返回 "已取消" 错误，.part 保留供续传）。
pub fn download(
    addr: SocketAddr,
    id: &str,
    dest_dir: &std::path::Path,
    progress: &dyn Fn(u64, u64),
    cancel: Option<&AtomicBool>,
) -> Result<PathBuf> {
    // 先拿总大小
    let list = fetch_list(addr)?;
    let offer = list
        .iter()
        .find(|o| o.id == id)
        .ok_or_else(|| LanError::Other("对端已下架该文件".into()))?;
    let name = offer.name.clone();
    let size = offer.size;

    let final_path = dest_dir.join(&name);
    let part_path = dest_dir.join(format!("{name}.part"));
    let mut retries = 0u32;
    loop {
        if let Some(c) = cancel {
            if c.load(Ordering::SeqCst) {
                return Err(LanError::Other("已取消".into()));
            }
        }
        let mut have = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
        if have > size {
            // .part 比源文件还大：历史并发损坏，删掉重下
            let _ = std::fs::remove_file(&part_path);
            have = 0;
        }
        if have >= size {
            // Windows rename 目标已存在会失败，先清掉旧文件
            let _ = std::fs::remove_file(&final_path);
            std::fs::rename(&part_path, &final_path)?;
            progress(size, size);
            return Ok(final_path);
        }
        if retries >= 100 {
            return Err(LanError::Other("重试次数超限，放弃续传".into()));
        }
        let before = have;

        // 连接 + 请求 + 响应头阶段：任何抖动都按可重试处理（大文件传输动辄几十分钟，
        // 网络闪断不该让整个任务前功尽弃；.part 断点始终保留，重试从 have 续传）
        let attempt = (|| -> Result<(TcpStream, u16, std::collections::BTreeMap<String, String>, Vec<u8>)> {
            if let Some(c) = cancel {
                if c.load(Ordering::SeqCst) {
                    return Err(LanError::Other("已取消".into()));
                }
            }
            let mut s = connect_http(addr)?;
            // 读超时：10 秒无数据视为连接异常，走续传（避免永久卡死）
            s.set_read_timeout(Some(Duration::from_secs(10)))?;
            let req = if have > 0 {
                format!(
                    "GET /file/{} HTTP/1.1\r\nHost: {}\r\nRange: bytes={have}-\r\nConnection: close\r\n\r\n",
                    percent_encode(id),
                    addr
                )
            } else {
                format!(
                    "GET /file/{} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                    percent_encode(id),
                    addr
                )
            };
            s.write_all(req.as_bytes())?;
            let (status, headers, body) = parse_response(&mut s, false)?;
            Ok((s, status, headers, body))
        })();
        let (mut s, status, headers, mut body) = match attempt {
            Ok(v) => v,
            Err(LanError::Other(ref m)) if m == "已取消" => {
                return Err(LanError::Other("已取消".into()));
            }
            Err(e) => {
                // 头阶段失败：本尝试没有收到任何字节，累计重试计数
                retries += 1;
                if retries >= 100 {
                    return Err(LanError::Other(format!(
                        "多次重试仍连不上（最后一次错误：{e}）"
                    )));
                }
                std::thread::sleep(Duration::from_millis(400));
                continue;
            }
        };

        let total = match status {
            200 => {
                if have > 0 {
                    // 服务端不支持 Range（不应发生，我们的站点支持），重下
                    let _ = std::fs::remove_file(&part_path);
                    have = 0;
                }
                headers
                    .get("content-length")
                    .and_then(|v| v.parse::<u64>().ok())
                    .ok_or_else(|| LanError::BadFrame("缺 Content-Length".into()))?
            }
            206 => {
                let cr = headers
                    .get("content-range")
                    .ok_or_else(|| LanError::BadFrame("206 缺 Content-Range".into()))?;
                // bytes S-E/TOTAL
                cr.rsplit('/').next().unwrap_or("").parse::<u64>().unwrap_or(size)
            }
            416 => {
                // 已下载满（有 .part 但 size 已满足），收尾
                let _ = std::fs::remove_file(&final_path);
                std::fs::rename(&part_path, &final_path)?;
                return Ok(final_path);
            }
            code => {
                // 4xx/5xx：正文就是错误说明，直接透传给用户看
                let msg = String::from_utf8_lossy(&body).trim().to_string();
                return Err(LanError::Other(if msg.is_empty() {
                    format!("/file 返回 {code}")
                } else {
                    msg
                }));
            }
        };
        if total != size {
            return Err(LanError::Other("对端文件大小与列表不符".into()));
        }

        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&part_path)?;
        let mut received = have;
        let mut last_report = received;

        // 先写入响应头里捎带的正文
        if !body.is_empty() && received < size {
            let take = body.len().min((size - received) as usize);
            out.write_all(&body[..take])?;
            received += take as u64;
            body.clear();
        }
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            if let Some(c) = cancel {
                if c.load(Ordering::SeqCst) {
                    drop(out);
                    return Err(LanError::Other("已取消".into()));
                }
            }
            if received >= size {
                break;
            }
            let n = match s.read(&mut chunk) {
                Ok(n) => n,
                Err(_) => break, // 网络中断/读超时，走续传
            };
            if n == 0 {
                break;
            }
            out.write_all(&chunk[..n])?;
            received += n as u64;
            if received - last_report >= 256 * 1024 {
                last_report = received;
                progress(received, size);
            }
        }
        out.flush()?;
        drop(out);
        progress(received, size);

        if received >= size {
            let _ = std::fs::remove_file(&final_path);
            std::fs::rename(&part_path, &final_path)?;
            return Ok(final_path);
        }
        // 有实质进展则重置重试计数（只有连续无进展的失败才累计到上限）
        if received > before {
            retries = 0;
        } else {
            retries += 1;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// 计算文件 sha256（十六进制小写）。大文件分块流式读取。
pub fn compute_sha256(path: &std::path::Path) -> Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HTTP_PORT;

    fn make_offer(dir: &std::path::Path, name: &str, content: &[u8]) -> FileOffer {
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        FileOffer {
            id: format!("f-{}", name.replace('.', "-")),
            name: name.into(),
            size: content.len() as u64,
            path,
        }
    }

    fn big_content(mb: usize, seed: u8) -> Vec<u8> {
        let mut v = vec![0u8; mb * 1024 * 1024];
        for (i, b) in v.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(seed);
        }
        v
    }

    #[test]
    fn percent_roundtrip() {
        let s = "大橘 测试 (1).txt";
        let enc = percent_encode(s);
        assert!(!enc.contains(' ') && !enc.contains('大'));
        assert_eq!(percent_decode(&enc), s);
    }

    /// 端到端：起站 → /list → 整传 → Range 续传 → sha256 一致。
    #[test]
    fn station_download_and_resume() {
        let tmp = std::env::temp_dir().join(format!("lanmate-test-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();

        let content = big_content(2, 7); // 2MB
        let expect_hash = {
            use sha2::Digest;
            format!("{:x}", Sha256::digest(&content))
        };
        let offer = make_offer(&tmp, "测试文件.txt", &content);

        let table = new_table();
        table.write().unwrap().insert(offer.id.clone(), offer.clone());
        let mut station = start_station(HTTP_PORT + 1, table, None).expect("起站");
        std::thread::sleep(Duration::from_millis(200));

        let addr: SocketAddr = format!("127.0.0.1:{}", HTTP_PORT + 1).parse().unwrap();

        // /list 不应暴露本地路径
        let list = fetch_list(addr).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "测试文件.txt");
        assert_eq!(list[0].size as usize, content.len());

        // 下载
        let recv_dir = tmp.join("recv");
        std::fs::create_dir_all(&recv_dir).unwrap();
        let got = download(addr, &offer.id, &recv_dir, &|_r, _t| {}, None).unwrap();
        assert_eq!(got.file_name().unwrap(), "测试文件.txt");
        let got_hash = compute_sha256(&got).unwrap();
        assert_eq!(got_hash, expect_hash, "下载内容应与源文件 sha256 一致");

        // 续传：预置半个 .part
        let half = content.len() / 2;
        std::fs::write(recv_dir.join("测试文件.txt.part"), &content[..half]).unwrap();
        let got2 = download(addr, &offer.id, &recv_dir, &|_r, _t| {}, None).unwrap();
        let got2_hash = compute_sha256(&got2).unwrap();
        assert_eq!(got2_hash, expect_hash, "续传后应完整");

        // 416 路径：Range 超界
        let mut s = connect_http(addr).unwrap();
        let req = format!(
            "GET /file/{} HTTP/1.1\r\nHost: {}\r\nRange: bytes=999999999-\r\nConnection: close\r\n\r\n",
            percent_encode(&offer.id),
            addr
        );
        s.write_all(req.as_bytes()).unwrap();
        let (status, _, _) = parse_response(&mut s, true).unwrap();
        assert_eq!(status, 416);

        station.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 兜底发现端到端：/info 返回本机身份；POST /announce 把对端登记进在线表并回传本机身份；
    /// 自己登记自己不进表；未启用身份的文件站（旧版本）对这些路径返回 404。
    #[test]
    fn announce_registers_both_sides() {
        // 避开联测探针使用的 43113 / 43115
        let port = HTTP_PORT + 20;
        let me = Arc::new(Mutex::new(crate::discovery::self_info(Some("本机".into()))));
        let peers = Arc::new(PeerTable::new());
        let mut station = start_station(
            port,
            new_table(),
            Some(StationIdentity {
                self_peer: me.clone(),
                peers: peers.clone(),
            }),
        )
        .expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

        // /info
        let mut s = connect_http(addr).unwrap();
        s.write_all(b"GET /info HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .unwrap();
        let (status, _, body) = parse_response(&mut s, true).unwrap();
        assert_eq!(status, 200);
        let info: PeerInfo = serde_json::from_slice(&body).unwrap();
        assert_eq!(info.user, "本机");
        assert_eq!(info.http_port, port, "文件站端口填实际监听端口");

        // /announce：对端登记进表，响应是本机身份
        let mut other = crate::discovery::self_info(Some("对端".into()));
        other.id = "peer-other".into();
        other.user = "对端".into();
        let got = announce(addr, Duration::from_millis(800), &other).expect("登记应成功");
        assert_eq!(got.id, me.lock().unwrap().id);
        let seen = peers.snapshot();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].id, "peer-other");
        assert_eq!(seen[0].addr, IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), "对端地址以连接来源为准");

        // 自己登记自己（多网卡回环扫描到自己）不进在线表
        // （先克隆再调用：登记期间文件站线程也要读这把锁，不能拿着锁等网络响应）
        let me_now = me.lock().unwrap().clone();
        announce(addr, Duration::from_millis(800), &me_now).unwrap();
        assert_eq!(peers.snapshot().len(), 1, "自己不应出现在自己的在线表里");

        // 报文不合法 → 400
        let mut s = connect_http(addr).unwrap();
        s.write_all(b"POST /announce HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello").unwrap();
        let (status, _, _) = parse_response(&mut s, true).unwrap();
        assert_eq!(status, 400);

        station.stop();

        // 旧版本的文件站没有这个接口
        let mut legacy = start_station(HTTP_PORT + 21, new_table(), None).expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let legacy_addr: SocketAddr = format!("127.0.0.1:{}", HTTP_PORT + 21).parse().unwrap();
        assert!(announce(legacy_addr, Duration::from_millis(800), &other).is_err());
        legacy.stop();
    }
}
