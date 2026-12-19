use crate::AppState;
use keyring::Entry;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

const MODEL_CONFIG_KEY: &str = "model_config";
const KEYRING_SERVICE: &str = "com.desktopagent.platform";
const KEYRING_USER: &str = "model-api-key";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfig {
    pub base_url: String,
    pub chat_model: String,
    pub embedding_model: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfigView {
    pub base_url: String,
    pub chat_model: String,
    pub embedding_model: String,
    pub has_api_key: bool,
    pub keyring_available: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfigInput {
    pub base_url: String,
    pub chat_model: String,
    pub embedding_model: String,
    pub api_key: Option<String>,
}

fn keyring_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| format!("Windows 凭据管理器不可用：{e}"))
}

pub fn get_api_key() -> Option<String> {
    let entry = keyring_entry().ok()?;
    if let Ok(value) = entry.get_password()
        && !value.trim().is_empty()
    {
        return Some(value);
    }
    None
}

fn set_api_key(value: &str) -> Result<(), String> {
    let entry = keyring_entry()?;
    entry
        .set_password(value)
        .map_err(|e| format!("保存 API Key 失败：{e}"))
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
        Some(value) => serde_json::from_str(&value).map_err(|e| format!("模型配置损坏：{e}")),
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
    Ok(())
}

fn view(conn: &Connection) -> Result<ModelConfigView, String> {
    let config = get_config_row(conn)?;
    Ok(ModelConfigView {
        base_url: config.base_url,
        chat_model: config.chat_model,
        embedding_model: config.embedding_model,
        has_api_key: get_api_key().is_some(),
        keyring_available: keyring_entry().is_ok(),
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
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        return Err("Base URL 必须以 http:// 或 https:// 开头".into());
    }
    let chat_model = input.chat_model.trim().to_string();
    let embedding_model = input.embedding_model.trim().to_string();
    if chat_model.is_empty() && embedding_model.is_empty() {
        return Err("聊天模型和 embedding 模型至少填一个".into());
    }
    let config = ModelConfig {
        base_url,
        chat_model,
        embedding_model,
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
pub fn clear_model_api_key() -> Result<bool, String> {
    let entry = keyring_entry()?;
    match entry.delete_credential() {
        Ok(()) => Ok(true),
        Err(_) => Ok(false),
    }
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
            embedding_model: "embed-model".into(),
        };
        save_config_row(&conn, &cfg).unwrap();
        let loaded = get_config_row(&conn).unwrap();
        assert_eq!(loaded.base_url, cfg.base_url);
        assert_eq!(loaded.embedding_model, "embed-model");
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
