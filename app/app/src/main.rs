#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! LanMate 桌面客户端入口。

// 各功能模块（settings / messaging / …）用 `use super::*` 取这里列出的名字：
// 新增模块要用的类型时加在这里，不必在每个文件里重复写一遍。
pub(crate) use std::collections::hash_map::DefaultHasher;
pub(crate) use std::collections::HashMap;
pub(crate) use std::hash::{Hash, Hasher};
pub(crate) use std::net::SocketAddr;
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use std::sync::atomic::{AtomicBool, Ordering};
pub(crate) use std::sync::{mpsc, Arc, Mutex};

pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use tauri::menu::{Menu, MenuItem};
pub(crate) use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
pub(crate) use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
pub(crate) use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
pub(crate) use tauri_plugin_notification::NotificationExt;

pub(crate) use lanmate_core::files::{FileOffer, OfferTable};
pub(crate) use lanmate_core::peer::PeerInfo;
pub(crate) use lanmate_core::store::Store;
pub(crate) use lanmate_core::transport::Inbound;
pub(crate) use lanmate_core::{files, transport, DiscoveryHandle, TransportHandle};

pub(crate) use installer::InstallState;

mod deploy;
mod installer;
mod messaging;
mod nettools;
mod power;
mod screenshot;
mod settings;
mod shares;
mod shell;
mod state;
mod transfers;
mod update;
mod wall;

use state::AppState;
use settings::{lang_get, load_profile};
use shell::{
    HIDE_ON_CLOSE, NUDGE_COOLDOWN, bounce_dock, default_recv_dir, friendly_body, show_main, start_hidden,
};
use shares::{load_shares_from, restore_paste_shares, shares_json_path};
use update::cleanup_update_leftovers;
#[cfg(windows)]
use update::respond_update_request;
// 任务栏闪烁只有 Windows 有（FlashWindowEx）
#[cfg(windows)]
use shell::flash_window;


