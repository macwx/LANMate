//! 平台差异集中处：系统/架构标识、主机名与用户名、配置目录、系统调用封装。
//!
//! 发现包里的 `os` / `arch`、打开链接与文件夹、调用系统命令的方式都从这里取；
//! 其它模块不直接写 `cfg(target_os)`（nettools 的命令差异除外）。

use std::path::{Path, PathBuf};

/// 操作系统标识（发现包 `PeerInfo.os`）："windows" / "macos" / "linux"。
pub fn os_id() -> &'static str {
    std::env::consts::OS
}

/// CPU 架构标识（发现包 `PeerInfo.arch`）："x86_64" / "aarch64"。
pub fn arch_id() -> &'static str {
    std::env::consts::ARCH
}

/// 便携模式的标记文件名：把它放在可执行文件旁边，配置、聊天记录等数据就都存在程序目录里，
/// 整个目录可以随 U 盘带走。
pub const PORTABLE_MARKER: &str = "lanmate.portable";

/// 便携模式的数据目录（可执行文件所在目录下的 `data`）；不是便携模式时返回 None。
pub fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join(PORTABLE_MARKER)
        .is_file()
        .then(|| dir.join("data"))
}

/// 应用配置目录（不存在则创建）。
/// 便携模式：程序目录下的 `data`；
/// 否则 Windows `%APPDATA%\lanmate`、macOS `~/Library/Application Support/lanmate`、Linux `~/.config/lanmate`。
/// 环境变量 `LANMATE_CONFIG_DIR` 可指定别的目录：同一台机器上并排跑两套联测时各用各的配置和聊天记录。
pub fn app_config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("LANMATE_CONFIG_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            let dir = PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&dir);
            return dir;
        }
    }
    let dir = portable_dir().unwrap_or_else(|| {
        dirs::config_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join(crate::config::APP_DIR)
    });
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 主机名。Windows 取环境变量 COMPUTERNAME（与历史版本广播的设备名一致），
/// 其它平台读系统主机名；都取不到回退 "pc"。
pub fn hostname() -> String {
    let from_env = ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .filter(|_| cfg!(windows))
        .find_map(|k| std::env::var(k).ok());
    from_env
        .or_else(sysinfo::System::host_name)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "pc".into())
}

/// 用户显示名（登录用户名；取不到时用主目录名）。
pub fn display_user() -> String {
    ["USERNAME", "USER", "LOGNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            dirs::home_dir()
                .and_then(|h| h.file_name().map(|n| n.to_string_lossy().into_owned()))
        })
        .unwrap_or_else(|| "用户".into())
}

/// 调用系统命令时不弹出控制台窗口。只有 Windows 需要处理，其它平台原样返回。
pub trait NoWindow {
    fn no_window(&mut self) -> &mut Self;
}

impl NoWindow for std::process::Command {
    fn no_window(&mut self) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            self.creation_flags(CREATE_NO_WINDOW)
        }
        #[cfg(not(windows))]
        {
            self
        }
    }
}

/// 系统命令定位。macOS/Linux 桌面会话的 PATH 不一定包含 /usr/sbin、/sbin
/// （arp、traceroute、ping 装在这里），先按常见目录找，找不到再交给 PATH。
pub fn system_command(program: &str) -> std::process::Command {
    if cfg!(unix) {
        for dir in ["/usr/sbin", "/sbin", "/usr/bin", "/bin"] {
            let p = Path::new(dir).join(program);
            if p.is_file() {
                return std::process::Command::new(p);
            }
        }
    }
    std::process::Command::new(program)
}

/// 用系统默认浏览器打开 http(s) 链接。
pub fn open_url(url: &str) -> std::io::Result<()> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "仅支持 http(s) 链接",
        ));
    }
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    system_command(opener).arg(url).no_window().spawn().map(|_| ())
}

/// 打开本地路径：文件夹直接打开；文件在文件管理器中定位到它（Linux 的 xdg-open 没有统一的定位接口，打开所在文件夹）。
pub fn open_path(path: &Path) -> std::io::Result<()> {
    let is_file = path.is_file();
    if !is_file && !path.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "路径不存在",
        ));
    }
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        if is_file {
            c.arg(format!("/select,{}", path.display()));
        } else {
            c.arg(path);
        }
        c
    } else if cfg!(target_os = "macos") {
        let mut c = system_command("open");
        if is_file {
            c.arg("-R");
        }
        c.arg(path);
        c
    } else {
        let mut c = system_command("xdg-open");
        let dir = if is_file { path.parent().unwrap_or(path) } else { path };
        c.arg(dir);
        c
    };
    cmd.no_window().spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_match_build_target() {
        assert!(["windows", "macos", "linux"].contains(&os_id()));
        assert!(["x86_64", "aarch64"].contains(&arch_id()));
    }

    #[test]
    fn config_dir_is_app_named_and_exists() {
        let dir = app_config_dir();
        assert!(dir.ends_with(crate::config::APP_DIR));
        assert!(dir.is_dir());
    }

    #[test]
    fn names_are_non_empty() {
        assert!(!hostname().is_empty());
        assert!(!display_user().is_empty());
    }

    #[test]
    fn open_url_rejects_non_http() {
        assert!(open_url("file:///etc/passwd").is_err());
        assert!(open_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn open_path_rejects_missing() {
        assert!(open_path(Path::new("__lanmate_no_such_dir__/x")).is_err());
    }
}
