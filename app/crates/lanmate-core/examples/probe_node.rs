//! 集成自测探针：模拟局域网第二台机器，验证与真实 app 的全链路互通。
//!
//! 前置：lanmate-app 已在运行（监听 43110/43111/43112）。
//! 用法：cargo run -p lanmate-core --example probe_node
//!
//! 验证项：
//! 1. [发现]   probe（"测试-悟空"节点）经 UDP 广播被 app 发现（逆向验证：probe 也能收到 app 的 announce）
//! 2. [消息]   probe → app 的 TCP 消息发送成功并收到 app 的自动回执
//! 3. [文件站] probe 能读取 app 的 /list（含共享文件时逐项列出）

use std::time::Duration;

use lanmate_core::discovery::{self, DiscoveryHandle};
use lanmate_core::files;
use lanmate_core::peer::PeerInfo;
use lanmate_core::transport;

fn main() {
    println!("=== 大橘 LANMate 集成自测探针 ===");

    // 1. 起一个模拟节点（修改 user/device 使其在 app 里显示为另一台机器）
    let mut probe_peer = discovery::self_info(Some("测试-悟空".into()));
    probe_peer.device = "WK-QA-PROBE".into();
    let mut disc: DiscoveryHandle = discovery::start(probe_peer.clone())
        .expect("probe 启动发现失败");
    println!("[1] probe 节点已上线：{}（{}）", probe_peer.user, probe_peer.device);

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
            println!("    等待发现 app 节点…（{}ms）", i * 200);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let app = app_peer.expect("未在 10 秒内发现 app 节点——UDP 发现链路失败");
    println!(
        "[2] 发现 app 节点：{}（{} @ {}） tcp:{}/http:{} ✓",
        app.user, app.device, app.addr, app.tcp_port, app.http_port
    );

    // 3. TCP 消息：probe → app，app 应自动回执
    let msg_id = transport::send_chat(&app, "探针测试消息：你好大橘！", &probe_peer.id, &probe_peer.user)
        .expect("TCP 消息发送失败");
    println!("[3] TCP 消息已送达并收到回执，msg_id={msg_id} ✓");

    // 4. 文件站：读 app 的 /list
    let addr = std::net::SocketAddr::new(app.addr, app.http_port);
    match files::fetch_list(addr) {
        Ok(list) => {
            if list.is_empty() {
                println!("[4] 文件站 /list 可访问，当前共享 0 个文件（HTTP 服务正常）✓");
            } else {
                println!("[4] 文件站 /list 返回 {} 个共享文件 ✓", list.len());
                for f in &list {
                    println!("    - {}（{} 字节）", f.name, f.size);
                }
            }
        }
        Err(e) => panic!("文件站读取失败：{e}"),
    }

    // 5. 反向：消息由 app 发往 probe（通过 stdin 交互不可行，改为监听 probe 的入站 5 秒）
    //    此项需要 app UI 侧发送，作为人工验收项；探针保持监听 5 秒并打印任何入站消息。
    println!("[5] probe 保持在线 5 秒（若你在 app 里向「测试-悟空」发消息，将在此显示）…");
    let (tx, rx) = std::sync::mpsc::channel();
    let mut tp = transport::start(tx).expect("probe 消息服务启动失败");
    if let Ok((_addr, lanmate_core::transport::Inbound::Chat(c))) =
        rx.recv_timeout(Duration::from_secs(5))
    {
        println!("[5] 收到 app 发来的消息：{}", c.text);
        let _ = c.msg_id;
    } else {
        println!("[5] 5 秒内无入站消息（正常，此项为人工验收）");
    }

    disc.stop();
    tp.stop();
    println!("=== 探针自测完成 ===");
}
