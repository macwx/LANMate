//! HTTP 文件站：接收方主动拉取（拉取即确认），支持 Range 断点续传。
//!
//! 路由：
//! - GET /list        → 在架文件列表 JSON（不含本地路径）
//! - GET /file/{id}   → 下载文件，支持 `Range: bytes=S-` / `bytes=S-E`
//! - GET /info        → 本机身份 JSON（供兜底发现识别对方是不是LanMate）
//! - POST /announce   → 登记对端（请求体为对端身份 JSON），响应为本机身份。
//!                      广播不通时，双方靠这一个请求互相进入在线表。
//!
//! 身份 JSON 里带节点公钥、时间戳和签名（见 `identity` 模块）：签名无效的登记不进在线表；
//! 不带签名的旧版本对端照常登记（身份记为「未验证」），本机开了「只信任已验证的设备」时不登记。

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{LanError, Result};
use crate::identity::{self, Verified};
use crate::tls::{self, BoxIo, TlsState};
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
    /// 源文件 SHA-256（十六进制小写，可选；新版本共享/打包后由后台线程计算填入，旧版本无此字段）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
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
    port: u16,
}

impl StationHandle {
    /// 实际监听的端口（传 0 启动时由系统分配，需要从这里读取）。
    pub fn port(&self) -> u16 {
        self.port
    }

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

/// 文件站对外提供的身份与回调：`/info` 返回本机身份，`/announce` 把对端登记进在线表，
/// `/upload` 接收浏览器上传，两个回调分别在某文件被完整下载、某次上传完成时触发。
#[derive(Clone)]
pub struct StationIdentity {
    /// 本机身份（昵称、状态等修改后即时生效，不必重启）
    pub self_peer: Arc<Mutex<PeerInfo>>,
    pub peers: Arc<PeerTable>,
    /// 浏览器上传的保存目录（None 表示不接受上传）
    pub upload_dir: Option<Arc<Mutex<PathBuf>>>,
    /// 上传完成回调（保存后的路径、字节数）
    pub on_upload: Option<Arc<dyn Fn(PathBuf, u64) + Send + Sync>>,
    /// 共享文件被完整下载后的回调（文件 id、字节数）
    pub on_download: Option<Arc<dyn Fn(String, u64) + Send + Sync>>,
    /// 加密传输（未开启或为 None 时只接受明文连接）
    pub tls: Option<Arc<TlsState>>,
}

impl StationIdentity {
    pub fn new(self_peer: Arc<Mutex<PeerInfo>>, peers: Arc<PeerTable>) -> Self {
        Self {
            self_peer,
            peers,
            upload_dir: None,
            on_upload: None,
            on_download: None,
            tls: None,
        }
    }

    /// 对外披露的本机身份：地址由对端按连接来源记录，文件站端口填实际监听端口。
    fn info(&self, port: u16) -> PeerInfo {
        let mut me = self.self_peer.lock().unwrap().clone();
        me.addr = IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED);
        me.http_port = port;
        me
    }
}

/// 启动 HTTP 文件站（监听 0.0.0.0:port）。`identity` 为 None 时只提供 /list 与 /file。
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
                        // 监听套接字是非阻塞的，接入的连接也继承了这个属性：显式改回阻塞模式，
                        // 后面的 peek（判断是否 TLS）才能等到第一个字节
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                        // 以 TLS 握手开头、且本机开启了加密传输的连接按 TLS 处理，其余按明文
                        // （浏览器、旧版本对端走明文，保证互通）
                        let src = peer.ip();
                        let tls = identity
                            .as_ref()
                            .filter(|_| tls::starts_with_tls_hello(&stream))
                            .and_then(|id| id.tls.as_ref())
                            .and_then(|t| t.server_config());
                        match tls {
                            Some(config) => match tls::accept_server(stream, config) {
                                Ok(mut s) => {
                                    let _ = handle_conn(&mut s, src, actual_port, &offers, identity.as_ref());
                                }
                                Err(_) => {} // 握手失败：对端指纹或证书不对，直接断开
                            },
                            None => {
                                let mut stream = stream;
                                let _ = handle_conn(&mut stream, src, actual_port, &offers, identity.as_ref());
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
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        })?;

    Ok(StationHandle {
        stop,
        thread: Some(t),
        port: actual_port,
    })
}

/// 浏览器访问文件站时看到的页面（手机、平板、其它电脑都不需要安装软件）。
const WEB_INDEX: &str = include_str!("web/index.html");

/// 请求头。请求体可能随头部同批到达（`body_prefix`），其余部分由调用方按需继续读。
struct RequestHead {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body_prefix: Vec<u8>,
}

/// 有请求体的 JSON 接口（目前只有 POST /announce）允许的最大体积。
const MAX_REQUEST_BODY: usize = 32 * 1024;

fn read_head<S: Read>(stream: &mut S) -> Result<RequestHead> {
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
    Ok(RequestHead {
        method,
        path,
        headers,
        body_prefix: buf[head_end + 4..].to_vec(),
    })
}

impl RequestHead {
    /// 路径与查询串分开：`/upload?name=a.txt` → (`/upload`, `name=a.txt`)。
    /// 返回所有权值：后面的分支可能把整个请求头消费掉，不能再借用它。
    fn split_path(&self) -> (String, String) {
        match self.path.split_once('?') {
            Some((p, q)) => (p.to_string(), q.to_string()),
            None => (self.path.clone(), String::new()),
        }
    }

