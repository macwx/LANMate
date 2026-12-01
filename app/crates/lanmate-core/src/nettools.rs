//! 网络小工具：网段扫描 / 端口探测 / ping / 路由追踪。
//!
//! 全部为本地实现：扫描用 TCP connect（无需管理员权限），
//! ping/tracert 调 Windows 系统命令并按 GBK 解码输出。

use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 单台主机的扫描结果。
#[derive(Serialize, Clone)]
pub struct ScanHost {
    pub ip: String,
    /// TCP 连接耗时（毫秒，取该机所有开放端口的最小值；无连通为 0）
    pub ms: u64,
    /// 开放的端口列表
    pub ports: Vec<u16>,
    /// 是否运行蓝莓特（消息端口 43111 或文件站端口 43112 开放）
    pub lanmate: bool,
}

/// 校验主机名/IP 输入（直传系统命令参数，只放行安全字符）。
pub fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'))
}

/// 从本机默认出站地址推导 /24 网段（含本机自身）的全部主机地址。
pub fn subnet_hosts() -> Vec<Ipv4Addr> {
    let Some(IpAddr::V4(me)) = crate::util::primary_local_addr() else {
        return Vec::new();
    };
    let net = u32::from(me) & 0xFFFF_FF00; // /24
    let mut out = Vec::with_capacity(255);
    for i in 1..255 {
        out.push(Ipv4Addr::from(net + i));
    }
    out
}

/// 命令输出解码：先按 UTF-8，失败则按中文控制台默认码页 GBK。
fn decode_output(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let (cow, _, _) = encoding_rs::GBK.decode(bytes);
    cow.into_owned()
}

/// 扫描 /24 网段：并发 TCP connect 探测指定端口（无需管理员权限）。
/// `on_progress(done, total)` 每 32 项回调一次，供前端进度条。
pub fn scan_subnet(
    ports: &[u16],
    timeout_ms: u64,
    on_progress: Arc<dyn Fn(usize, usize) + Send + Sync>,
) -> Vec<ScanHost> {
    let hosts = subnet_hosts();
    let mut jobs: VecDeque<(Ipv4Addr, u16)> = VecDeque::new();
    for h in &hosts {
        for p in ports {
            jobs.push_back((*h, *p));
        }
    }
    let total = jobs.len();
    if total == 0 {
        return Vec::new();
    }
    let jobs = Arc::new(Mutex::new(jobs));
    let done = Arc::new(AtomicUsize::new(0));
    let found: Arc<Mutex<Vec<(Ipv4Addr, u16, u64)>>> = Arc::new(Mutex::new(Vec::new()));
    let timeout = Duration::from_millis(timeout_ms);
    let workers = total.min(128);
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let jobs = jobs.clone();
        let done = done.clone();
        let found = found.clone();
        let on_progress = on_progress.clone();
        handles.push(std::thread::spawn(move || {
            loop {
                let job = jobs.lock().unwrap().pop_front();
                let Some((ip, port)) = job else { break };
                let addr = SocketAddr::from((ip, port));
                let t0 = Instant::now();
                let ok = TcpStream::connect_timeout(&addr, timeout).is_ok();
                let ms = t0.elapsed().as_millis() as u64;
                if ok {
                    found.lock().unwrap().push((ip, port, ms));
                }
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                if d % 32 == 0 || d == total {
                    on_progress(d, total);
                }
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    // 按主机聚合（BTreeMap 使结果按 IP 数值排序）
    let mut by_ip: BTreeMap<Ipv4Addr, ScanHost> = BTreeMap::new();
    for (ip, port, ms) in found.lock().unwrap().drain(..) {
        let e = by_ip.entry(ip).or_insert_with(|| ScanHost {
            ip: ip.to_string(),
            ms: u64::MAX,
            ports: Vec::new(),
            lanmate: false,
        });
        e.ports.push(port);
        e.ms = e.ms.min(ms.max(1));
        if port == crate::TCP_PORT || port == crate::HTTP_PORT {
            e.lanmate = true;
        }
    }
    by_ip
        .into_values()
        .map(|mut h| {
            h.ports.sort_unstable();
            h
        })
        .collect()
}

/// TCP 端口探测：true = 可连通。
pub fn port_check(host: &str, port: u16, timeout_ms: u64) -> Result<bool, String> {
    let addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("无法解析目标地址: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err("无法解析目标地址".into());
    }
    let timeout = Duration::from_millis(timeout_ms);
    for a in addrs {
        if TcpStream::connect_timeout(&a, timeout).is_ok() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 调系统 ping（4 次，单次等待 1 秒），返回完整输出文本。
pub fn run_ping(host: &str) -> Result<String, String> {
    let out = std::process::Command::new("ping")
        .args(["-n", "4", "-w", "1000", host])
        .output()
        .map_err(|e| e.to_string())?;
    let mut s = decode_output(&out.stdout);
    if s.trim().is_empty() {
        s = decode_output(&out.stderr);
    }
    Ok(s)
}

/// 调系统 tracert 路由追踪（不解析域名，最多 15 跳），逐行回调输出。
pub fn run_tracert(host: &str, mut on_line: impl FnMut(String)) -> Result<(), String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = Command::new("tracert")
        .args(["-d", "-h", "15", host])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdout = child.stdout.take().ok_or("无法读取 tracert 输出")?;
    // tracert 用 \r 原地刷新逐跳进度，按 \r / \n 任一分行即可拿到渐进输出
    let mut buf: Vec<u8> = Vec::new();
    let mut byte = [0u8; 1];
    let flush = |buf: &mut Vec<u8>, on_line: &mut dyn FnMut(String)| {
        if buf.is_empty() {
            return;
        }
        let line = decode_output(buf).trim().to_string();
        buf.clear();
        if !line.is_empty() {
            on_line(line);
        }
    };
    loop {
        match stdout.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                if byte[0] == b'\r' || byte[0] == b'\n' {
                    flush(&mut buf, &mut on_line);
                } else {
                    buf.push(byte[0]);
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    flush(&mut buf, &mut on_line);
    let _ = child.wait();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_host_accepts_ip_and_rejects_junk() {
        assert!(valid_host("127.0.0.1"));
        assert!(valid_host("192.168.1.1"));
        assert!(valid_host("my-pc.local"));
        assert!(!valid_host(""));
        assert!(!valid_host("a b"));
        assert!(!valid_host("x;del"));
        assert!(!valid_host("&calc"));
    }

    #[test]
    fn subnet_hosts_254_or_255() {
        let hosts = subnet_hosts();
        assert!(hosts.is_empty() || hosts.len() == 254 || hosts.len() == 255);
    }

    #[test]
    fn port_check_loopback_closed_ok() {
        // 用一个大概率未监听的高位端口验证「不通」路径
        let open = port_check("127.0.0.1", 59999, 300).unwrap_or(false);
        assert!(!open);
    }

    #[test]
    fn ping_loopback_contains_ttl() {
        let out = run_ping("127.0.0.1").unwrap();
        assert!(out.to_lowercase().contains("ttl"));
    }
}
