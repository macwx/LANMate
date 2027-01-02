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
    /// 本次启动是否为自更新脚本替换后拉起（`--self-updated`）
    self_updated: bool,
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
        self_updated: std::env::args().any(|a| a == "--self-updated"),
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

/// 安装已下载的新版本（仅 Windows 绿色 exe）：SHA-256 校验 → 备份 .bak / 就位 .new →
/// 启动外部 PowerShell 替换脚本 → 当前进程先退出（释放 43110/43111/43112 端口与 exe 文件锁）→
/// 脚本等进程退出后替换并拉起新版，5 秒存活观察，秒退则回滚 .bak。
#[tauri::command]
pub(crate) fn apply_self_update(
    app: AppHandle,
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
    if same_path(&cur, &new_p) {
        return Err("更新文件就是当前正在运行的程序，请换一个位置的新包".into());
    }
    verify_sha256(&new_p, expect_sha256.as_deref())?;
    prepare_and_launch_update(&app, &cur, &new_p)
}

pub(crate) fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    let norm = |p: &std::path::Path| {
        let s = std::fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('/', "\\")
            .to_lowercase();
        s
    };
    norm(a) == norm(b)
}

fn verify_sha256(new_p: &std::path::Path, expect: Option<&str>) -> Result<(), String> {
    if let Some(expect) = expect.map(str::trim).filter(|s| !s.is_empty()) {
        let got = lanmate_core::files::compute_sha256(new_p).map_err(|e| e.to_string())?;
        if !got.eq_ignore_ascii_case(expect) {
            let _ = std::fs::remove_file(new_p);
            return Err(format!(
                "SHA-256 校验失败，已删除可疑文件（期望 {expect}，实际 {got}）"
            ));
        }
    }
    Ok(())
}

pub(crate) fn spawn_and_exit(app: &AppHandle) {
    // 主动释放单实例锁并退出事件循环；800ms 兜底强制退出，确保外部替换脚本等得到进程结束
    tauri_plugin_single_instance::destroy(app);
    app.exit(0);
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(800));
        std::process::exit(0);
    });
}

pub(crate) fn prepare_and_launch_update(
    app: &AppHandle,
    cur: &std::path::Path,
    new: &std::path::Path,
) -> Result<(), String> {
    let cur_bak = cur.with_extension("exe.bak");
    let cur_new = cur.with_extension("exe.new");
    let _ = std::fs::remove_file(&cur_bak);
    std::fs::copy(cur, &cur_bak).map_err(|e| format!("备份当前程序失败：{e}"))?;

    let _ = std::fs::remove_file(&cur_new);
    if std::fs::rename(new, &cur_new).is_err() {
        std::fs::copy(new, &cur_new).map_err(|e| format!("暂存新版本失败：{e}"))?;
        let _ = std::fs::remove_file(new);
    }

    let script_path = std::env::temp_dir().join(format!("lanmate-update-{}.ps1", std::process::id()));
    let script = build_update_script(cur, &cur_new, &cur_bak, std::process::id());
    // UTF-8 BOM：Windows PowerShell 5.1 没有 BOM 会把无 ASCII 路径按 ANSI 解码出错
    let mut content = String::from("\u{feff}");
    content.push_str(&script);
    std::fs::write(&script_path, content.as_bytes()).map_err(|e| format!("写入更新脚本失败：{e}"))?;

    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-WindowStyle",
        "Hidden",
        "-File",
    ])
    .arg(&script_path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    if let Err(e) = cmd.spawn() {
        let _ = std::fs::remove_file(&script_path);
        let _ = std::fs::remove_file(&cur_new);
        return Err(format!("启动更新替换程序失败：{e}"));
    }
    spawn_and_exit(app);
    Ok(())
}

