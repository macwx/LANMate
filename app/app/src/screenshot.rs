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
    .visible(false)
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

/// 选区窗口先在后台隐藏完成加载，底图 decode + 首帧绘制完成后由 shot.html 调用此命令显示，消除 WebView2 白屏冷启动闪烁。
/// 查询选区窗口原生 HWND 是否可见（供自动化测试与诊断验证隐藏加载无闪烁）。
#[tauri::command]
pub fn is_shot_window_visible(app: AppHandle) -> bool {
    app.get_webview_window("screenshot").map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false)
}

#[tauri::command]
pub fn show_screenshot_window(app: AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("screenshot") {
        w.show().map_err(|e| format!("显示截图窗口失败：{e}"))?;
        w.set_focus().map_err(|e| format!("聚焦截图窗口失败：{e}"))?;
    }
    Ok(())
}

/// 文件名清洗（只保留文件名部分，去掉 Windows/Unix 非法字符并确保 .png 后缀）。
pub(crate) fn sanitize_png_name(raw: &str) -> String {
    let base = std::path::Path::new(raw.trim())
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cleaned: String = base
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control())
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim();
    let name = if cleaned.is_empty() { "截图.png".to_string() } else { cleaned.to_string() };
    if name.to_lowercase().ends_with(".png") { name } else { format!("{name}.png") }
}

/// 同名不覆盖：若已存在则在扩展名前追加 -1、-2……
pub(crate) fn unique_file_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name
        .strip_suffix(".png")
        .or_else(|| name.strip_suffix(".PNG"))
        .unwrap_or(name);
    for i in 1..1000 {
        let cand = dir.join(format!("{stem}-{i}.png"));
        if !cand.exists() {
            return cand;
        }
    }
    first
}

/// 把标注合成后的 PNG 保存到用户当前接收目录（同名不覆盖），返回完整路径，供用户「先编辑再保存」。
#[tauri::command]
pub fn save_screenshot_png(
    state: tauri::State<'_, crate::state::AppState>,
    data_base64: String,
    suggested_name: String,
) -> Result<String, String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(data_base64.trim())
        .map_err(|e| format!("图像数据解码失败：{e}"))?;
    if raw.len() < 8 || !raw.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("保存内容不是有效的 PNG 图片".into());
    }
    if raw.len() > 60 * 1024 * 1024 {
        return Err("图片过大（超过 60MB），请缩小框选范围".into());
    }
    let dir = state
        .recv_dir
        .lock()
        .map_err(|_| "读取接收目录失败".to_string())?
        .clone();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建保存目录失败：{e}"))?;
    let target = unique_file_path(&dir, &sanitize_png_name(&suggested_name));
    std::fs::write(&target, &raw).map_err(|e| format!("写入图片失败：{e}"))?;
    Ok(target.to_string_lossy().into_owned())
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

    #[test]
    fn screenshot_filename_sanitize_and_non_overwrite() {
        assert_eq!(sanitize_png_name("../a/b:图<1>"), "b图1.png");
        assert_eq!(sanitize_png_name("hello"), "hello.png");
        let dir = std::env::temp_dir().join(format!("lm-shot-name-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p1 = unique_file_path(&dir, "测试.png");
        assert!(!p1.exists());
        std::fs::write(&p1, b"png").unwrap();
        let p2 = unique_file_path(&dir, "测试.png");
        assert_ne!(p1, p2);
        assert_eq!(p2.file_name().unwrap().to_string_lossy(), "测试-1.png");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
