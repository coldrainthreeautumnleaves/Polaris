use crate::AppState;
use rusqlite::{Connection, OptionalExtension, params};
use tauri::State;

pub(crate) const PARTNER_PROFILE_KEY: &str = "partner_profile_md";
pub(crate) const MAX_PARTNER_CHARS: usize = 16_000;
pub(crate) const PARTNER_PROMPT_CHARS: usize = 6_000;

pub(crate) fn load_partner_profile(conn: &Connection) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![PARTNER_PROFILE_KEY],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub(crate) fn store_partner_profile(conn: &Connection, content: &str) -> Result<(), String> {
    validate_partner_profile(content)?;
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![PARTNER_PROFILE_KEY, content],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn validate_partner_profile(content: &str) -> Result<(), String> {
    let count = content.chars().count();
    if count > MAX_PARTNER_CHARS {
        return Err(format!(
            "自定义提示词最多 {MAX_PARTNER_CHARS} 个字符（当前 {count} 个）"
        ));
    }
    Ok(())
}

fn lock_db<'a>(
    state: &'a State<'a, AppState>,
) -> Result<std::sync::MutexGuard<'a, Connection>, String> {
    state
        .db
        .lock()
        .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())
}

#[tauri::command]
pub fn get_partner_profile(state: State<'_, AppState>) -> Result<String, String> {
    let conn = lock_db(&state)?;
    Ok(load_partner_profile(&conn)?.unwrap_or_default())
}

#[tauri::command]
pub fn save_partner_profile(state: State<'_, AppState>, content: String) -> Result<String, String> {
    let conn = lock_db(&state)?;
    store_partner_profile(&conn, &content)?;
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        conn
    }

    #[test]
    fn partner_profile_round_trips_without_changing_text() {
        let conn = settings_db();
        assert_eq!(load_partner_profile(&conn).unwrap(), None);
        let content = "# 伙伴人设\n\n- 称呼：小极星\n- 说话风格：简短、直接\n\n保留空行与标点！\n";
        store_partner_profile(&conn, content).unwrap();
        assert_eq!(
            load_partner_profile(&conn).unwrap().as_deref(),
            Some(content)
        );
    }

    #[test]
    fn partner_profile_rejects_over_limit() {
        let conn = settings_db();
        let too_long = "星".repeat(MAX_PARTNER_CHARS + 1);
        assert!(store_partner_profile(&conn, &too_long).is_err());
        assert_eq!(load_partner_profile(&conn).unwrap(), None);
    }
}
