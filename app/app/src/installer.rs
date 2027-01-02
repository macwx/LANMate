//! 安装与自启：把免安装程序变成「正式软件」体验。三个平台对外接口一致，机制各自不同。
//!
//! | 平台 | 安装到本机 | 开机自启 |
//! |---|---|---|
//! | Windows | 由官方 NSIS 安装包负责安装与覆盖（不提供绿色自复制安装） | `HKCU\...\Run` 注册表键 |
//! | macOS | 复制运行中的 .app 到 `/Applications`（无权限时放 `~/Applications`） | `~/Library/LaunchAgents` 下的 LaunchAgent |
//! | Linux | 由 deb / AppImage 负责，不提供此操作 | `~/.config/autostart` 下的 .desktop 文件 |
//!
//! 卸载 = 移除开机自启与本程序创建的安装副本（尽力而为）。

use serde::Serialize;
use std::path::{Path, PathBuf};

/// 应用标识（与 tauri.conf.json 的 identifier 一致），用作 macOS LaunchAgent 标签与 Linux 自启文件名。
#[cfg_attr(windows, allow(dead_code))]
pub const APP_ID: &str = "com.lanmate.app";
/// 当前平台是否提供「安装到本机」（Linux 由包管理器 / AppImage 负责）。
#[cfg(not(windows))]
const INSTALL_SUPPORTED: bool = !cfg!(target_os = "linux");

/// macOS 应用包名（与 tauri.conf.json 的 productName 一致）。
#[cfg(target_os = "macos")]
const APP_BUNDLE: &str = "LanMate.app";

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct InstallState {
    /// 当前平台是否提供「安装到本机」（Linux 为 false，界面隐藏安装/卸载入口）
    pub install_supported: bool,
    /// 安装位置里已有程序
    pub installed: bool,
    /// 当前是否正运行在 NSIS 安装版里（仅 Windows 为 true，其它平台恒为 false）
    pub nsis: bool,
    /// 安装位置（未安装时也返回预期路径）
    pub install_path: String,
    /// 桌面快捷方式（仅 Windows 有）
    pub desktop_shortcut: bool,
    /// 开始菜单快捷方式（仅 Windows 有）
    pub startmenu_shortcut: bool,
    pub autostart: bool,
}

pub fn install_app() -> Result<InstallState, String> {
    imp::install_app()
}

pub fn uninstall_app() -> Result<InstallState, String> {
    imp::uninstall_app()
}

pub fn install_state() -> InstallState {
    imp::install_state()
}

pub fn set_autostart(enable: bool) -> Result<(), String> {
    imp::set_autostart(enable)
}

/// NSIS 安装版的官方卸载器路径（仅当当前进程正运行在 NSIS 安装目录内时返回 Some）。
pub fn nsis_uninstaller_path() -> Option<PathBuf> {
    imp::nsis_uninstaller()
}

/// 判断自启命令字符串是否指向指定 exe（忽略引号、正反斜杠与大小写差异）。
#[cfg(any(windows, test))]
pub fn autostart_targets_exe(value: &str, exe: &Path) -> bool {
    let norm = |s: &str| s.replace('/', "\\").replace('"', "").to_lowercase();
    norm(value).contains(&norm(&exe.to_string_lossy()))
}

// ---------- 各平台共用的纯函数（单测在任意平台运行） ----------

/// 由 .app 包内的可执行文件推出包目录：`/Applications/X.app/Contents/MacOS/bin` → `/Applications/X.app`。
/// 可执行文件不在 .app 包内（直接运行二进制）时返回 None。
#[cfg(any(target_os = "macos", test))]
pub fn app_bundle_dir(exe: &Path) -> Option<PathBuf> {
    // 可执行文件向上三层依次是 MacOS / Contents / X.app
    let bundle = exe.parent()?.parent()?.parent()?;
    bundle
        .extension()
        .filter(|e| *e == "app")
        .map(|_| bundle.to_path_buf())
}

