//! 截图发送：抓取主屏幕 → 弹出全屏选区窗口 → 框选的区域作为图片附件挂到聊天输入框。
//!
//! 选区窗口是独立的 webview（`ui/shot.html`），截图以 base64 传给它显示；
//! 框选完成后它通过 `screenshot-captured` 事件把裁剪结果交回主窗口。

use base64::Engine;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// 预抓屏缓存：选区窗口打开前先把屏幕抓下来存这里。
/// 选区窗口一旦显示就盖住了桌面，若等窗口创建后再抓屏只会抓到它自己（白屏），
/// 所以由 `open_screenshot_window` 预先抓屏，选区窗口启动后调用 `screen_capture` 直接取缓存。
/// 缓存只读不清空（图片未加载完成前窗口重载 / 重试仍能拿到同一张底图），关窗时统一清空。
#[derive(Default)]
pub struct ShotCache {
    pub data: Mutex<Option<String>>,
    /// 打开截图前主窗口是否可见（供日志与调试参考）
    pub main_was_visible: AtomicBool,
}

/// 真正抓取一次主屏幕，返回 PNG 的 base64。
#[cfg(not(target_os = "linux"))]
pub fn capture_primary() -> Result<String, String> {
    let monitor = xcap::Monitor::all()
        .map_err(|e| capture_error(&e))?
        .into_iter()
        .next()
        .ok_or_else(|| "没有可用的显示器".to_string())?;
    let image = monitor.capture_image().map_err(|e| capture_error(&e))?;
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("截图编码失败：{e}"))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(out.into_inner()))
}

/// Linux 版不编译截图库（它会带来 PipeWire 运行时依赖，影响 AppImage / deb 启动），界面上给出明确提示。
#[cfg(target_os = "linux")]
pub fn capture_primary() -> Result<String, String> {
    Err("Linux 版暂不支持截图发送，请用系统截图工具截图后粘贴到聊天里".into())
}

/// 选区窗口取图：只读返回预抓屏缓存，绝不在窗口已显示后现场抓屏（否则截到选区窗口自己，全屏白/黑）。
#[tauri::command]
pub fn screen_capture(cache: tauri::State<'_, ShotCache>) -> Result<String, String> {
    cache
        .data
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "截图缓存已失效，请关闭后重新发起截图".to_string())
}

/// 把截图库的错误翻译成用户能处理的提示。
fn capture_error(e: &dyn std::fmt::Display) -> String {
    let msg = e.to_string();
    #[cfg(target_os = "macos")]
    {
        // 未签名或未授权的应用拿不到屏幕内容
        return format!("无法截取屏幕：{msg}。请在「系统设置 → 隐私与安全性 → 录屏与系统录音」里允许LanMate");
    }
    #[cfg(not(target_os = "macos"))]
    {
        format!("无法截取屏幕：{msg}")
    }
}

/// 内部打开流程（命令与全局热键共用）。
pub(crate) async fn open_shot_inner(app: AppHandle) -> Result<(), String> {
    if app.get_webview_window("screenshot").is_some() {
        // 已经在截图：把选区窗口提到前台即可，不重复抓屏（否则会截到全屏遮罩）
        if let Some(old) = app.get_webview_window("screenshot") {
            let _ = old.set_focus();
        }
        return Ok(());
    }
    // 先隐藏主窗口再抓屏，避免把 LanMate 自己截进底图；抓完失败要恢复主窗口。
    let main = app.get_webview_window("main");
    let main_visible = main.as_ref().map(|w| w.is_visible().unwrap_or(true)).unwrap_or(false);
    if let Some(w) = &main {
        if main_visible {
            let _ = w.hide();
        }
    }
    if let Some(state) = app.try_state::<ShotCache>() {
        state.main_was_visible.store(main_visible, Ordering::Relaxed);
    }
    // 等主窗口隐藏真正落到桌面合成器（DWM）后再抓屏（放在阻塞线程池里，不占 UI / async worker）
    let shot = tauri::async_runtime::spawn_blocking(|| {
        std::thread::sleep(std::time::Duration::from_millis(180));
        capture_primary()
    })
    .await
    .map_err(|e| format!("截图线程异常：{e}"))?;
    let b64 = match shot {
        Ok(v) => v,
        Err(e) => {
            if let Some(w) = &main {
                if main_visible {
                    crate::shell::show_main(&app);
                    let _ = w.show();
                }
            }
            return Err(e);
        }
    };
    if let Some(state) = app.try_state::<ShotCache>() {
        if let Ok(mut g) = state.data.lock() {
            *g = Some(b64);
        }
    }
    if let Err(e) = build_shot_window(&app) {
        if let Some(state) = app.try_state::<ShotCache>() {
            if let Ok(mut g) = state.data.lock() {
                *g = None;
            }
        }
        crate::shell::show_main(&app);
        return Err(e);
    }
    Ok(())
}

