//! 共享表：在架文件、粘贴图片、测速临时数据、文件夹打包、二维码。

use super::state::AppState;
use super::*;

pub(crate) fn make_id(path: &std::path::Path, size: u64) -> String {
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    size.hash(&mut h);
    format!("f-{:016x}", h.finish())
}

// ---------- 共享表持久化（shares.json）：重启后历史图片/文件仍可预览 ----------
// FileOffer.path 带 skip_serializing（防止 /list 泄露本地路径），
// 落盘走独立结构，只在本地 shares.json 中使用。

#[derive(Serialize, Deserialize)]
pub(crate) struct ShareRec {
    id: String,
    name: String,
    size: u64,
    path: String,
    #[serde(default)]
    sha256: Option<String>,
}

/// 判断是否为消息内联媒体附件（粘贴图、表情包、语音消息存放在配置目录 paste/ 下），
/// 这类文件只作为聊天消息的底层传输索引保留，不应出现在文件站「我的共享文件」与持久共享清单中。
pub(crate) fn is_message_media_path(p: &std::path::Path, paste_dir: &std::path::Path) -> bool {
    let norm = |x: &std::path::Path| x.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(p).starts_with(&(norm(paste_dir) + "\\"))
}

pub(crate) fn station_offers(offers: &files::OfferTable, paste_dir: &std::path::Path) -> Vec<FileOffer> {
    offers
        .read()
        .unwrap()
        .values()
        .filter(|o| !is_message_media_path(&o.path, paste_dir))
        .cloned()
        .collect()
}

pub(crate) fn save_shares_to(path: &std::path::Path, offers: &files::OfferTable) {
    let paste_dir = lanmate_core::app_config_dir().join("paste");
    let list: Vec<ShareRec> = offers
        .read()
        .unwrap()
        .values()
        .filter(|o| !is_message_media_path(&o.path, &paste_dir))
        .map(|o| ShareRec {
            id: o.id.clone(),
            name: o.name.clone(),
            size: o.size,
            path: o.path.to_string_lossy().into_owned(),
            sha256: o.sha256.clone(),
        })
        .collect();
    if let Ok(json) = serde_json::to_string(&list) {
        let _ = std::fs::write(path, json);
    }
}

pub(crate) fn load_shares_from(path: &std::path::Path, offers: &files::OfferTable) {
    let Ok(txt) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(list) = serde_json::from_str::<Vec<ShareRec>>(&txt) else {
        return;
    };
    let mut w = offers.write().unwrap();
    for r in list {
        let p = PathBuf::from(&r.path);
        // 背后文件已不存在的（被清理/移动）跳过，避免 /file 服务报错
        if p.is_file() {
            w.insert(
                r.id.clone(),
                files::FileOffer {
                    id: r.id,
                    name: r.name,
                    size: r.size,
                    path: p,
                    sha256: r.sha256,
                },
            );
        }
    }
}

/// 扫描粘贴图片目录，按 make_id（path+size 确定性哈希）重建共享映射。
/// 历史版本共享表未持久化，粘贴图文件一直留在磁盘，这里能把旧 fid 全部救回。
pub(crate) fn restore_paste_shares(offers: &files::OfferTable) {
    let dir = lanmate_core::app_config_dir().join("paste");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut w = offers.write().unwrap();
    for e in rd.flatten() {
        let p = e.path();
        let Ok(meta) = e.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = make_id(&p, meta.len());
        w.entry(id.clone()).or_insert(files::FileOffer {
            id,
            name,
            size: meta.len(),
            path: p,
            sha256: None,
        });
    }
}

pub(crate) fn shares_json_path() -> PathBuf {
    lanmate_core::app_config_dir().join("shares.json")
}

#[cfg(test)]
mod shares_tests {
    use super::*;

    fn temp_table() -> files::OfferTable {
        files::new_table()
    }

