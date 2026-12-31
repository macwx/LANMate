//! 设置与个人资料：语言、主题、加密传输、安装与自启、接收目录与接收策略、昵称状态、快捷短语、常用目录、便签。

use super::*;
use std::collections::BTreeMap;

// ---------- 语言 ----------

/// 界面语言：zh（简体中文，默认）/ en（English，试用版）。
#[tauri::command]
pub(crate) fn lang_get() -> String {
    match lanmate_core::config::load_config()
        .get("lang")
        .and_then(|v| v.as_str())
    {
        Some(v @ ("zh" | "en")) => v.to_string(),
        _ => "zh".to_string(),
    }
}

/// 保存界面语言（持久化）。
#[tauri::command]
pub(crate) fn lang_set(lang: String) -> Result<(), String> {
    if !matches!(lang.as_str(), "zh" | "en") {
        return Err("未知的语言".into());
    }
    lanmate_core::save_config_key("lang", serde_json::json!(lang))
        .map_err(|e| format!("写入配置失败: {e}"))
}

// ---------- 界面主题 ----------

/// 读取界面主题：light（浅色）/ dark（深色）/ system（跟随系统，默认）。
#[tauri::command]
pub(crate) fn theme_get() -> String {
    match lanmate_core::config::load_config()
        .get("theme")
        .and_then(|v| v.as_str())
    {
        Some(v @ ("light" | "dark" | "system")) => v.to_string(),
        _ => "system".to_string(),
    }
}

/// 保存界面主题（持久化）。
#[tauri::command]
pub(crate) fn theme_set(theme: String) -> Result<(), String> {
    if !matches!(theme.as_str(), "light" | "dark" | "system") {
        return Err("未知的界面主题".into());
    }
    lanmate_core::save_config_key("theme", serde_json::json!(theme))
        .map_err(|e| format!("写入配置失败: {e}"))
}

/// 加密传输状态。`fingerprint` 是本机证书的 SHA-256 指纹（未开启时为 None）。
#[derive(Serialize, Clone)]
pub(crate) struct TlsInfo {
    enabled: bool,
    fingerprint: Option<String>,
}

#[tauri::command]
pub(crate) fn tls_info(state: State<AppState>) -> TlsInfo {
    let enabled = state.tls.enabled();
    TlsInfo {
        enabled,
        fingerprint: state.tls.fingerprint(),
    }
}

/// 开关加密传输。开启时首次会生成自签名证书；对端通过广播里的指纹校验本机身份，
/// 指纹随下一轮广播（2 秒内）同步给其他人。关闭后恢复全部明文。
#[tauri::command]
pub(crate) fn tls_set(state: State<AppState>, enable: bool) -> Result<TlsInfo, String> {
    if enable {
        state
            .tls
            .enable(&lanmate_core::app_config_dir())
            .map_err(|e| format!("开启加密传输失败：{e}"))?;
    } else {
        state.tls.disable();
    }
    state.self_peer.lock().unwrap().tls = state.tls.fingerprint();
    lanmate_core::save_config_key("tls_enabled", serde_json::json!(enable))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    Ok(TlsInfo {
        enabled: state.tls.enabled(),
        fingerprint: state.tls.fingerprint(),
    })
}

/// 当前安装状态（是否已安装 / 是否开机自启；快捷方式仅 Windows 有）。
#[tauri::command]
pub(crate) fn get_install_state() -> InstallState {
    installer::install_state()
}

/// 开关开机自启。Windows 写注册表 Run 键，macOS 写 LaunchAgent，Linux 写 XDG 自启项。
#[tauri::command]
pub(crate) fn set_autostart(enable: bool) -> Result<(), String> {
    installer::set_autostart(enable)
}

/// 读取持久化身份配置：(昵称, 状态, 签名)。
pub(crate) fn load_profile() -> (Option<String>, String, Option<String>) {
    let cfg = lanmate_core::config::load_config();
    let nick = cfg
        .get("nickname")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let status = cfg
        .get("status")
        .and_then(|v| v.as_str())
        .filter(|s| matches!(*s, "online" | "busy" | "away"))
        .unwrap_or("online")
        .to_string();
    let sig = cfg
        .get("signature")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    (nick, status, sig)
}

/// 保存昵称到持久化配置。
pub(crate) fn save_nickname_to_config(nickname: &str) -> std::io::Result<()> {
    lanmate_core::config::save_config_key("nickname", serde_json::json!(nickname))
}

