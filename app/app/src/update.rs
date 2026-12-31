//! 应用自更新：局域网邻居更新源、自定义更新源、Windows 上的改名置换与回滚。

#[cfg(windows)]
use super::shares::{make_id, save_shares_to, shares_json_path};
#[cfg(windows)]
use super::state::AppState;
use super::*;

// ---------- 应用自更新 ----------
// 渠道：① 局域网内版本更新的机器（NEEDUPD → FILE| 回包 → 下载）；
//      ② GitHub Releases（有外网时）；③ 自定义 latest.json 更新源（企业内网自建）。
// 安装：仅 Windows 支持应用内替换（改名置换：.old 备份 + .new 就位 + 拉起新进程 + 秒退回滚），
// macOS / Linux 的程序包是 .app / deb / AppImage，需下载对应平台安装包手动安装。

/// 本机应用版本与运行平台（前端检查更新 / 判断能否从局域网邻居获取更新包）。
#[derive(Serialize)]
pub(crate) struct SelfUpdateInfo {
    version: String,
    /// 当前可执行文件路径
    exe_path: String,
    /// "windows" / "macos" / "linux"
    os: String,
    /// "x86_64" / "aarch64"
    arch: String,
}

#[tauri::command]
pub(crate) fn self_update_info() -> SelfUpdateInfo {
    let exe_path = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    SelfUpdateInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        exe_path,
        os: lanmate_core::os_id().into(),
        arch: lanmate_core::arch_id().into(),
    }
}

/// 向局域网内指定机器请求更新（NEEDUPD|我的版本，控制消息不经聊天落库）。
/// 只有 Windows 能接收邻居回传的程序包并在应用内替换。
#[tauri::command]
pub(crate) fn request_update(state: State<AppState>, peer_id: String) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("当前平台请下载对应系统的安装包更新".into());
    }
    let peer = state
        .discovery
        .peers
        .get(&peer_id)
        .ok_or_else(|| "对方已离线".to_string())?;
    let sp = state.self_peer.lock().unwrap().clone();
    if !peer.same_platform(&sp.os, lanmate_core::arch_id()) {
        return Err("对方是其它系统的机器，程序包不通用".into());
    }
    transport::send_chat(
        &peer,
        &format!("NEEDUPD|{}", env!("CARGO_PKG_VERSION")),
        &sp.id,
        &sp.user,
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// 用系统默认浏览器打开更新下载页（仅允许 http(s)）。
#[tauri::command]
pub(crate) fn open_url(url: String) -> Result<(), String> {
    lanmate_core::platform::open_url(&url).map_err(|e| e.to_string())
}

/// 读取自定义更新源 URL（空串 = 未配置；latest.json 格式 {version, notes, url, sha256}）。
#[tauri::command]
pub(crate) fn get_update_url() -> String {
    lanmate_core::config::load_config()
        .get("update_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .trim_end_matches('/')
        .to_string()
}

/// 保存自定义更新源 URL（空串清除）。
#[tauri::command]
pub(crate) fn set_update_url(url: String) -> Result<(), String> {
    let u = url.trim().trim_end_matches('/').to_string();
    if !u.is_empty() && !u.starts_with("http://") && !u.starts_with("https://") {
        return Err("更新源必须是 http(s) URL".into());
    }
    lanmate_core::config::save_config_key("update_url", serde_json::json!(u))
        .map_err(|e| format!("写入配置失败: {e}"))
}

/// 安装已下载的新版本（仅 Windows）：SHA-256 校验 → 改名置换 → 拉起新进程 → 本进程退出。
#[tauri::command]
pub(crate) fn apply_self_update(
    new_path: String,
    expect_sha256: Option<String>,
) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("当前平台请下载对应系统的安装包更新".into());
    }
    let cur = std::env::current_exe().map_err(|e| format!("定位自身失败: {e}"))?;
    let new_p = PathBuf::from(&new_path);
    if !new_p.is_file() {
        return Err("更新文件不存在（可能下载中断）".into());
    }
    if cur == new_p {
        return Err("更新文件不能是自身".into());
    }
    if let Some(expect) = expect_sha256
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let got = lanmate_core::files::compute_sha256(&new_p).map_err(|e| e.to_string())?;
        if !got.eq_ignore_ascii_case(expect) {
            let _ = std::fs::remove_file(&new_p);
            return Err(format!(
                "SHA-256 校验失败，已删除可疑文件（期望 {expect}，实际 {got}）"
            ));
        }
    }
    stage_and_spawn_update(&cur, &new_p).map_err(|e| e.to_string())
}

