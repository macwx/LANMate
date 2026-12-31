//! 截图发送：抓取主屏幕 → 弹出全屏选区窗口 → 框选的区域作为图片附件挂到聊天输入框。
//!
//! 选区窗口是独立的 webview（`ui/shot.html`），截图以 base64 传给它显示；
//! 框选完成后它通过 `screenshot-captured` 事件把裁剪结果交回主窗口。

use base64::Engine;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// 预抓屏缓存：选区窗口打开前先把屏幕抓下来存这里。
/// 选区窗口一旦显示就盖住了桌面，若等窗口创建后再抓屏只会抓到它自己（白屏），
/// 所以由 `open_screenshot_window` 预先抓屏，选区窗口启动后调用 `screen_capture` 直接取缓存。
#[derive(Default)]
pub struct ShotCache(pub Mutex<Option<String>>);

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

/// 选区窗口取图：返回预抓屏缓存（取出即清空）；缓存为空时现场抓一次。
#[tauri::command]
pub fn screen_capture(cache: tauri::State<'_, ShotCache>) -> Result<String, String> {
    if let Some(b64) = cache.0.lock().ok().and_then(|mut g| g.take()) {
        return Ok(b64);
    }
    capture_primary()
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

/// 打开覆盖整个主屏幕的选区窗口。
/// - 必须是 async 命令：窗口创建需要主线程的事件循环，同步命令里创建会死锁；
/// - 必须继承主窗口的浏览器启动参数，否则同一数据目录下 WebView2 拒绝再建环境（0x8007139F）；
/// - 残留的旧窗口直接销毁（close 走关闭握手，可能拖住新建）。
#[tauri::command]
pub async fn open_screenshot_window(
    app: AppHandle,
    cache: tauri::State<'_, ShotCache>,
) -> Result<(), String> {
    if let Some(old) = app.get_webview_window("screenshot") {
        if old.destroy().is_err() {
            let _ = old.close();
        }
    }
    // 先抓屏、再建窗口：窗口显示后再抓屏会抓到窗口自己，用户看到的就是整屏白/黑
    let b64 = capture_primary()?;
    if let Ok(mut g) = cache.0.lock() {
        *g = Some(b64);
    }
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
        &app,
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
    if let Some(args) = crate::nettools::browser_args_of(&app) {
        builder = builder.additional_browser_args(&args);
    }
    builder
        .build()
        .map_err(|e| format!("打开截图窗口失败：{e}"))?;
    Ok(())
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