#[tauri::command]
pub(crate) fn recv_dir(state: State<AppState>) -> String {
    state
        .recv_dir
        .lock()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

/// 更改接收目录（持久化到配置，重启后仍生效）。
#[tauri::command]
pub(crate) fn set_recv_dir(state: State<AppState>, path: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    if !p.is_dir() {
        return Err("所选路径不是文件夹".into());
    }
    let abs = p.canonicalize().map_err(|e| format!("路径无效: {e}"))?;
    let _ = std::fs::create_dir_all(&abs);
    let s = abs
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();
    *state.recv_dir.lock().unwrap() = abs;
    let _ = lanmate_core::save_config_key("recv_dir", serde_json::json!(s));
    Ok(s)
}

/// 在接收目录按文件名查找（“打开文件夹”兜底：历史记录缺本地路径时用）。
#[tauri::command]
pub(crate) fn find_received(state: State<AppState>, name: String) -> Option<String> {
    let root = state.recv_dir.lock().unwrap().clone();
    // 名字来自对方的分发消息：只取最后一段，不让它指到接收目录之外
    let name = Path::new(&name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.is_empty() {
        return None;
    }
    let direct = root.join(&name);
    if direct.is_file() {
        return Some(direct.to_string_lossy().into_owned());
    }
    if let Ok(rd) = std::fs::read_dir(&root) {
        for e in rd.flatten() {
            let p = e.path().join(&name);
            if p.is_file() {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }
    None
}

// ---------- 接收策略：分发文件是否自动接收 / 信任的设备 ----------

/// 接收策略。默认全部自动接收（与旧版一致）；打开「需确认」后，
/// 对方批量分发的文件要手动点击接收，信任的设备除外。
#[derive(Serialize, Clone)]
pub(crate) struct RecvPolicy {
    /// 是否需要逐次确认接收
    pub confirm: bool,
    /// 信任的设备（节点 ID，仅用于界面展示）
    pub trusted: Vec<String>,
    /// 信任的设备的节点公钥（见 `lanmate_core::identity`）。对方发来的消息带这个公钥的有效签名时
    /// 才算信任设备：节点 ID 可以伪造，公钥对应的私钥造不出来
    pub trusted_keys: Vec<String>,
    /// 「不接收文件」：拒收对方分发的文件和浏览器上传
    pub block: bool,
    /// 允许别人把安装包远程部署到本机
    pub allow_deploy: bool,
    /// 收到部署包后自动静默安装（仅 Windows 的 exe / msi）
    pub deploy_execute: bool,
}

/// config.json 顶层的一个字符串数组：去空白、去空项。
pub(crate) fn read_string_list(cfg: &serde_json::Value, key: &str) -> Vec<String> {
    cfg.get(key)
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn load_recv_policy() -> RecvPolicy {
    let cfg = lanmate_core::load_config();
    let confirm = cfg
        .get("dispatch_confirm")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let trusted: Vec<String> = cfg
        .get("trusted_peers")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let trusted_keys: Vec<String> = read_string_list(&cfg, "trusted_keys");
    RecvPolicy {
        confirm,
        trusted,
        trusted_keys,
        block: lanmate_core::config::incoming_blocked(),
        allow_deploy: lanmate_core::config::bool_setting("allow_deploy"),
        deploy_execute: lanmate_core::config::bool_setting("deploy_execute"),
    }
}

#[tauri::command]
pub(crate) fn recv_policy_get() -> RecvPolicy {
    load_recv_policy()
}

/// 设置是否需要确认接收（持久化）。
#[tauri::command]
pub(crate) fn recv_policy_set(confirm: bool) -> Result<(), String> {
    lanmate_core::save_config_key("dispatch_confirm", serde_json::json!(confirm))
        .map_err(|e| format!("写入配置失败: {e}"))
}

/// 设置页可以直接开关的布尔项（保存在 config.json 顶层）：
/// `start_hidden` 启动时不显示窗口；`block_incoming` 不接收文件。
pub(crate) const BOOL_SETTINGS: [&str; 5] = [
    "start_hidden",
    "block_incoming",
    "allow_deploy",
    "deploy_execute",
    // 只与身份经过验证的设备通信（旧版本对端不可见）
    "auth_strict",
];

#[tauri::command]
pub(crate) fn bool_setting_get(key: String) -> Result<bool, String> {
    if !BOOL_SETTINGS.contains(&key.as_str()) {
        return Err("未知的设置项".into());
    }
    Ok(lanmate_core::config::bool_setting(&key))
}

#[tauri::command]
pub(crate) fn bool_setting_set(key: String, value: bool) -> Result<(), String> {
    if !BOOL_SETTINGS.contains(&key.as_str()) {
        return Err("未知的设置项".into());
    }
    lanmate_core::save_config_key(&key, serde_json::json!(value))
        .map_err(|e| format!("写入配置失败: {e}"))
}

/// 把设备加入或移出信任列表，返回更新后的策略。
///
/// 信任按节点公钥记录：对方必须在线且身份带公钥，之后只有它本人（持有私钥的那台机器）
/// 发来的消息才算「信任的设备」。移出信任时对方不在线也可以（按节点 ID 找到对应的公钥）。
#[tauri::command]
pub(crate) fn trusted_peer_set(
    state: State<AppState>,
    peer_id: String,
    trusted: bool,
) -> Result<RecvPolicy, String> {
    let mut policy = load_recv_policy();
    // 设为信任时：对方必须在线，记下它此刻经过验证的公钥
    let key = if trusted {
        let peer = state
            .discovery
            .peers
            .get(&peer_id)
            .ok_or_else(|| "对方已离线，无法确认身份".to_string())?;
        Some(peer.auth.clone().ok_or_else(|| {
            format!(
                "{} 的版本不支持身份验证，无法设为信任设备（请升级到 v0.18 或更高版本）",
                peer.user
            )
        })?)
    } else {
        None
    };
    // 取消信任：把这个节点 ID 记过的公钥一并移除（对方可能已经离线，按记录找）
    if !trusted {
        let mut drop: Vec<String> = Vec::new();
        for (i, id) in policy.trusted.iter().enumerate() {
            if id == &peer_id {
                if let Some(k) = policy.trusted_keys.get(i) {
                    drop.push(k.clone());
                }
            }
        }
        policy.trusted_keys.retain(|k| !drop.contains(k));
    }
    policy.trusted.retain(|id| *id != peer_id);
    if let Some(key) = key {
        policy.trusted.push(peer_id.clone());
        policy.trusted_keys.push(key);
    }
    lanmate_core::save_config_key("trusted_peers", serde_json::json!(policy.trusted))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    lanmate_core::save_config_key("trusted_keys", serde_json::json!(policy.trusted_keys))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    Ok(policy)
}

// ---------- 设备备注 ----------

/// 备注最长 20 个字符（和昵称一致）。
const REMARK_MAX: usize = 20;

/// 一条设备备注。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct RemarkEntry {
    /// 我给这台设备起的名字
    pub name: String,
    /// 设置备注时对方的节点公钥（旧版本对端没有 → 空串）。
    /// 公钥变了就不是同一台设备，备注作废
    pub key: String,
    /// 对方当时的名字（对方离线时在设置页里认出这条备注是谁）
    pub peer: String,
}

fn remark_entry(v: &serde_json::Value) -> Option<RemarkEntry> {
    let name = v.get("name")?.as_str()?.to_string();
    if name.is_empty() {
        return None;
    }
    Some(RemarkEntry {
        name,
        key: v.get("key").and_then(|k| k.as_str()).unwrap_or("").to_string(),
        peer: v.get("peer").and_then(|p| p.as_str()).unwrap_or("").to_string(),
    })
}

/// 读出全部备注（节点 ID → 备注）。
fn load_remarks() -> BTreeMap<String, RemarkEntry> {
    let mut out = BTreeMap::new();
    if let Some(obj) = lanmate_core::config::load_config().get("remarks").and_then(|v| v.as_object()) {
        for (id, v) in obj {
            if let Some(e) = remark_entry(v) {
                out.insert(id.clone(), e);
            }
        }
    }
    out
}

/// 把备注表写回配置。
fn save_remarks(remarks: &BTreeMap<String, RemarkEntry>) -> Result<(), String> {
    lanmate_core::save_config_key("remarks", serde_json::json!(remarks))
        .map_err(|e| format!("写入配置失败: {e}"))
}

#[tauri::command]
pub(crate) fn peer_remark_list() -> BTreeMap<String, RemarkEntry> {
    load_remarks()
}

/// 设置 / 清除一台设备的备注（只存本机，不发给对方）。`name` 为空即清除。
#[tauri::command]
pub(crate) fn peer_remark_set(
    peer_id: String,
    peer_key: Option<String>,
    peer_name: String,
    name: String,
) -> Result<BTreeMap<String, RemarkEntry>, String> {
    let name = name.trim();
    if name.chars().count() > REMARK_MAX {
        return Err(format!("备注过长（最多 {REMARK_MAX} 个字符）"));
    }
    let mut remarks = load_remarks();
    if name.is_empty() {
        remarks.remove(&peer_id);
    } else {
        remarks.insert(
            peer_id,
            RemarkEntry {
                name: name.to_string(),
                key: peer_key.unwrap_or_default(),
                peer: peer_name,
            },
        );
    }
    save_remarks(&remarks)?;
    Ok(remarks)
}

/// 本机的身份验证状态：公钥、是否只信任已验证的设备（界面展示用）。
#[derive(Serialize, Clone)]
pub(crate) struct AuthInfo {
    /// 本机节点公钥（64 位十六进制）
    pub public_key: String,
    /// 只与身份经过验证的设备通信
    pub strict: bool,
    /// v0.18 起协议自带身份验证，始终开启
    pub enabled: bool,
}

#[tauri::command]
pub(crate) fn auth_info() -> AuthInfo {
    AuthInfo {
        public_key: lanmate_core::NodeKey::current().public_hex(),
        strict: lanmate_core::config::bool_setting("auth_strict"),
        enabled: true,
    }
}

/// 用资源管理器打开本地文件夹（传输记录“打开文件夹”按钮）。
#[tauri::command]
pub(crate) fn open_path(path: String) -> Result<(), String> {
    lanmate_core::platform::open_path(Path::new(&path)).map_err(|e| e.to_string())
}

/// 保存昵称（持久化到 config.json；广播每轮取最新身份，其他人数秒内可见）。
#[tauri::command]
pub(crate) fn set_nickname(state: State<AppState>, nickname: String) -> Result<String, String> {
    let nick = nickname.trim();
    if nick.is_empty() {
        return Err("昵称不能为空".into());
    }
    if nick.chars().count() > 20 {
        return Err("昵称过长（最多 20 个字符）".into());
    }
    save_nickname_to_config(nick).map_err(|e| format!("写入配置失败: {e}"))?;
    state.self_peer.lock().unwrap().user = nick.to_string();
    Ok(nick.to_string())
}

/// 设置在线状态与个性签名（持久化；随下一轮广播对其他人生效）。
#[tauri::command]
pub(crate) fn set_status(
    state: State<AppState>,
    status: String,
    signature: String,
) -> Result<(), String> {
    let st = match status.as_str() {
        "online" | "busy" | "away" => status.as_str(),
        _ => "online",
    };
    let sig = signature.trim().to_string();
    if sig.chars().count() > 30 {
        return Err("签名过长（最多 30 个字符）".into());
    }
    lanmate_core::config::save_config_key("status", serde_json::json!(st))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    lanmate_core::config::save_config_key("signature", serde_json::json!(sig))
        .map_err(|e| format!("写入配置失败: {e}"))?;
    let mut sp = state.self_peer.lock().unwrap();
    sp.status = Some(st.to_string());
    sp.signature = if sig.is_empty() { None } else { Some(sig) };
    Ok(())
}

/// 快捷回复短语默认集（用户未自定义时使用）。
pub(crate) const DEFAULT_PHRASES: [&str; 4] = ["收到", "好的", "稍等，正在处理", "谢谢"];

#[tauri::command]
pub(crate) fn get_quick_phrases() -> Vec<String> {
    let cfg = lanmate_core::config::load_config();
    let list: Vec<String> = cfg
        .get("quick_phrases")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if list.is_empty() {
        DEFAULT_PHRASES.iter().map(|s| s.to_string()).collect()
    } else {
        list
    }
}

#[tauri::command]
pub(crate) fn set_quick_phrases(list: Vec<String>) -> Result<(), String> {
    let mut cleaned: Vec<String> = Vec::new();
    for s in list {
        let t = s.trim().to_string();
        if t.is_empty() || cleaned.contains(&t) {
            continue;
        }
        if t.chars().count() > 30 {
            return Err("短语过长（最多 30 个字符）".into());
        }
        cleaned.push(t);
        if cleaned.len() >= 20 {
            break;
        }
    }
    lanmate_core::config::save_config_key("quick_phrases", serde_json::json!(cleaned))
        .map_err(|e| format!("写入配置失败: {e}"))
}

/// 导出聊天记录文本到指定路径（UI 模式下保存对话框由前端 dialog 插件完成）。
#[tauri::command]
pub(crate) fn export_chat_text(dest: String, content: String) -> Result<String, String> {
    let p = PathBuf::from(&dest);
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&p, content).map_err(|e| format!("写入失败: {e}"))?;
    Ok(p.to_string_lossy().into_owned())
}

/// 判断路径类型：dir / file / missing。
#[tauri::command]
pub(crate) fn path_kind(path: String) -> String {
    let p = PathBuf::from(&path);
    if p.is_dir() {
        "dir".into()
    } else if p.is_file() {
        "file".into()
    } else {
        "missing".into()
    }
}

/// 常用目录快捷入口（持久化到 config.json 的 quick_dirs）。
#[tauri::command]
pub(crate) fn quick_dirs_get() -> Vec<String> {
    lanmate_core::config::load_config()
        .get("quick_dirs")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) fn quick_dirs_set(list: Vec<String>) -> Result<(), String> {
    let mut cleaned: Vec<String> = Vec::new();
    for s in list {
        let t = s.trim().trim_end_matches(['\\', '/']).to_string();
        if t.is_empty() || cleaned.contains(&t) {
            continue;
        }
        if !PathBuf::from(&t).is_dir() {
            return Err(format!("目录不存在：{t}"));
        }
        cleaned.push(t);
        if cleaned.len() >= 20 {
            break;
        }
    }
    lanmate_core::config::save_config_key("quick_dirs", serde_json::json!(cleaned))
        .map_err(|e| format!("写入配置失败: {e}"))
}

// ---------- 便签（本机速记，notes.json 持久化） ----------

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Note {
    id: String,
    text: String,
    ts: u64,
}

pub(crate) fn notes_path() -> PathBuf {
    lanmate_core::app_config_dir().join("notes.json")
}

pub(crate) fn load_notes() -> Vec<Note> {
    std::fs::read_to_string(notes_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub(crate) fn save_notes(notes: &[Note]) -> Result<(), String> {
    let p = notes_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&p, serde_json::to_string_pretty(notes).unwrap())
        .map_err(|e| format!("写入便签失败: {e}"))
}

#[tauri::command]
pub(crate) fn note_list() -> Vec<Note> {
    load_notes()
}

#[tauri::command]
pub(crate) fn note_add(text: String) -> Result<Vec<Note>, String> {
    let t = text.trim().to_string();
    if t.is_empty() {
        return Err("便签内容不能为空".into());
    }
    if t.chars().count() > 2000 {
        return Err("便签过长（最多 2000 字）".into());
    }
    let mut notes = load_notes();
    let ts = transport::now_ms();
    notes.insert(
        0,
        Note {
            id: format!("n-{ts}-{}", notes.len()),
            text: t,
            ts,
        },
    );
    if notes.len() > 200 {
        notes.truncate(200);
    }
    save_notes(&notes)?;
    Ok(notes)
}

#[tauri::command]
pub(crate) fn note_delete(id: String) -> Result<Vec<Note>, String> {
    let mut notes = load_notes();
    notes.retain(|n| n.id != id);
    save_notes(&notes)?;
    Ok(notes)
}

/// 安装到本机。Windows：复制 exe 并创建桌面/开始菜单快捷方式；macOS：把 .app 复制到「应用程序」。
#[tauri::command]
pub(crate) fn install_app() -> Result<InstallState, String> {
    installer::install_app()
}

/// 卸载：移除开机自启与安装副本（尽力而为）。
#[tauri::command]
pub(crate) fn uninstall_app() -> Result<InstallState, String> {
    installer::uninstall_app()
}

#[cfg(test)]
mod remark_tests {
    use super::*;

    fn entry(key: &str) -> RemarkEntry {
        RemarkEntry { name: "老王".into(), key: key.into(), peer: "wang-pc".into() }
    }

    #[test]
    fn remark_entry_round_trips_through_json_and_skips_empty() {
        let v = serde_json::json!({"name": "老王", "key": "abc", "peer": "wang-pc"});
        assert_eq!(remark_entry(&v), Some(entry("abc")));
        let legacy = serde_json::json!({"name": "老王"});
        assert_eq!(remark_entry(&legacy).unwrap().key, "");
        assert_eq!(remark_entry(&serde_json::json!({"name": ""})), None);
        assert_eq!(remark_entry(&serde_json::json!({"key": "abc"})), None);
    }
}