/// 改名置换的纯文件步骤（不含拉起进程，可单测）：
/// 备份 .bak → 新包挪到 .new → 当前 exe 改名 .old → .new 就位。
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn stage_update_files(
    cur: &std::path::Path,
    new: &std::path::Path,
) -> std::io::Result<()> {
    let cur_bak = cur.with_extension("exe.bak");
    let cur_old = cur.with_extension("exe.old");
    let cur_new = cur.with_extension("exe.new");

    // 备份当前版本（运行中的 exe 允许复制，兜底回滚用）
    let _ = std::fs::remove_file(&cur_bak);
    std::fs::copy(cur, &cur_bak)?;

    // 新包先挪到同目录临时名（跨盘 rename 失败则 copy 兜底）
    let _ = std::fs::remove_file(&cur_new);
    if std::fs::rename(new, &cur_new).is_err() {
        std::fs::copy(new, &cur_new)?;
        let _ = std::fs::remove_file(new);
    }

    // 运行中的 exe 允许改名；改名失败说明被占用，中止（原始文件未动）
    let _ = std::fs::remove_file(&cur_old);
    std::fs::rename(cur, &cur_old)?;

    // 新包就位；失败则回滚旧版
    if std::fs::rename(&cur_new, cur).is_err() {
        std::fs::rename(&cur_old, cur)?;
        let _ = std::fs::remove_file(&cur_bak);
        return Err(std::io::Error::other("新版本写入失败，已回滚旧版本"));
    }
    Ok(())
}

/// 完整自更新：文件置换 → 拉起新进程 → 1.5s 存活确认（秒退则回滚）→ 退出旧进程。
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn stage_and_spawn_update(
    cur: &std::path::Path,
    new: &std::path::Path,
) -> std::io::Result<()> {
    let cur_bak = cur.with_extension("exe.bak");
    stage_update_files(cur, new)?;

    // 拉起新版本，1.5s 后确认存活
    let mut child = std::process::Command::new(cur)
        .arg("--self-updated")
        .spawn()?;
    std::thread::sleep(std::time::Duration::from_millis(1500));
    if let Ok(Some(_)) = child.try_wait() {
        // 新版本秒退：挪走新包便于排查，回滚备份并重启旧版本
        let broken = cur.with_extension("exe.broken");
        let _ = std::fs::remove_file(&broken);
        let _ = std::fs::rename(cur, &broken);
        let restored = std::fs::copy(&cur_bak, cur).is_ok();
        if restored {
            let _ = std::process::Command::new(cur).spawn();
        }
        return Err(std::io::Error::other(
            "新版本启动异常，已回滚旧版本（损坏包保留为 .broken）",
        ));
    }

    // 新版本已接管：退出旧进程
    std::process::exit(0);
}

/// 清理上次自更新留下的旧版本（.old / .new / .bak，仅 Windows 会产生）；文件被占用则留待下次。
pub(crate) fn cleanup_update_leftovers() {
    if cfg!(windows) {
        if let Ok(cur) = std::env::current_exe() {
            for ext in ["exe.old", "exe.new", "exe.bak"] {
                let _ = std::fs::remove_file(cur.with_extension(ext));
            }
        }
    }
}

/// 响应邻居的更新请求（NEEDUPD|对方版本，仅 Windows 有此能力）：
/// 对方版本比自己的旧、且与本机同为 Windows 程序包平台时，把自己的 exe 共享进文件站并按 FILE| 协议回包，
/// 对方走现有下载管线拉取（断点续传/进度/校验全复用）。
#[cfg(windows)]
pub(crate) fn respond_update_request(handle: &AppHandle, chat: &lanmate_core::transport::ChatMsg) {
    let Some(their_ver) = chat.text.strip_prefix("NEEDUPD|") else {
        return;
    };
    let my_ver = env!("CARGO_PKG_VERSION");
    if !lanmate_core::version_gt(my_ver, their_ver.trim()) {
        return;
    }
    let Some(st) = handle.try_state::<AppState>() else {
        return;
    };
    // 只把程序包共享给同平台的机器：macOS / Linux 或不同架构的邻居用不了本机的 exe
    let same_platform = st
        .discovery
        .peers
        .get(&chat.from)
        .map(|p| p.same_platform(lanmate_core::os_id(), lanmate_core::arch_id()))
        .unwrap_or(false);
    if !same_platform {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Ok(meta) = std::fs::metadata(&exe) else {
        return;
    };
    let name = format!("LANMate-{my_ver}.exe");
    let offer = files::FileOffer {
        id: make_id(&exe, meta.len()),
        name: name.clone(),
        size: meta.len(),
        path: exe,
    };
    let fresh = st
        .offers
        .write()
        .unwrap()
        .insert(offer.id.clone(), offer.clone())
        .is_none();
    if fresh {
        save_shares_to(&shares_json_path(), &st.offers);
    }
    let Some(peer) = st.discovery.peers.get(&chat.from) else {
        return;
    };
    let sp = st.self_peer.lock().unwrap().clone();
    let _ = transport::send_chat(
        &peer,
        &format!("FILE|{}|{}|{}", offer.id, offer.name, offer.size),
        &sp.id,
        &sp.user,
    );
}
