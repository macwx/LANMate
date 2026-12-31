//! 网络小工具：网段扫描 / 端口探测 / ping / 路由追踪 / ARP 邻居。
//!
//! 扫描用 TCP connect（无需管理员权限）；ping / 路由追踪 / ARP 调系统命令，
//! 命令与参数按平台选择（见 `ping_args` / `trace_command` / `arp_table`）。
//! 输出先按 UTF-8 解码，失败再按中文 Windows 控制台的 GBK 解码。

use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::platform::{NoWindow, system_command};

/// 单台主机的扫描结果。
#[derive(Serialize, Clone)]
pub struct ScanHost {
    pub ip: String,
    /// 计算机名（Windows 取 NetBIOS 名，其它平台反向解析）；解析失败为空串
    pub name: String,
    /// TCP 连接耗时（毫秒，取该机所有开放端口的最小值；无连通为 0）
    pub ms: u64,
    /// 开放的端口列表
    pub ports: Vec<u16>,
    /// 是否运行LanMate（消息端口 43111 或文件站端口 43112 开放）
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

/// 这个端口是不是LanMate的（消息或文件站）。按当前生效的端口判断：
/// 端口可以用环境变量改（同机多实例联测），写死默认值会让改过端口的设备在扫描里认不出来。
pub fn is_lanmate_port(port: u16) -> bool {
    port == crate::tcp_port() || port == crate::http_port()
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
            name: String::new(),
            ms: u64::MAX,
            ports: Vec::new(),
            lanmate: false,
        });
        e.ports.push(port);
        e.ms = e.ms.min(ms.max(1));
        if is_lanmate_port(port) {
            e.lanmate = true;
        }
    }
    let mut hosts: Vec<ScanHost> = by_ip
        .into_values()
        .map(|mut h| {
            h.ports.sort_unstable();
            h.name = String::new();
            h
        })
        .collect();
    resolve_names(&mut hosts, |h| &mut h.name, |h| h.ip.clone());
    hosts
}

/// 并发为主机列表解析计算机名（最多 32 线程）。
/// macOS / Linux 的反向解析在局域网没有可用 DNS 时会长时间阻塞，所以设 6 秒总时限，超时的主机名字留空；
/// Windows 的 nbtstat 自带单次 2 秒超时，等全部线程结束。
fn resolve_names<T>(
    items: &mut [T],
    set_name: impl Fn(&mut T) -> &mut String,
    ip_of: impl Fn(&T) -> String,
) {
    use std::sync::mpsc;
    let len = items.len();
    if len == 0 {
        return;
    }
    let ips: Arc<Vec<String>> = Arc::new(items.iter().map(ip_of).collect());
    let idx = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel::<(usize, String)>();
    for _ in 0..len.min(32) {
        let tx = tx.clone();
        let idx = idx.clone();
        let ips = ips.clone();
        std::thread::spawn(move || loop {
            let i = idx.fetch_add(1, Ordering::Relaxed);
            if i >= len {
                break;
            }
            if let Some(n) = resolve_host_name(&ips[i]) {
                let _ = tx.send((i, n));
            }
        });
    }
    drop(tx);
    let deadline = (!cfg!(windows)).then(|| Instant::now() + Duration::from_secs(6));
    let mut names = Vec::new();
    loop {
        // 没有时限时给一个很大的等待值，直到全部线程结束（通道关闭）
        let wait = deadline
            .map(|d| d.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(3600));
        if wait.is_zero() {
            break;
        }
        match rx.recv_timeout(wait) {
            Ok(x) => names.push(x),
            Err(_) => break, // 全部线程结束，或已到时限
        }
    }
    for (i, name) in names {
        if let Some(item) = items.get_mut(i) {
            *set_name(item) = name;
        }
    }
}

