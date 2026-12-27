use crate::AppState;
use keyring::Entry;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const MODEL_CONFIG_KEY: &str = "model_config";
const KEYRING_SERVICE: &str = "com.desktopagent.platform";
const CHAT_KEY_USER: &str = "model-api-key";
const EMBEDDING_KEY_USER: &str = "model-embedding-api-key";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfig {
    pub base_url: String,
    pub chat_model: String,
    pub embedding_model: String,
    #[serde(default)]
    pub embedding_base_url: String,
    #[serde(default = "default_reasoning_effort")]
    pub reasoning_effort: String,
    #[serde(default = "default_api_format")]
    pub api_format: String,
}

fn default_reasoning_effort() -> String {
    "high".into()
}

fn default_api_format() -> String {
    "openai".into()
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            chat_model: String::new(),
            embedding_model: String::new(),
            embedding_base_url: String::new(),
            reasoning_effort: default_reasoning_effort(),
            api_format: default_api_format(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfigView {
    pub base_url: String,
    pub embedding_base_url: String,
    pub chat_model: String,
    pub embedding_model: String,
    pub has_api_key: bool,
    pub has_embedding_api_key: bool,
    pub keyring_available: bool,
    pub reasoning_effort: String,
    pub api_format: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfigInput {
    pub base_url: String,
    pub embedding_base_url: String,
    pub chat_model: String,
    pub embedding_model: String,
    pub api_key: Option<String>,
    pub embedding_api_key: Option<String>,
    pub reasoning_effort: Option<String>,
    pub api_format: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestInput {
    pub kind: String,
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    pub reasoning_effort: Option<String>,
    pub api_format: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestReport {
    pub ok: bool,
    pub kind: String,
    pub model: String,
    pub latency_ms: u64,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatModelOption {
    pub id: String,
    pub label: String,
}

fn keyring_entry_for(username: &str) -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, username).map_err(|e| format!("Windows 凭据管理器不可用：{e}"))
}

pub fn get_api_key() -> Option<String> {
    let entry = keyring_entry_for(CHAT_KEY_USER).ok()?;
    if let Ok(value) = entry.get_password()
        && !value.trim().is_empty()
    {
        return Some(value);
    }
    None
}

pub fn get_embedding_api_key() -> Option<String> {
    let entry = keyring_entry_for(EMBEDDING_KEY_USER).ok()?;
    if let Ok(value) = entry.get_password()
        && !value.trim().is_empty()
    {
        return Some(value);
    }
    None
}

fn set_api_key(value: &str) -> Result<(), String> {
    let entry = keyring_entry_for(CHAT_KEY_USER)?;
    entry
        .set_password(value)
        .map_err(|e| format!("保存 API Key 失败：{e}"))
}

fn set_embedding_api_key(value: &str) -> Result<(), String> {
    let entry = keyring_entry_for(EMBEDDING_KEY_USER)?;
    entry
        .set_password(value)
        .map_err(|e| format!("保存向量接口 API Key 失败：{e}"))
}

pub fn get_config_row(conn: &Connection) -> Result<ModelConfig, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![MODEL_CONFIG_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    match raw {
        Some(value) => serde_json::from_str(&value).map_err(|e| format!("服务商配置损坏：{e}")),
        None => Ok(ModelConfig::default()),
    }
}

pub fn save_config_row(conn: &Connection, config: &ModelConfig) -> Result<(), String> {
    let value = serde_json::to_string(config).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![MODEL_CONFIG_KEY, value],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM settings WHERE key LIKE 'model.tools_unsupported.%'",
        [],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn view(conn: &Connection) -> Result<ModelConfigView, String> {
    let config = get_config_row(conn)?;
    Ok(ModelConfigView {
        embedding_base_url: config.embedding_base_url.clone(),
        base_url: config.base_url,
        chat_model: config.chat_model,
        embedding_model: config.embedding_model,
        has_api_key: get_api_key().is_some(),
        has_embedding_api_key: get_embedding_api_key().is_some(),
        keyring_available: keyring_entry_for(CHAT_KEY_USER).is_ok(),
        reasoning_effort: config.reasoning_effort,
        api_format: config.api_format,
    })
}

fn normalize_api_format(value: Option<&str>) -> Result<String, String> {
    let normalized = value.unwrap_or_default().trim().to_lowercase();
    let normalized = if normalized.is_empty() {
        default_api_format()
    } else {
        normalized
    };
    if !matches!(normalized.as_str(), "openai" | "anthropic" | "gemini") {
        return Err("对话接口类型只支持 openai / anthropic / gemini".into());
    }
    Ok(normalized)
}

fn normalize_reasoning_effort(value: &str) -> Result<String, String> {
    let normalized = value.trim().to_lowercase();
    if !matches!(
        normalized.as_str(),
        "" | "minimal" | "low" | "medium" | "high" | "max"
    ) {
        return Err("思考强度必须是 minimal / low / medium / high / max，或留空关闭".into());
    }
    Ok(normalized)
}

fn lock_db<'a>(
    state: &'a tauri::State<'a, AppState>,
) -> Result<std::sync::MutexGuard<'a, Connection>, String> {
    state
        .db
        .lock()
        .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())
}

#[tauri::command]
pub fn get_model_config(state: tauri::State<'_, AppState>) -> Result<ModelConfigView, String> {
    let conn = lock_db(&state)?;
    view(&conn)
}

#[tauri::command]
pub fn save_model_config(
    state: tauri::State<'_, AppState>,
    input: ModelConfigInput,
) -> Result<ModelConfigView, String> {
    let base_url = input.base_url.trim().trim_end_matches('/').to_string();
    let embedding_base_url = input
        .embedding_base_url
        .trim()
        .trim_end_matches('/')
        .to_string();
    for (label, value) in [
        ("对话接口 Base URL", &base_url),
        ("向量接口 Base URL", &embedding_base_url),
    ] {
        if !value.is_empty() && !(value.starts_with("http://") || value.starts_with("https://")) {
            return Err(format!("{label} 必须以 http:// 或 https:// 开头"));
        }
    }
    let chat_model = input.chat_model.trim().to_string();
    let embedding_model = input.embedding_model.trim().to_string();
    let reasoning_effort = normalize_reasoning_effort(
        &input
            .reasoning_effort
            .unwrap_or_else(default_reasoning_effort),
    )?;
    let api_format = normalize_api_format(input.api_format.as_deref())?;
    if chat_model.is_empty() && embedding_model.is_empty() {
        return Err("对话服务标识和向量检索服务标识至少填一个".into());
    }
    if !chat_model.is_empty() && base_url.is_empty() {
        return Err("填写对话服务标识时，也要填写对话接口 Base URL".into());
    }
    if !embedding_model.is_empty() && embedding_base_url.is_empty() {
        return Err("填写向量检索服务标识时，也要填写向量接口 Base URL".into());
    }
    let config = ModelConfig {
        base_url,
        chat_model,
        embedding_model,
        embedding_base_url,
        reasoning_effort,
        api_format,
    };
    let conn = lock_db(&state)?;
    save_config_row(&conn, &config)?;
    if let Some(key) = input.api_key {
        let key = key.trim();
        if !key.is_empty() {
            set_api_key(key)?;
        }
    }
    if let Some(key) = input.embedding_api_key {
        let key = key.trim();
        if !key.is_empty() {
            set_embedding_api_key(key)?;
        }
    }
    view(&conn)
}

#[tauri::command]
pub fn set_chat_preferences(
    state: tauri::State<'_, AppState>,
    model: Option<String>,
    reasoning_effort: Option<String>,
) -> Result<ModelConfigView, String> {
    let conn = lock_db(&state)?;
    let mut config = get_config_row(&conn)?;
    if let Some(model) = model {
        let model = model.trim();
        if model.is_empty() {
            return Err("模型标识不能为空".into());
        }
        if config.base_url.trim().is_empty() {
            return Err("尚未配置服务商 Base URL，请到「设置」配置。".into());
        }
        config.chat_model = model.to_string();
    }
    if let Some(effort) = reasoning_effort {
        config.reasoning_effort = normalize_reasoning_effort(&effort)?;
    }
    save_config_row(&conn, &config)?;
    view(&conn)
}

fn chat_models_url(base_url: &str, api_format: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    let endpoint = match api_format {
        "anthropic" => "/messages",
        "gemini" => "",
        _ => "/chat/completions",
    };
    let base = if !endpoint.is_empty() && base.ends_with(endpoint) {
        base.trim_end_matches(endpoint)
    } else {
        base
    };
    if base.ends_with("/models") {
        base.to_string()
    } else {
        format!("{base}/models")
    }
}

fn push_chat_model(options: &mut Vec<ChatModelOption>, id: &str, label: Option<&str>) {
    let id = id.trim();
    if id.is_empty() || options.iter().any(|option| option.id == id) {
        return;
    }
    let label = label
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| id.rsplit('/').next().unwrap_or(id).to_string());
    options.push(ChatModelOption {
        id: id.to_string(),
        label,
    });
}

fn parse_chat_models(api_format: &str, payload: &Value) -> Vec<ChatModelOption> {
    let mut options = Vec::new();
    if api_format == "gemini" {
        if let Some(items) = payload.get("models").and_then(Value::as_array) {
            for item in items {
                let Some(name) = item.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let id = name.trim().trim_start_matches("models/");
                let label = item
                    .get("displayName")
                    .or_else(|| item.get("display_name"))
                    .and_then(Value::as_str);
                push_chat_model(&mut options, id, label);
            }
        }
    } else {
        let items = payload
            .get("data")
            .and_then(Value::as_array)
            .or_else(|| payload.as_array());
        if let Some(items) = items {
            for item in items {
                if let Some(id) = item.get("id").and_then(Value::as_str) {
                    let label = item
                        .get("display_name")
                        .or_else(|| item.get("displayName"))
                        .or_else(|| item.get("name"))
                        .and_then(Value::as_str);
                    push_chat_model(&mut options, id, label);
                } else if let Some(id) = item.as_str() {
                    push_chat_model(&mut options, id, None);
                }
            }
        }
    }
    disambiguate_chat_model_labels(&mut options);
    options.truncate(500);
    options
}

fn disambiguate_chat_model_labels(options: &mut [ChatModelOption]) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for option in options.iter() {
        *counts.entry(option.label.clone()).or_insert(0) += 1;
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for option in options.iter_mut() {
        if counts.get(&option.label).copied().unwrap_or(0) > 1 {
            let owner = option
                .id
                .split('/')
                .next()
                .filter(|value| !value.is_empty() && *value != option.id);
            let candidate = match owner {
                Some(owner) => format!("{} · {owner}", option.label),
                None => option.id.clone(),
            };
            option.label = if seen.contains_key(&candidate) {
                option.id.clone()
            } else {
                candidate
            };
        }
        *seen.entry(option.label.clone()).or_insert(0) += 1;
    }
}

#[tauri::command]
pub async fn list_chat_models(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ChatModelOption>, String> {
    let config = {
        let conn = lock_db(&state)?;
        get_config_row(&conn)?
    };
    let base_url = config.base_url.trim().trim_end_matches('/');
    if base_url.is_empty() {
        return Err("尚未配置服务商 Base URL，请到「设置」配置。".into());
    }
    let api_key =
        get_api_key().ok_or_else(|| "尚未配置 API Key，请到「设置」保存。".to_string())?;
    let url = chat_models_url(base_url, &config.api_format);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败：{e}"))?;
    let request = client.get(&url);
    let request = match config.api_format.as_str() {
        "anthropic" => request
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01"),
        "gemini" => request.header("x-goog-api-key", api_key),
        _ => request.bearer_auth(api_key),
    };
    let response = request
        .send()
        .await
        .map_err(|e| format!("请求模型列表失败：{e}"))?;
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(format!(
            "服务商接口返回 {status}：{}",
            text.chars().take(300).collect::<String>()
        ));
    }
    let payload: Value = response
        .json()
        .await
        .map_err(|e| format!("解析模型列表失败：{e}"))?;
    let models = parse_chat_models(&config.api_format, &payload);
    if models.is_empty() {
        return Err("服务商没有返回可用模型".into());
    }
    Ok(models)
}

#[tauri::command]
pub async fn test_model_provider(input: ProviderTestInput) -> Result<ProviderTestReport, String> {
    let kind = input.kind.trim().to_lowercase();
    let base_url = input.base_url.trim().trim_end_matches('/').to_string();
    let model = input.model.trim().to_string();
    if base_url.is_empty() {
        return Err("请先填写 Base URL".into());
    }
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        return Err("Base URL 必须以 http:// 或 https:// 开头".into());
    }
    if model.is_empty() {
        return Err("请先填写模型名".into());
    }
    if !matches!(kind.as_str(), "chat" | "embedding") {
        return Err("未知的测试类型".into());
    }
    let api_format = normalize_api_format(input.api_format.as_deref())?;
    let api_key = input
        .api_key
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty())
        .or_else(|| {
            if kind == "chat" {
                get_api_key()
            } else {
                get_embedding_api_key()
            }
        })
        .ok_or_else(|| "还没有填写 API Key，也没有保存过 Key".to_string())?;
    let started = Instant::now();
    let detail = if kind == "chat" {
        let reasoning_effort = input
            .reasoning_effort
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let config = ModelConfig {
            base_url: base_url.clone(),
            chat_model: model.clone(),
            embedding_model: String::new(),
            embedding_base_url: String::new(),
            reasoning_effort,
            api_format,
        };
        let messages = vec![serde_json::json!({
            "role": "user", "content": "Reply with OK only. Do not call tools."
        })];
        let tools = serde_json::json!([]);
        let cancel = AtomicBool::new(false);
        let paused = AtomicBool::new(false);
        let outcome = tokio::time::timeout(
            Duration::from_secs(45),
            crate::agent::call_chat_completion_stream(
                &config,
                &api_key,
                &messages,
                &tools,
                &cancel,
                &paused,
                |_, _| {},
            ),
        )
        .await
        .map_err(|_| "连接测试超时（45 秒）".to_string())??;
        if outcome.content.trim().is_empty() && outcome.reasoning_content.trim().is_empty() {
            return Err("接口返回成功，但没有文本内容".into());
        }
        if outcome.content.trim().is_empty() {
            format!(
                "连接成功：模型只返回了思考内容（{} 字符）",
                outcome.reasoning_content.chars().count()
            )
        } else {
            format!(
                "连接成功：模型返回了 {} 个字符",
                outcome.content.chars().count()
            )
        }
    } else {
        let vectors = tokio::time::timeout(
            Duration::from_secs(45),
            crate::embeddings::call_embeddings(
                &base_url,
                &api_key,
                &model,
                &["connection test".to_string()],
            ),
        )
        .await
        .map_err(|_| "连接测试超时（45 秒）".to_string())??;
        let dimension = vectors.first().map(Vec::len).unwrap_or(0);
        if dimension == 0 {
            return Err("接口返回成功，但没有向量数据".into());
        }
        format!("连接成功：返回向量维度 {dimension}")
    };
    Ok(ProviderTestReport {
        ok: true,
        kind,
        model,
        latency_ms: started.elapsed().as_millis() as u64,
        detail,
    })
}