    /// Content-Length 声明的请求体长度。
    fn content_length(&self) -> Result<u64> {
        self.headers
            .get("content-length")
            .and_then(|v| v.parse::<u64>().ok())
            .ok_or_else(|| LanError::BadFrame("缺少 Content-Length".into()))
    }

    /// 把请求体完整读入内存（小请求用，`body_prefix` 已读到的部分计入）。超过 `max` 视为非法。
    fn into_body<S: Read>(self, stream: &mut S, max: usize) -> Result<Vec<u8>> {
        let want = self.content_length()? as usize;
        if want > max {
            return Err(LanError::BadFrame("请求体过大".into()));
        }
        let mut body = self.body_prefix;
        body.truncate(want);
        let mut chunk = [0u8; 1024];
        while body.len() < want {
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                return Err(LanError::BadFrame("请求体未读完即断开".into()));
            }
            let take = n.min(want - body.len());
            body.extend_from_slice(&chunk[..take]);
        }
        Ok(body)
    }
}

/// 查询串里的一个参数（已做百分号解码）。
fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| percent_decode(v))
    })
}

fn json_bytes_response<S: Write>(stream: &mut S, code: u16, reason: &str, body: &[u8]) -> Result<()> {
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    Ok(())
}

/// 身份报文响应（/info、/announce）：带节点公钥和签名，对端据此验证这台机器的身份。
fn identity_response<S: Write>(stream: &mut S, peer: &PeerInfo) -> Result<()> {
    json_bytes_response(stream, 200, "OK", &serde_json::to_vec(&identity::encode_peer_envelope(peer))?)
}

fn http_error<S: Write>(stream: &mut S, code: u16, msg: &str, extra: Option<String>) -> std::io::Result<()> {
    let reason = match code {
        400 => "Bad Request",
        403 => "Forbidden",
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

/// 来自外部的文件名（浏览器上传、对端文件站报上来的名字）：只取最后一段，
/// 去掉路径分隔符和控制字符，限制长度。文件名由对方给定，不清洗的话 `..\..\x.exe`
/// 或绝对路径会让文件落到接收目录之外。
pub fn sanitize_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    name = name.trim().trim_matches('.').to_string();
    // 过长的名字保留扩展名
    if name.chars().count() > 120 {
        let stem: String = name.chars().take(100).collect();
        let ext = std::path::Path::new(&name)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        name = format!("{stem}{ext}");
    }
    if name.is_empty() {
        "未命名.bin".into()
    } else {
        name
    }
}

/// 目录里已有同名文件时，命名为「名字 (1).扩展名」「名字 (2).扩展名」……
fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (1..10_000)
        .map(|i| dir.join(format!("{stem} ({i}){ext}")))
        .find(|c| !c.exists())
        .unwrap_or(candidate)
}

/// 接收浏览器上传：请求体按 Content-Length 流式写入 `dir`，先写 .part，写完再改名。
fn save_upload<S: Read>(stream: &mut S, head: RequestHead, raw_name: &str, dir: &Path) -> Result<(PathBuf, u64)> {
    std::fs::create_dir_all(dir)?;
    let dest = unique_path(dir, &sanitize_file_name(raw_name));
    let file_name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let part = dir.join(format!("{file_name}.part"));
    let total = head.content_length()?;
    let mut out = std::fs::File::create(&part)?;
    let mut remaining = total;
    // 头部同批到达的请求体先写入
    let prefix_len = (head.body_prefix.len() as u64).min(remaining) as usize;
    out.write_all(&head.body_prefix[..prefix_len])?;
    remaining -= prefix_len as u64;
    let mut buf = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let want = buf.len().min(remaining as usize);
        let n = stream.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    out.flush()?;
    drop(out);
    if remaining > 0 {
        let _ = std::fs::remove_file(&part);
        return Err(LanError::BadFrame("上传中断，已丢弃不完整的文件".into()));
    }
    std::fs::rename(&part, &dest)?;
    Ok((dest, total))
}

