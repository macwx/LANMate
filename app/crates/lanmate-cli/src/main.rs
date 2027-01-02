//! LanMate 命令行。
//!
//! 在终端、脚本、没有桌面的服务器上，向局域网里运行LanMate的电脑发送文件、文件夹或文字。
//! 对方电脑上看到的效果与「批量分发」一致：默认自动接收，保存到接收目录。
//!
//! ```text
//! lanmate-cli devices                         # 列出在线设备
//! lanmate-cli send --to 张三 报告.pdf ./照片   # 发送文件；文件夹会打包成 zip
//! lanmate-cli send --to 192.168.1.20 a.txt    # 按地址发送
//! lanmate-cli text --to 张三 "今晚八点开会"     # 发送一段文字
//! ```

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use lanmate_core::files::{self, FileOffer, StationIdentity};
use lanmate_core::peer::PeerInfo;
use lanmate_core::{discovery, transport};

/// 本命令行在对方设备列表里显示的名字。
const CLI_USER: &str = "命令行";

#[derive(Parser)]
#[command(
    name = "lanmate-cli",
    version,
    about = "LanMate 命令行：向局域网里运行LanMate的电脑发送文件、文件夹或文字"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 列出局域网里在线的LanMate设备
    Devices {
        /// 收集广播的时间（秒）
        #[arg(long, default_value_t = 3.0)]
        wait: f32,
    },
    /// 发送文件或文件夹（文件夹会打包成 zip）
    Send {
        /// 目标设备：昵称（需能唯一确定）或 IP 地址
        #[arg(long)]
        to: String,
        /// 对方的消息端口（默认 43111）
        #[arg(long, default_value_t = lanmate_core::TCP_PORT)]
        port: u16,
        /// 等待对方接收完成的秒数；0 表示发出请求后立即返回
        #[arg(long, default_value_t = 120)]
        timeout: u64,
        /// 文件或文件夹路径
        paths: Vec<PathBuf>,
    },
    /// 发送一段文字（出现在对方的聊天里）
    Text {
        /// 目标设备：昵称（需能唯一确定）或 IP 地址
        #[arg(long)]
        to: String,
        /// 对方的消息端口（默认 43111）
        #[arg(long, default_value_t = lanmate_core::TCP_PORT)]
        port: u16,
        /// 文字内容；省略时从标准输入读取
        message: Option<String>,
    },
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Cmd::Devices { wait } => devices(wait),
        Cmd::Send { to, port, timeout, paths } => send(to, port, timeout, paths),
        Cmd::Text { to, port, message } => text(to, port, message),
    };
    std::process::exit(code);
}

/// 命令行自己的身份。`http_port` 是本次临时文件站的端口；为 0 表示只查询、不登记。
fn cli_identity(http_port: u16) -> PeerInfo {
    let mut me = discovery::self_info(Some(CLI_USER.into()));
    me.id = format!("cli-{}", std::process::id());
    me.user = CLI_USER.into();
    me.tcp_port = 0;
    me.http_port = http_port;
    me
}

/// 把目标解析成对端信息：IP 地址直接使用；昵称先听广播，听不到再向网段内各机器逐个查询。
fn resolve_target(spec: &str, tcp_port: u16) -> Result<PeerInfo, String> {
    if let Ok(ip) = spec.parse::<IpAddr>() {
        return Ok(PeerInfo {
            id: format!("cli-target-{ip}"),
            device: spec.into(),
            user: spec.into(),
            os: String::new(),
            arch: None,
            tls: None,
            version: String::new(),
            addr: ip,
            tcp_port,
            http_port: lanmate_core::HTTP_PORT,
            status: None,
            signature: None,
            auth: None,
        });
    }
    let found = discover(Duration::from_secs(3));
    let exact: Vec<&PeerInfo> = found.iter().filter(|p| p.user == spec).collect();
    let picked = match exact.len() {
        1 => exact[0].clone(),
        0 => {
            let fuzzy: Vec<&PeerInfo> = found.iter().filter(|p| p.user.contains(spec)).collect();
            match fuzzy.len() {
                1 => fuzzy[0].clone(),
                0 => return Err(format!("没有找到昵称为「{spec}」的在线设备")),
                _ => {
                    return Err(format!(
                        "昵称包含「{spec}」的设备不止一台：{}",
                        fuzzy.iter().map(|p| p.user.as_str()).collect::<Vec<_>>().join("、")
                    ))
                }
            }
        }
        _ => {
            return Err(format!(
                "昵称为「{spec}」的设备不止一台，请改用 IP 地址（--to 地址）"
            ))
        }
    };
    Ok(PeerInfo {
        tcp_port,
        ..picked
    })
}