#[tauri::command]
pub fn clear_model_api_key() -> Result<bool, String> {
    let chat = keyring_entry_for(CHAT_KEY_USER)?
        .delete_credential()
        .is_ok();
    let embedding = keyring_entry_for(EMBEDDING_KEY_USER)?
        .delete_credential()
        .is_ok();
    Ok(chat || embedding)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;

    #[test]
    fn config_row_roundtrip() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        assert_eq!(get_config_row(&conn).unwrap().base_url, "");
        let cfg = ModelConfig {
            base_url: "https://api.example.com/v1".into(),
            embedding_base_url: "https://vector.example.com/v1".into(),
            chat_model: "chat-model".into(),
            embedding_model: "embed-model".into(),
            reasoning_effort: "high".into(),
            api_format: "openai".into(),
        };
        save_config_row(&conn, &cfg).unwrap();
        let loaded = get_config_row(&conn).unwrap();
        assert_eq!(loaded.base_url, cfg.base_url);
        assert_eq!(loaded.embedding_model, "embed-model");
        assert_eq!(loaded.embedding_base_url, cfg.embedding_base_url);
        assert_eq!(loaded.reasoning_effort, "high");
    }

    #[test]
    fn legacy_config_without_embedding_base_url_still_loads() {
        let old: ModelConfig = serde_json::from_str(
            r#"{"baseUrl":"https://chat.example.com/v1","chatModel":"chat","embeddingModel":"embed"}"#,
        )
        .unwrap();
        assert_eq!(old.base_url, "https://chat.example.com/v1");
        assert_eq!(old.embedding_base_url, "");
        assert_eq!(old.reasoning_effort, "high");
    }

    #[test]
    fn keyring_roundtrip_probe() {
        let entry =
            Entry::new("com.desktopagent.platform.test", "settings-roundtrip-probe").unwrap();
        entry.set_password("probe-value").unwrap();
        assert_eq!(entry.get_password().unwrap(), "probe-value");
        let _ = entry.delete_credential();
    }

    #[test]
    fn chat_models_url_normalizes_configured_endpoints() {
        assert_eq!(
            chat_models_url("http://127.0.0.1:3425/v1/", "openai"),
            "http://127.0.0.1:3425/v1/models"
        );
        assert_eq!(
            chat_models_url("https://api.example.com/v1/chat/completions", "openai"),
            "https://api.example.com/v1/models"
        );
        assert_eq!(
            chat_models_url("https://api.anthropic.com/v1/messages", "anthropic"),
            "https://api.anthropic.com/v1/models"
        );
        assert_eq!(
            chat_models_url("https://generativelanguage.googleapis.com/v1beta", "gemini"),
            "https://generativelanguage.googleapis.com/v1beta/models"
        );
    }

    #[test]
    fn chat_models_payload_parses_supported_formats() {
        let openai: Value = serde_json::from_str(
            r#"{"data":[{"id":"codeflow/deepseek-ai/DeepSeek-V4.1-Flash","display_name":"DeepSeek V4.1 Flash"},{"id":"plain-model"}]}"#,
        )
        .unwrap();
        let models = parse_chat_models("openai", &openai);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "codeflow/deepseek-ai/DeepSeek-V4.1-Flash");
        assert_eq!(models[0].label, "DeepSeek V4.1 Flash");
        assert_eq!(models[1].label, "plain-model");

        let duplicates: Value = serde_json::from_str(
            r#"{"data":[{"id":"codeflow/deepseek-ai/DeepSeek-V4.1-Flash","display_name":"DeepSeek V4.1 Flash"},{"id":"deepseek/deepseek-flash","display_name":"DeepSeek V4.1 Flash"},{"id":"deepseek/deepseek-flash-2","display_name":"DeepSeek V4.1 Flash"}]}"#,
        )
        .unwrap();
        let models = parse_chat_models("openai", &duplicates);
        assert_eq!(models[0].label, "DeepSeek V4.1 Flash · codeflow");
        assert_eq!(models[1].label, "DeepSeek V4.1 Flash · deepseek");
        assert_eq!(models[2].label, "deepseek/deepseek-flash-2");

        let anthropic: Value = serde_json::from_str(
            r#"{"data":[{"id":"claude-sonnet-4-5","display_name":"Claude Sonnet 4.5"}]}"#,
        )
        .unwrap();
        let models = parse_chat_models("anthropic", &anthropic);
        assert_eq!(models[0].id, "claude-sonnet-4-5");
        assert_eq!(models[0].label, "Claude Sonnet 4.5");

        let gemini: Value = serde_json::from_str(
            r#"{"models":[{"name":"models/gemini-2.5-flash","displayName":"Gemini 2.5 Flash"}]}"#,
        )
        .unwrap();
        let models = parse_chat_models("gemini", &gemini);
        assert_eq!(models[0].id, "gemini-2.5-flash");
        assert_eq!(models[0].label, "Gemini 2.5 Flash");
    }

    #[test]
    fn reasoning_effort_validation_accepts_supported_values() {
        for value in ["", "minimal", "low", "medium", "high", "max", " HIGH "] {
            assert!(normalize_reasoning_effort(value).is_ok(), "value: {value}");
        }
        assert!(normalize_reasoning_effort("extreme").is_err());
    }
}
