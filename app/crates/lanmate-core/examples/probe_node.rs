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
    const PROBE_TCP_PORT: u16 = 43115;

    // 1. 起一个模拟节点（修改 user/device 使其在 app 里显示为另一台机器）
    let mut probe_peer = discovery::self_info(Some("测试-悟空".into()));
    probe_peer.device = "WK-QA-PROBE".into();
    probe_peer.http_port = PROBE_HTTP_PORT;
    probe_peer.tcp_port = PROBE_TCP_PORT;   // 43111 可能被同机的 app 占用，改用独立端口并随 announce 声明
    let probe_shared = std::sync::Arc::new(std::sync::Mutex::new(probe_peer.clone()));
    let mut disc: DiscoveryHandle = discovery::start_shared(probe_shared.clone())
        .expect("probe 启动发现失败");

    // 文件站带身份：app 的兜底发现（POST /announce）能把 probe 加进在线表，反向也登记 app
    let station = files::start_station(
        PROBE_HTTP_PORT,
        offers.clone(),
        Some(files::StationIdentity::new(probe_shared, disc.peers.clone())),
    )
    .expect("probe 文件站启动失败");
    log(&format!("[0] probe 文件站已启动（端口 {PROBE_HTTP_PORT}），共享 {shared} 个文件"));
    log(&format!("[1] probe 节点已上线：{}（{}）", probe_peer.user, probe_peer.device));

    // 2. 等 app 出现在在线表（可用 PROBE_WAIT_USER 指定等待的昵称，避免局域网内其他节点抢先命中）
    let want_user = std::env::var("PROBE_WAIT_USER").ok().filter(|s| !s.is_empty());
    let mut app_peer: Option<PeerInfo> = None;
    for i in 0..60 {
        let others: Vec<PeerInfo> = disc
            .snapshot()
            .into_iter()
            .filter(|p| {
                p.id != probe_peer.id
                    && want_user.as_deref().map(|w| p.user == w).unwrap_or(true)
            })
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
    let app = app_peer
        .unwrap_or_else(|| panic!("未在 12 秒内发现 app 节点——UDP 发现链路失败"));
    log(&format!(
        "[2] 发现 app 节点：{}（{} @ {}） tcp:{}/http:{} ✓",
        app.user, app.device, app.addr, app.tcp_port, app.http_port
    ));

    // 3. TCP 消息：probe → app，app 应自动回执
    let msg_id = transport::send_chat(&app, "探针测试消息：你好大橘！", &probe_peer.id, &probe_peer.user)
        .expect("TCP 消息发送失败");
    log(&format!("[3] TCP 消息已送达并收到回执，msg_id={msg_id} ✓"));

    // 3b. 公告广播：probe → app（fire-and-forget，验证 app 的公告接收/横幅渲染链路）
    match transport::send_notice(&app, "探针公告：这是一条联测公告", &probe_peer.id, &probe_peer.user) {
        Ok(()) => log("[3b] 公告已发出（fire-and-forget）✓"),
        Err(e) => log(&format!("[3b] 公告发送失败：{e}")),
    }

    // 4. 文件站：读 app 的 /list
    let addr = std::net::SocketAddr::new(app.addr, app.http_port);
    match files::fetch_list(addr, None) {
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

    // 5. 监听入站消息 120 秒：普通消息记录；AUTOPULL（批量分发协议）自动下载到 probe_recv
    let keep_secs: u64 = std::env::var("PROBE_KEEP_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(120);
    log(&format!("[5] probe 保持在线 {keep_secs} 秒（监听消息 / AUTOPULL 自动接收）…"));
    let (tx, rx) = std::sync::mpsc::channel();
    // 43111 可能已被 app 占用（同机联测场景），监听失败不致命
    let tp = transport::start_on(tx, PROBE_TCP_PORT).ok();
    if tp.is_none() {
        log(&format!("[5] 端口 {PROBE_TCP_PORT} 监听失败，probe 无法收消息"));
    }
    let recv_dir = std::path::PathBuf::from("C:\\Users\\46712\\WorkBuddy\\lanMate\\tools\\probe_recv");
    let _ = std::fs::create_dir_all(&recv_dir);
    if let Some(mut t) = tp {
        // 5.5 更新链路演练：向 app 发 NEEDUPD（假称自己版本很旧），
        // app 应把自己的 exe 共享回来（FILE|LANMate-*.exe），probe 自动下载到 probe_recv。
        // 延迟 45s：错开 app 端 UIA 早期断言窗口，避免大文件下载干扰渲染树读取。
        let app_for_upd = app.clone();
        std::thread::Builder::new()
            .name("probe-needupd".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_secs(45));
                match transport::send_chat(&app_for_upd, "NEEDUPD|0.0.1", "probe-e2e-node", "测试-悟空") {
                    Ok(_) => log("[upd] 已发送 NEEDUPD|0.0.1 更新请求"),
                    Err(e) => log(&format!("[upd] NEEDUPD 发送失败：{e}")),
                }
            })
            .ok();
        let deadline = std::time::Instant::now() + Duration::from_secs(keep_secs);
        while std::time::Instant::now() < deadline {
            match rx.recv_timeout(deadline - std::time::Instant::now()) {
                Ok((_addr, lanmate_core::transport::Inbound::Chat(c))) => {
                    log(&format!("[in] 收到消息：{}", c.text));
                    // 更新包共享回包：FILE|fid|LANMate-x.y.z.exe|size → 自动下载（自更新演练）
                    let upd = c.text.strip_prefix("FILE|").and_then(|m| {
                        let parts: Vec<&str> = m.splitn(3, '|').collect();
                        (parts.len() == 3 && parts[1].starts_with("LANMate-"))
                            .then(|| (parts[0], parts[1]))
                    });
                    if let Some((fid, name)) = upd {
                        log(&format!("[upd] 收到更新包共享：{name}，开始下载…"));
                        let app_addr =
                            std::net::SocketAddr::new(app.addr, app.http_port);
                        let no_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                        match files::download(
                            app_addr,
                            fid,
                            &recv_dir,
                            &|_rec, _tot| {},
                            Some(&no_cancel),
                            None,
                        ) {
                            Ok(path) => log(&format!(
                                "[upd] 更新包下载完成：{} → {} ✓",
                                name,
                                path.display()
                            )),
                            Err(e) => log(&format!("[upd] 更新包下载失败：{name}：{e}")),
                        }
                        let _ = c.msg_id;
                        continue;
                    }
                    if let Some(m) = c.text.strip_prefix("AUTOPULL|") {
                        let parts: Vec<&str> = m.splitn(3, '|').collect();
                        if parts.len() == 3 {
                            let (fid, name, _size) = (parts[0], parts[1], parts[2]);
                            log(&format!("[pull] 收到分发请求：{name}（fid={fid}），开始自动接收…"));
                            let app_addr =
                                std::net::SocketAddr::new(app.addr, app.http_port);
                            let no_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                            match files::download(
                                app_addr,
                                fid,
                                &recv_dir,
                                &|rec, tot| {
                                    if tot > 0 && rec % (1024 * 1024) < 64 * 1024 {
                                        log(&format!("[pull] {name} 进度 {}/{} 字节", rec, tot));
                                    }
                                },
                                Some(&no_cancel),
                                None,
                            ) {
                                Ok(path) => log(&format!(
                                    "[pull] 自动接收完成：{} → {} ✓",
                                    name,
                                    path.display()
                                )),
                                Err(e) => log(&format!("[pull] 自动接收失败：{name}：{e}")),
                            }
                        }
                    }
                    let _ = c.msg_id;
                }
                Ok((_addr, lanmate_core::transport::Inbound::Notice { from_name, text, .. })) => {
                    log(&format!("[notice] 收到公告（{from_name}）：{text}"));
                }
                Ok(_) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(_) => break,
            }
        }
        t.stop();
        log("[5] 监听结束");
    } else {
        log("[5] 43111 被占用，probe 无法监听入站消息");
    }

    disc.stop();
    log("=== 探针自测完成 ===");
}