/// 发现在线设备：先被动听广播，再（没听到时）向网段内各机器的文件站逐个查询。
fn discover(duration: Duration) -> Vec<PeerInfo> {
    let mut found = discovery::listen(duration);
    if found.is_empty() {
        let probe = cli_identity(0);
        let table = Arc::new(lanmate_core::peer::PeerTable::new());
        discovery::scan_register(&discovery::fallback_hosts(), &probe, &table);
        found = table.snapshot();
    }
    found
}

fn devices(wait: f32) -> i32 {
    let found = discover(Duration::from_secs_f32(wait.max(0.5)));
    if found.is_empty() {
        println!("没有发现在线的LanMate设备。请确认对方已打开LanMate，并与本机在同一局域网内。");
        return 1;
    }
    println!("{:<16} {:<20} {:<16} {:<14} {:<6} {}", "昵称", "设备名", "地址", "系统", "加密", "版本");
    for p in found {
        let os = match &p.arch {
            Some(a) => format!("{}/{}", p.os, a),
            None => p.os.clone(),
        };
        // 「加密」一列为“是”时，发往该设备的文字会走加密通道
        println!(
            "{:<16} {:<20} {:<16} {:<14} {:<6} {}",
            p.user,
            p.device,
            p.addr,
            os,
            if p.tls.is_some() { "是" } else { "" },
            p.version
        );
    }
    0
}

/// 收集要发送的文件：普通文件原样发送，文件夹打包成 zip（放在临时目录）。
fn collect(paths: &[PathBuf]) -> Result<Vec<(PathBuf, String)>, String> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            let zip_path = zip_folder(p)?;
            out.push((zip_path, format!("{}.zip", folder_name(p))));
        } else if p.is_file() {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "未命名".into());
            out.push((p.clone(), name));
        } else {
            return Err(format!("找不到文件或文件夹：{}", p.display()));
        }
    }
    Ok(out)
}

fn folder_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "文件夹".into())
}

fn zip_folder(src: &Path) -> Result<PathBuf, String> {
    let out_dir = std::env::temp_dir().join(format!("lanmate-cli-{}", std::process::id()));
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let out_path = out_dir.join(format!("{}.zip", folder_name(src)));
    let file = std::fs::File::create(&out_path).map_err(|e| format!("创建压缩包失败: {e}"))?;
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut items = Vec::new();
    collect_recursive(src, src, &mut items)?;
    if items.is_empty() {
        return Err(format!("文件夹是空的：{}", src.display()));
    }
    for (path, rel) in items {
        zw.start_file(rel.clone(), opts)
            .map_err(|e| format!("写入 {rel} 失败: {e}"))?;
        let mut f = std::fs::File::open(&path).map_err(|e| format!("打开 {} 失败: {e}", path.display()))?;
        std::io::copy(&mut f, &mut zw).map_err(|e| format!("压缩 {rel} 失败: {e}"))?;
    }
    zw.finish().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())?;
    Ok(out_path)
}

fn collect_recursive(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("读取目录失败 {}: {e}", dir.display()))?;
    for entry in rd.flatten() {
        let p = entry.path();
        let rel = p
            .strip_prefix(root)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        if p.is_dir() {
            collect_recursive(root, &p, out)?;
        } else if p.is_file() {
            out.push((p, rel));
        }
    }
    Ok(())
}