/// LaunchAgent 配置：登录后静默拉起 exe（带 `--hidden`，不弹窗口）。
#[cfg(any(target_os = "macos", test))]
pub fn launch_agent_plist(label: &str, exe: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\t<string>{}</string>\n\
         \t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t\t<string>--hidden</string>\n\t</array>\n\
         \t<key>RunAtLoad</key>\n\t<true/>\n\
         </dict>\n\
         </plist>\n",
        xml_escape(label),
        xml_escape(&exe.to_string_lossy()),
    )
}

/// XDG 自启项（主流桌面环境登录后按 Exec 拉起）。
#[cfg(any(target_os = "linux", test))]
pub fn autostart_desktop_entry(name: &str, exe: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={}\n\
         Comment=局域网通信\n\
         Exec={}\n\
         Terminal=false\n",
        name,
        desktop_exec_escape(&exe.to_string_lossy()),
    )
}

#[cfg(any(target_os = "macos", test))]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Desktop Entry 的 Exec 取值：整体加引号，并转义其中的反斜杠、引号、反引号、$；% 是字段代码前缀，写成 %%。
#[cfg(any(target_os = "linux", test))]
fn desktop_exec_escape(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' | '"' | '`' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 比较是否同一文件/目录。Windows 的 canonicalize 会加 `\\?\` 前缀，比较前去掉。
#[cfg(any(windows, target_os = "macos"))]
fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => {
            let norm = |p: PathBuf| p.to_string_lossy().replace(r"\\?\", "").to_lowercase();
            norm(x) == norm(y)
        }
        _ => false,
    }
}

/// 递归复制目录（跟随符号链接复制其目标内容；可执行权限随文件一并复制）。
#[cfg(any(target_os = "macos", test))]
pub fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

// ---------- Windows ----------

#[cfg(windows)]
mod imp {
    use super::InstallState;
    use std::path::PathBuf;

    const AUTOSTART_VALUE: &str = "LANMate";
    const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NSIS_UNINSTALL_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\LanMate";

