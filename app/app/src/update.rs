//! 应用自更新：自定义 latest.json 更新源与 GitHub Releases 检查；Windows 更新统一走官方 NSIS 安装包覆盖升级。
use super::*;

// ---------- 应用自更新 ----------
// 渠道：① GitHub Releases（有外网时）；② 自定义 latest.json 更新源（企业内网自建）。
// 安装：Windows 只提供安装版，应用内升级下载官方 NSIS 安装包后被动覆盖安装并自动重启；
// macOS / Linux 下载对应平台安装包（.dmg / .deb）后手动安装。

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
    // 主动释放单实例锁并退出事件循环；800ms 兜底强制退出，确保安装器/卸载器运行时本进程已释放文件锁
    tauri_plugin_single_instance::destroy(app);
    app.exit(0);
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(800));
        std::process::exit(0);
    });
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
        let mut child = cmd.spawn().map_err(|e| std::io::Error::other(format!("启动下载工具失败：{e}")))?;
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


/// NSIS 被动覆盖升级参数：/P 只显示进度条且装完自动关闭；/UPDATE 保留原安装目录；
/// /R 配合 /ARGS 在安装成功回调里以当前用户拉起新版并传 `--self-updated`（前端据此提示更新成功）。
pub(crate) fn nsis_update_args() -> [&'static str; 5] {
    ["/P", "/UPDATE", "/R", "/ARGS", "--self-updated"]
}

/// 应用内「立即升级并重启」（Windows 安装版唯一应用内升级方式）：
/// 校验 SHA-256 后运行 NSIS 安装包做被动覆盖安装并自动重启，随后退出当前实例。
#[tauri::command]
pub(crate) fn apply_nsis_update(
    app: AppHandle,
    installer_path: String,
    expect_sha256: Option<String>,
) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("当前平台请下载对应系统的安装包手动更新".into());
    }
    let p = PathBuf::from(&installer_path);
    if !p.is_file() {
        return Err("安装包文件不存在（可能已被移动或删除）".into());
    }
    if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err("升级包必须是 NSIS 安装程序（.exe）".into());
    }
    verify_sha256(&p, expect_sha256.as_deref())?;
    std::process::Command::new(&p)
        .args(nsis_update_args())
        .spawn()
        .map_err(|e| format!("启动安装包升级失败：{e}"))?;
    spawn_and_exit(&app);
    Ok(())
}

#[cfg(test)]
mod update_args_tests {
    #[test]
    fn nsis_update_args_auto_close_update_mode_and_relaunch() {
        assert_eq!(
            super::nsis_update_args(),
            ["/P", "/UPDATE", "/R", "/ARGS", "--self-updated"]
        );
    }
}
