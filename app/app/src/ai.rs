//! AI 助手模型接入：OpenAI 兼容 Chat Completions 接口（支持公网网关或内网 Ollama / vLLM / new-api）。
//! API Key 与地址只保存在本机 config.json；仅在前端用户主动触发 AI 功能时把选中的文本发给模型，绝不自动上传文件或聊天记录。

use serde_json::{json, Value};

/// 允许用户填写 `https://host/v1` 或直接填写完整的 `.../v1/chat/completions`。
pub(crate) fn chat_completions_url(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.to_lowercase().ends_with("/chat/completions") {
        b.to_string()
    } else {
        format!("{b}/chat/completions")
    }
}

pub(crate) fn extract_error_msg(v: &Value) -> Option<String> {
    v.get("error")
        .and_then(|e| e.get("message").and_then(|m| m.as_str()).or_else(|| e.as_str()))
        .map(|s| s.to_string())
        .or_else(|| v.get("message").and_then(|m| m.as_str()).map(|s| s.to_string()))
}

pub(crate) fn extract_chat_content(v: &Value) -> Result<String, String> {
    if let Some(msg) = extract_error_msg(v) {
        return Err(format!("模型接口返回错误：{msg}"));
    }
    let content = v
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .ok_or_else(|| "模型响应缺少 choices[0].message.content 字段".to_string())?;
    if let Some(s) = content.as_str() {
        let t = s.trim();
        if t.is_empty() {
            return Err("模型返回了空内容".into());
        }
        return Ok(t.to_string());
    }
    if let Some(arr) = content.as_array() {
        let joined: String = arr
            .iter()
            .filter_map(|x| x.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("");
        if !joined.trim().is_empty() {
            return Ok(joined.trim().to_string());
        }
    }
    Err("模型响应 content 格式无法识别".into())
}

#[tauri::command]
pub(crate) fn ai_config_get() -> Value {
    let cfg = lanmate_core::config::load_config();
    json!({
        "enabled": cfg.get("ai_enabled").and_then(|v| v.as_bool()).unwrap_or(false),
        "base_url": cfg.get("ai_base_url").and_then(|v| v.as_str()).unwrap_or(""),
        "model": cfg.get("ai_model").and_then(|v| v.as_str()).unwrap_or(""),
        "api_key": cfg.get("ai_api_key").and_then(|v| v.as_str()).unwrap_or(""),
    })
}

#[tauri::command]
pub(crate) fn ai_config_set(
    enabled: bool,
    base_url: String,
    model: String,
    api_key: String,
) -> Result<Value, String> {
    let b = base_url.trim().trim_end_matches('/').to_string();
    let m = model.trim().to_string();
    if enabled {
        if !b.starts_with("http://") && !b.starts_with("https://") {
            return Err("接口地址必须以 http:// 或 https:// 开头（支持内网 http 地址）".into());
        }
        if m.is_empty() {
            return Err("请填写模型名称（如 deepseek-chat / qwen2.5-32b-instruct）".into());
        }
    }
    lanmate_core::save_config_key("ai_enabled", json!(enabled)).map_err(|e| format!("保存配置失败：{e}"))?;
    lanmate_core::save_config_key("ai_base_url", json!(b)).map_err(|e| format!("保存配置失败：{e}"))?;
    lanmate_core::save_config_key("ai_model", json!(m)).map_err(|e| format!("保存配置失败：{e}"))?;
    lanmate_core::save_config_key("ai_api_key", json!(api_key.trim())).map_err(|e| format!("保存配置失败：{e}"))?;
    Ok(ai_config_get())
}

/// 调用 OpenAI 兼容 Chat Completions。使用系统自带 curl（Windows 10+/macOS/Linux 均内置），不引入额外 HTTP 依赖。
#[tauri::command]
pub(crate) async fn ai_chat(prompt: String, system: String) -> Result<String, String> {
    if prompt.trim().is_empty() {
        return Err("要发送给模型的内容为空".into());
    }
    let cfg = ai_config_get();
    if !cfg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err("AI 助手未启用：请先在「设置 → AI 助手」开启开关并填写接口地址与模型".into());
    }
    let base = cfg.get("base_url").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let model = cfg.get("model").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let api_key = cfg.get("api_key").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if base.is_empty() || model.is_empty() {
        return Err("模型接口地址或模型名称为空，请先在「设置 → AI 助手」补全".into());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let url = chat_completions_url(&base);
        let body_json = json!({
            "model": model,
            "messages": [
                { "role": "system", "content": if system.trim().is_empty() { "你是局域网办公协作助手，回答简洁、准确、直接可用。" } else { system.trim() } },
                { "role": "user", "content": prompt }
            ],
            "temperature": 0.3,
            "stream": false
        });
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let body_path = std::env::temp_dir().join(format!("lanmate-ai-{}-{}.json", std::process::id(), stamp));
        std::fs::write(&body_path, serde_json::to_vec(&body_json).map_err(|e| e.to_string())?)
            .map_err(|e| format!("写入请求临时文件失败：{e}"))?;

        let mut cmd = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        cmd.args(["-sS", "-L", "--connect-timeout", "10", "--max-time", "90", "-X", "POST"]);
        cmd.arg("-H").arg("Content-Type: application/json");
        if !api_key.trim().is_empty() {
            cmd.arg("-H").arg(format!("Authorization: Bearer {}", api_key.trim()));
        }
        let body_arg = format!("@{}", body_path.to_string_lossy());
        cmd.arg(&url)
            .arg("--data-binary")
            .arg(&body_arg)
            .arg("-w")
            .arg("\n__LM_HTTP__%{http_code}");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW，避免弹出黑窗
        }
        let out = cmd.output();
        let _ = std::fs::remove_file(&body_path);
        let out = out.map_err(|e| format!("启动 curl 失败：{e}"))?;
        if !out.status.success() {
            return Err(format!(
                "连接模型接口失败（curl 退出码 {}）：{}。请检查地址是否可达、端口是否放行",
                out.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let marker = "\n__LM_HTTP__";
        let idx = text
            .rfind(marker)
            .ok_or_else(|| format!("模型接口响应格式异常：{}", text.chars().take(200).collect::<String>()))?;
        let status: u16 = text[idx + marker.len()..].trim().parse().unwrap_or(0);
        let body = &text[..idx];
        if !(200..300).contains(&status) {
            let parsed: Option<Value> = serde_json::from_str(body).ok();
            let msg = parsed
                .as_ref()
                .and_then(extract_error_msg)
                .unwrap_or_else(|| body.chars().take(200).collect());
            return Err(format!("模型接口返回 HTTP {status}：{msg}"));
        }
        let v: Value = serde_json::from_str(body).map_err(|e| format!("模型响应不是有效 JSON：{e}"))?;
        extract_chat_content(&v)
    })
    .await
    .map_err(|e| format!("AI 请求线程异常：{e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_normalization_accepts_v1_or_full_endpoint() {
        assert_eq!(chat_completions_url("https://api.macw.cc/v1/"), "https://api.macw.cc/v1/chat/completions");
        assert_eq!(chat_completions_url("http://192.168.1.20:11434/v1"), "http://192.168.1.20:11434/v1/chat/completions");
        assert_eq!(
            chat_completions_url("https://api.macw.cc/v1/chat/completions"),
            "https://api.macw.cc/v1/chat/completions"
        );
    }

    #[test]
    fn response_parses_string_and_array_content_and_errors() {
        let v = json!({"choices": [{"message": {"content": "  你好，连接正常  "}}]});
        assert_eq!(extract_chat_content(&v).unwrap(), "你好，连接正常");
        let v2 = json!({"choices": [{"message": {"content": [{"type": "text", "text": "第一段"}, {"type": "text", "text": "第二段"}]}}]});
        assert_eq!(extract_chat_content(&v2).unwrap(), "第一段第二段");
        let err = json!({"error": {"message": "Invalid API key", "type": "auth"}});
        assert!(extract_chat_content(&err).unwrap_err().contains("Invalid API key"));
    }
}