    /// NSIS 默认安装目录（用户未改注册表 InstallLocation 时的回退预期位置）。
    fn nsis_default_dir() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("LanMate")
    }

    fn current_exe() -> PathBuf {
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("lanmate-app.exe"))
    }

    /// 实际生效的 exe：自启始终拉起当前开启开关的这个 exe，避免指向历史旧副本。
    fn effective_exe() -> PathBuf {
        current_exe()
    }

    /// NSIS 安装版在注册表卸载项里记录的安装目录（InstallLocation 可能带首尾引号）。
    fn nsis_install_dir() -> Option<PathBuf> {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let key = hkcu.open_subkey(NSIS_UNINSTALL_SUBKEY).ok()?;
        let raw: String = key.get_value("InstallLocation").ok()?;
        let cleaned = raw.trim().trim_matches('"').trim().to_string();
        if cleaned.is_empty() {
            return None;
        }
        Some(PathBuf::from(cleaned))
    }

    /// 当前进程若就是 NSIS 安装目录里的 lanmate-app.exe，返回官方卸载器路径。
    pub fn nsis_uninstaller() -> Option<PathBuf> {
        let dir = nsis_install_dir()?;
        if !super::same_file(&current_exe(), &dir.join("lanmate-app.exe")) {
            return None;
        }
        let u = dir.join("uninstall.exe");
        if u.is_file() {
            Some(u)
        } else {
            None
        }
    }

    fn desktop_lnk_path() -> Option<PathBuf> {
        dirs::desktop_dir().map(|d| d.join("LanMate.lnk"))
    }

    fn startmenu_lnk_path() -> Option<PathBuf> {
        dirs::data_dir().map(|d| {
            d.join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("LanMate.lnk")
        })
    }

    /// 旧版中文名快捷方式文件名，安装/卸载时顺手清理，避免新旧两个入口并存。
    const LEGACY_LNK: [&str; 2] = ["蓝莓特 LANMate.lnk", "蓝莓特LANMate.lnk"];

    fn remove_legacy_lnks() {
        for name in LEGACY_LNK {
            if let Some(d) = dirs::desktop_dir() {
                let _ = std::fs::remove_file(d.join(name));
            }
            if let Some(d) = dirs::data_dir() {
                let _ = std::fs::remove_file(
                    d.join("Microsoft")
                        .join("Windows")
                        .join("Start Menu")
                        .join("Programs")
                        .join(name),
                );
            }
        }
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
            .map(|v| super::autostart_targets_exe(&v, &current_exe()))
            .unwrap_or(false)
    }

    pub fn set_autostart(enable: bool) -> Result<(), String> {
        let key = run_key()?;
        if enable {
            let exe = effective_exe();
            // 开机自启不弹窗口，驻留托盘
            key.set_value(
                AUTOSTART_VALUE,
                &format!("\"{}\" --hidden", exe.to_string_lossy()),
            )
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
        let cur_nsis = nsis_install_dir()
            .map(|d| super::same_file(&current_exe(), &d.join("lanmate-app.exe")))
            .unwrap_or(false);
        let expected = nsis_install_dir()
            .unwrap_or_else(nsis_default_dir)
            .join("lanmate-app.exe");
        let path = if cur_nsis {
            current_exe().to_string_lossy().into_owned()
        } else {
            expected.to_string_lossy().into_owned()
        };
        InstallState {
            // Windows 只提供 NSIS 安装版，不提供自复制「安装」按钮（界面隐藏安装按钮但保留卸载）
            install_supported: false,
            installed: cur_nsis,
            nsis: cur_nsis,
            install_path: path,
            desktop_shortcut: desktop_lnk_path().map(|p| p.exists()).unwrap_or(false),
            startmenu_shortcut: startmenu_lnk_path().map(|p| p.exists()).unwrap_or(false),
            autostart: get_autostart(),
        }
    }

    /// Windows 不再提供绿色 exe 自复制「安装到本机」，安装与覆盖统一由官方 NSIS 安装包完成。
    pub fn install_app() -> Result<InstallState, String> {
        Err("Windows 请通过官方 NSIS 安装包安装到本机".into())
    }

    /// 卸载：移除快捷方式与自启，删除安装目录（被占用时尽力而为）。
    pub fn uninstall_app() -> Result<InstallState, String> {
        if let Some(p) = desktop_lnk_path() {
            let _ = std::fs::remove_file(p);
        }
        if let Some(p) = startmenu_lnk_path() {
            let _ = std::fs::remove_file(p);
        }
        remove_legacy_lnks();
        let _ = set_autostart(false);
        Ok(install_state())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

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

        #[test]
        fn autostart_target_matching_ignores_quotes_case_and_slashes() {
            let exe = PathBuf::from(r"C:/Users/Test/AppData/Local/LanMate/lanmate-app.exe");
            assert!(super::super::autostart_targets_exe(
                r#""C:/Users/Test/AppData/Local/LanMate/lanmate-app.exe" --hidden"#,
                &exe
            ));
            assert!(super::super::autostart_targets_exe(
                "c:/users/test/appdata/local/lanmate/lanmate-app.exe",
                &exe
            ));
            assert!(!super::super::autostart_targets_exe(
                r#""D:/download/lanmate-app.exe" --hidden"#,
                &exe
            ));
        }
    }
}

// ---------- macOS ----------

#[cfg(target_os = "macos")]
mod imp {
    pub fn nsis_uninstaller() -> Option<PathBuf> {
        None
    }
    use super::{app_bundle_dir, copy_dir, launch_agent_plist, same_file, APP_BUNDLE, APP_ID, InstallState};
    use std::path::{Path, PathBuf};

