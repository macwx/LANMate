//! 安装与自启：把免安装 exe 变成「正式软件」体验。
//! - 安装 = 复制 exe 到 %LOCALAPPDATA%\Programs\LANMate + 桌面/开始菜单快捷方式（.lnk）
//! - 自启 = HKCU\...\Run 注册表键（无需管理员）
//! - 卸载 = 移除快捷方式 + 自启 + 安装目录（尽力而为）

use serde::Serialize;
use std::path::{Path, PathBuf};

const AUTOSTART_VALUE: &str = "LANMate";
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct InstallState {
    /// 安装目录里已有 exe
    pub installed: bool,
    /// 安装位置（未安装时也返回预期路径）
    pub install_path: String,
    pub desktop_shortcut: bool,
    pub startmenu_shortcut: bool,
    pub autostart: bool,
}

/// 用户级安装目录（VS Code 同款约定，无需管理员权限）。
pub fn install_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Programs")
        .join("LANMate")
}

pub fn installed_exe() -> PathBuf {
    install_dir().join("lanmate-app.exe")
}

fn current_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("lanmate-app.exe"))
}

/// 实际生效的 exe：已安装则用安装副本，否则用当前 exe。
fn effective_exe() -> PathBuf {
    let dst = installed_exe();
    if dst.exists() {
        dst
    } else {
        current_exe()
    }
}

pub fn desktop_lnk_path() -> Option<PathBuf> {
    dirs::desktop_dir().map(|d| d.join("蓝莓特 LANMate.lnk"))
}

pub fn startmenu_lnk_path() -> Option<PathBuf> {
    dirs::data_dir().map(|d| {
        d.join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("蓝莓特 LANMate.lnk")
    })
}

/// 忽略 \\?\ 前缀与大小写比较是否同一文件（canonicalize 在 Windows 会加 \\?\）。
fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => {
            let norm = |p: PathBuf| {
                p.to_string_lossy()
                    .replace(r"\\?\", "")
                    .to_lowercase()
            };
            norm(x) == norm(y)
        }
        _ => false,
    }
}

/// 创建指向 target 的快捷方式（带图标与工作目录）。
/// 用 PowerShell WScript.Shell COM 生成完整 .lnk——纯 Rust 的 lnk crate
/// 写入功能是半成品（不写 LinkInfo，Windows 未必能解析），不用。
fn make_lnk(target: &Path, dest: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let t = esc(target);
    let d = esc(dest);
    let wd = esc(target.parent().unwrap_or(target));
    let script = format!(
        "$ws=New-Object -ComObject WScript.Shell;\
         $s=$ws.CreateShortcut('{d}');\
         $s.TargetPath='{t}';\
         $s.WorkingDirectory='{wd}';\
         $s.IconLocation='{t},0';\
         $s.Save()",
        d = d,
        t = t,
        wd = wd
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("启动 PowerShell 失败：{e}"))?;
    if !out.status.success() {
        return Err(format!(
            "创建快捷方式失败：{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

fn run_key() -> Result<winreg::RegKey, String> {
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    hkcu.open_subkey_with_flags(
        RUN_SUBKEY,
        winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
    )
    .map_err(|e| format!("打开注册表失败：{e}"))
}

pub fn get_autostart() -> bool {
    run_key()
        .ok()
        .and_then(|k| k.get_value::<String, _>(AUTOSTART_VALUE).ok())
        .is_some()
}

pub fn set_autostart(enable: bool) -> Result<(), String> {
    let key = run_key()?;
    if enable {
        let exe = effective_exe();
        key.set_value(AUTOSTART_VALUE, &exe.to_string_lossy().to_string())
            .map_err(|e| format!("写入自启失败：{e}"))
    } else {
        match key.delete_value(AUTOSTART_VALUE) {
            Ok(()) => Ok(()),
            Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("删除自启失败：{e}")),
        }
    }
}

pub fn install_state() -> InstallState {
    InstallState {
        installed: installed_exe().exists(),
        install_path: installed_exe().to_string_lossy().to_string(),
        desktop_shortcut: desktop_lnk_path().map(|p| p.exists()).unwrap_or(false),
        startmenu_shortcut: startmenu_lnk_path().map(|p| p.exists()).unwrap_or(false),
        autostart: get_autostart(),
    }
}

/// 安装：复制 exe → 建两个快捷方式。幂等；安装副本正在运行被锁时保留旧副本继续。
pub fn install_app() -> Result<InstallState, String> {
    let src = current_exe();
    let dst = installed_exe();
    std::fs::create_dir_all(install_dir()).map_err(|e| format!("创建安装目录失败：{e}"))?;
    if !same_file(&src, &dst) {
        match std::fs::copy(&src, &dst) {
            Ok(_) => {}
            Err(e) => {
                if !dst.exists() {
                    return Err(format!("复制程序失败：{e}"));
                }
                // 旧副本被占用（正在运行）：保留旧版继续刷新快捷方式
            }
        }
    }
    if let Some(p) = desktop_lnk_path() {
        make_lnk(&dst, &p)?;
    }
    if let Some(p) = startmenu_lnk_path() {
        make_lnk(&dst, &p)?;
    }
    Ok(install_state())
}

/// 卸载：移除快捷方式与自启，删除安装目录（被占用时尽力而为）。
pub fn uninstall_app() -> Result<InstallState, String> {
    if let Some(p) = desktop_lnk_path() {
        let _ = std::fs::remove_file(p);
    }
    if let Some(p) = startmenu_lnk_path() {
        let _ = std::fs::remove_file(p);
    }
    let _ = set_autostart(false);
    let _ = std::fs::remove_dir_all(install_dir());
    Ok(install_state())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lnk_roundtrip_save_and_open() {
        let dir = std::env::temp_dir().join(format!("lanmate-lnk-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("test-shortcut.lnk");
        let target = std::env::temp_dir().join("some-target.exe");
        make_lnk(&target, &dest).expect("create lnk");
        assert!(dest.exists(), "lnk file should exist");
        let size = dest.metadata().unwrap().len();
        assert!(size > 200, "lnk too small ({size} bytes), likely empty shell");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn registry_write_read_delete() {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(
                r"Software\LANMateTest",
                winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
            )
            .or_else(|_| hkcu.create_subkey(r"Software\LANMateTest").map(|(k, _)| k))
            .expect("open test key");
        key.set_value("probe", &"hello").unwrap();
        assert_eq!(key.get_value::<String, _>("probe").unwrap(), "hello");
        key.delete_value("probe").unwrap();
        assert!(key.get_value::<String, _>("probe").is_err());
        let _ = hkcu.delete_subkey(r"Software\LANMateTest");
    }

    #[test]
    fn state_shape_before_install_is_consistent() {
        // 不依赖当前机器是否已安装，只验证结构与序列化
        let st = install_state();
        assert!(!st.install_path.is_empty());
        assert!(st.install_path.ends_with("lanmate-app.exe"));
        let json = serde_json::to_string(&st).unwrap();
        assert!(json.contains("desktop_shortcut"));
    }
}