/// 带硬超时的命令执行（超时强杀子进程返回 None），用于 nbtstat 这类可能对离线主机长时间等待的工具。
/// 只收集标准输出；子进程退出码不参与判断（ping 对不通时也靠输出文本判定）。
fn run_with_timeout(cmd: &mut std::process::Command, timeout_ms: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());
    cmd.stdin(std::process::Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    // 后台读满输出缓冲，避免子进程因管道写满而卡死
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    loop {
        match child.try_wait() {
            Ok(Some(_status)) => return reader.join().ok(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    }
}

/// 从 nbtstat 输出解析 NetBIOS 名称表，取第一个 <00> UNIQUE 注册名。
pub fn parse_nbtstat_output(text: &str) -> Option<String> {
    for line in text.lines() {
        let t = line.trim();
        let unique = t.to_uppercase().contains("UNIQUE") || t.contains("唯一");
        if t.contains("<00>") && unique {
            if let Some(name) = t.split_whitespace().next() {
                let name = name.trim();
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
        }
    }
    None
}

/// 反查 IP 对应的计算机名：Windows 用 nbtstat（NetBIOS 名，不依赖局域网 DNS）；
/// macOS / Linux 用系统反向解析（DNS / mDNS）。查不到返回 None。
pub fn resolve_host_name(host: &str) -> Option<String> {
    if !valid_host(host) {
        return None;
    }
    if cfg!(windows) {
        return netbios_name(host);
    }
    #[cfg(unix)]
    {
        return reverse_dns_name(host);
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// nbtstat 反查 Windows 计算机名，失败返回 None。
fn netbios_name(host: &str) -> Option<String> {
    let out = run_with_timeout(system_command("nbtstat").args(["-A", host]).no_window(), 2000)?;
    Some(parse_nbtstat_output(&decode_output(&out))?).filter(|s| !s.is_empty())
}

/// 系统反向解析（getnameinfo，DNS / mDNS 都交给系统解析器）。
/// 直接调用 libc：dns-lookup 这类封装在解析失败时会调用 res_init()，而 macOS 上该符号
/// 所在的系统库它没有声明链接，会导致链接失败。
#[cfg(unix)]
fn reverse_dns_name(host: &str) -> Option<String> {
    let ip: Ipv4Addr = host.parse().ok()?;
    // 逐字段赋值而不是结构体字面量：macOS / BSD 的 sockaddr_in 比 Linux 多一个 sin_len 字段
    let mut sa: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    sa.sin_family = libc::AF_INET as libc::sa_family_t;
    sa.sin_port = 0;
    sa.sin_addr.s_addr = u32::from(ip).to_be();
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly"
    ))]
    {
        sa.sin_len = std::mem::size_of::<libc::sockaddr_in>() as u8;
    }
    let mut node = [0 as libc::c_char; 256];
    // NI_NAMEREQD：必须有名字才返回，不回退成数字地址
    let rc = unsafe {
        libc::getnameinfo(
            &sa as *const libc::sockaddr_in as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
            node.as_mut_ptr(),
            node.len() as libc::socklen_t,
            std::ptr::null_mut(),
            0,
            libc::NI_NAMEREQD,
        )
    };
    if rc != 0 {
        return None;
    }
    let name = unsafe { std::ffi::CStr::from_ptr(node.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    let name = name.trim_end_matches('.').to_string();
    (!name.is_empty()).then_some(name)
}

/// ping 命令参数。Windows `-n 次数 -w 毫秒`；macOS `-c 次数 -W 毫秒`；Linux `-c 次数 -W 秒`（每次等待 1 秒）。
fn ping_args(host: &str, count: u32) -> Vec<String> {
    let count = count.to_string();
    if cfg!(windows) {
        vec!["-n".into(), count, "-w".into(), "1000".into(), host.into()]
    } else if cfg!(target_os = "macos") {
        vec!["-c".into(), count, "-W".into(), "1000".into(), host.into()]
    } else {
        vec!["-c".into(), count, "-W".into(), "1".into(), host.into()]
    }
}

/// 对方电脑公开的共享文件夹。
#[derive(Serialize, Clone)]
pub struct SmbShare {
    /// 共享名，如 "public"
    pub name: String,
    /// 备注（没有则为空）
    pub comment: String,
}

/// 列出对方电脑公开的共享文件夹（Windows 用 `net view \\主机`；其它平台没有等价的系统命令，返回空表）。
/// 管理用的隐藏共享（名字以 $ 结尾）和打印机不列出。
pub fn smb_shares(host: &str) -> Result<Vec<SmbShare>, String> {
    if !valid_host(host) {
        return Err("目标地址含非法字符".into());
    }
    if !cfg!(windows) {
        return Ok(Vec::new());
    }
    let out = system_command("net")
        .args(["view", &format!("\\\\{host}")])
        .no_window()
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("无法列出共享，可能对方未开启文件共享或需要凭据".into());
    }
    Ok(parse_net_view_output(&decode_output(&out.stdout)))
}

/// 解析 `net view` 的输出：中英文表头下的「共享名 类型 使用为 注释」，只取磁盘共享。
pub fn parse_net_view_output(text: &str) -> Vec<SmbShare> {
    let mut out = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() < 2 {
            continue;
        }
        let name = words[0];
        let is_disk = matches!(words[1], "磁盘" | "Disk" | "disk");
        if !is_disk || name.ends_with('$') {
            continue;
        }
        out.push(SmbShare {
            name: name.to_string(),
            // 磁盘共享的「使用为」一列为空，类型之后的内容都是注释
            comment: words.iter().skip(2).cloned().collect::<Vec<_>>().join(" "),
        });
    }
    out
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
    let out = system_command("ping")
        .args(ping_args(host, 4))
        .no_window()
        .output()
        .map_err(|e| e.to_string())?;
    let mut s = decode_output(&out.stdout);
    if s.trim().is_empty() {
        s = decode_output(&out.stderr);
    }
    Ok(s)
}

/// 解析常见格式的 MAC 地址（冒号 / 连字符 / 点分），返回 6 字节。
pub fn parse_mac(s: &str) -> Result<[u8; 6], String> {
    let hex: String = s
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect::<String>();
    if hex.len() != 12 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("MAC 格式应为 aa:bb:cc:dd:ee:ff（冒号、连字符或点分均可）".into());
    }
    let mut out = [0u8; 6];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
            .map_err(|_| "MAC 含非法字符".to_string())?;
    }
    Ok(out)
}

