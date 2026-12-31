use crate::AppState;
use keyring_core::Entry;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const MODEL_CONFIG_KEY: &str = "model_config";
const KEYRING_SERVICE: &str = "com.desktopagent.platform";
const CHAT_KEY_USER: &str = "model-api-key";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfig {
    pub base_url: String,
    pub chat_model: String,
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
            reasoning_effort: default_reasoning_effort(),
            api_format: default_api_format(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfigView {
    pub base_url: String,
    pub chat_model: String,
    pub has_api_key: bool,
    pub keyring_available: bool,
    pub reasoning_effort: String,
    pub api_format: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfigInput {
    pub base_url: String,
    pub chat_model: String,
    pub api_key: Option<String>,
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

fn ensure_keyring_store() -> Result<(), String> {
    static INIT: OnceLock<Result<(), String>> = OnceLock::new();
    INIT.get_or_init(|| {
        let store = windows_native_keyring_store::Store::new()
            .map_err(crate::messages::settings::credential_manager_unavailable)?;
        keyring_core::set_default_store(store);
        Ok(())
    })
    .clone()
}

fn keyring_entry_for_service(service: &str, username: &str) -> Result<Entry, String> {
    ensure_keyring_store()?;
    Entry::new(service, username).map_err(crate::messages::settings::credential_manager_unavailable)
}

fn keyring_entry_for(username: &str) -> Result<Entry, String> {
    keyring_entry_for_service(KEYRING_SERVICE, username)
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

fn set_api_key(value: &str) -> Result<(), String> {
    let entry = keyring_entry_for(CHAT_KEY_USER)?;
    entry
        .set_password(value)
        .map_err(crate::messages::settings::save_api_key_failed)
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
        Some(value) => serde_json::from_str(&value)
            .map_err(crate::messages::settings::provider_config_corrupted),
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
        base_url: config.base_url,
        chat_model: config.chat_model,
        has_api_key: get_api_key().is_some(),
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
        return Err(crate::messages::settings::API_FORMAT_INVALID.into());
    }
    Ok(normalized)
}

fn normalize_reasoning_effort(value: &str) -> Result<String, String> {
    let normalized = value.trim().to_lowercase();
    if !matches!(
        normalized.as_str(),
        "" | "minimal" | "low" | "medium" | "high" | "max"
    ) {
        return Err(crate::messages::settings::REASONING_EFFORT_INVALID.into());
    }
    Ok(normalized)
}

fn lock_db<'a>(
    state: &'a tauri::State<'a, AppState>,
) -> Result<std::sync::MutexGuard<'a, Connection>, String> {
    state
        .db
        .lock()
        .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())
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
    if !base_url.is_empty()
        && !(base_url.starts_with("http://") || base_url.starts_with("https://"))
    {
        return Err(crate::messages::settings::BASE_URL_SCHEME_INVALID.into());
    }
    let chat_model = input.chat_model.trim().to_string();
    let reasoning_effort = normalize_reasoning_effort(
        &input
            .reasoning_effort
            .unwrap_or_else(default_reasoning_effort),
    )?;
    let api_format = normalize_api_format(input.api_format.as_deref())?;
    if chat_model.is_empty() {
        return Err(crate::messages::settings::CHAT_MODEL_REQUIRED.into());
    }
    if base_url.is_empty() {
        return Err(crate::messages::settings::BASE_URL_REQUIRED.into());
    }
    let config = ModelConfig {
        base_url,
        chat_model,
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
            return Err(crate::messages::settings::MODEL_ID_REQUIRED.into());
        }
        if config.base_url.trim().is_empty() {
            return Err(crate::messages::BASE_URL_NOT_CONFIGURED.into());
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
        return Err(crate::messages::BASE_URL_NOT_CONFIGURED.into());
    }
    let api_key =
        get_api_key().ok_or_else(|| crate::messages::API_KEY_NOT_CONFIGURED.to_string())?;
    let url = chat_models_url(base_url, &config.api_format);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(crate::messages::http_client_create_failed)?;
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
        .map_err(crate::messages::settings::list_models_request_failed)?;
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(crate::messages::provider_returned(
            status,
            &text.chars().take(300).collect::<String>(),
        ));
    }
    let payload: Value = response
        .json()
        .await
        .map_err(crate::messages::settings::parse_model_list_failed)?;
    let models = parse_chat_models(&config.api_format, &payload);
    if models.is_empty() {
        return Err(crate::messages::settings::NO_MODELS_RETURNED.into());
    }
    Ok(models)
}