fn handle_conn<S: Read + Write>(
    stream: &mut S,
    src: IpAddr,
    port: u16,
    offers: &OfferTable,
    identity: Option<&StationIdentity>,
) -> Result<()> {
    let head = match read_head(stream) {
        Ok(h) => h,
        Err(_) => return Ok(()), // 对端主动断开等，静默
    };
    let (path, query) = head.split_path();
    match (head.method.as_str(), path.as_str()) {
        ("GET", "/list") => {
            let list: Vec<FileOffer> = offers.read().unwrap().values().cloned().collect();
            json_bytes_response(stream, 200, "OK", &serde_json::to_vec(&list)?)?;
        }
        ("GET", "/info") if identity.is_some() => {
            identity_response(stream, &identity.unwrap().info(port))?;
        }
        ("POST", "/announce") if identity.is_some() => {
            let id = identity.unwrap();
            let body = head.into_body(stream, MAX_REQUEST_BODY)?;
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) else {
                return http_error(stream, 400, "登记报文无法解析", None).map_err(LanError::from);
            };
            // 自己（多网卡回环扫描到自己）不进在线表。
            // 对端声明文件站端口为 0 表示只想查询、不想被登记（如命令行的设备列表）
            let myself = id.self_peer.lock().unwrap().id.clone();
            let query_only = v.get("http_port").and_then(|h| h.as_u64()) == Some(0);
            if !query_only && v.get("id").and_then(|i| i.as_str()) != Some(myself.as_str()) {
                // 校验签名后才进在线表；地址以连接来源为准，防多网卡错配（地址不参与签名）
                if let Some(mut peer) = crate::discovery::admit_peer(&v, &id.peers) {
                    peer.addr = src;
                    id.peers.upsert(peer);
                }
            }
            identity_response(stream, &id.info(port))?;
        }
        ("GET", "/") | ("GET", "/index.html") => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                WEB_INDEX.len()
            );
            stream.write_all(head.as_bytes())?;
            stream.write_all(WEB_INDEX.as_bytes())?;
        }
        ("POST", "/upload") => {
            let Some(id) = identity else {
                return http_error(stream, 403, "这台电脑未开放上传", None).map_err(LanError::from);
            };
            let Some(dir) = id.upload_dir.clone() else {
                return http_error(stream, 403, "这台电脑未开放上传", None).map_err(LanError::from);
            };
            if crate::config::incoming_blocked() {
                let body = r#"{"error":"对方开启了「不接收文件」，暂时无法上传"}"#.as_bytes();
                return json_bytes_response(stream, 403, "Forbidden", body);
            }
            let name = query_param(&query, "name").unwrap_or_default();
            let dir = dir.lock().unwrap().clone();
            match save_upload(stream, head, &name, &dir) {
                Ok((path, size)) => {
                    if let Some(cb) = &id.on_upload {
                        cb(path.clone(), size);
                    }
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let body = format!(r#"{{"ok":true,"name":{},"size":{size}}}"#, serde_json::to_string(&name)?);
                    json_bytes_response(stream, 200, "OK", body.as_bytes())?;
                }
                Err(e) => {
                    let body = format!(r#"{{"error":{}}}"#, serde_json::to_string(&e.to_string())?);
                    json_bytes_response(stream, 400, "Bad Request", body.as_bytes())?;
                }
            }
        }
        ("GET", p) if p.starts_with("/file/") => {
            let id = percent_decode(p.trim_start_matches("/file/"));
            let offer = offers.read().unwrap().get(&id).cloned();
            let Some(offer) = offer else {
                return http_error(stream, 404, "文件不存在或已下架", None)
                    .map_err(LanError::from);
            };
            let is_full_get = head.headers.get("range").is_none();
            let sent = serve_file(stream, &offer, head.headers.get("range").map(|s| s.as_str()));
            // 整个文件（非续传片段）发送成功时，通知“已被完整下载”
            if let (Ok(sent_len), Some(cb)) = (&sent, identity.and_then(|i| i.on_download.clone())) {
                if is_full_get && *sent_len == offer.size {
                    cb(offer.id.clone(), *sent_len);
                }
            }
            return sent.map(|_| ());
        }
        (_, "/list") => {
            http_error(stream, 405, "仅支持 GET", None)?;
        }
        (_, p) if p.starts_with("/file/") => {
            http_error(stream, 405, "仅支持 GET", None)?;
        }
        _ => http_error(stream, 404, "未知路径", None)?,
    }
    Ok(())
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

/// 文件站的响应类型。语音消息靠它才能在对方聊天窗里直接播放
/// （WebKit 不播放类型为通用二进制的媒体）；其余文件保持通用二进制，照旧按附件下载。
fn content_type_for(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("");
    match ext.to_ascii_lowercase().as_str() {
        "webm" => "video/webm",
        "mp4" | "m4v" => "video/mp4",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "flac" => "audio/flac",
        _ => "application/octet-stream",
    }
}

fn serve_file<S: Read + Write>(stream: &mut S, offer: &FileOffer, range: Option<&str>) -> Result<u64> {
    // 源文件打不开（被移动/删除）时回规范 410，而不是裸断连——
    // 否则客户端只会看到"响应头未完成即断开"这种不知所云的错误
    let mut file = match std::fs::File::open(&offer.path) {
        Ok(f) => f,
        Err(_) => {
            http_error(
                stream,
                410,
                "文件已不可用（共享方本地文件已被移动或删除）",
                None,
            )
            .map_err(LanError::from)?;
            return Ok(0);
        }
    };
    let size = offer.size;
    let (status, start, end) = match range {
        Some(r) => match parse_range(r, size) {
            Ok((s, e)) => ("206 Partial Content", s, e),
            Err(msg) => {
                let extra = format!("Content-Range: bytes */{size}\r\n");
                http_error(stream, 416, msg, Some(extra)).map_err(LanError::from)?;
                return Ok(0);
            }
        },
        None => ("200 OK", 0, size.saturating_sub(1)),
    };
    // 空文件没有字节可发（size - 1 会下溢）
    let content_len = if size == 0 { 0 } else { end - start + 1 };
    use std::io::Seek;
    if start > 0 {
        file.seek(std::io::SeekFrom::Start(start))?;
    }

    let disposition = format!(
        "attachment; filename*=UTF-8''{}",
        percent_encode(&offer.name)
    );
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {content_len}\r\nAccept-Ranges: bytes\r\nContent-Disposition: {disposition}\r\nConnection: close\r\n",
        content_type_for(&offer.name)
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
    // 返回实际发出的字节数，调用方据此判断文件是否被完整下载
    Ok(content_len - remaining)
}

/// 下载收尾：把 `.part` 改成正式文件名。接收目录里已有同名文件时不覆盖，
/// 另起「名字 (1).ext」（两位同事发来同名的「周报.docx」时，后到的不能顶掉先到的）。
fn finish_download(part: &Path, dest_dir: &Path, name: &str) -> Result<PathBuf> {
    let dest = unique_path(dest_dir, name);
    // 空文件从头到尾没有写过 .part：直接建一个空文件（之前这里会因为 .part 不存在而下载失败）
    if !part.exists() {
        std::fs::File::create(&dest)?;
        return Ok(dest);
    }
    std::fs::rename(part, &dest)?;
    Ok(dest)
}

/// 下载完成前的统一收尾：先核对来源提供的 SHA-256（若有），通过后改名并清理 `.part.fid` 归属标记。
/// 校验失败会删除损坏的 `.part` 与标记，用户重新下载即可从头拿到完整文件。
fn finish_checked(
    part: &Path,
    fid_marker: &Path,
    dest_dir: &Path,
    name: &str,
    expect_sha: Option<&str>,
) -> Result<PathBuf> {
    if let Some(expect) = expect_sha {
        if part.exists() {
            let got = compute_sha256(part).unwrap_or_default();
            if !got.eq_ignore_ascii_case(expect) {
                let _ = std::fs::remove_file(part);
                let _ = std::fs::remove_file(fid_marker);
                return Err(LanError::Other(
                    "文件完整性校验失败（SHA-256 不一致），已清理损坏缓存，请重新下载".into(),
                ));
            }
        }
    }
    let done = finish_download(part, dest_dir, name)?;
    let _ = std::fs::remove_file(fid_marker);
    Ok(done)
}

// ---------- 客户端 ----------

/// 连接对端文件站。`tls` 为对端公布的证书指纹：有值时走加密通道并校验指纹，否则明文。
fn connect_http(addr: SocketAddr, tls: Option<&str>, read_timeout: Option<Duration>) -> Result<BoxIo> {
    let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| LanError::PeerUnreachable(format!("{addr}: {e}")))?;
    stream.set_read_timeout(read_timeout)?;
    match tls {
        Some(fp) => tls::connect_client(stream, fp),
        None => Ok(Box::new(stream)),
    }
}