    #[test]
    fn shares_roundtrip_and_missing_file_skipped() {
        let dir = std::env::temp_dir().join(format!("lanmate-shares-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let json_path = dir.join("shares.json");

        let real = dir.join("keep.png");
        std::fs::write(&real, b"hello").unwrap();
        let gone = dir.join("gone.png"); // 不创建：模拟背后文件已被清理

        let t = temp_table();
        {
            let mut w = t.write().unwrap();
            for (name, p, size) in [
                (
                    "keep.png",
                    real.clone(),
                    std::fs::metadata(&real).unwrap().len(),
                ),
                ("gone.png", gone.clone(), 12345),
            ] {
                let id = make_id(&p, size);
                w.insert(
                    id.clone(),
                    files::FileOffer {
                        id,
                        name: name.into(),
                        size,
                        path: p,
                        sha256: None,
                    },
                );
            }
        }
        save_shares_to(&json_path, &t);

        let t2 = temp_table();
        load_shares_from(&json_path, &t2);
        let n = t2.read().unwrap().len();
        assert_eq!(n, 1, "背后文件已删除的共享不应恢复");
        let kept = t2.read().unwrap().values().next().unwrap().clone();
        assert_eq!(kept.name, "keep.png");
        assert!(kept.path.is_file());

        // 再存一次内容应稳定（幂等）
        save_shares_to(&json_path, &t2);
        let t3 = temp_table();
        load_shares_from(&json_path, &t3);
        assert_eq!(t3.read().unwrap().len(), 1);

        let _ = std::fs::remove_file(&json_path);
        let _ = std::fs::remove_file(&real);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn message_media_in_paste_dir_hidden_from_station_shares() {
        let base = std::env::temp_dir().join(format!("lm-media-filter-{}", std::process::id()));
        let paste_dir = base.join("paste");
        let _ = std::fs::create_dir_all(&paste_dir);
        let voice = paste_dir.join("语音 23.05.02.webm");
        let sticker = paste_dir.join("表情 3.gif");
        let user_file = base.join("win-handoff.zip");
        for p in [&voice, &sticker, &user_file] {
            std::fs::write(p, b"x").unwrap();
        }
        let t = temp_table();
        {
            let mut w = t.write().unwrap();
            for p in [&voice, &sticker, &user_file] {
                let len = std::fs::metadata(p).unwrap().len();
                w.insert(
                    make_id(p, len),
                    files::FileOffer { id: make_id(p, len), name: p.file_name().unwrap().to_string_lossy().into_owned(), size: len, path: p.clone(), sha256: None },
                );
            }
        }
        let visible = station_offers(&t, &paste_dir);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].name, "win-handoff.zip");
        assert!(!is_message_media_path(&user_file, &paste_dir));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn restore_paste_shares_rebuilds_deterministic_fid() {
        let dir = lanmate_core::app_config_dir().join("paste");
        let _ = std::fs::create_dir_all(&dir);
        let probe =
            dir.join("lanmate-test-paste-{}.png".replace("{}", &std::process::id().to_string()));
        std::fs::write(&probe, b"pngbytes").unwrap();
        let size = std::fs::metadata(&probe).unwrap().len();
        let expect_id = make_id(&probe, size);

        let t = temp_table();
        restore_paste_shares(&t);
        let got = t.read().unwrap().get(&expect_id).cloned();
        assert!(got.is_some(), "paste 目录文件应按确定性 fid 恢复");
        assert_eq!(got.unwrap().path, probe);

        let _ = std::fs::remove_file(&probe);
    }

    #[test]
    fn zip_folder_packs_without_compression_and_cleans_orphans() {
        use std::io::Read as _;
        let base = std::env::temp_dir().join(format!("lanmate-zip-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let folder = base.join("资料");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        std::fs::write(folder.join("a.txt"), b"hello zip").unwrap();
        std::fs::write(folder.join("sub").join("b.bin"), vec![7u8; 100_000]).unwrap();
        // zip_temp_dir 固定走 app_config_dir，这里直接测核心打包函数写出的 zip 与清理函数
        let res = zip_folder_core(folder.to_str().unwrap(), &|_, _, _, _| {}).unwrap();
        assert!(res.name.ends_with(".zip") && res.size > 100_000);
        let zp = PathBuf::from(&res.path);
        let f = std::fs::File::open(&zp).unwrap();
        let mut ar = zip::ZipArchive::new(f).unwrap();
        assert_eq!(ar.len(), 2);
        let mut s = String::new();
        ar.by_name("a.txt").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s, "hello zip");

        // cleanup_zip_temp：只删不被在架表引用的临时 zip
        let table = temp_table();
        {
            let mut w = table.write().unwrap();
            w.insert(
                "keep-z".into(),
                FileOffer {
                    id: "keep-z".into(),
                    name: res.name.clone(),
                    size: res.size,
                    path: zp.clone(),
                    sha256: None,
                },
            );
        }
        // 临时 zip 不在 app_config_dir/zip_temp 时不会被误删（它只清 zip_temp_dir 下的孤儿文件）
        cleanup_zip_temp(&table);
        assert!(zp.exists(), "仍在共享的 zip 必须保留");
        let orphan = zip_temp_dir().join(format!("orphan-test-{}.zip", std::process::id()));
        std::fs::create_dir_all(zip_temp_dir()).unwrap();
        std::fs::write(&orphan, b"orphan").unwrap();
        cleanup_zip_temp(&table);
        assert!(!orphan.exists(), "zip_temp 下未被引用的孤儿 zip 应被清理");
        let _ = std::fs::remove_file(&zp);
        let _ = std::fs::remove_dir_all(&base);
    }

}

#[tauri::command]
pub(crate) fn offer_list(state: State<AppState>) -> Vec<FileOffer> {
    // 「我的共享文件」只展示用户主动共享/聊天发送的文件，排除语音、表情包、聊天图片等 paste 目录媒体
    let paste_dir = lanmate_core::app_config_dir().join("paste");
    station_offers(&state.offers, &paste_dir)
}

#[tauri::command]
pub(crate) fn offer_add(state: State<AppState>, path: String) -> Result<FileOffer, String> {
    let p = PathBuf::from(&path);
    let meta = std::fs::metadata(&p).map_err(|e| format!("读取文件失败: {e}"))?;
    if !meta.is_file() {
        return Err("仅支持共享文件（不支持目录）".into());
    }
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "未命名".into());
    let offer = FileOffer {
        id: make_id(&p, meta.len()),
        name,
        size: meta.len(),
        path: p,
        sha256: None,
    };
    state
        .offers
        .write()
        .unwrap()
        .insert(offer.id.clone(), offer.clone());
    save_shares_to(&shares_json_path(), &state.offers);
    spawn_hash_offer(&state.offers, &offer.id, offer.size);
    Ok(offer)
}

/// 后台为共享文件计算 SHA-256 并回填到在架表（/list 发给接收方核对完整性）。
/// 只对 ≤512MB 的文件自动计算：大文件不在后台反复扫盘占 I/O，接收端仍有 `.part.fid` + 字节数校验兜底。
pub(crate) fn spawn_hash_offer(offers: &files::OfferTable, id: &str, size: u64) {
    if size > 512 * 1024 * 1024 {
        return;
    }
    let offers = offers.clone();
    let id = id.to_string();
    std::thread::Builder::new()
        .name("lanmate-offer-hash".into())
        .spawn(move || {
            let path = offers.read().unwrap().get(&id).map(|o| o.path.clone());
            let Some(path) = path else { return };
            let Ok(sha) = files::compute_sha256(&path) else { return };
            if let Some(o) = offers.write().unwrap().get_mut(&id) {
                o.sha256 = Some(sha);
            }
            save_shares_to(&shares_json_path(), &offers);
        })
        .ok();
}

/// 启动时回填历史共享的缺失哈希（单线程串行算，避免多个大文件并发扫盘）。
pub(crate) fn backfill_offer_hashes(offers: &files::OfferTable) {
    let offers = offers.clone();
    std::thread::Builder::new()
        .name("lanmate-hash-backfill".into())
        .spawn(move || {
            let todo: Vec<(String, PathBuf)> = offers
                .read()
                .unwrap()
                .values()
                .filter(|o| o.sha256.is_none() && o.size <= 512 * 1024 * 1024)
                .map(|o| (o.id.clone(), o.path.clone()))
                .collect();
            for (id, path) in todo {
                if let Ok(sha) = files::compute_sha256(&path) {
                    if let Some(o) = offers.write().unwrap().get_mut(&id) {
                        if o.sha256.is_none() {
                            o.sha256 = Some(sha);
                        }
                    }
                }
            }
            save_shares_to(&shares_json_path(), &offers);
        })
        .ok();
}

#[tauri::command]
pub(crate) fn offer_remove(state: State<AppState>, id: String) {
    let removed = state.offers.write().unwrap().remove(&id);
    // 文件夹打包产生的临时 zip：取消共享后顺手删除，不再堆积占用磁盘
    if let Some(o) = removed {
        if let Some(tmp_dir) = zip_temp_dir().canonicalize().ok() {
            if o.path.canonicalize().ok().as_ref().is_some_and(|p| p.starts_with(&tmp_dir)) {
                let _ = std::fs::remove_file(&o.path);
            }
        }
    }
    save_shares_to(&shares_json_path(), &state.offers);
}

// ---------- 粘贴图片：分片上传 → 存为临时文件 → 共享 ----------

pub(crate) fn sanitize_name(raw: &str) -> String {
    let mut s = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '(' | ')' | '（' | '）' | ' ') {
            s.push(c);
        } else {
            s.push('_');
        }
    }
    let s = s.trim().to_string();
    if s.is_empty() {
        "粘贴图片.png".into()
    } else if !std::path::Path::new(&s).extension().is_some() {
        format!("{s}.png")
    } else {
        s
    }
}

