//! 软件部署：在本机运行对方推来的安装程序。

use super::*;

#[cfg(test)]
mod deploy_tests {
    use super::unnumbered;

    #[test]
    fn auto_numbered_suffix_is_stripped_only_when_real() {
        assert_eq!(unnumbered("a (2).exe"), "a.exe");
        assert_eq!(unnumbered("安装包 (12).msi"), "安装包.msi");
        assert_eq!(unnumbered("noext (3)"), "noext");
        // 括号里不是编号、或没有扩展名分隔：原名不变
        assert_eq!(unnumbered("report (final).exe"), "report (final).exe");
        assert_eq!(unnumbered("a.exe"), "a.exe");
        // 多段扩展名只认最后一段，编号不在最后一段之前：原名不变
        assert_eq!(unnumbered("x (2).tar.gz"), "x (2).tar.gz");
        assert_eq!(unnumbered("仅括号 ().exe"), "仅括号 ().exe");
    }
}

// ---------- 软件部署：在本机运行对方推来的安装程序 ----------

/// 部署包许可的 有效期：过了这么久还没装，需要对方重新发起。
const DEPLOY_GRANT_TTL: std::time::Duration = std::time::Duration::from_secs(2 * 3600);

/// `a (2).exe` → `a.exe`：接收目录里有同名文件时下载会自动编号，部署许可是按原始文件名发的。
fn unnumbered(name: &str) -> String {
    let (stem, dot_ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    // 括号里必须只有数字：「a (2).exe」要还原，「report (final).exe」不动
    match stem
        .strip_suffix(')')
        .and_then(|rest| rest.rfind(" (").map(|i| (&rest[..i], &rest[i + 2..])))
    {
        Some((head, num)) if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) => {
            format!("{head}{dot_ext}")
        }
        _ => name.to_string(),
    }
}

/// 登记一个「发送方身份经过验证」的部署包：之后 `deploy_run` 才允许运行它。
/// 前端传来的路径不可全信（页面脚本被注入时可以调用任何命令），这里以消息泵的校验结论为准。
pub(crate) fn allow_deploy_package(state: &AppState, name: &str) {
    let mut ok = state.deploy_ok.lock().unwrap();
    ok.retain(|_, at| at.elapsed() < DEPLOY_GRANT_TTL);
    if ok.len() >= 64 {
        ok.clear();
    }
    ok.insert(name.to_string(), std::time::Instant::now());
}

/// 运行收到的安装包（静默）。exe 直接执行并带上对方给的参数（默认 /S）；
/// msi 交给 msiexec /i /qn。安装可能要几分钟，结果通过 `deploy-finished` 事件通知前端。
#[tauri::command]
pub(crate) fn deploy_run(
    state: State<AppState>,
    app: AppHandle,
    path: String,
    args: Option<String>,
) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("只有 Windows 支持自动运行安装程序".into());
    }
    let p = PathBuf::from(&path);
    if !p.is_file() {
        return Err("安装包不存在".into());
    }
    // 只运行「发送方身份经过验证的部署流程」下载到接收目录里的安装包
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let granted = {
        let mut ok = state.deploy_ok.lock().unwrap();
        ok.retain(|_, at| at.elapsed() < DEPLOY_GRANT_TTL);
        ok.contains_key(&name) || ok.contains_key(&unnumbered(&name))
    };
    let in_recv_dir = p
        .parent()
        .and_then(|d| d.canonicalize().ok())
        .zip(state.recv_dir.lock().unwrap().canonicalize().ok())
        .map(|(a, b)| a == b)
        .unwrap_or(false);
    if !granted || !in_recv_dir {
        return Err("这个文件不是经过身份验证的部署流程收到的安装包，已拒绝运行".into());
    }
    let is_msi = p
        .extension()
        .map(|e| e.eq_ignore_ascii_case("msi"))
        .unwrap_or(false);
    let args: Vec<String> = args
        .unwrap_or_default()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    let mut cmd = if is_msi {
        let mut c = std::process::Command::new("msiexec");
        c.args(["/i", &path, "/qn", "/norestart"]);
        c
    } else {
        let mut c = std::process::Command::new(&p);
        if args.is_empty() {
            c.arg("/S");
        } else {
            c.args(&args);
        }
        c
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| format!("启动安装程序失败：{e}"))?;
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    std::thread::spawn(move || {
        // 最长等 30 分钟；超过后不再等待，按“已启动”处理
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30 * 60);
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) => {
                    if std::time::Instant::now() > deadline {
                        break None;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1000));
                }
                Err(_) => break None,
            }
        };
        let (ok, msg) = match status {
            Some(st) if st.success() => (true, "安装程序已正常结束".to_string()),
            Some(st) => (
                false,
                format!("安装程序退出码异常：{}", st.code().unwrap_or(-1)),
            ),
            None => (true, "安装程序仍在运行（已超过 30 分钟）".to_string()),
        };
        let _ = app.emit(
            "deploy-finished",
            serde_json::json!({ "path": path, "name": name, "ok": ok, "msg": msg }),
        );
    });
    Ok(())
}

// ---------- 加密传输 ----------
