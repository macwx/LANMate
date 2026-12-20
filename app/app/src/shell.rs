//! 窗口行为：显示主窗口、通知正文、任务栏闪烁、Dock 跳动、启动方式。

use super::settings::lang_get;
use super::*;

/// 显示并聚焦主窗口（托盘点击 / 全局热键 / 托盘菜单共用）。
pub(crate) fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// 协议串 → 通知正文（不让 FILE|IMG|AUTOPULL 原始串出现在通知里）。
pub(crate) fn friendly_body(text: &str) -> String {
    let en = lang_get() == "en";
    if text.starts_with("AUTOPULL|") {
        return if en {
            "sent files, receiving automatically"
        } else {
            "发来了批量分发文件，正在自动接收"
        }
        .into();
    }
    if text.starts_with("FILE|") {
        return if en {
            "shared a file — open the chat to see it"
        } else {
            "共享了一个文件，点击聊天查看"
        }
        .into();
    }
    if text.starts_with("IMG|") {
        return if en {
            "sent an image"
        } else {
            "发来了一张图片"
        }
        .into();
    }
    if text == "NUDGE|" {
        return if en {
            "nudged you"
        } else {
            "向你发送了一个抖动"
        }
        .into();
    }
    if text.starts_with("VOICE|") {
        return if en {
            "sent a voice message — open the chat to play it"
        } else {
            "发来一段语音，点击聊天播放"
        }
        .into();
    }
    let t = text.trim();
    if t.chars().count() > 80 {
        format!("{}…", t.chars().take(80).collect::<String>())
    } else {
        t.to_string()
    }
}

#[cfg(test)]
mod friendly_body_tests {
    use super::friendly_body;

    #[test]
    fn protocol_strings_become_readable_notice() {
        assert!(matches!(
            friendly_body("NUDGE|").as_str(),
            "向你发送了一个抖动" | "nudged you"
        ));
        let voice = friendly_body("VOICE|f-1|语音_19_30_00.webm|20480|3200");
        assert!(voice.contains("语音") || voice.contains("voice message"));
        let image = friendly_body("IMG|f-1|a.png|10");
        assert!(image.contains("图片") || image.contains("image"));
        assert_eq!(friendly_body("  你好  "), "你好");
    }
}

/// 抖一抖的冷却时间：同一发送方在此期间的重复抖动直接丢弃，不进聊天也不提醒。
pub(crate) const NUDGE_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(5);

/// 未聚焦/隐藏时闪任务栏图标（FlashWindowEx）。
#[cfg(windows)]
pub(crate) fn flash_window(w: &tauri::WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FlashWindowEx, FLASHWINFO, FLASHW_ALL, FLASHW_TIMERNOFG,
    };
    if let Ok(hwnd) = w.hwnd() {
        let mut fi = FLASHWINFO {
            cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
            hwnd: hwnd.0 as _,
            dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
            uCount: 5,
            dwTimeout: 0,
        };
        unsafe {
            FlashWindowEx(&mut fi);
        }
    }
}

/// 默认接收目录：便携模式在程序目录的 data/received，否则「下载目录\LANMate」。
pub(crate) fn default_recv_dir() -> PathBuf {
    if let Some(data) = lanmate_core::platform::portable_dir() {
        return data.join("received");
    }
    dirs::download_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")))
        .join("LANMate")
}

/// 是否静默启动（不显示主窗口，驻留托盘）：启动参数带 `--hidden`，或打开了「启动时不显示窗口」。
pub(crate) fn start_hidden() -> bool {
    std::env::args().any(|a| a == "--hidden") || lanmate_core::config::bool_setting("start_hidden")
}

/// 关闭按钮的行为。Windows / macOS：隐藏到托盘（退出走托盘菜单）；
/// Linux 的托盘图标依赖桌面环境扩展（如 GNOME 默认不显示），隐藏后可能找不回窗口，所以关闭即退出。
pub(crate) const HIDE_ON_CLOSE: bool = !cfg!(target_os = "linux");

/// macOS：窗口未聚焦时让 Dock 图标跳动一下，提示有新消息。
pub(crate) fn bounce_dock(w: &tauri::WebviewWindow) {
    if cfg!(target_os = "macos") {
        let _ = w.request_user_attention(Some(tauri::UserAttentionType::Informational));
    }
}