/// 外部替换脚本（纯函数可单测）：等旧 PID 退出 → 重试改名 cur→old、new→cur →
/// 拉起新版观察 5 秒，秒退则回滚 .bak → 清理 .old 与脚本自身。
pub(crate) fn build_update_script(
    cur: &std::path::Path,
    new: &std::path::Path,
    bak: &std::path::Path,
    pid: u32,
) -> String {
    let ps = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
    let (c, n, b) = (ps(cur), ps(new), ps(bak));
    format!(
        r#"$ErrorActionPreference = 'Continue'
$cur = '{c}'
$new = '{n}'
$bak = '{b}'
$broken = '{b}.broken'
$old = $cur + '.old'
$proc = Get-Process -Id {pid} -ErrorAction SilentlyContinue
if ($proc) {{ $proc.WaitForExit(30000) | Out-Null }}
Start-Sleep -Milliseconds 300
$swapped = $false
for ($i = 0; $i -lt 60; $i++) {{
    try {{
        if (Test-Path -LiteralPath $old) {{ Remove-Item -LiteralPath $old -Force -ErrorAction SilentlyContinue }}
        if (Test-Path -LiteralPath $cur) {{ Move-Item -LiteralPath $cur -Destination $old -Force -ErrorAction Stop }}
        Move-Item -LiteralPath $new -Destination $cur -Force -ErrorAction Stop
        $swapped = $true
        break
    }} catch {{ Start-Sleep -Milliseconds 500 }}
}}
if ($swapped) {{
    $alive = $false
    try {{
        $p = Start-Process -FilePath $cur -ArgumentList '--self-updated' -PassThru -ErrorAction Stop
        Start-Sleep -Seconds 5
        $alive = -not $p.HasExited
    }} catch {{ $alive = $false }}
    if (-not $alive) {{
        try {{
            if (Test-Path -LiteralPath $broken) {{ Remove-Item -LiteralPath $broken -Force -ErrorAction SilentlyContinue }}
            if (Test-Path -LiteralPath $cur) {{ Move-Item -LiteralPath $cur -Destination $broken -Force -ErrorAction SilentlyContinue }}
            Copy-Item -LiteralPath $bak -Destination $cur -Force
            Start-Process -FilePath $cur
        }} catch {{}}
    }}
}} else {{
    try {{
        Copy-Item -LiteralPath $bak -Destination $cur -Force
        Start-Process -FilePath $cur
    }} catch {{}}
}}
Remove-Item -LiteralPath $old -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue
"#
    )
}

/// 用系统自带 curl.exe（Windows 10+ 内置，支持 HTTPS 与 302 跳转）把更新包下载到临时目录，
/// 可选 SHA-256 校验后返回本地路径。下载期间不阻塞 UI，并周期发送 `update-download-progress` 事件。
#[tauri::command]
pub(crate) async fn download_url_to_file(
    app: AppHandle,
    url: String,
    name: String,
    expect_sha256: Option<String>,
) -> Result<String, String> {
    if !cfg!(windows) {
        return Err("应用内自动下载升级包目前仅支持 Windows，请点击下载按钮后在浏览器中下载".into());
    }
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("下载地址必须是 http(s) URL".into());
    }
    let safe_name: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let safe_name = if safe_name.ends_with(".exe") { safe_name } else { "update-package.exe".into() };
    let dir = std::env::temp_dir().join("lanmate-update-download");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建下载临时目录失败：{e}"))?;
    let dest = dir.join(format!("{}-{}", std::process::id(), safe_name));
    let _ = std::fs::remove_file(&dest);
    let dest_clone = dest.clone();
    let app2 = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let mut cmd = std::process::Command::new("curl.exe");
        cmd.args(["-L", "--fail", "--connect-timeout", "15", "--max-time", "900", "-sS", "-o"])
            .arg(&dest_clone)
            .arg(&url);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("启动下载工具失败：{e}")))?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(920);
        loop {
            match child.try_wait() {
                Ok(Some(st)) => break Ok(st),
                Ok(None) => {
                    if std::time::Instant::now() > deadline {
                        let _ = child.kill();
                        break Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "下载超时"));
                    }
                    let received = std::fs::metadata(&dest_clone).map(|m| m.len()).unwrap_or(0);
                    let _ = app2.emit("update-download-progress", serde_json::json!({ "received": received }));
                    std::thread::sleep(std::time::Duration::from_millis(400));
                }
                Err(e) => break Err(e),
            }
        }
    })
    .await
    .map_err(|e| format!("下载线程异常：{e}"))?
    .map_err(|e| format!("下载更新包失败：{e}"))?;
    if !status.success() {
        let _ = std::fs::remove_file(&dest);
        return Err(format!("下载失败（curl 退出码 {}），请检查网络后重试", status.code().unwrap_or(-1)));
    }
    if let Err(e) = verify_sha256(&dest, expect_sha256.as_deref()) {
        return Err(e);
    }
    Ok(dest.to_string_lossy().into_owned())
}