#[tauri::command]
pub async fn test_model_provider(input: ProviderTestInput) -> Result<ProviderTestReport, String> {
    let kind = input.kind.trim().to_lowercase();
    let base_url = input.base_url.trim().trim_end_matches('/').to_string();
    let model = input.model.trim().to_string();
    if base_url.is_empty() {
        return Err(crate::messages::settings::BASE_URL_REQUIRED_FIRST.into());
    }
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        return Err(crate::messages::settings::BASE_URL_SCHEME_INVALID_FIRST.into());
    }
    if model.is_empty() {
        return Err(crate::messages::settings::MODEL_NAME_REQUIRED_FIRST.into());
    }
    if kind != "chat" {
        return Err(crate::messages::settings::UNKNOWN_TEST_TYPE.into());
    }
    let api_format = normalize_api_format(input.api_format.as_deref())?;
    let api_key = input
        .api_key
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty())
        .or_else(get_api_key)
        .ok_or_else(|| crate::messages::settings::NO_API_KEY_PROVIDED_OR_SAVED.to_string())?;
    let started = Instant::now();
    let detail = {
        let reasoning_effort = input
            .reasoning_effort
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let config = ModelConfig {
            base_url: base_url.clone(),
            chat_model: model.clone(),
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
        .map_err(|_| crate::messages::settings::CONNECTION_TEST_TIMEOUT.to_string())??;
        if outcome.content.trim().is_empty() && outcome.reasoning_content.trim().is_empty() {
            return Err(crate::messages::settings::EMPTY_PROVIDER_RESPONSE.into());
        }
        if outcome.content.trim().is_empty() {
            crate::messages::settings::connection_success_thinking_only(
                outcome.reasoning_content.chars().count(),
            )
        } else {
            crate::messages::settings::connection_success_chars(outcome.content.chars().count())
        }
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
    Ok(keyring_entry_for(CHAT_KEY_USER)?
        .delete_credential()
        .is_ok())
}

fn clear_config_row(conn: &Connection) -> Result<ModelConfig, String> {
    conn.execute(
        "DELETE FROM settings WHERE key = ?1",
        params![MODEL_CONFIG_KEY],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM settings WHERE key LIKE 'model.tools_unsupported.%'",
        [],
    )
    .map_err(|e| e.to_string())?;
    Ok(ModelConfig::default())
}

/// Remove the saved provider: its connection settings, the tool-support
/// markers derived from it and the API key kept in the credential manager.
#[tauri::command]
pub fn delete_model_config(state: tauri::State<'_, AppState>) -> Result<ModelConfigView, String> {
    let conn = lock_db(&state)?;
    clear_config_row(&conn)?;
    let _ = clear_model_api_key();
    view(&conn)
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
            chat_model: "chat-model".into(),
            reasoning_effort: "high".into(),
            api_format: "openai".into(),
        };
        save_config_row(&conn, &cfg).unwrap();
        let loaded = get_config_row(&conn).unwrap();
        assert_eq!(loaded.base_url, cfg.base_url);
        assert_eq!(loaded.reasoning_effort, "high");
    }

    #[test]
    fn legacy_config_with_embedding_fields_still_loads() {
        let old: ModelConfig = serde_json::from_str(
            r#"{"baseUrl":"https://chat.example.com/v1","chatModel":"chat","embeddingModel":"embed"}"#,
        )
        .unwrap();
        assert_eq!(old.base_url, "https://chat.example.com/v1");
        assert_eq!(old.reasoning_effort, "high");
    }

    #[test]
    fn deleting_model_config_clears_the_provider_and_markers() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        save_config_row(
            &conn,
            &ModelConfig {
                base_url: "https://api.example.com/v1".into(),
                chat_model: "chat-model".into(),
                reasoning_effort: "high".into(),
                api_format: "openai".into(),
            },
        )
        .unwrap();
        conn.execute(
            "INSERT INTO settings(key, value) VALUES ('model.tools_unsupported.x', '1')",
            [],
        )
        .unwrap();
        let cleared = clear_config_row(&conn).unwrap();
        assert!(cleared.base_url.is_empty());
        assert!(cleared.chat_model.is_empty());
        let loaded = get_config_row(&conn).unwrap();
        assert!(loaded.base_url.is_empty());
        let markers: i64 = conn
            .query_row(
                "SELECT count(*) FROM settings WHERE key LIKE 'model.tools_unsupported.%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(markers, 0);
    }

    #[test]
    fn keyring_roundtrip_probe() {
        let entry =
            keyring_entry_for_service("com.desktopagent.platform.test", "settings-roundtrip-probe")
                .unwrap();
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