    fn current_exe() -> PathBuf {
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("lanmate-app"))
    }

    /// 「应用程序」里的安装副本。
    fn installed_app() -> PathBuf {
        PathBuf::from("/Applications").join(APP_BUNDLE)
    }

    /// 当前用户的应用目录（「应用程序」不可写时的安装位置）。
    fn user_installed_app() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Applications")
            .join(APP_BUNDLE)
    }

    /// 已安装的包目录（系统级优先，其次用户级）；都没装返回 None。
    fn installed_bundle() -> Option<PathBuf> {
        [installed_app(), user_installed_app()]
            .into_iter()
            .find(|p| p.is_dir())
    }

    fn autostart_plist() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{APP_ID}.plist"))
    }

    /// 开机自启拉起的可执行文件：安装副本里的主程序（未安装返回 None——
    /// 从下载的 dmg 里直接运行时路径在挂载盘上，推出 dmg 后就失效了）。
    fn autostart_exe() -> Option<PathBuf> {
        let bin = current_exe().file_name()?.to_os_string();
        let exe = installed_bundle()?.join("Contents").join("MacOS").join(bin);
        exe.is_file().then_some(exe)
    }

    pub fn get_autostart() -> bool {
        autostart_plist().is_file()
    }

    pub fn set_autostart(enable: bool) -> Result<(), String> {
        let plist = autostart_plist();
        if !enable {
            return match std::fs::remove_file(&plist) {
                Ok(()) => Ok(()),
                Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("移除开机自启失败：{e}")),
            };
        }
        let exe = autostart_exe()
            .ok_or_else(|| "请先安装到「应用程序」文件夹，再开启开机自启".to_string())?;
        if let Some(dir) = plist.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(&plist, launch_agent_plist(APP_ID, &exe))
            .map_err(|e| format!("写入开机自启失败：{e}"))
    }

    pub fn install_state() -> InstallState {
        InstallState {
            install_supported: super::INSTALL_SUPPORTED,
            installed: installed_bundle().is_some(),
            nsis: false,
            install_path: installed_app().to_string_lossy().into_owned(),
            desktop_shortcut: false,
            startmenu_shortcut: false,
            autostart: get_autostart(),
        }
    }

    /// 整包复制到 dst；dst 已有旧副本时先改名为 .old，新副本就位后删除旧副本，失败则还原。
    fn copy_bundle(src: &Path, dst: &Path) -> std::io::Result<()> {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let staging = dst.with_extension("app.new");
        let old = dst.with_extension("app.old");
        let _ = std::fs::remove_dir_all(&staging);
        copy_dir(src, &staging)?;
        if dst.exists() {
            let _ = std::fs::remove_dir_all(&old);
            std::fs::rename(dst, &old)?;
        }
        match std::fs::rename(&staging, dst) {
            Ok(()) => {
                let _ = std::fs::remove_dir_all(&old);
                Ok(())
            }
            Err(e) => {
                if old.exists() {
                    let _ = std::fs::rename(&old, dst);
                }
                let _ = std::fs::remove_dir_all(&staging);
                Err(e)
            }
        }
    }

    /// 安装：把运行中的 .app 复制到「应用程序」；无写入权限时放当前用户的应用目录。
    pub fn install_app() -> Result<InstallState, String> {
        let src = app_bundle_dir(&current_exe())
            .ok_or_else(|| "当前不是以 .app 方式运行，无法安装".to_string())?;
        let dst = installed_app();
        if !same_file(&src, &dst) {
            if let Err(e) = copy_bundle(&src, &dst) {
                let user_dst = user_installed_app();
                if !same_file(&src, &user_dst) {
                    copy_bundle(&src, &user_dst)
                        .map_err(|e2| format!("复制应用到「应用程序」失败：{e2}（{e}）"))?;
                }
            }
        }
        Ok(install_state())
    }

    /// 卸载：移除开机自启与安装副本；正在运行的那份保留，由用户在「访达」里移除。
    pub fn uninstall_app() -> Result<InstallState, String> {
        let _ = set_autostart(false);
        let running = app_bundle_dir(&current_exe());
        for dst in [installed_app(), user_installed_app()] {
            if dst.is_dir() && running.as_ref() != Some(&dst) {
                let _ = std::fs::remove_dir_all(&dst);
            }
        }
        Ok(install_state())
    }
}

// ---------- Linux ----------

#[cfg(target_os = "linux")]
mod imp {
    pub fn nsis_uninstaller() -> Option<PathBuf> {
        None
    }
    use super::{autostart_desktop_entry, APP_ID, InstallState};
    use std::path::PathBuf;