/// 构造 Wake-on-LAN magic packet：6 字节 0xFF + 16 遍目标 MAC。
pub fn wol_packet(mac: &[u8; 6]) -> Vec<u8> {
    let mut pkt = vec![0xFFu8; 6];
    for _ in 0..16 {
        pkt.extend_from_slice(mac);
    }
    pkt
}

/// 发送 Wake-on-LAN magic packet（UDP 广播）。
/// 同时向全局广播 255.255.255.255 与本机 /24 定向广播各发一份（端口 9 与 7），提高跨网段兼容性。
pub fn wol_send(mac: &str) -> Result<(), String> {
    let bytes = parse_mac(mac)?;
    let pkt = wol_packet(&bytes);
    let sock = std::net::UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| e.to_string())?;
    sock.set_broadcast(true).map_err(|e| e.to_string())?;
    let mut targets: Vec<String> = vec![
        "255.255.255.255:9".into(),
        "255.255.255.255:7".into(),
    ];
    // 本机 /24 定向广播（部分交换机不转发全局广播）
    if let Some(IpAddr::V4(me)) = crate::util::primary_local_addr() {
        let net = u32::from(me) & 0xFFFF_FF00;
        let bc = Ipv4Addr::from(net | 0x0000_00FF);
        targets.push(format!("{bc}:9"));
    }
    let mut sent = 0;
    let mut last_err = String::new();
    for t in &targets {
        match sock.send_to(&pkt, t) {
            Ok(_) => sent += 1,
            Err(e) => last_err = format!("{t}: {e}"),
        }
    }
    if sent == 0 {
        return Err(format!("全部广播目标发送失败（{last_err}）"));
    }
    Ok(())
}

/// ARP 邻居条目。
#[derive(Serialize, Clone)]
pub struct ArpEntry {
    pub ip: String,
    pub mac: String,
    /// OUI 厂商名（未识别为空串）
    pub vendor: String,
    /// 计算机名（Windows 取 NetBIOS 名，其它平台反向解析）；解析失败为空串
    pub name: String,
    /// true=动态 / false=静态
    pub dynamic: bool,
}