fn build_shot_window(app: &AppHandle) -> Result<(), String> {
    let monitor = app
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "没有可用的显示器".to_string())?;
    let size = monitor.size();
    let pos = monitor.position();
    // monitor.size()/position() 是物理像素，窗口 API 用逻辑尺寸：按缩放比折算，
    // 否则 125%/150% 缩放的屏幕会被选区窗口超出，框选坐标也对不上
    let scale = monitor.scale_factor();
    let mut builder = WebviewWindowBuilder::new(
        app,
        "screenshot",
        WebviewUrl::App("shot.html".into()),
    )
    .title("截图")
    .inner_size(size.width as f64 / scale, size.height as f64 / scale)
    .position(pos.x as f64 / scale, pos.y as f64 / scale)
    .decorations(false)
    .always_on_top(true)
    .resizable(false)
    .focused(true);
    if let Some(args) = crate::nettools::browser_args_of(app) {
        builder = builder.additional_browser_args(&args);
    }
    builder
        .build()
        .map_err(|e| format!("打开截图窗口失败：{e}"))?;
    Ok(())
}

/// 打开覆盖整个主屏幕的选区窗口（async 命令：窗口创建需要在主线程事件循环执行）。
#[tauri::command]
pub async fn open_screenshot_window(app: AppHandle) -> Result<(), String> {
    open_shot_inner(app).await
}

/// 关闭并销毁选区窗口、清空截图缓存并恢复主窗口。
/// 必须销毁而不是 hide：下次再截图时若复用旧 webview 会残留上一张底图。
#[tauri::command]
pub fn close_screenshot_window(app: AppHandle) {
    close_shot_inner(&app);
}

pub(crate) fn close_shot_inner(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("screenshot") {
        if w.destroy().is_err() {
            let _ = w.close();
        }
    }
    if let Some(state) = app.try_state::<ShotCache>() {
        if let Ok(mut g) = state.data.lock() {
            *g = None;
        }
    }
    crate::shell::show_main(app);
}

/// 全局截图快捷键入口。
pub(crate) fn trigger_hotkey_screenshot(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = open_shot_inner(app.clone()).await {
            crate::shell::show_main(&app);
            let _ = app.emit("screenshot-failed", serde_json::json!({ "error": e }));
        }
    });
}

#[cfg(all(test, not(target_os = "linux")))]
mod tests {
    use super::*;

    /// 抓取主屏幕应得到一张 PNG（base64 以 PNG 文件头开头）。
    #[test]
    fn screen_capture_returns_png() {
        let b64 = match capture_primary() {
            Ok(v) => v,
            // 锁屏或没有交互式桌面时系统不允许抓屏，这里只验证有桌面时的行为
            Err(e) => {
                eprintln!("跳过：当前无法截取屏幕（{e}）");
                return;
            }
        };
        assert!(b64.starts_with("iVBORw0KGgo"), "应为 PNG 的 base64，实际开头：{}", &b64[..12.min(b64.len())]);
        let raw = base64::engine::general_purpose::STANDARD
            .decode(&b64)
            .expect("base64 应可解码");
        assert!(raw.len() > 1000, "截图不应是空图");
    }
}