fn send(to: String, port: u16, timeout: u64, paths: Vec<PathBuf>) -> i32 {
    if paths.is_empty() {
        eprintln!("请指定要发送的文件或文件夹。");
        return 2;
    }
    let run = || -> Result<(), String> {
        let items = collect(&paths)?;
        let target = resolve_target(&to, port)?;

        // 临时文件站：对方从这里下载
        let offers = files::new_table();
        for (i, (path, name)) in items.iter().enumerate() {
            let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
            offers.write().unwrap().insert(
                format!("cli-{i}"),
                FileOffer { id: format!("cli-{i}"), name: name.clone(), size, path: path.clone(), sha256: None },
            );
        }
        let me = Arc::new(Mutex::new(cli_identity(0)));
        let (done_tx, done_rx) = mpsc::channel::<String>();
        let mut identity = StationIdentity::new(me.clone(), Arc::new(lanmate_core::peer::PeerTable::new()));
        identity.on_download = Some(Arc::new(move |id, _| {
            let _ = done_tx.send(id);
        }));
        let mut station = files::start_station(0, offers.clone(), Some(identity))
            .map_err(|e| format!("启动临时文件站失败: {e}"))?;
        me.lock().unwrap().http_port = station.port();
        let me = me.lock().unwrap().clone();

        // 登记到对方：对方由此知道本机的地址和文件站端口（旧版本不支持时改用广播告知）
        let station_addr = SocketAddr::new(target.addr, target.http_port);
        let registered = files::announce(station_addr, Duration::from_secs(3), &me).is_ok();
        if !registered {
            announce_by_udp(&me, target.addr);
        }

        for (i, (_, name)) in items.iter().enumerate() {
            let size = offers.read().unwrap().values().find(|o| o.id == format!("cli-{i}")).map(|o| o.size).unwrap_or(0);
            transport::send_chat(&target, &format!("AUTOPULL|cli-{i}|{name}|{size}"), &me.id, &me.user)
                .map_err(|e| format!("发送「{name}」失败: {e}"))?;
            println!("已发出：{name}（{}）", human_size(size));
        }

        if timeout == 0 {
            return Ok(());
        }
        // 等待期间每 4 秒重新登记一次，否则对方 10 秒后会把本机当作离线
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let keep = me.clone();
        let stop_keep = stop.clone();
        let addr = station_addr;
        let keeper = std::thread::spawn(move || {
            while !stop_keep.load(std::sync::atomic::Ordering::SeqCst) {
                let _ = files::announce(addr, Duration::from_secs(2), &keep);
                std::thread::sleep(Duration::from_secs(4));
            }
        });

        let deadline = Instant::now() + Duration::from_secs(timeout);
        let mut got = std::collections::HashSet::new();
        let mut result = Ok(());
        while got.len() < items.len() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                result = Err(format!(
                    "等待超时：对方接收了 {} / {} 个文件。如果对方开启了「需确认」，需要在对方电脑上点击接收。",
                    got.len(),
                    items.len()
                ));
                break;
            }
            if let Ok(id) = done_rx.recv_timeout(left.min(Duration::from_millis(500))) {
                if got.insert(id.clone()) {
                    let name = offers.read().unwrap().get(&id).map(|o| o.name.clone()).unwrap_or(id);
                    println!("对方已接收：{name}");
                }
            }
        }
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = keeper.join();
        station.stop();
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("lanmate-cli-{}", std::process::id())));
        result
    };
    match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// 旧版本的文件站没有登记接口：直接给对方发几个 UDP 广播包告知本机身份。
fn announce_by_udp(me: &PeerInfo, target: IpAddr) {
    let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") else { return };
    let packet = discovery::encode_packet(me);
    for _ in 0..3 {
        let _ = sock.send_to(&packet, SocketAddr::new(target, lanmate_core::DISCOVERY_PORT));
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn text(to: String, port: u16, message: Option<String>) -> i32 {
    let msg = match message {
        Some(m) => m,
        None => {
            let mut buf = String::new();
            if std::io::stdin().read_to_string(&mut buf).is_err() {
                eprintln!("读取标准输入失败");
                return 2;
            }
            buf.trim_end_matches(['\r', '\n']).to_string()
        }
    };
    if msg.is_empty() {
        eprintln!("文字内容不能为空。");
        return 2;
    }
    let run = || -> Result<(), String> {
        let target = resolve_target(&to, port)?;
        let me = cli_identity(0);
        transport::send_chat(&target, &msg, &me.id, &me.user)
            .map(|_| ())
            .map_err(|e| format!("发送失败: {e}"))
    };
    match run() {
        Ok(_) => {
            println!("已发送给 {to}。");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn human_size(n: u64) -> String {
    let units = ["B", "KB", "MB", "GB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{n} B") } else { format!("{v:.1} {}", units[i]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_size_formats() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn collect_expands_folders_to_zip_and_rejects_missing() {
        let tmp = std::env::temp_dir().join(format!("lanmate-cli-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let dir = tmp.join("资料");
        std::fs::create_dir_all(dir.join("子目录")).unwrap();
        std::fs::write(dir.join("a.txt"), b"hello").unwrap();
        std::fs::write(dir.join("子目录/b.txt"), b"world").unwrap();
        std::fs::write(tmp.join("单文件.txt"), b"one").unwrap();

        let items = collect(&[tmp.join("单文件.txt"), dir.clone()]).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].1, "单文件.txt");
        assert_eq!(items[1].1, "资料.zip");
        let zip = zip::ZipArchive::new(std::fs::File::open(&items[1].0).unwrap()).unwrap();
        let mut names: Vec<String> = zip.file_names().map(|s| s.to_string()).collect();
        names.sort();
        assert_eq!(names, vec!["a.txt", "子目录/b.txt"]);

        assert!(collect(&[tmp.join("不存在.txt")]).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn target_by_ip_uses_default_ports() {
        let p = resolve_target("192.168.1.20", lanmate_core::TCP_PORT).unwrap();
        assert_eq!(p.addr.to_string(), "192.168.1.20");
        assert_eq!(p.http_port, lanmate_core::HTTP_PORT);
    }
}