/// `drain_full=true`（小响应如 /list）按 Content-Length 读完再返回；
/// `drain_full=false`（/file 大文件流式下载）只返回首段已到数据，剩余由调用方继续读流。
fn parse_response<S: Read>(
    stream: &mut S,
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
pub fn fetch_list(addr: SocketAddr, tls: Option<&str>) -> Result<Vec<FileOffer>> {
    let mut s = connect_http(addr, tls, None)?;
    let req = format!("GET /list HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", addr);
    s.write_all(req.as_bytes())?;
    let (status, _, body) = parse_response(&mut s, true)?;
    if status != 200 {
        return Err(LanError::BadFrame(format!("/list 返回 {status}")));
    }
    Ok(serde_json::from_slice(&body)?)
}

/// 兜底发现：向对端文件站登记本机（POST /announce），对端会把本机加入它的在线表，
/// 响应体是对端的身份。旧版本LanMate的文件站没有这个接口，返回 404，按失败处理即可。
pub fn announce(addr: SocketAddr, timeout: Duration, self_peer: &PeerInfo) -> Result<PeerInfo> {
    let mut s = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| LanError::PeerUnreachable(format!("{addr}: {e}")))?;
    s.set_read_timeout(Some(Duration::from_millis(1500)))?;
    s.set_write_timeout(Some(Duration::from_millis(1500)))?;
    let body = serde_json::to_vec(&identity::encode_peer_envelope(self_peer))?;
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
    let v: serde_json::Value = serde_json::from_slice(&resp)?;
    match identity::decode_peer_envelope(&v) {
        Verified::Verified(peer) | Verified::Legacy(peer) => Ok(peer),
        // 对端带了公钥却签名无效：身份可能是伪造的，宁可不登记
        Verified::Invalid => Err(LanError::BadFrame("对端身份签名校验失败".into())),
    }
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
    tls: Option<&str>,
) -> Result<PathBuf> {
    // 先拿总大小
    let list = fetch_list(addr, tls)?;
    let offer = list
        .iter()
        .find(|o| o.id == id)
        .ok_or_else(|| LanError::Other("对端已下架该文件".into()))?;
    // 文件名由对端给定：只取最后一段，保证文件落在接收目录里
    let name = sanitize_file_name(&offer.name);
    let size = offer.size;

    let part_path = dest_dir.join(format!("{name}.part"));
    let fid_path = part_path.with_file_name(format!("{name}.part.fid"));
    // 断点归属标记：只有确认 .part 属于本次请求的同一个 file_id 才允许续传/直接收尾。
    // 避免「同名不同内容的旧残留 .part 恰好大小一样」被当成已下载完成而直接改名交付。
    let fid_match = std::fs::read_to_string(&fid_path)
        .map(|s| s == id)
        .unwrap_or(false);
    if !fid_match {
        let _ = std::fs::remove_file(&part_path);
    }
    std::fs::write(&fid_path, id.as_bytes())?;
    let expect_sha = offer.sha256.as_deref().map(str::trim).filter(|s| !s.is_empty());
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
            let done = finish_checked(&part_path, &fid_path, dest_dir, &name, expect_sha)?;
            progress(size, size);
            return Ok(done);
        }
        if retries >= 100 {
            return Err(LanError::Other("重试次数超限，放弃续传".into()));
        }
        let before = have;

        // 连接 + 请求 + 响应头阶段：任何抖动都按可重试处理（大文件传输动辄几十分钟，
        // 网络闪断不该让整个任务前功尽弃；.part 断点始终保留，重试从 have 续传）
        let attempt = (|| -> Result<(BoxIo, u16, std::collections::BTreeMap<String, String>, Vec<u8>)> {
            if let Some(c) = cancel {
                if c.load(Ordering::SeqCst) {
                    return Err(LanError::Other("已取消".into()));
                }
            }
            // 读超时：10 秒无数据视为连接异常，走续传（避免永久卡死）
            let mut s = connect_http(addr, tls, Some(Duration::from_secs(10)))?;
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
                return finish_checked(&part_path, &fid_path, dest_dir, &name, expect_sha);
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
            return finish_checked(&part_path, &fid_path, dest_dir, &name, expect_sha);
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
            sha256: None,
        }
    }

    fn big_content(mb: usize, seed: u8) -> Vec<u8> {
        let mut v = vec![0u8; mb * 1024 * 1024];
        for (i, b) in v.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(seed);
        }
        v
    }

    /// 同名残留 .part 大小恰好一样、但归属标记不是本次 fid（或没有标记）：必须重新下载，不能直接改名交付。
    #[test]
    fn part_with_wrong_or_missing_fid_marker_is_not_reused() {
        let tmp = std::env::temp_dir().join(format!("lanmate-fid-mark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let src = tmp.join("src");
        let recv = tmp.join("recv");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&recv).unwrap();
        let content = big_content(1, 7);
        let mut offer = make_offer(&src, "same.bin", &content);
        offer.id = "f-owner-new".into();
        offer.sha256 = Some(compute_sha256(&offer.path).unwrap());
        let table = new_table();
        table.write().unwrap().insert(offer.id.clone(), offer.clone());
        let port = HTTP_PORT + 47;
        let mut station = start_station(port, table, None).expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let expect = compute_sha256(&src.join("same.bin")).unwrap();

        // 情形 1：无 .part.fid 标记的旧同名残留（大小一样、内容不同）
        std::fs::write(recv.join("same.bin.part"), big_content(1, 200)).unwrap();
        let got = download(addr, &offer.id, &recv, &|_, _| {}, None, None).unwrap();
        assert_eq!(compute_sha256(&got).unwrap(), expect, "无标记残留不得直接交付");
        assert!(!recv.join("same.bin.part").exists());
        assert!(!recv.join("same.bin.part.fid").exists(), "完成后应清理归属标记");

        // 情形 2：.part.fid 指向另一个 fid 的残留
        std::fs::write(recv.join("same.bin.part"), big_content(1, 123)).unwrap();
        std::fs::write(recv.join("same.bin.part.fid"), "f-someone-else").unwrap();
        let got2 = download(addr, &offer.id, &recv, &|_, _| {}, None, None).unwrap();
        assert_eq!(compute_sha256(&got2).unwrap(), expect, "他人 fid 残留不得续传交付");

        station.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 发送方提供了 sha256 但落盘内容不一致：报错、清理损坏 .part、不生成成品文件。
    #[test]
    fn sha256_mismatch_fails_and_cleans_part() {
        let tmp = std::env::temp_dir().join(format!("lanmate-badsha-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let src = tmp.join("src");
        let recv = tmp.join("recv");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&recv).unwrap();
        let mut offer = make_offer(&src, "pkg.bin", &big_content(1, 42));
        offer.sha256 = Some("0".repeat(64));
        let table = new_table();
        table.write().unwrap().insert(offer.id.clone(), offer.clone());
        let port = HTTP_PORT + 48;
        let mut station = start_station(port, table, None).expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

        let err = download(addr, &offer.id, &recv, &|_, _| {}, None, None).unwrap_err();
        assert!(err.to_string().contains("SHA-256"), "错误信息应说明哈希不符：{err}");
        assert!(!recv.join("pkg.bin").exists(), "校验失败不能产出成品文件");
        assert!(!recv.join("pkg.bin.part").exists(), "校验失败应清理损坏断点");

        station.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn percent_roundtrip() {
        let s = "LanMate 测试 (1).txt";
        let enc = percent_encode(s);
        assert!(!enc.contains(' ') && !enc.contains('大'));
        assert_eq!(percent_decode(&enc), s);
    }

    /// 接收目录里已有同名文件时不覆盖：另起「名字 (1)」，先收到的文件原样保留。
    #[test]
    fn download_keeps_existing_file_with_same_name() {
        let tmp = std::env::temp_dir().join(format!("lanmate-same-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let src = tmp.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let recv_dir = tmp.join("recv");
        std::fs::create_dir_all(&recv_dir).unwrap();
        // 接收目录里已经有一份别人之前发来的「周报.docx」
        std::fs::write(recv_dir.join("周报.docx"), b"OLD").unwrap();

        let port = HTTP_PORT + 45;
        let offer = make_offer(&src, "周报.docx", b"NEW");
        let table: OfferTable = new_table();
        table.write().unwrap().insert(offer.id.clone(), offer.clone());
        let table = table.clone();
    let mut station = start_station(port, table.clone(), None).expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

        let got = download(addr, &offer.id, &recv_dir, &|_r, _t| {}, None, None).unwrap();
        assert_eq!(got, recv_dir.join("周报 (1).docx"), "同名文件应另起编号");
        assert_eq!(std::fs::read(&got).unwrap(), b"NEW");
        assert_eq!(std::fs::read(recv_dir.join("周报.docx")).unwrap(), b"OLD", "原有文件不应被覆盖");

        // 再收一次：继续编号，不覆盖任何一份
        let again = download(addr, &offer.id, &recv_dir, &|_r, _t| {}, None, None).unwrap();
        assert_eq!(again, recv_dir.join("周报 (2).docx"));

        // 空文件也能收到（之前会因为找不到 .part 而失败）
        let empty = make_offer(&src, "空文件.txt", b"");
        table.write().unwrap().insert(empty.id.clone(), empty.clone());
        let got = download(addr, &empty.id, &recv_dir, &|_r, _t| {}, None, None).expect("空文件应能下载");
        assert_eq!(std::fs::metadata(&got).unwrap().len(), 0);

        station.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 安全：对端文件站报上来的文件名带「..」、路径分隔符或是绝对路径时，
    /// 下载的文件也只能落在接收目录里，不能写到目录之外（否则等于让对方往启动目录里放文件）。
    #[test]
    fn download_never_escapes_recv_dir() {
        let tmp = std::env::temp_dir().join(format!("lanmate-traversal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let src = tmp.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let recv_dir = tmp.join("recv");
        std::fs::create_dir_all(&recv_dir).unwrap();

        let port = HTTP_PORT + 44;
        let base = make_offer(&src, "payload.bin", b"PAYLOAD");
        let table = new_table();
        let evil_names = [
            "..\\..\\evil.txt",
            "../../evil.txt",
            "..\\evil.txt",
            "/tmp/lanmate-evil-absolute.txt",
            "C:\\Windows\\evil.txt",
            "..",
            ".",
            "",
            "sub/dir/inside.txt",
        ];
        for (i, name) in evil_names.iter().enumerate() {
            let mut o = base.clone();
            o.id = format!("evil-{i}");
            o.name = (*name).to_string();
            table.write().unwrap().insert(o.id.clone(), o.clone());
        }
        let mut station = start_station(port, table, None).expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

        for (i, name) in evil_names.iter().enumerate() {
            let got = download(addr, &format!("evil-{i}"), &recv_dir, &|_r, _t| {}, None, None)
                .unwrap_or_else(|e| panic!("「{name}」应能下载：{e}"));
            assert_eq!(got.parent().unwrap(), recv_dir, "文件名「{name}」只能落在接收目录里，实际：{}", got.display());
            assert!(got.is_file());
            assert_eq!(std::fs::read(&got).unwrap(), b"PAYLOAD");
        }
        // 接收目录之外没有多出任何文件
        assert!(!tmp.join("evil.txt").exists(), "不应写到接收目录的上层");
        assert!(!std::path::Path::new("/tmp/lanmate-evil-absolute.txt").exists(), "绝对路径不应被采用");
        assert!(!recv_dir.join("sub").exists(), "不应按对方给的名字建子目录");
        let written = std::fs::read_dir(&recv_dir).unwrap().count();
        assert!(written <= evil_names.len(), "只应有下载的文件，不应有残留的 .part");

        station.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn file_name_sanitizer_strips_paths() {
        assert_eq!(sanitize_file_name("../../evil.txt"), "evil.txt");
        assert_eq!(sanitize_file_name("..\\..\\evil.txt"), "evil.txt");
        assert_eq!(sanitize_file_name("/etc/passwd"), "passwd");
        assert_eq!(sanitize_file_name("C:\\Windows\\x.exe"), "x.exe");
        assert_eq!(sanitize_file_name("a:b.txt"), "a_b.txt");
        assert_eq!(sanitize_file_name("  正常 文件.txt  "), "正常 文件.txt");
        assert_eq!(sanitize_file_name(".."), "未命名.bin");
        assert_eq!(sanitize_file_name(""), "未命名.bin");
        // 过长的名字保留扩展名
        let long = format!("{}.png", "a".repeat(300));
        let out = sanitize_file_name(&long);
        assert!(out.chars().count() <= 110 && out.ends_with(".png"), "{out}");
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
        // 避开联测探针的 43113 / 43115，以及其它测试占用的端口
        let mut station = start_station(HTTP_PORT + 26, table, None).expect("起站");
        std::thread::sleep(Duration::from_millis(200));

        let addr: SocketAddr = format!("127.0.0.1:{}", HTTP_PORT + 26).parse().unwrap();

        // /list 不应暴露本地路径
        let list = fetch_list(addr, None).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "测试文件.txt");
        assert_eq!(list[0].size as usize, content.len());

        // 下载
        let recv_dir = tmp.join("recv");
        std::fs::create_dir_all(&recv_dir).unwrap();
        let got = download(addr, &offer.id, &recv_dir, &|_r, _t| {}, None, None).unwrap();
        assert_eq!(got.file_name().unwrap(), "测试文件.txt");
        let got_hash = compute_sha256(&got).unwrap();
        assert_eq!(got_hash, expect_hash, "下载内容应与源文件 sha256 一致");

        // 续传：预置半个 .part
        let half = content.len() / 2;
        std::fs::write(recv_dir.join("测试文件.txt.part"), &content[..half]).unwrap();
        let got2 = download(addr, &offer.id, &recv_dir, &|_r, _t| {}, None, None).unwrap();
        let got2_hash = compute_sha256(&got2).unwrap();
        assert_eq!(got2_hash, expect_hash, "续传后应完整");

        // 416 路径：Range 超界
        let mut s = connect_http(addr, None, None).unwrap();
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
            Some(StationIdentity::new(me.clone(), peers.clone())),
        )
        .expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

        // /info
        let mut s = connect_http(addr, None, None).unwrap();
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
        let mut s = connect_http(addr, None, None).unwrap();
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

    /// 身份签名：/info 响应带签名；签名被改过的登记不进在线表；
    /// 见过带签名身份的节点之后发不带签名的登记，被拒绝（降级冒充）。
    #[test]
    fn announce_rejects_bad_signature_and_downgrade() {
        // discovery 的测试会断言 HTTP_PORT+41 上没有服务，这里不能再占用
        let port = HTTP_PORT + 42;
        let me = Arc::new(Mutex::new(crate::discovery::self_info(Some("本机".into()))));
        let peers = Arc::new(PeerTable::new());
        let mut station = start_station(port, new_table(), Some(StationIdentity::new(me.clone(), peers.clone())))
            .expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

        // /info 带公钥和签名，校验通过
        let mut s = connect_http(addr, None, None).unwrap();
        s.write_all(b"GET /info HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
        let (status, _, body) = parse_response(&mut s, true).unwrap();
        assert_eq!(status, 200);
        let info: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(info.get("auth_sig").is_some(), "身份应带签名");
        assert!(matches!(identity::decode_peer_envelope(&info), Verified::Verified(_)));

        let mut other = crate::discovery::self_info(Some("对端".into()));
        other.id = "peer-signed".into();
        let post = |body: &serde_json::Value| {
            let raw = serde_json::to_vec(body).unwrap();
            let mut s = connect_http(addr, None, None).unwrap();
            write!(s, "POST /announce HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", raw.len()).unwrap();
            s.write_all(&raw).unwrap();
            parse_response(&mut s, true).unwrap().0
        };

        // 昵称被改：签名对不上，不进在线表
        let mut tampered = identity::encode_peer_envelope(&other);
        tampered["user"] = serde_json::json!("被冒充");
        assert_eq!(post(&tampered), 200, "登记请求本身照常应答");
        assert!(peers.snapshot().is_empty(), "签名无效的身份不应进在线表");

        // 完好的签名：进表，身份记为已验证
        assert_eq!(post(&identity::encode_peer_envelope(&other)), 200);
        let seen = peers.snapshot();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].user, "对端");
        assert!(seen[0].verified());

        // 同一节点把签名剥掉再来（伪装成旧版本）：拒绝，在线表不被覆盖
        let mut stripped = identity::encode_peer_envelope(&other);
        for k in ["auth", "auth_ts", "auth_sig"] {
            stripped.as_object_mut().unwrap().remove(k);
        }
        assert_eq!(post(&stripped), 200);
        assert!(peers.snapshot()[0].verified(), "已验证的身份不应被不带签名的登记覆盖");

        // 真正的旧版本对端（没见过它的签名）：照常进表，身份记为未验证
        let mut legacy = crate::discovery::self_info(Some("旧版本".into()));
        legacy.id = "peer-legacy".into();
        legacy.auth = None;
        let plain = serde_json::to_value(&legacy).unwrap();
        assert_eq!(post(&plain), 200);
        let seen = peers.snapshot();
        assert_eq!(seen.len(), 2);
        let l = seen.iter().find(|p| p.id == "peer-legacy").unwrap();
        assert!(!l.verified());

        station.stop();
    }

    /// 浏览器页面与上传：GET / 返回网页；POST /upload 按内容落盘，同名自动编号、路径段被去掉；
    /// 未开放上传目录的文件站拒绝上传。
    #[test]
    fn browser_page_and_upload() {
        let port = HTTP_PORT + 23;
        let tmp = std::env::temp_dir().join(format!("lanmate-upload-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let up_dir = tmp.join("recv");
        std::fs::create_dir_all(&up_dir).unwrap();

        let uploaded: Arc<Mutex<Vec<(PathBuf, u64)>>> = Arc::new(Mutex::new(Vec::new()));
        let got = uploaded.clone();
        let mut identity = StationIdentity::new(
            Arc::new(Mutex::new(crate::discovery::self_info(Some("本机".into())))),
            Arc::new(PeerTable::new()),
        );
        identity.upload_dir = Some(Arc::new(Mutex::new(up_dir.clone())));
        identity.on_upload = Some(Arc::new(move |path, size| {
            got.lock().unwrap().push((path, size));
        }));
        let mut station = start_station(port, new_table(), Some(identity)).expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

        // 网页
        let mut s = connect_http(addr, None, None).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .unwrap();
        let (status, headers, body) = parse_response(&mut s, true).unwrap();
        assert_eq!(status, 200);
        assert!(headers
            .get("content-type")
            .map(|v| v.contains("text/html"))
            .unwrap_or(false));
        let html = String::from_utf8_lossy(&body);
        assert!(html.contains("上传到这台电脑") && html.contains("从这台电脑下载"));

        let upload = |name: &str, data: &[u8]| -> (u16, String) {
            let mut s = connect_http(addr, None, None).unwrap();
            let req = format!(
                "POST /upload?name={} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                percent_encode(name),
                data.len()
            );
            s.write_all(req.as_bytes()).unwrap();
            s.write_all(data).unwrap();
            let (st, _, body) = parse_response(&mut s, true).unwrap();
            (st, String::from_utf8_lossy(&body).into_owned())
        };
        // 中文文件名；路径段被去掉，只保留文件名
        let (status, body) = upload("../../日记 本.txt", "你好，LanMate".as_bytes());
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("\"ok\":true"));
        assert_eq!(
            std::fs::read(up_dir.join("日记 本.txt")).unwrap(),
            "你好，LanMate".as_bytes()
        );
        // 同名再传一次：自动编号，不覆盖已有文件
        let (status, _) = upload("日记 本.txt", b"second");
        assert_eq!(status, 200);
        assert_eq!(std::fs::read(up_dir.join("日记 本 (1).txt")).unwrap(), b"second");
        assert_eq!(std::fs::read(up_dir.join("日记 本.txt")).unwrap(), "你好，LanMate".as_bytes());
        {
            let got = uploaded.lock().unwrap();
            assert_eq!(got.len(), 2, "每次上传成功都应触发一次回调");
            assert_eq!(got[0].0, up_dir.join("日记 本.txt"));
            assert_eq!(got[0].1, "你好，LanMate".len() as u64);
        }
        // 目录里不应残留临时文件
        let leftovers: Vec<String> = std::fs::read_dir(&up_dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        station.stop();

        // 没有开放上传目录的文件站
        let port2 = HTTP_PORT + 24;
        let mut plain = start_station(
            port2,
            new_table(),
            Some(StationIdentity::new(
                Arc::new(Mutex::new(crate::discovery::self_info(Some("本机".into())))),
                Arc::new(PeerTable::new()),
            )),
        )
        .expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr2: SocketAddr = format!("127.0.0.1:{port2}").parse().unwrap();
        let mut s = connect_http(addr2, None, None).unwrap();
        s.write_all(b"POST /upload?name=a.txt HTTP/1.1\r\nHost: x\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx")
            .unwrap();
        let (status, _, _) = parse_response(&mut s, true).unwrap();
        assert_eq!(status, 403);
        plain.stop();

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 加密传输：开启后同一个文件站同时接受明文连接（浏览器、旧版本对端）和加密连接；
    /// 加密连接按对端公布的指纹校验，指纹不符则下载失败。
    #[test]
    fn encrypted_download_and_plaintext_coexist() {
        use crate::tls::TlsState;
        let port = HTTP_PORT + 25;
        let tmp = std::env::temp_dir().join(format!("lanmate-tls-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let offer = make_offer(&tmp, "机密文件.txt", b"top secret");

        let state = Arc::new(TlsState::new());
        state.enable(&tmp).unwrap();
        let fp = state.fingerprint().unwrap();
        let mut identity = StationIdentity::new(
            Arc::new(Mutex::new(crate::discovery::self_info(Some("本机".into())))),
            Arc::new(PeerTable::new()),
        );
        identity.tls = Some(state.clone());
        let table = new_table();
        table.write().unwrap().insert(offer.id.clone(), offer.clone());
        let mut station = start_station(port, table, Some(identity)).expect("起站");
        std::thread::sleep(Duration::from_millis(200));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

        let recv_plain = tmp.join("recv-plain");
        let recv_tls = tmp.join("recv-tls");
        std::fs::create_dir_all(&recv_plain).unwrap();
        std::fs::create_dir_all(&recv_tls).unwrap();
        // 明文（浏览器、旧版本对端）
        let got = download(addr, &offer.id, &recv_plain, &|_r, _t| {}, None, None).unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), b"top secret");
        // 加密连接：指纹正确
        assert_eq!(fetch_list(addr, Some(&fp)).unwrap().len(), 1);
        let got = download(addr, &offer.id, &recv_tls, &|_r, _t| {}, None, Some(&fp)).unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), b"top secret", "加密通道下载的内容应完整");
        // 加密连接：指纹不符，连接不会被建立
        let wrong = "0".repeat(64);
        assert!(download(addr, &offer.id, &tmp.join("recv-bad"), &|_r, _t| {}, None, Some(&wrong)).is_err());

        station.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod content_type_tests {
    use super::content_type_for;

    #[test]
    fn audio_names_get_playable_type() {
        assert_eq!(content_type_for("语音_19_30_00.webm"), "video/webm");
        assert_eq!(content_type_for("语音.M4A"), "audio/mp4");
        assert_eq!(content_type_for("a.ogg"), "audio/ogg");
        assert_eq!(content_type_for("笔记.txt"), "application/octet-stream");
        assert_eq!(content_type_for("无扩展名"), "application/octet-stream");
    }
}