/// 运行 NSIS 安装包（`*-setup.exe`）并退出当前实例，由安装器负责关闭残留进程、覆盖安装并建立快捷方式。
/// `silent=true` 时传 `/S` 静默安装（安装器完成不自动拉起程序，由 PREINSTALL 钩子控制）。
#[tauri::command]
pub(crate) fn apply_nsis_installer(
    app: AppHandle,
    installer_path: String,
    silent: bool,
    expect_sha256: Option<String>,
) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("当前平台请使用对应的安装包更新".into());
    }
    let p = PathBuf::from(&installer_path);
    if !p.is_file() {
        return Err("安装包文件不存在（可能已被移动或删除）".into());
    }
    if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err("请选择 Windows 安装程序（.exe）".into());
    }
    verify_sha256(&p, expect_sha256.as_deref())?;
    let mut cmd = std::process::Command::new(&p);
    if silent {
        cmd.arg("/S");
    }
    cmd.spawn().map_err(|e| format!("启动安装程序失败：{e}"))?;
    spawn_and_exit(&app);
    Ok(())
}

/// 改名置换的纯文件步骤（保留给单测验证回滚备份约定）：
/// 备份 .bak → 新包挪到 .new → 当前 exe 改名 .old → .new 就位。
#[cfg(all(test, windows))]
pub(crate) fn stage_update_files(
    cur: &std::path::Path,
    new: &std::path::Path,
) -> std::io::Result<()> {
    let cur_bak = cur.with_extension("exe.bak");
    let cur_old = cur.with_extension("exe.old");
    let cur_new = cur.with_extension("exe.new");

    let _ = std::fs::remove_file(&cur_bak);
    std::fs::copy(cur, &cur_bak)?;

    let _ = std::fs::remove_file(&cur_new);
    if std::fs::rename(new, &cur_new).is_err() {
        std::fs::copy(new, &cur_new)?;
        let _ = std::fs::remove_file(new);
    }

    let _ = std::fs::remove_file(&cur_old);
    std::fs::rename(cur, &cur_old)?;

    if std::fs::rename(&cur_new, cur).is_err() {
        std::fs::rename(&cur_old, cur)?;
        let _ = std::fs::remove_file(&cur_bak);
        return Err(std::io::Error::other("新版本写入失败，已回滚旧版本"));
    }
    Ok(())
}

/// 供单实例回调判断双击的 exe 是否可当作绿色便携包替换当前实例：
/// 文件名是 `lanmate-app.exe` 或 `LANMate-x.y.z.exe`，且不与当前运行 exe 相同。
#[cfg(windows)]
pub(crate) fn portable_replacement_candidate(second_exe: &std::path::Path, cur: &std::path::Path) -> bool {
    if !second_exe.is_file() || same_path(second_exe, cur) {
        return false;
    }
    let name = second_exe
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name == "lanmate-app.exe" || (name.starts_with("lanmate-") && name.ends_with(".exe") && !name.contains("setup"))
}

/// 读取 exe 的版本号（Windows 文件版本信息）；读不到时退化为解析文件名里的 x.y.z。
#[cfg(windows)]
pub(crate) fn exe_version_of(exe: &std::path::Path) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let p = exe.to_string_lossy().replace('\'', "''");
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("(Get-Item -LiteralPath '{p}').VersionInfo.ProductVersion")])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    if out.status.success() {
        let v = String::from_utf8_lossy(&out.stdout).trim().trim_start_matches('v').to_string();
        if v.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return Some(v);
        }
    }
    let name = exe.file_name()?.to_string_lossy();
    name.split('-')
        .nth(1)
        .map(|s| s.trim_end_matches(".exe").trim_start_matches('v').to_string())
        .filter(|s| s.chars().next().is_some_and(|c| c.is_ascii_digit()))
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
        sha256: None,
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

#[cfg(test)]
mod update_script_tests {
    use super::build_update_script;

    #[test]
    fn update_script_waits_for_old_pid_and_keeps_rollback() {
        let s = build_update_script(
            std::path::Path::new(r"C:\dir\app's.exe"),
            std::path::Path::new(r"C:\dir\app.exe.new"),
            std::path::Path::new(r"C:\dir\app.exe.bak"),
            12345,
        );
        assert!(s.contains(r"$cur = 'C:\dir\app''s.exe'"), "单引号需按 PowerShell 规则转义：{s}");
        assert!(s.contains("WaitForExit(30000)"));
        assert!(s.contains("Start-Sleep -Seconds 5"));
        assert!(s.contains("Copy-Item -LiteralPath $bak -Destination $cur -Force"));
    }
}
