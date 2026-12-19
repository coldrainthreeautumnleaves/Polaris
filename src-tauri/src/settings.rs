use crate::AppState;
use keyring::Entry;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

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
}

fn default_reasoning_effort() -> String {
    "high".into()
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            chat_model: String::new(),
            embedding_model: String::new(),
            embedding_base_url: String::new(),
            reasoning_effort: default_reasoning_effort(),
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
    })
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
    let reasoning_effort = input
        .reasoning_effort
        .unwrap_or_else(default_reasoning_effort)
        .trim()
        .to_lowercase();
    if !matches!(
        reasoning_effort.as_str(),
        "" | "minimal" | "low" | "medium" | "high" | "max"
    ) {
        return Err("思考强度必须是 minimal / low / medium / high / max，或留空关闭".into());
    }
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
}