#[tauri::command]
pub(crate) fn img_begin(state: State<AppState>, name: String) -> Result<String, String> {
    let sid = format!(
        "img-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    state
        .paste
        .lock()
        .unwrap()
        .insert(sid.clone(), (sanitize_name(&name), Vec::new()));
    Ok(sid)
}

#[tauri::command]
pub(crate) fn img_chunk(state: State<AppState>, sid: String, b64: String) -> Result<(), String> {
    use base64::Engine;
    let mut map = state.paste.lock().unwrap();
    let entry = map
        .get_mut(&sid)
        .ok_or_else(|| "分片会话不存在或已结束".to_string())?;
    if entry.1.len() > 100 * 1024 * 1024 {
        return Err("图片过大（超过 100MB 上限）".into());
    }
    let data = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("base64 解码失败: {e}"))?;
    entry.1.extend_from_slice(&data);
    Ok(())
}

#[tauri::command]
pub(crate) fn img_finish(state: State<AppState>, sid: String) -> Result<FileOffer, String> {
    let (name, buf) = state
        .paste
        .lock()
        .unwrap()
        .remove(&sid)
        .ok_or_else(|| "分片会话不存在或已结束".to_string())?;
    if buf.is_empty() {
        return Err("图片数据为空".into());
    }
    let dir = lanmate_core::app_config_dir().join("paste");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(&name);
    std::fs::write(&path, &buf).map_err(|e| e.to_string())?;
    let offer = FileOffer {
        id: make_id(&path, buf.len() as u64),
        name,
        size: buf.len() as u64,
        path,
        sha256: None,
    };
    state
        .offers
        .write()
        .unwrap()
        .insert(offer.id.clone(), offer.clone());
    save_shares_to(&shares_json_path(), &state.offers);
    Ok(offer)
}