/// 内置常见 OUI 厂商前缀（取前 3 字节），覆盖办公与家用环境主流设备。
pub fn oui_vendor(mac: &[u8; 6]) -> &'static str {
    const T: [(&[u8; 3], &str); 48] = [
        (b"\x00\xE0\x4C", "Realtek"),
        (b"\x00\x1B\x21", "Intel"),
        (b"\x00\x1D\xD9", "Intel"),
        (b"\x00\x24\xD7", "Intel"),
        (b"\x3C\x97\x0E", "Intel"),
        (b"\x84\xA6\xC8", "Intel"),
        (b"\x8C\xEC\x4B", "Intel"),
        (b"\xA4\xBB\x6D", "Intel"),
        (b"\xB4\x6B\xFC", "Intel"),
        (b"\xD8\xBB\xC1", "Intel"),
        (b"\x00\x25\x64", "ASUSTek"),
        (b"\x18\x31\xBF", "ASUSTek"),
        (b"\x40\xB0\x76", "ASUSTek"),
        (b"\x04\xD4\xC4", "Giga-Byte"),
        (b"\x94\xDE\x80", "Giga-Byte"),
        (b"\xE0\xD5\x5E", "Micro-Star"),
        (b"\x00\x1A\xA0", "Dell"),
        (b"\x00\x21\x70", "Dell"),
        (b"\xF8\xBC\x12", "Dell"),
        (b"\x00\x1F\x29", "Hewlett-Packard"),
        (b"\x3C\xD9\x2B", "Hewlett-Packard"),
        (b"\x00\x24\xE8", "Hewlett-Packard"),
        (b"\x00\x1A\x4B", "Cisco"),
        (b"\x00\x23\x04", "Cisco"),
        (b"\x00\x23\x5A", "H3C"),
        (b"\x30\xE1\x71", "H3C"),
        (b"\x00\x0F\xE2", "Huawei"),
        (b"\x28\x6E\xD4", "Huawei"),
        (b"\x4C\x1F\xCC", "Huawei"),
        (b"\x98\xE7\xF5", "Huawei"),
        (b"\xC0\x70\x09", "Huawei"),
        (b"\x14\xC3\x44", "TP-Link"),
        (b"\x50\xC7\xBF", "TP-Link"),
        (b"\xA4\x2B\x8C", "TP-Link"),
        (b"\xC0\x06\xC3", "TP-Link"),
        (b"\x00\x11\x32", "Synology"),
        (b"\x90\x09\xD0", "Synology"),
        (b"\x00\x1C\x42", "Parallels"),
        (b"\x00\x15\x5D", "Microsoft(Hyper-V)"),
        (b"\x00\x0C\x29", "VMware"),
        (b"\x00\x50\x56", "VMware"),
        (b"\x08\x00\x27", "VirtualBox"),
        (b"\xAC\xDE\x48", "Apple"),
        (b"\xF0\x18\x98", "Apple"),
        (b"\x00\x9E\xC8", "Xiaomi"),
        (b"\x28\xCD\xC1", "Xiaomi"),
        (b"\x64\x09\x80", "Xiaomi"),
        (b"\x00\x06\x6C", "ProMos/Toshiba"),
    ];
    for (p, name) in T {
        if &mac[..3] == *p {
            return name;
        }
    }
    ""
}

/// 是否 IPv4 点分十进制字面量。
fn is_ipv4_literal(s: &str) -> bool {
    s.split('.').count() == 4
        && s.split('.')
            .all(|p| !p.is_empty() && p.len() <= 3 && p.chars().all(|c| c.is_ascii_digit()))
}

