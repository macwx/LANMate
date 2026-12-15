//! 大屏模式：一台接电视或投影的电脑打开全屏窗口，聊天室的消息变成弹幕飘过，
//! 同事投来的照片全屏展示。页面见 ui/wall.html；关闭用 Esc 或页面右上角的 ✕。

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const WALL_LABEL: &str = "wall";

/// 打开大屏窗口（已经打开就置前）。置顶、无边框；全屏由页面加载后自己请求——
/// 在命令线程里直接创建全屏置顶窗口会在锁屏等状态下卡住整条命令链路。
/// 命令必须是 async：窗口创建需要主线程的事件循环，同步命令里创建会死锁。
#[tauri::command]
pub async fn wall_open(app: AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(WALL_LABEL) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return Ok(());
    }
    // 浏览器启动参数必须和主窗口一致：同一份数据目录下参数不同，WebView2 会拒绝再建一个环境
    let browser_args = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .and_then(|w| w.additional_browser_args.clone());
    let mut builder = WebviewWindowBuilder::new(&app, WALL_LABEL, WebviewUrl::App("wall.html".into()))
        .title("蓝莓特 · 大屏模式")
        .inner_size(1280.0, 720.0)
        .decorations(false)
        .always_on_top(true);
    if let Some(args) = browser_args {
        builder = builder.additional_browser_args(&args);
    }
    builder
        .build()
        .map_err(|e| format!("打开大屏窗口失败：{e}"))?;
    Ok(())
}

#[tauri::command]
pub fn wall_is_open(app: AppHandle) -> bool {
    app.get_webview_window(WALL_LABEL).is_some()
}

#[tauri::command]
pub fn wall_close(app: AppHandle) {
    if let Some(w) = app.get_webview_window(WALL_LABEL) {
        // 直接销毁：普通的 close 走关闭询问流程，锁屏等状态下 WebView 的拆除可能拖几十秒
        if w.destroy().is_err() {
            let _ = w.close();
        }
    }
}