// ---------- 两机测速：对方请求时生成一份临时数据供其下载计时，测完两边各自清理 ----------

pub(crate) const SPEED_PROBE_ID: &str = "speed-probe";
pub(crate) const SPEED_PROBE_NAME: &str = "测速数据 16MB.bin";

#[tauri::command]
pub(crate) fn speed_probe_create(state: State<AppState>) -> Result<FileOffer, String> {
    let path = lanmate_core::app_config_dir().join("speed_probe.bin");
    std::fs::write(&path, vec![0u8; 16 * 1024 * 1024]).map_err(|e| e.to_string())?;
    let offer = FileOffer {
        id: SPEED_PROBE_ID.into(),
        name: SPEED_PROBE_NAME.into(),
        size: 16 * 1024 * 1024,
        path,
        sha256: None,
    };
    state
        .offers
        .write()
        .unwrap()
        .insert(offer.id.clone(), offer.clone());
    Ok(offer)
}

#[tauri::command]
pub(crate) fn speed_probe_remove(state: State<AppState>) {
    if let Some(offer) = state.offers.write().unwrap().remove(SPEED_PROBE_ID) {
        let _ = std::fs::remove_file(offer.path);
    }
}

/// 只允许删除测速产生的临时文件，文件名必须以「测速数据」开头。
pub(crate) fn is_speed_temp_name(name: &str) -> bool {
    name.starts_with("测速数据")
}