fn main() {
    cleanup_update_leftovers();
    tauri::Builder::default()
        // 单实例插件必须最先挂载：双击绿色版 lanmate-app.exe 时第二实例把路径转交运行中的实例后退出。
        // windows.rs 先发 cwd 再逐个 push args_os，所以回调的 args[0] 就是第二实例的 exe 路径。
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            crate::shell::show_main(app);
            #[cfg(windows)]
            {
                let Some(exe_str) = _args.first() else { return };
                let second = PathBuf::from(exe_str);
                let Ok(cur) = std::env::current_exe() else { return };
                if !update::portable_replacement_candidate(&second, &cur) {
                    return;
                }
                let handle = app.clone();
                std::thread::spawn(move || {
                    let newer = update::exe_version_of(&second)
                        .map(|v| lanmate_core::version_gt(&v, env!("CARGO_PKG_VERSION")))
                        .unwrap_or(false);
                    if newer {
                        if let Err(e) = update::prepare_and_launch_update(&handle, &cur, &second) {
                            let _ = handle.emit(
                                "single-instance-notice",
                                serde_json::json!({ "message": format!("新版本替换失败：{e}") }),
                            );
                        }
                    } else {
                        let _ = handle.emit(
                            "single-instance-notice",
                            serde_json::json!({ "message": "双击的程序版本不高于当前运行版本，已为你打开当前窗口" }),
                        );
                    }
                });
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        // 「按住说话」需要麦克风：页面只在本机用户按下按钮时才会申请，这里直接放行，
        // 不依赖各平台表现不一致的权限弹窗（Windows 的浏览器弹窗、Linux 的桌面门户）
        .on_permission_request(|_, kind| match kind {
            tauri::webview::PermissionKind::Microphone => tauri::webview::PermissionResponse::Allow,
            _ => tauri::webview::PermissionResponse::Default,
        })
        // 不配全局 with_handler（它会对所有热键额外触发，导致截图快捷键也弹出主窗口）；
        // 在 setup 里分别用 on_shortcut 绑定 Alt+Z（呼出主窗口）与截图快捷键。
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            messaging::get_self_info,
            messaging::get_peers,
            nettools::list_net_interfaces,
            nettools::get_bind_ip,
            nettools::set_bind_ip,
            messaging::send_chat,
            messaging::load_history,
            shares::offer_list,
            shares::offer_add,
            shares::offer_remove,
            transfers::fetch_peer_files,
            transfers::download_file,
            settings::recv_dir,
            settings::set_recv_dir,
            settings::default_recv_dir_get,
            settings::recv_policy_get,
            settings::recv_policy_set,
            settings::deploy_mode_set,
            settings::hidden_nav_get,
            settings::hidden_nav_set,
            settings::screenshot_hotkey_get,
            settings::screenshot_hotkey_set,
            settings::peer_remark_list,
            settings::peer_remark_set,
            settings::trusted_peer_set,
            settings::bool_setting_get,
            settings::bool_setting_set,
            settings::auth_info,
            settings::tls_info,
            settings::tls_set,
            settings::lang_get,
            settings::lang_set,
            settings::theme_get,
            settings::theme_set,
            screenshot::screen_capture,
            deploy::deploy_run,
            screenshot::open_screenshot_window,
            screenshot::close_screenshot_window,
            settings::open_path,
            settings::find_received,
            messaging::received_list,
            messaging::received_forget,
            messaging::received_clear,
            settings::set_nickname,
            transfers::cancel_download,
            shares::img_begin,
            shares::img_chunk,
            shares::img_finish,
            messaging::get_local_asset,
            messaging::query_peer_asset,
            messaging::send_notice,
            settings::set_status,
            settings::get_quick_phrases,
            settings::set_quick_phrases,
            settings::export_chat_text,
            settings::path_kind,
            shares::zip_folder,
            nettools::scan_subnet,
            nettools::net_ping,
            nettools::net_tracert,
            nettools::net_port_check,
            nettools::net_smb_shares,
            nettools::net_traffic,
            nettools::wol_send,
            nettools::arp_table,
            nettools::ping_once,
            settings::quick_dirs_get,
            settings::quick_dirs_set,
            settings::note_list,
            settings::note_add,
            settings::note_delete,
            settings::install_app,
            settings::uninstall_app,
            settings::get_install_state,
            settings::set_autostart,
            update::self_update_info,
            update::request_update,
            update::apply_self_update,
            update::apply_nsis_installer,
            update::download_url_to_file,
            update::get_update_url,
            update::set_update_url,
            update::open_url,
            power::lock_screen,
            power::power_off,
            shares::speed_probe_create,
            shares::speed_probe_remove,
            shares::speed_file_delete,
            shares::qr_svg,
            wall::wall_open,
            wall::wall_is_open,
            wall::wall_close
        ])
        // 演示模式：--demo [--page=xxx] 启动参数 → 页面加载后注入（README 截图用）
        // E2E：--e2e-autodispatch=path1|path2 → 注入自动分发任务（无需对话框，供自动化测试）
        .on_page_load(|webview, _payload| {
            let args: Vec<String> = std::env::args().collect();
            if args.iter().any(|a| a == "--demo") {
                let page = args
                    .iter()
                    .find(|a| a.starts_with("--page="))
                    .map(|a| a[7..].to_string())
                    .unwrap_or_else(|| "machines".into());
                let _ = webview.eval(&format!(
                    "window.__DEMO_MODE__=true;window.__DEMO_PAGE__='{}'",
                    page
                ));
            }
            if let Some(a) = args.iter().find(|a| a.starts_with("--e2e-autodispatch=")) {
                let paths = a[19..].replace('\\', "\\\\").replace('\'', "\\'");
                let _ = webview.eval(&format!(
                    "window.__E2E_DISPATCH__='{}'",
                    paths
                ));
            }
            if let Some(a) = args.iter().find(|a| a.starts_with("--e2e-drop=")) {
                let path = a[11..].replace('\\', "\\\\").replace('\'', "\\'");
                let _ = webview.eval(&format!("window.__E2E_DROP__='{}'", path));
            }
            if let Some(a) = args.iter().find(|a| a.starts_with("--e2e-export=")) {
                let path = a[13..].replace('\\', "\\\\").replace('\'', "\\'");
                let _ = webview.eval(&format!("window.__E2E_EXPORT__='{}'", path));
            }
            // E2E：把执行器轨迹和页面文字写到文件（没有系统自动化接口的平台靠它读取结果）
            if let Some(a) = args.iter().find(|a| a.starts_with("--e2e-trace-file=")) {
                let path = a[17..].replace('\\', "\\\\").replace('\'', "\\'");
                let _ = webview.eval(&format!("window.__E2E_TRACE_FILE__='{}'", path));
            }
            if args.iter().any(|a| a == "--e2e-steps") {
                let _ = webview.eval("window.__E2E_STEPS__=true");
            }
            // 互动功能联测（抖一抖 / 语音 / 聊天室 / 投票 / 收费文件 / 找电脑 / 锁屏请求 / 大屏）：锁屏时鼠标点不了窗口，
            // 由页面直接调用与点击相同的产品函数（实现在 extras.js）
            if args.iter().any(|a| a == "--e2e-interactive") {
                let _ = webview.eval("window.__E2E_INTERACTIVE__=true");
            }
            if args.iter().any(|a| a == "--self-updated") {
                let _ = webview.eval("window.__SELF_UPDATED__=true");
            }
        })
        // 关闭按钮：Windows / macOS 隐藏到托盘（退出走托盘菜单），Linux 关闭即退出；拖入文件 → 发给当前聊天会话
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                // 只拦截主窗口「关闭最小化到托盘」；截图选区窗口、大屏窗口等子窗口点关闭应直接销毁
                if HIDE_ON_CLOSE && window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            WindowEvent::DragDrop(dde) => {
                if let tauri::DragDropEvent::Drop { paths, .. } = dde {
                    if !paths.is_empty() {
                        let list: Vec<String> = paths
                            .iter()
                            .map(|p| p.to_string_lossy().into_owned())
                            .collect();
                        let _ = window
                            .app_handle()
                            .emit("drag-drop-file", serde_json::json!({ "paths": list }));
                    }
                }
            }
            _ => {}
        })
        .setup(|app| {
            // 本机身份：昵称 + 在线状态 + 个性签名。身份由发现服务、文件站共享，
            // 修改后随下一轮广播（2 秒内）同步给其他人，无需重启
            let (nick, status, sig) = load_profile();
            let mut self_peer = lanmate_core::self_info(nick);
            self_peer.status = Some(status);
            self_peer.signature = sig;
            let self_peer = Arc::new(std::sync::Mutex::new(self_peer));

            // 0. 聊天历史库
            let store = Arc::new(
                Store::open(&lanmate_core::app_config_dir().join("chat_history.db"))
                    .map_err(|e| format!("打开聊天历史库失败: {e}"))?,
            );

            // 0.1 全局热键：Alt+Z 呼出主窗口 + 可配置截图快捷键（被占用时不影响启动）
            if let Err(e) = app.global_shortcut().on_shortcut("Alt+Z", |app, _sc, ev| {
                if ev.state() == ShortcutState::Pressed {
                    show_main(app);
                }
            }) {
                eprintln!("注册全局热键 Alt+Z 失败（可能已被其它程序占用）: {e}");
            }
            let shot_hk = settings::load_shot_hotkey();
            app.manage(settings::ShotHotkey(Mutex::new(shot_hk.clone())));
            if !shot_hk.is_empty() {
                if let Err(e) = settings::register_shot_hotkey(app.handle(), &shot_hk) {
                    eprintln!("{e}");
                }
            }

            // 0.2 托盘图标（左键显示，右键菜单）
            let en = lang_get() == "en";
            let show_i = MenuItem::with_id(
                app,
                "show",
                if en { "Show window" } else { "显示主窗口" },
                true,
                None::<&str>,
            )?;
            let quit_i = MenuItem::with_id(
                app,
                "quit",
                if en { "Quit" } else { "退出" },
                true,
                None::<&str>,
            )?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;
            TrayIconBuilder::with_id("main-tray")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("LanMate")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "show" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)
                .map_err(|e| format!("创建托盘图标失败: {e}"))?;

            // 1. UDP 发现
            let discovery = lanmate_core::discovery::start_shared(self_peer.clone())
                .map_err(|e| format!("启动发现服务失败（请检查防火墙/端口 43110 占用）: {e}"))?;
            let peers_watch = discovery.peers.clone();

            // 2. TCP 消息服务 → 入站消息推给前端
            let (tx, rx) = mpsc::channel::<(SocketAddr, Inbound)>();
            // 加密传输：设置里打开过就加载证书开启（文件站与消息服务同时生效）
            let tls = Arc::new(lanmate_core::tls::TlsState::new());
            if lanmate_core::config::bool_setting("tls_enabled") {
                if let Err(e) = tls.enable(&lanmate_core::app_config_dir()) {
                    eprintln!("开启加密传输失败: {e}");
                }
                self_peer.lock().unwrap().tls = tls.fingerprint();
            }
            // 带上在线表：出现过带签名身份的节点，之后发不带签名的消息会被拒绝（降级冒充）
            let transport = transport::start_with_identity(
                tx,
                lanmate_core::tcp_port(),
                Some(tls.clone()),
                Some(discovery.peers.clone()),
            )
                .map_err(|e| format!("启动消息服务失败（端口 43111 占用）: {e}"))?;

            let handle = app.handle().clone();
            let pump_store = store.clone();
            std::thread::Builder::new()
                .name("lanmate-inbox-pump".into())
                .spawn(move || {
                    let mut nudge_at: HashMap<String, std::time::Instant> = HashMap::new();
                    for (_addr, inbound) in rx {
                        match inbound {
                            Inbound::Chat(chat) => {
                                // 更新请求控制消息（NEEDUPD|对方版本）：不落库、不进聊天。
                                // 只有 Windows 响应：其它平台的程序包无法在应用内替换。
                                // （以前这条 if 整个只在 Windows 编译，macOS / Linux 上会把「NEEDUPD|x.y.z」原样显示在聊天里）
                                if chat.text.starts_with("NEEDUPD|") {
                                    // 只把本机程序包共享给身份经过验证的邻居：未验证的请求方可能在冒充同网段的机器
                                    #[cfg(windows)]
                                    if chat.auth.is_some() {
                                        respond_update_request(&handle, &chat);
                                    }
                                    continue;
                                }
                                // 软件部署控制消息：不落库、不进聊天
                                if chat.text.starts_with("DEPLOY|") {
                                    // 部署包的发送方身份经过验证（`auth` 是校验通过的公钥）时才允许之后运行它
                                    let verified = chat.auth.is_some();
                                    if verified {
                                        if let Some(st) = handle.try_state::<AppState>() {
                                            if let Some(name) = chat.text.split('|').nth(2) {
                                                deploy::allow_deploy_package(&st, name);
                                            }
                                        }
                                    }
                                    let _ = handle.emit(
                                        "deploy-inbound",
                                        &serde_json::json!({
                                            "from": chat.from,
                                            "from_name": chat.from_name,
                                            "text": chat.text,
                                            "verified": verified,
                                        }),
                                    );
                                    continue;
                                }
                                if chat.text.starts_with("DEPLOY-RESULT|") {
                                    let _ = handle.emit("deploy-result", &chat);
                                    continue;
                                }
                                // 控制消息（CTL|…）：找电脑、公共聊天室、投票、收取文件、剪贴板接力、
                                // 远程锁屏关机等互动功能的信令。不进聊天记录，单独转发给前端；
                                // 送达回执仍由消息服务在同一条连接上自动应答。
                                if let Some(ctl) = chat.text.strip_prefix("CTL|") {
                                    // 「找电脑」：窗口藏在托盘里也要亮出来，否则对方看不到屏幕提示
                                    if ctl == "RING" {
                                        show_main(&handle);
                                    }
                                    let _ = handle.emit(
                                        "ctl-inbound",
                                        &serde_json::json!({
                                            "from": chat.from,
                                            "from_name": chat.from_name,
                                            "text": ctl,
                                            // 发送方身份是否经过验证：改剪贴板等需要信任的动作据此判断
                                            "verified": chat.auth.is_some(),
                                        }),
                                    );
                                    continue;
                                }
                                if chat.text == "NUDGE|" {
                                    let now = std::time::Instant::now();
                                    let spammed = nudge_at
                                        .get(&chat.from)
                                        .is_some_and(|t| now.duration_since(*t) < NUDGE_COOLDOWN);
                                    nudge_at.insert(chat.from.clone(), now);
                                    if spammed {
                                        continue;
                                    }
                                }
                                pump_store.insert(&chat.from, "peer", &chat.text);
                                let _ = handle.emit("chat-inbound", &chat);
                                // 未聚焦/隐藏时：闪任务栏（Windows）/ 跳动 Dock 图标（macOS）+ 系统通知
                                if let Some(w) = handle.get_webview_window("main") {
                                    let focused = w.is_focused().unwrap_or(true);
                                    let visible = w.is_visible().unwrap_or(true);
                                    if !focused || !visible {
                                        #[cfg(windows)]
                                        flash_window(&w);
                                        bounce_dock(&w);
                                        let _ = handle.notification().builder()
                                            .title(&chat.from_name)
                                            .body(&friendly_body(&chat.text))
                                            .show();
                                    }
                                }
                            }
                            Inbound::AssetQuery { from_name, .. } => {
                                let _ = handle.emit(
                                    "asset-query-inbound",
                                    &serde_json::json!({ "from_name": from_name }),
                                );
                            }
                            n @ Inbound::Notice { .. } => {
                                let _ = handle.emit("notice-inbound", &n);
                            }
                            _ => {}
                        }
                    }
                })
                .map_err(|e| format!("启动消息泵失败: {e}"))?;

            // 3. 接收目录：配置里存过就用配置值；便携模式默认在程序目录下；
            // 否则默认「用户的下载目录\LANMate」（不藏进 AppData，用户能直接找到下载的文件）
            let recv_dir: Arc<std::sync::Mutex<PathBuf>> =
                Arc::new(std::sync::Mutex::new(match lanmate_core::load_config()
                    .get("recv_dir")
                    .and_then(|v| v.as_str())
                {
                    Some(p) if !p.is_empty() => PathBuf::from(p),
                    _ => default_recv_dir(),
                }));
            let _ = std::fs::create_dir_all(&*recv_dir.lock().unwrap());

            // 4. HTTP 文件站：共享文件、身份接口（/info、/announce，供兜底发现使用），
            //    以及给手机等设备用的浏览器页面（下载共享文件、上传到接收目录）
            let offers = files::new_table();
            let mut identity =
                files::StationIdentity::new(self_peer.clone(), discovery.peers.clone());
            identity.tls = Some(tls.clone());
            identity.upload_dir = Some(recv_dir.clone());
            {
                let handle = app.handle().clone();
                let upload_inbox = store.clone();
                identity.on_upload = Some(Arc::new(move |path, size| {
                    // 收件箱登记：浏览器上传没有发送方昵称，记为空串
                    upload_inbox.record_received(
                        &path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        &path.to_string_lossy(),
                        size,
                        "",
                    );
                    let _ = handle.emit(
                        "browser-upload",
                        serde_json::json!({
                            "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                            "size": size,
                            "dir": path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
                        }),
                    );
                }));
            }
            let station = files::start_station(lanmate_core::http_port(), offers.clone(), Some(identity))
                .map_err(|e| format!("启动文件站失败（端口 43112 占用）: {e}"))?;

            // 恢复共享表：shares.json + 粘贴图片目录重建（重启后历史图片仍可预览）
            load_shares_from(&shares_json_path(), &offers);
            restore_paste_shares(&offers);
            // 大文件辅助：清理 zip_temp 下未被在架共享引用的孤儿打包文件，后台串行补齐小文件 SHA-256
            shares::cleanup_zip_temp(&offers);
            shares::backfill_offer_hashes(&offers);

            app.manage(AppState {
                self_peer,
                discovery,
                transport,
                station,
                offers,
                recv_dir,
                downloads: Arc::new(Mutex::new(HashMap::new())),
                paste: Arc::new(Mutex::new(HashMap::new())),
                store,
                tls,
                deploy_ok: Mutex::new(HashMap::new()),
            });

            // 截图选区窗口的预抓屏缓存（先抓屏再开窗，避免截到窗口自己）
            app.manage(screenshot::ShotCache::default());
            // 对端列表变化时推事件给前端立即刷新（前端 2s 轮询仅作兜底）
            {
                let handle = app.handle().clone();
                let watch = peers_watch.clone();
                std::thread::spawn(move || {
                    let mut last: Vec<String> = Vec::new();
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        let sig: Vec<String> = watch
                            .snapshot()
                            .iter()
                            .map(|p| {
                                format!(
                                    "{}|{}|{}|{}",
                                    p.id,
                                    p.user,
                                    p.addr,
                                    p.status.clone().unwrap_or_default()
                                )
                            })
                            .collect();
                        if sig != last {
                            last = sig;
                            let _ = handle.emit("peers-changed", ());
                        }
                    }
                });
            }

            // 联测（带 --e2e-… 参数启动）：窗口置顶并尽量调到前台。
            // macOS 上窗口被别的窗口完全盖住时，系统会挂起页面脚本，页面里的自动执行器就不走了
            if std::env::args().any(|a| a.starts_with("--e2e-")) {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_always_on_top(true);
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }

            // 静默启动：开机自启带 --hidden，或在设置里打开了「启动时不显示窗口」。
            // Linux 关闭即退出、托盘不一定可用，隐藏后可能找不回窗口，所以不处理。
            if start_hidden() && HIDE_ON_CLOSE {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            Ok(())
        })
        .build({
            // 便携模式（程序旁有 lanmate.portable）：WebView 缓存等由 Tauri 管理的目录
            // 也放进程序目录下的 data，整个程序目录可以随 U 盘带走
            let mut context = tauri::generate_context!();
            if lanmate_core::platform::portable_dir().is_some() {
                context.config_mut().app.app_directories_override =
                    Some(tauri::utils::config::AppDirectoriesOverride::Root("data".into()));
            }
            context
        })
        .expect("LanMate 启动失败")
        .run(|app, event| {
            // macOS：关闭按钮只是隐藏窗口，点击 Dock 图标时把主窗口调回前台
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main(app);
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = (app, event);
            }
        });
}