/// 宽松解析地址表里的 MAC：冒号或连字符分隔，每段 1~2 位十六进制。
/// macOS 的 arp 输出会省略前导 0（如 `0:11:22:33:44:55`），所以不能直接用 [`parse_mac`]。
fn parse_mac_loose(s: &str) -> Option<[u8; 6]> {
    let norm = s.to_ascii_lowercase().replace('-', ":");
    let mut parts = norm.split(':');
    let mut out = [0u8; 6];
    for b in out.iter_mut() {
        let p = parts.next()?;
        if p.is_empty() || p.len() > 2 || !p.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        *b = u8::from_str_radix(p, 16).ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// 解析 `arp -a` 输出为邻居列表（自动 UTF-8/GBK 解码）。兼容三种格式：
/// - Windows：`192.168.1.1  aa-bb-cc-dd-ee-ff  动态`
/// - macOS：`? (192.168.1.1) at aa:bb:cc:dd:ee:ff on en0 ifscope [ethernet]`
/// - Linux：`? (192.168.1.1) at aa:bb:cc:dd:ee:ff [ether] on enp3s0`
///
/// 没有 MAC 的条目（如 `(incomplete)`）跳过。
pub fn parse_arp_output(text: &str) -> Vec<ArpEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(ip_pos) = words
            .iter()
            .position(|w| is_ipv4_literal(w.trim_matches(['(', ')'])))
        else {
            continue;
        };
        // MAC 紧跟在 IP（Windows）或 at 关键字（macOS/Linux）之后，只在其后 3 个词内查找
        let Some(mac) = words[ip_pos + 1..]
            .iter()
            .take(3)
            .find_map(|w| parse_mac_loose(w))
        else {
            continue;
        };
        let rest = words[ip_pos + 1..].join(" ").to_ascii_lowercase();
        let dynamic = !(rest.contains("静态") || rest.contains("static") || rest.contains("permanent"));
        let vendor = oui_vendor(&mac).to_string();
        let mac: Vec<String> = mac.iter().map(|b| format!("{b:02x}")).collect();
        out.push(ArpEntry {
            ip: words[ip_pos].trim_matches(['(', ')']).to_string(),
            mac: mac.join(":"),
            vendor,
            name: String::new(),
            dynamic,
        });
    }
    out
}

/// 读取本机 ARP 表（并发反查每条邻居的计算机名）。
pub fn arp_table() -> Result<Vec<ArpEntry>, String> {
    let mut cmd = system_command("arp");
    cmd.arg("-a");
    // macOS/Linux 的 arp -a 会把地址反解成主机名，-n 保持 IP 字面量便于解析
    if cfg!(not(windows)) {
        cmd.arg("-n");
    }
    let out = cmd.no_window().output().map_err(|e| e.to_string())?;
    let text = decode_output(&out.stdout);
    let mut entries = parse_arp_output(&text);
    resolve_names(&mut entries, |e| &mut e.name, |e| e.ip.clone());
    Ok(entries)
}

/// 单次 ping，返回 RTT 毫秒（超时/失败返回 None），供持续监控循环调用。
pub fn ping_once(host: &str) -> Result<Option<u64>, String> {
    if !valid_host(host) {
        return Err("目标地址含非法字符".into());
    }
    let out = system_command("ping")
        .args(ping_args(host, 1))
        .no_window()
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Ok(None);
    }
    let s = decode_output(&out.stdout);
    // 英文 time=12ms / 中文 时间=12ms；<1ms（回环常见）无等号，单独匹配，视为 0ms
    for key in ["time=", "时间="] {
        if let Some(p) = s.find(key) {
            let rest = &s[p + key.len()..];
            if rest.starts_with('<') {
                return Ok(Some(0));
            }
            let num: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(v) = num.parse::<f64>() {
                return Ok(Some(v as u64));
            }
        }
    }
    for key in ["time<", "时间<"] {
        if s.contains(key) {
            return Ok(Some(0));
        }
    }
    Ok(None)
}