#[tauri::command]
pub(crate) fn speed_file_delete(path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    let allowed = p
        .file_name()
        .map(|n| is_speed_temp_name(&n.to_string_lossy()))
        .unwrap_or(false);
    if !allowed {
        return Err("只能删除测速产生的临时文件".into());
    }
    match std::fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod speed_tests {
    use super::is_speed_temp_name;

    #[test]
    fn only_speed_temp_files_may_be_deleted() {
        assert!(is_speed_temp_name("测速数据 16MB.bin"));
        assert!(!is_speed_temp_name("周报.docx"));
        assert!(!is_speed_temp_name("我的测速数据.docx"));
    }
}

/// 把一段文字画成二维码（SVG）：文件站页面上用手机扫一扫，不用手输地址。
#[tauri::command]
pub(crate) fn qr_svg(text: String) -> Result<String, String> {
    use qrcode::render::svg;
    use qrcode::QrCode;
    let code =
        QrCode::new(text.as_bytes()).map_err(|e| format!("内容太长，无法生成二维码：{e}"))?;
    let mut render = code.render::<svg::Color>();
    render.quiet_zone(true);
    render.module_dimensions(4, 4);
    render.dark_color(svg::Color("#4A2E15"));
    render.light_color(svg::Color("#ffffff"));
    let svg = render.build();
    // 去掉开头的 XML 声明，只留 <svg>…，直接放进页面即可
    let start = svg.find("<svg").unwrap_or(0);
    Ok(svg[start..].to_string())
}

#[cfg(test)]
mod qr_tests {
    #[test]
    fn renders_an_svg_for_a_url() {
        let svg = super::qr_svg("http://192.168.1.5:43112/".into()).unwrap();
        assert!(
            svg.starts_with("<svg")
                && svg.contains("<rect")
                && svg.contains("<path")
                && !svg.contains("<?xml"),
            "应为 SVG 二维码，实际开头：{}",
            &svg[..svg.len().min(240)]
        );
    }

    #[test]
    fn too_long_text_is_an_error_not_a_panic() {
        assert!(super::qr_svg("x".repeat(5000)).is_err());
    }
}

#[derive(Serialize)]
pub(crate) struct ZipResult {
    path: String,
    name: String,
    size: u64,
}

/// 递归收集目录下全部文件（相对路径用 / 分隔，zip 规范）。
pub(crate) fn collect_files(
    root: &std::path::Path,
    dir: &std::path::Path,
    out: &mut Vec<(PathBuf, String)>,
) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("读取目录失败 {}: {e}", dir.display()))?;
    for entry in rd.flatten() {
        let p = entry.path();
        let rel = p
            .strip_prefix(root)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        if p.is_dir() {
            collect_files(root, &p, out)?;
        } else if p.is_file() {
            out.push((p, rel));
        }
    }
    Ok(())
}

fn zip_temp_dir() -> PathBuf {
    lanmate_core::app_config_dir().join("zip_temp")
}

