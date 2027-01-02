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

/// 仓库根目录：按本程序的位置推算（<仓库>/app/target/<配置>/examples/probe_node.exe），
/// 这样在另一个目录（如 git worktree）里编译的探针会把日志和接收目录写在自己的仓库下。
/// 程序被改名或挪过位置时改用 PROBE_ROOT 环境变量。
fn repo_root() -> std::path::PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(root) = exe.ancestors().nth(5) {
            if root.join("app").join("Cargo.toml").is_file() {
                return root.to_path_buf();
            }
        }
    }
    std::env::var("PROBE_ROOT")
        .ok()
        .map(std::path::PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Users\46712\WorkBuddy\lanMate"))
}

fn env_port(key: &str, default: u16) -> u16 {
    std::env::var(key)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(default)
}

/// 输出到 stdout 与日志文件（沙箱环境下 stdout 重定向不可靠）。
fn log(msg: &str) {
    println!("{msg}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(repo_root().join("tools").join("probe.log"))
    {
        let _ = writeln!(f, "{msg}");
    }
}

/// 从 app 的文件站拉取一个文件到 probe_recv（分发文件与语音共用）。
fn pull_from(app: &PeerInfo, fid: &str, name: &str, tag: &str) {
    let addr = std::net::SocketAddr::new(app.addr, app.http_port);
    let no_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let recv_dir = repo_root().join("tools").join("probe_recv");
    match files::download(
        addr,
        fid,
        &recv_dir,
        &|rec, tot| {
            if tot > 0 && rec % (1024 * 1024) < 64 * 1024 {
                log(&format!("[{tag}] {name} 进度 {rec}/{tot} 字节"));
            }
        },
        Some(&no_cancel),
        None,
    ) {
        Ok(path) => log(&format!(
            "[{tag}] 自动接收完成：{name} → {} ✓",
            path.display()
        )),
        Err(e) => log(&format!("[{tag}] 自动接收失败：{name}：{e}")),
    }
}

fn main() {
    let _ = std::fs::remove_file(repo_root().join("tools").join("probe.log"));
    log("=== LanMate 集成自测探针 ===");

    // 0. 文件站：probe 共享两张表情图，供 app 端「浏览他人 → 下载」真实链路测试
    let offers = files::new_table();
    let emoji_dir = repo_root().join("app").join("app").join("ui").join("emoji").join("qqPng");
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
                        sha256: None,
                    },
                );
                shared += 1;
            }
        }
    }
    // 探针自己的端口：默认 43113 / 43115；同一台机器上并排跑两套联测时用 PROBE_HTTP_PORT / PROBE_TCP_PORT 错开
    let probe_http_port: u16 = env_port("PROBE_HTTP_PORT", 43113);
    let probe_tcp_port: u16 = env_port("PROBE_TCP_PORT", 43115);

    // 1. 起一个模拟节点（修改 user/device 使其在 app 里显示为另一台机器）
    let mut probe_peer = discovery::self_info(Some("测试-悟空".into()));
    probe_peer.device = "WK-QA-PROBE".into();
    probe_peer.http_port = probe_http_port;
    probe_peer.tcp_port = probe_tcp_port;   // 43111 可能被同机的 app 占用，改用独立端口并随 announce 声明
    let probe_shared = std::sync::Arc::new(std::sync::Mutex::new(probe_peer.clone()));
    let mut disc: DiscoveryHandle = discovery::start_shared(probe_shared.clone())
        .expect("probe 启动发现失败");

    // 文件站带身份：app 的兜底发现（POST /announce）能把 probe 加进在线表，反向也登记 app
    // 句柄要留到作用域结束：drop 会停掉文件站。这里不再读它，所以名字带下划线
    let _station = files::start_station(
        probe_http_port,
        offers.clone(),
        Some(files::StationIdentity::new(probe_shared, disc.peers.clone())),
    )
    .expect("probe 文件站启动失败");
    log(&format!("[0] probe 文件站已启动（端口 {probe_http_port}），共享 {shared} 个文件"));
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
    let msg_id = transport::send_chat(&app, "探针测试消息：你好LanMate！", &probe_peer.id, &probe_peer.user)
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
    let tp = transport::start_on(tx, probe_tcp_port).ok();
    if tp.is_none() {
        log(&format!("[5] 端口 {probe_tcp_port} 监听失败，probe 无法收消息"));
    }
    let recv_dir = repo_root().join("tools").join("probe_recv");
    let _ = std::fs::create_dir_all(&recv_dir);
    // 互动功能联测：
    // - PROBE_NUDGE=1 向 app 发一个抖动；PROBE_VOICE=<音频文件> 把它共享进文件站并按 VOICE| 协议发给 app；
    // - PROBE_CTL=a;;b;;c 依次向 app 发送这些控制消息（「CTL|」之后的内容），每条间隔 3 秒。
    // 都延迟 PROBE_EXTRA_DELAY 秒（默认 40），给联测脚本留出打开聊天窗口的时间。
    if std::env::var("PROBE_NUDGE").is_ok()
        || std::env::var("PROBE_VOICE").is_ok()
        || std::env::var("PROBE_CTL").is_ok()
    {
        let delay: u64 = std::env::var("PROBE_EXTRA_DELAY")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(40);
        let app_x = app.clone();
        let (from_id, from_name) = (probe_peer.id.clone(), probe_peer.user.clone());
        let offers_x = offers.clone();
        std::thread::Builder::new()
            .name("probe-extras".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_secs(delay));
                if std::env::var("PROBE_NUDGE").is_ok() {
                    match transport::send_chat(&app_x, "NUDGE|", &from_id, &from_name) {
                        Ok(_) => log("[nudge] 已向 app 发送抖动"),
                        Err(e) => log(&format!("[nudge] 抖动发送失败：{e}")),
                    }
                }
                if let Ok(path) = std::env::var("PROBE_VOICE") {
                    let p = std::path::PathBuf::from(&path);
                    let Ok(meta) = std::fs::metadata(&p) else {
                        log(&format!("[voice] 找不到音频文件 {path}"));
                        return;
                    };
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "probe-voice.wav".into());
                    let ms: u64 = std::env::var("PROBE_VOICE_MS").ok().and_then(|s| s.parse().ok()).unwrap_or(1500);
                    offers_x.write().unwrap().insert(
                        "probe-voice".into(),
                        files::FileOffer { id: "probe-voice".into(), name: name.clone(), size: meta.len(), path: p, sha256: None },
                    );
                    match transport::send_chat(
                        &app_x,
                        &format!("VOICE|probe-voice|{name}|{}|{ms}", meta.len()),
                        &from_id,
                        &from_name,
                    ) {
                        Ok(_) => log(&format!("[voice] 已向 app 发送语音：{name}（{ms} 毫秒）")),
                        Err(e) => log(&format!("[voice] 语音发送失败：{e}")),
                    }
                }
                if let Ok(list) = std::env::var("PROBE_CTL") {
                    for item in list.split(";;").map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        // 大屏联测：WALLIMG|<文件名>|{base} → 先共享一张 1×1 的 PNG，再按 WALLIMG| 协议发给 app
                        let item = if let Some(rest) = item.strip_prefix("WALLIMG|") {
                            let name = rest.split('|').next().unwrap_or("probe-wall.png").to_string();
                            const PNG: [u8; 70] = [
                                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
                                0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 218, 99, 252, 207, 192, 80, 15, 0,
                                4, 133, 1, 128, 132, 169, 140, 33, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
                            ];
                            let path = repo_root().join("tools").join("probe_recv").join(&name);
                            if std::fs::write(&path, PNG).is_ok() {
                                offers_x.write().unwrap().insert(
                                    "probe-wall".into(),
                                    files::FileOffer { id: "probe-wall".into(), name: name.clone(), size: PNG.len() as u64, path, sha256: None },
                                );
                            }
                            let base = format!("http://127.0.0.1:{probe_http_port}");
                            format!("WALLIMG|probe-wall|{name}|{base}")
                        } else {
                            item.to_string()
                        };
                        match transport::send_chat(&app_x, &format!("CTL|{item}"), &from_id, &from_name) {
                            Ok(_) => log(&format!("[ctl] 已向 app 发送控制消息：{item}")),
                            Err(e) => log(&format!("[ctl] 控制消息 {item} 发送失败：{e}")),
                        }
                        std::thread::sleep(Duration::from_secs(3));
                    }
                }
            })
            .ok();
    }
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
        let mut ctl_voted: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut ctl_joined: std::collections::HashSet<String> = std::collections::HashSet::new();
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
                            pull_from(&app, fid, name, "pull");
                        }
                    }
                    if let Some(v) = c.text.strip_prefix("VOICE|") {
                        let parts: Vec<&str> = v.splitn(4, '|').collect();
                        if parts.len() == 4 {
                            let (fid, name, _size, ms) = (parts[0], parts[1], parts[2], parts[3]);
                            log(&format!("[voice] 收到语音：{name}（{ms} 毫秒，fid={fid}），开始自动接收…"));
                            pull_from(&app, fid, name, "voice");
                        }
                    }
                    // 测速联测：收到测速请求后共享一份 4 MB 的临时数据；对方测完后清理
                    if c.text == "CTL|SPEED" {
                        let path = recv_dir.join("probe_speed.bin");
                        if std::fs::write(&path, vec![0u8; 4 * 1024 * 1024]).is_ok() {
                            let size = 4u64 * 1024 * 1024;
                            offers.write().unwrap().insert(
                                "probe-speed".into(),
                                files::FileOffer { id: "probe-speed".into(), name: "测速数据 4MB.bin".into(), size, path, sha256: None },
                            );
                            let _ = transport::send_chat(&app, &format!("CTL|SPEED-READY|probe-speed|测速数据 4MB.bin|{size}"), &probe_peer.id, &probe_peer.user);
                            log("[speed] 已共享 4 MB 测速数据");
                        }
                    }
                    if c.text == "CTL|SPEED-DONE" {
                        if let Some(o) = offers.write().unwrap().remove("probe-speed") {
                            let _ = std::fs::remove_file(o.path);
                        }
                        log("[speed] 测速结束，已清理临时数据");
                    }
                    // 投票联测：收到 app 发起（或更新）的投票后，等 2 秒替「第一位同事」投出一票
                    if let Some(poll) = c.text.strip_prefix("CTL|POLL|") {
                        log(&format!("[ctl] 收到投票/接龙：{poll}"));
                        let v: serde_json::Value = serde_json::from_str(poll).unwrap_or_default();
                        let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        let open_poll = v.get("opts").and_then(|o| o.as_array())
                            .map(|a| !a.is_empty() && a[0].get("n").is_some())
                            .unwrap_or(false)
                            && !v.get("closed").and_then(|x| x.as_bool()).unwrap_or(true);
                        if open_poll && ctl_voted.insert(id.clone()) {
                            let app_v = app.clone();
                            let (id_v, name_v, pid) = (probe_peer.id.clone(), probe_peer.user.clone(), id.clone());
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_secs(2));
                                match transport::send_chat(&app_v, &format!("CTL|VOTE|{pid}|0"), &id_v, &name_v) {
                                    Ok(_) => log(&format!("[ctl] 已投票：{pid}")),
                                    Err(e) => log(&format!("[ctl] 投票发送失败：{e}")),
                                }
                            });
                        }
                        // 接龙联测：收到接龙后，等 2 秒替「第一位同事」接上一项
                        let is_chain = v.get("kind").and_then(|x| x.as_str()) == Some("chain")
                            && !v.get("closed").and_then(|x| x.as_bool()).unwrap_or(true);
                        if is_chain && ctl_joined.insert(id.clone()) {
                            let app_c = app.clone();
                            let (from_c, name_c, cid) = (probe_peer.id.clone(), probe_peer.user.clone(), id.clone());
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_secs(2));
                                match transport::send_chat(&app_c, &format!("CTL|JOIN|{cid}|{name_c} · 负责订会议室"), &from_c, &name_c) {
                                    Ok(_) => log(&format!("[ctl] 已接龙：{cid}")),
                                    Err(e) => log(&format!("[ctl] 接龙发送失败：{e}")),
                                }
                            });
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