/// 路由追踪命令（最多 15 跳，不反解域名）。
/// Windows `tracert`；macOS `traceroute -w 1000`（毫秒）；Linux `traceroute -w 1`（秒），未安装时退回 `tracepath`。
fn trace_command(host: &str) -> std::process::Command {
    let mut cmd = if cfg!(windows) {
        let mut c = system_command("tracert");
        c.args(["-d", "-h", "15", host]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = system_command("traceroute");
        c.args(["-n", "-m", "15", "-w", "1000", host]);
        c
    } else {
        let mut c = system_command("traceroute");
        c.args(["-n", "-m", "15", "-w", "1", "-q", "1", host]);
        c
    };
    cmd.no_window();
    cmd
}

/// 路由追踪，逐行回调输出。
pub fn run_tracert(host: &str, mut on_line: impl FnMut(String)) -> Result<(), String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = match trace_command(host)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        // 部分发行版默认只带 tracepath，没有 traceroute
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                && cfg!(not(any(windows, target_os = "macos"))) =>
        {
            let mut fallback = system_command("tracepath");
            fallback.args(["-n", "-m", "15", host]).no_window();
            fallback
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?
        }
        Err(e) => return Err(e.to_string()),
    };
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

    /// 网段扫描里「是不是LanMate」按当前生效的端口判断（端口可以用环境变量改）。
    #[test]
    fn lanmate_ports_follow_the_configured_values() {
        assert!(is_lanmate_port(crate::tcp_port()));
        assert!(is_lanmate_port(crate::http_port()));
        assert!(!is_lanmate_port(80));
        assert!(!is_lanmate_port(445));
    }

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

    #[test]
    fn mac_formats_parse() {
        assert_eq!(parse_mac("aa:bb:cc:dd:ee:ff").unwrap(), [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
        assert_eq!(parse_mac("AA-BB-CC-DD-EE-FF").unwrap(), [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
        assert_eq!(parse_mac("aabbccddeeff").unwrap(), [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
        assert!(parse_mac("").is_err());
        assert!(parse_mac("aa:bb:cc:dd:ee").is_err());
        assert!(parse_mac("zz:bb:cc:dd:ee:ff").is_err());
    }

    #[test]
    fn magic_packet_layout() {
        let pkt = wol_packet(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
        assert_eq!(pkt.len(), 102); // 6 + 16*6
        assert!(pkt[..6].iter().all(|&b| b == 0xFF));
        for i in 0..16 {
            assert_eq!(&pkt[6 + i * 6..12 + i * 6], &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
        }
    }

    #[test]
    fn oui_lookup_known_prefixes() {
        assert_eq!(oui_vendor(&[0x00, 0xE0, 0x4C, 0, 0, 0]), "Realtek");
        assert_eq!(oui_vendor(&[0x00, 0x0C, 0x29, 0, 0, 0]), "VMware");
        assert_eq!(oui_vendor(&[0xDE, 0xAD, 0xBE, 0, 0, 0]), "");
    }

    #[test]
    fn arp_output_parses_cn_and_en() {
        let cn = "\n接口: 192.168.1.23 --- 0x8\n  Internet 地址         物理地址              类型\n  192.168.1.1           aa-bb-cc-dd-ee-ff     动态\n  192.168.1.99          00-0c-29-11-22-33     静态\n";
        let v = parse_arp_output(cn);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].ip, "192.168.1.1");
        assert_eq!(v[0].mac, "aa:bb:cc:dd:ee:ff");
        assert!(v[0].dynamic);
        assert_eq!(v[1].vendor, "VMware");
        assert!(!v[1].dynamic);
        let en = "  10.0.0.2        3c-97-0e-aa-bb-cc     dynamic\n";
        let v2 = parse_arp_output(en);
        assert_eq!(v2.len(), 1);
        assert_eq!(v2[0].vendor, "Intel");
        assert!(v2[0].dynamic);
        // 接口行（只有 IP 没有 MAC）不应被当成邻居条目
        assert!(parse_arp_output("接口: 192.168.1.23 --- 0x8\n").is_empty());
    }

    #[test]
    fn arp_output_parses_macos_and_linux() {
        let macos = "? (192.168.1.1) at aa:bb:cc:dd:ee:ff on en0 ifscope [ethernet]\n\
                     ? (192.168.1.23) at 0:11:22:33:44:55 on en0 ifscope [ethernet]\n\
                     ? (192.168.1.50) at (incomplete) on en0 ifscope [ethernet]\n\
                     printer.local (192.168.1.9) at 00:0c:29:11:22:33 on en0 ifscope permanent [ethernet]\n";
        let v = parse_arp_output(macos);
        assert_eq!(v.len(), 3, "无 MAC 的 incomplete 条目应跳过");
        assert_eq!(v[0].ip, "192.168.1.1");
        assert!(v[0].dynamic);
        assert_eq!(v[1].mac, "00:11:22:33:44:55", "省略前导 0 的 MAC 应补齐");
        assert_eq!(v[2].vendor, "VMware");
        assert!(!v[2].dynamic, "permanent 条目为静态");

        let linux = "? (192.168.1.1) at aa:bb:cc:dd:ee:ff [ether] on enp3s0\n\
                     server (192.168.1.5) at aa:bb:cc:dd:ee:ff [ether] PERMANENT on enp3s0\n";
        let v2 = parse_arp_output(linux);
        assert_eq!(v2.len(), 2);
        assert!(v2[0].dynamic);
        assert!(!v2[1].dynamic, "PERMANENT 标志为静态");
    }

    #[test]
    fn loose_mac_accepts_short_octets_and_rejects_junk() {
        assert_eq!(parse_mac_loose("0:11:22:33:44:55").unwrap(), [0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
        assert_eq!(parse_mac_loose("AA-BB-CC-DD-EE-FF").unwrap(), [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
        assert!(parse_mac_loose("(incomplete)").is_none());
        assert!(parse_mac_loose("0:11:22:33:44:55:66").is_none(), "多于 6 段");
        assert!(parse_mac_loose("aa:bb:cc:dd:ee").is_none(), "少于 6 段");
        assert!(parse_mac_loose("aa:bb:cc:dd:ee:gg").is_none(), "非十六进制");
    }

    #[test]
    fn net_view_output_parses_cn_and_en() {
        let cn = "共享名       类型                使用为  注释\r\n-------------------------------------------------------------------------------\r\nC$           磁盘                默认共享\r\nIPC$         IPC                 远程 IPC\r\npublic       磁盘                公共资料 2024\r\n打印共享     打印                打印机\r\n命令成功完成。\r\n";
        let v = parse_net_view_output(cn);
        assert_eq!(v.len(), 1, "隐藏共享和打印机不列出");
        assert_eq!(v[0].name, "public");
        assert_eq!(v[0].comment, "公共资料 2024");
        let en = "Share name  Type  Used as  Comment\r\n---------------------------------\r\npublic     Disk            Shared docs\r\nThe command completed successfully.\r\n";
        let v2 = parse_net_view_output(en);
        assert_eq!(v2.len(), 1);
        assert_eq!(v2[0].name, "public");
        assert_eq!(v2[0].comment, "Shared docs");
    }

    #[test]
    fn ping_args_match_platform_conventions() {
        let a = ping_args("192.168.1.1", 4);
        let expect: Vec<String> = if cfg!(windows) {
            ["-n", "4", "-w", "1000", "192.168.1.1"]
        } else if cfg!(target_os = "macos") {
            ["-c", "4", "-W", "1000", "192.168.1.1"]
        } else {
            ["-c", "4", "-W", "1", "192.168.1.1"]
        }
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(a, expect, "macOS 的 -W 单位是毫秒，Linux 是秒");
    }

    #[test]
    fn ping_once_loopback_returns_ms() {
        let r = ping_once("127.0.0.1").unwrap();
        assert!(r.is_some(), "loopback ping should succeed");
        assert!(r.unwrap() < 50);
    }

    #[test]
    fn nbtstat_output_parses_unique_name() {
        let cn = "\n      ZLT-PC        <00>  唯一        已注册\n      WORKGROUP     <00>  组         已注册\n      ZLT-PC        <20>  唯一        已注册\n";
        assert_eq!(parse_nbtstat_output(cn).unwrap(), "ZLT-PC");
        let en = "    DEV-01          <00>  UNIQUE      Registered\n    DEV-01          <20>  UNIQUE      Registered\n";
        assert_eq!(parse_nbtstat_output(en).unwrap(), "DEV-01");
        assert_eq!(parse_nbtstat_output("no table here"), None);
    }
}