/// 清理 zip_temp 里不再被在架共享引用的残留 zip / 未完成 .zip.part（包括旧版本遗留的压缩包）。
pub(crate) fn cleanup_zip_temp(offers: &files::OfferTable) {
    let dir = zip_temp_dir();
    let keep: Vec<PathBuf> = offers
        .read()
        .unwrap()
        .values()
        .filter_map(|o| o.path.canonicalize().ok())
        .collect();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let keep_me = p.canonicalize().ok().is_some_and(|c| keep.contains(&c));
            if !keep_me {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

/// 把文件夹打包为 zip（存到应用配置目录 zip_temp 下），供既有文件协议发送。
/// 大文件夹打包放后台线程（async + spawn_blocking），不阻塞窗口事件循环：
/// - 采用 Stored（仅打包不二次压缩）：视频/压缩包本身压不动，免压缩省去 CPU 时间且体积可预期；
/// - 先写 `.part` 再改名 `.zip`，中断不会留下貌似完整的压缩包；
/// - 每处理一个文件发 `zip-progress` 事件给前端展示进度。
#[tauri::command]
pub(crate) async fn zip_folder(app: AppHandle, path: String) -> Result<ZipResult, String> {
    tauri::async_runtime::spawn_blocking(move || zip_folder_inner(app, path))
        .await
        .map_err(|e| format!("打包线程异常: {e}"))?
}

fn zip_folder_inner(app: AppHandle, path: String) -> Result<ZipResult, String> {
    zip_folder_core(&path, &|done_files, total_files, done_bytes, total_bytes| {
        let _ = app.emit(
            "zip-progress",
            serde_json::json!({
                "path": path,
                "done_files": done_files,
                "total_files": total_files,
                "done_bytes": done_bytes,
                "total_bytes": total_bytes,
            }),
        );
    })
}

fn zip_folder_core(path: &str, emit: &dyn Fn(usize, usize, u64, u64)) -> Result<ZipResult, String> {
    use std::io::{Read, Write};
    let src = PathBuf::from(&path);
    if !src.is_dir() {
        return Err("不是文件夹".into());
    }
    let name = src
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| "路径无效".to_string())?;
    let out_dir = zip_temp_dir();
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("创建临时目录失败: {e}"))?;
    let out_path = out_dir.join(format!("{}-{}.zip", name, transport::now_ms()));
    let part_path = out_path.with_file_name(format!(
        "{}.part",
        out_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let mut items = Vec::new();
    collect_files(&src, &src, &mut items)?;
    let total_bytes: u64 = items
        .iter()
        .filter_map(|(p, _)| std::fs::metadata(p).ok().map(|m| m.len()))
        .sum();
    let total_files = items.len();

    let work = (|| -> Result<(), String> {
        let file = std::fs::File::create(&part_path).map_err(|e| format!("创建压缩包失败: {e}"))?;
        let mut zw = zip::ZipWriter::new(std::io::BufWriter::new(file));
        // large_file(true) 开启 Zip64 扩展字段：否则文件夹内任一条目超过 4GB（u32::MAX）时
        // zip 2.x 会中途 abort 并报 "Large file option has not been set"，导致整个文件夹打包失败。
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .large_file(true);
        let mut done_bytes = 0u64;
        for (idx, (p, rel)) in items.iter().enumerate() {
            zw.start_file(rel.clone(), opts)
                .map_err(|e| format!("写入 {} 失败: {e}", rel))?;
            let mut f =
                std::fs::File::open(p).map_err(|e| format!("打开 {} 失败: {e}", p.display()))?;
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let n = f.read(&mut buf).map_err(|e| format!("读取 {} 失败: {e}", rel))?;
                if n == 0 {
                    break;
                }
                zw.write_all(&buf[..n]).map_err(|e| format!("写入 {} 失败: {e}", rel))?;
                done_bytes += n as u64;
            }
            emit(idx + 1, total_files, done_bytes, total_bytes);
        }
        let mut w = zw
            .finish()
            .map_err(|e| format!("收尾压缩包失败: {e}"))?;
        w.flush().map_err(|e| format!("刷新压缩包失败: {e}"))?;
        Ok(())
    })();

    if let Err(e) = work {
        let _ = std::fs::remove_file(&part_path);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&part_path, &out_path) {
        let _ = std::fs::remove_file(&part_path);
        return Err(format!("打包完成但保存失败: {e}"));
    }
    let size = std::fs::metadata(&out_path)
        .map_err(|e| e.to_string())?
        .len();
    Ok(ZipResult {
        path: out_path.to_string_lossy().into_owned(),
        name: out_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{name}.zip")),
        size,
    })
}

// ---------- 托盘 / 通知 / 热键 ----------
