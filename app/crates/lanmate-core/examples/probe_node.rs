//! 集成自测探针：模拟局域网第二台机器，验证与真实 app 的全链路互通。
//!
//! 前置：lanmate-app 已在运行（监听 43110/43111/43112）。
//! 用法：cargo run -p lanmate-core --example probe_node
//!
//! 验证项：
//! 1. [发现]   probe（"测试-悟空"节点）经 UDP 广播被 app 发现（逆向验证：probe 也能收到 app 的 announce）
//! 2. [消息]   probe → app 的 TCP 消息发送成功并收到 app 的自动回执
//! 3. [文件站] probe 能读取 app 的 /list（含共享文件时逐项列出）

use std::io::Write as _;
use std::time::Duration;

use lanmate_core::discovery::{self, DiscoveryHandle};
use lanmate_core::files;
use lanmate_core::peer::PeerInfo;
use lanmate_core::transport;

/// 输出到 stdout 与日志文件（沙箱环境下 stdout 重定向不可靠）。
fn log(msg: &str) {
    println!("{msg}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("C:\\Users\\46712\\WorkBuddy\\lanMate\\tools\\probe.log")
    {
        let _ = writeln!(f, "{msg}");
    }
}

fn main() {
    let _ = std::fs::remove_file("C:\\Users\\46712\\WorkBuddy\\lanMate\\tools\\probe.log");
    log("=== 大橘 LANMate 集成自测探针 ===");

    // 0. 文件站：probe 共享两张表情图，供 app 端「浏览他人 → 下载」真实链路测试
    let offers = files::new_table();
    let emoji_dir =
        std::path::Path::new("C:\\Users\\46712\\WorkBuddy\\lanMate\\app\\app\\ui\\emoji\\qqPng");
    let mut shared = 0;
    if emoji_dir.is_dir() {
        for name in ["1.png", "2.png", "3.png"] {
            let p = emoji_dir.join(name);
            if let Ok(meta) = std::fs::metadata(&p) {
                let fname = name.to_string();
                let id = format!("probe-{fname}");
                offers.write().unwrap().insert(
                    id.clone(),
                    files::FileOffer {
                        id,
                        name: fname.clone(),
                        size: meta.len(),
                        path: p,
                    },
                );
                shared += 1;
            }
        }
    }
    const PROBE_HTTP_PORT: u16 = 43113;
    let station = files::start_station(PROBE_HTTP_PORT, offers.clone())
        .expect("probe 文件站启动失败");
    log(&format!("[0] probe 文件站已启动（端口 {PROBE_HTTP_PORT}），共享 {shared} 个文件"));

    // 1. 起一个模拟节点（修改 user/device 使其在 app 里显示为另一台机器）
    let mut probe_peer = discovery::self_info(Some("测试-悟空".into()));
    probe_peer.device = "WK-QA-PROBE".into();
    probe_peer.http_port = PROBE_HTTP_PORT;
    let mut disc: DiscoveryHandle = discovery::start(probe_peer.clone())
        .expect("probe 启动发现失败");
    log(&format!("[1] probe 节点已上线：{}（{}）", probe_peer.user, probe_peer.device));

    // 2. 等 app 出现在在线表（app 也在广播，probe 的表里会出现非 probe 的节点）
    let mut app_peer: Option<PeerInfo> = None;
    for i in 0..50 {
        let others: Vec<PeerInfo> = disc
            .snapshot()
            .into_iter()
            .filter(|p| p.id != probe_peer.id)
            .collect();
        if let Some(p) = others.into_iter().next() {
            app_peer = Some(p);
            break;
        }
        if i % 5 == 0 {
            log(&format!("    等待发现 app 节点…（{}ms）", i * 200));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let app = app_peer.expect("未在 10 秒内发现 app 节点——UDP 发现链路失败");
    log(&format!(
        "[2] 发现 app 节点：{}（{} @ {}） tcp:{}/http:{} ✓",
        app.user, app.device, app.addr, app.tcp_port, app.http_port
    ));

    // 3. TCP 消息：probe → app，app 应自动回执
    let msg_id = transport::send_chat(&app, "探针测试消息：你好大橘！", &probe_peer.id, &probe_peer.user)
        .expect("TCP 消息发送失败");
    log(&format!("[3] TCP 消息已送达并收到回执，msg_id={msg_id} ✓"));

    // 4. 文件站：读 app 的 /list
    let addr = std::net::SocketAddr::new(app.addr, app.http_port);
    match files::fetch_list(addr) {
        Ok(list) => {
            if list.is_empty() {
                println!("[4] 文件站 /list 可访问，当前共享 0 个文件（HTTP 服务正常）✓");
            } else {
                log(&format!("[4] 文件站 /list 返回 {} 个共享文件 ✓", list.len()));
                for f in &list {
                    log(&format!("    - {}（{} 字节）", f.name, f.size));
                }
            }
        }
        Err(e) => panic!("文件站读取失败：{e}"),
    }

    // 5. 反向：消息由 app 发往 probe（通过 stdin 交互不可行，改为监听 probe 的入站）
    //    此项需要 app UI 侧发送，作为人工验收项；探针保持监听 25 秒并打印任何入站消息。
    log("[5] probe 保持在线 25 秒（供截图与人工验收）…");
    let (tx, rx) = std::sync::mpsc::channel();
    // 43111 可能已被 app 占用（同机联测场景），监听失败不致命
    let tp = transport::start(tx).ok();
    if let Ok((_addr, lanmate_core::transport::Inbound::Chat(c))) =
        rx.recv_timeout(Duration::from_secs(25))
    {
        log(&format!("[5] 收到 app 发来的消息：{}", c.text));
        let _ = c.msg_id;
    } else {
        log("[5] 25 秒内无入站消息（正常，此项为人工验收）");
    }

    disc.stop();
    if let Some(mut t) = tp {
        t.stop();
    }
    log("=== 探针自测完成 ===");
}
