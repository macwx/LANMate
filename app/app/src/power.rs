//! 远程锁屏 / 关机：收到同事的请求、并经本机用户在弹窗里确认后执行。
//! 各平台命令不同，这里只负责拼出命令；执行与否由界面上的确认决定。

#[tauri::command]
pub fn lock_screen() -> Result<(), String> {
    spawn(plan(std::env::consts::OS, Kind::Lock))
}

#[tauri::command]
pub fn power_off() -> Result<(), String> {
    spawn(plan(std::env::consts::OS, Kind::Off))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Lock,
    Off,
}

/// 返回（程序, 参数）。
fn plan(os: &str, kind: Kind) -> (&'static str, &'static [&'static str]) {
    match (os, kind) {
        ("windows", Kind::Lock) => {
            ("rundll32.exe", &["user32.dll,LockWorkStation"] as &[&str])
        }
        ("windows", Kind::Off) => ("shutdown", &["/s", "/t", "0"] as &[&str]),
        ("macos", Kind::Lock) => (
            "/System/Library/CoreServices/Menu Extras/User.menu/Contents/Resources/CGSession",
            &["-suspend"] as &[&str],
        ),
        ("macos", Kind::Off) => (
            "osascript",
            &["-e", "tell app \"System Events\" to shut down"] as &[&str],
        ),
        (_, Kind::Lock) => ("loginctl", &["lock-session"] as &[&str]),
        (_, Kind::Off) => ("systemctl", &["poweroff"] as &[&str]),
    }
}

fn spawn((cmd, args): (&'static str, &'static [&'static str])) -> Result<(), String> {
    std::process::Command::new(cmd)
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("执行 {cmd} 失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_uses_builtin_shutdown_tools() {
        assert_eq!(
            plan("windows", Kind::Lock),
            ("rundll32.exe", &["user32.dll,LockWorkStation"] as &[&str])
        );
        assert_eq!(
            plan("windows", Kind::Off),
            ("shutdown", &["/s", "/t", "0"] as &[&str])
        );
    }

    #[test]
    fn other_platforms_fall_back_to_their_own_tools() {
        assert_eq!(plan("macos", Kind::Lock).1, &["-suspend"] as &[&str]);
        assert_eq!(plan("macos", Kind::Off).0, "osascript");
        assert_eq!(plan("linux", Kind::Off).1, &["poweroff"] as &[&str]);
        assert_eq!(plan("freebsd", Kind::Lock).0, "loginctl");
    }
}