    /// 开机自启拉起的程序：AppImage 用镜像文件本身（其挂载点重启后不存在），其余用当前可执行文件。
    fn autostart_target() -> PathBuf {
        std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .or_else(|| std::env::current_exe().ok())
            .unwrap_or_else(|| PathBuf::from("lanmate-app"))
    }

    fn autostart_file() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("autostart")
            .join(format!("{APP_ID}.desktop"))
    }

    pub fn get_autostart() -> bool {
        autostart_file().is_file()
    }

    pub fn set_autostart(enable: bool) -> Result<(), String> {
        let file = autostart_file();
        if !enable {
            return match std::fs::remove_file(&file) {
                Ok(()) => Ok(()),
                Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("移除开机自启失败：{e}")),
            };
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(&file, autostart_desktop_entry("LanMate", &autostart_target()))
            .map_err(|e| format!("写入开机自启失败：{e}"))
    }

    pub fn install_state() -> InstallState {
        InstallState {
            install_supported: super::INSTALL_SUPPORTED,
            installed: true,
            nsis: false,
            install_path: autostart_target().to_string_lossy().into_owned(),
            desktop_shortcut: false,
            startmenu_shortcut: false,
            autostart: get_autostart(),
        }
    }

    /// Linux 版由 deb / AppImage 负责安装，没有「复制到本机」这一步（界面不提供该入口）。
    pub fn install_app() -> Result<InstallState, String> {
        Err("Linux 版无需安装：使用 deb 或 AppImage 即可".into())
    }

    pub fn uninstall_app() -> Result<InstallState, String> {
        let _ = set_autostart(false);
        Ok(install_state())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_bundle_dir_walks_up_from_macos_binary() {
        let exe = Path::new("/Applications/LANMate.app/Contents/MacOS/lanmate-app");
        assert_eq!(
            app_bundle_dir(exe),
            Some(PathBuf::from("/Applications/LANMate.app"))
        );
        // 直接运行二进制（不在 .app 包内）
        assert_eq!(app_bundle_dir(Path::new("/usr/bin/lanmate-app")), None);
        // 包名不以 .app 结尾
        assert_eq!(
            app_bundle_dir(Path::new("/opt/LANMate/Contents/MacOS/lanmate-app")),
            None
        );
    }

    #[test]
    fn launch_agent_plist_points_to_executable() {
        let plist = launch_agent_plist(APP_ID, Path::new("/Applications/A&B.app/Contents/MacOS/lanmate-app"));
        assert!(plist.contains("<key>Label</key>\n\t<string>com.lanmate.app</string>"));
        assert!(plist.contains("<string>/Applications/A&amp;B.app/Contents/MacOS/lanmate-app</string>"), "路径中的 & 需转义");
        assert!(plist.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert!(plist.contains("<string>--hidden</string>"), "开机自启应静默启动");
    }

    #[test]
    fn desktop_entry_escapes_exec() {
        let entry = autostart_desktop_entry("LanMate", Path::new("/home/a b/100%/LANMate.AppImage"));
        assert!(entry.starts_with("[Desktop Entry]\nType=Application\nName=LanMate\n"));
        assert!(entry.contains("Exec=\"/home/a b/100%%/LANMate.AppImage\"\n"), "{}", entry);
        assert!(entry.contains("Terminal=false"));
    }

    #[test]
    fn copy_dir_copies_nested_files() {
        let dir = std::env::temp_dir().join(format!("lanmate-copydir-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = dir.join("src");
        std::fs::create_dir_all(src.join("Contents/MacOS")).unwrap();
        std::fs::write(src.join("Contents/MacOS/lanmate-app"), b"bin").unwrap();
        std::fs::write(src.join("Contents/Info.plist"), b"<plist/>").unwrap();

        let dst = dir.join("dst");
        copy_dir(&src, &dst).unwrap();

        assert_eq!(std::fs::read(dst.join("Contents/MacOS/lanmate-app")).unwrap(), b"bin");
        assert_eq!(std::fs::read(dst.join("Contents/Info.plist")).unwrap(), b"<plist/>");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
