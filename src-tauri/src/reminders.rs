use crate::AppState;
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

const REMINDERS_KEY: &str = "reminders_v1";
const MAX_REMINDER_TEXT_CHARS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub text: String,
    pub due_at: String,
    pub repeat_kind: String,
    pub created_at: String,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub last_notified_at: Option<String>,
}

fn default_status() -> String {
    "pending".to_string()
}

fn load_reminders(conn: &Connection) -> Result<Vec<Reminder>, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![REMINDERS_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let reminders: Vec<Reminder> = serde_json::from_str(&raw).unwrap_or_default();
    Ok(reminders)
}

fn save_reminders(conn: &Connection, reminders: &[Reminder]) -> Result<(), String> {
    let raw = serde_json::to_string(reminders).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![REMINDERS_KEY, raw],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn normalize_iso(raw: &str) -> Result<String, String> {
    let parsed = DateTime::parse_from_rfc3339(raw)
        .map_err(|_| crate::messages::reminders::INVALID_TIME.to_string())?;
    Ok(parsed
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Secs, true))
}

fn create_reminder_record(
    reminders: &mut Vec<Reminder>,
    text: String,
    due_at: String,
    repeat_kind: String,
) -> Result<Reminder, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err(crate::messages::reminders::TEXT_EMPTY.to_string());
    }
    if text.chars().count() > MAX_REMINDER_TEXT_CHARS {
        return Err(crate::messages::reminders::text_too_long(
            MAX_REMINDER_TEXT_CHARS,
        ));
    }
    if repeat_kind != "once" && repeat_kind != "daily" {
        return Err(crate::messages::reminders::INVALID_REPEAT.to_string());
    }
    let reminder = Reminder {
        id: Uuid::new_v4().to_string(),
        text,
        due_at: normalize_iso(&due_at)?,
        repeat_kind,
        created_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        status: default_status(),
        last_notified_at: None,
    };
    reminders.push(reminder.clone());
    Ok(reminder)
}

fn acknowledge_record(
    reminders: &mut [Reminder],
    id: &str,
    now: &str,
) -> Result<Option<Reminder>, String> {
    let Some(reminder) = reminders.iter_mut().find(|item| item.id == id) else {
        return Ok(None);
    };
    let now_dt = DateTime::parse_from_rfc3339(now)
        .map_err(|_| crate::messages::reminders::INVALID_CURRENT_TIME.to_string())?
        .with_timezone(&Utc);
    if reminder.repeat_kind == "daily" {
        let mut due = DateTime::parse_from_rfc3339(&reminder.due_at)
            .map_err(|_| crate::messages::reminders::INVALID_TIME.to_string())?
            .with_timezone(&Utc);
        if due <= now_dt {
            due += Duration::days((now_dt - due).num_days() + 1);
        }
        reminder.due_at = due.to_rfc3339_opts(SecondsFormat::Secs, true);
        reminder.status = default_status();
    } else {
        reminder.status = "done".to_string();
    }
    reminder.last_notified_at = Some(now_dt.to_rfc3339_opts(SecondsFormat::Secs, true));
    Ok(Some(reminder.clone()))
}

fn lock_db<'a>(
    state: &'a State<'a, AppState>,
) -> Result<std::sync::MutexGuard<'a, Connection>, String> {
    state
        .db
        .lock()
        .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())
}

#[tauri::command]
pub fn list_reminders(state: State<'_, AppState>) -> Result<Vec<Reminder>, String> {
    let conn = lock_db(&state)?;
    let mut reminders = load_reminders(&conn)?;
    reminders.sort_by(|a, b| a.due_at.cmp(&b.due_at));
    Ok(reminders)
}

#[tauri::command]
pub fn create_reminder(
    state: State<'_, AppState>,
    text: String,
    due_at: String,
    repeat_kind: String,
) -> Result<Reminder, String> {
    let conn = lock_db(&state)?;
    let mut reminders = load_reminders(&conn)?;
    let reminder = create_reminder_record(&mut reminders, text, due_at, repeat_kind)?;
    save_reminders(&conn, &reminders)?;
    Ok(reminder)
}

#[tauri::command]
pub fn delete_reminder(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let conn = lock_db(&state)?;
    let mut reminders = load_reminders(&conn)?;
    let before = reminders.len();
    reminders.retain(|item| item.id != id);
    if reminders.len() == before {
        return Ok(false);
    }
    save_reminders(&conn, &reminders)?;
    Ok(true)
}

#[tauri::command]
pub fn ack_reminder(
    state: State<'_, AppState>,
    id: String,
    now: String,
) -> Result<Option<Reminder>, String> {
    let conn = lock_db(&state)?;
    let mut reminders = load_reminders(&conn)?;
    let updated = acknowledge_record(&mut reminders, &id, &now)?;
    if updated.is_some() {
        save_reminders(&conn, &reminders)?;
    }
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reminder_daily_catches_up_to_the_next_future_occurrence() {
        let mut reminders = vec![Reminder {
            id: "rem-1".to_string(),
            text: "喝水".to_string(),
            due_at: "2026-12-21T10:00:00Z".to_string(),
            repeat_kind: "daily".to_string(),
            created_at: "2026-12-20T10:00:00Z".to_string(),
            status: "pending".to_string(),
            last_notified_at: None,
        }];
        let updated = acknowledge_record(&mut reminders, "rem-1", "2026-12-23T11:00:00Z")
            .unwrap()
            .unwrap();
        assert_eq!(updated.due_at, "2026-12-24T10:00:00Z");
        assert_eq!(updated.status, "pending");
        assert_eq!(
            updated.last_notified_at.as_deref(),
            Some("2026-12-23T11:00:00Z")
        );
    }

    #[test]
    fn reminder_once_is_marked_done_after_notification() {
        let mut reminders = vec![Reminder {
            id: "rem-2".to_string(),
            text: "交周报".to_string(),
            due_at: "2026-12-21T10:00:00Z".to_string(),
            repeat_kind: "once".to_string(),
            created_at: "2026-12-20T10:00:00Z".to_string(),
            status: "pending".to_string(),
            last_notified_at: None,
        }];
        let updated = acknowledge_record(&mut reminders, "rem-2", "2026-12-21T10:01:00Z")
            .unwrap()
            .unwrap();
        assert_eq!(updated.status, "done");
        assert_eq!(updated.due_at, "2026-12-21T10:00:00Z");
        assert!(updated.last_notified_at.is_some());
    }

    #[test]
    fn reminder_persistence_round_trips_through_settings() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        let mut reminders = Vec::new();
        create_reminder_record(
            &mut reminders,
            "  站起来休息  ".to_string(),
            "2026-12-22T09:30:00+08:00".to_string(),
            "once".to_string(),
        )
        .unwrap();
        save_reminders(&conn, &reminders).unwrap();
        let loaded = load_reminders(&conn).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].text, "站起来休息");
        assert_eq!(loaded[0].due_at, "2026-12-22T01:30:00Z");
        assert!(
            create_reminder_record(
                &mut reminders,
                " ".to_string(),
                "2026-12-22T09:30:00+08:00".to_string(),
                "once".to_string()
            )
            .is_err()
        );
    }
}
