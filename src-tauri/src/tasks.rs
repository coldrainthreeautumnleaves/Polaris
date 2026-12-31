use crate::AppState;
use chrono::Utc;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
    pub working_dir: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskInput {
    pub title: String,
    pub working_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub id: i64,
    pub task_id: String,
    pub seq: i64,
    pub state_json: serde_json::Value,
    pub created_at: String,
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get(0)?,
        title: row.get(1)?,
        status: row.get(2)?,
        working_dir: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

fn get_task_row(conn: &Connection, id: &str) -> Result<Option<Task>, String> {
    let mut stmt = conn
        .prepare("SELECT id, title, status, working_dir, created_at, updated_at FROM tasks WHERE id = ?1")
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map(params![id], row_to_task)
        .map_err(|e| e.to_string())?;
    match rows.next() {
        Some(row) => row.map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

pub fn insert_task(conn: &Connection, input: CreateTaskInput) -> Result<Task, String> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(crate::messages::tasks::TITLE_EMPTY.into());
    }
    let id = Uuid::new_v4().to_string();
    let ts = now();
    conn.execute(
        "INSERT INTO tasks (id, title, status, working_dir, created_at, updated_at) VALUES (?1, ?2, 'active', ?3, ?4, ?4)",
        params![id, title, input.working_dir, ts],
    )
    .map_err(|e| e.to_string())?;
    get_task_row(conn, &id)?.ok_or_else(|| crate::messages::tasks::READBACK_MISSING.into())
}

pub fn list_task_rows(conn: &Connection, limit: i64) -> Result<Vec<Task>, String> {
    let mut stmt = conn
        .prepare("SELECT id, title, status, working_dir, created_at, updated_at FROM tasks ORDER BY updated_at DESC LIMIT ?1")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit.clamp(1, 500)], row_to_task)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn set_task_status(conn: &Connection, id: &str, status: &str) -> Result<Task, String> {
    let status = status.trim();
    if !matches!(status, "active" | "paused" | "done" | "cancelled") {
        return Err(crate::messages::tasks::INVALID_STATUS.into());
    }
    let changed = conn
        .execute(
            "UPDATE tasks SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![status, now(), id],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err(crate::messages::tasks::NOT_FOUND.into());
    }
    get_task_row(conn, id)?.ok_or_else(|| crate::messages::tasks::UPDATE_READBACK_MISSING.into())
}

pub fn delete_task_row(conn: &Connection, id: &str) -> Result<(), String> {
    let changed = conn
        .execute("DELETE FROM tasks WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err(crate::messages::tasks::NOT_FOUND.into());
    }
    Ok(())
}

pub fn append_checkpoint(
    conn: &Connection,
    task_id: &str,
    state: &serde_json::Value,
) -> Result<Checkpoint, String> {
    if get_task_row(conn, task_id)?.is_none() {
        return Err(crate::messages::tasks::NOT_FOUND.into());
    }
    let state_json = serde_json::to_string(state).map_err(|e| e.to_string())?;
    let next_seq: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM task_checkpoints WHERE task_id = ?1",
            params![task_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let ts = now();
    conn.execute(
        "INSERT INTO task_checkpoints (task_id, seq, state_json, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![task_id, next_seq, state_json, ts],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    Ok(Checkpoint {
        id,
        task_id: task_id.to_string(),
        seq: next_seq,
        state_json: state.clone(),
        created_at: ts,
    })
}

pub fn list_checkpoint_rows(conn: &Connection, task_id: &str) -> Result<Vec<Checkpoint>, String> {
    let mut stmt = conn
        .prepare("SELECT id, task_id, seq, state_json, created_at FROM task_checkpoints WHERE task_id = ?1 ORDER BY seq DESC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![task_id], |row| {
            let raw: String = row.get(3)?;
            Ok(Checkpoint {
                id: row.get(0)?,
                task_id: row.get(1)?,
                seq: row.get(2)?,
                state_json: serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null),
                created_at: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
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
pub fn list_tasks(
    state: tauri::State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<Task>, String> {
    let conn = lock_db(&state)?;
    list_task_rows(&conn, limit.unwrap_or(100))
}

#[tauri::command]
pub fn create_task(
    state: tauri::State<'_, AppState>,
    input: CreateTaskInput,
) -> Result<Task, String> {
    let conn = lock_db(&state)?;
    insert_task(&conn, input)
}

#[tauri::command]
pub fn update_task_status(
    state: tauri::State<'_, AppState>,
    id: String,
    status: String,
) -> Result<Task, String> {
    let conn = lock_db(&state)?;
    set_task_status(&conn, &id, &status)
}

#[tauri::command]
pub fn delete_task(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    let conn = lock_db(&state)?;
    delete_task_row(&conn, &id)?;
    let _ = crate::audit::append_audit(
        &conn,
        Some(&id),
        "user",
        "task.delete",
        Some("L1"),
        Some("allowed"),
        Some(&serde_json::json!({"taskId": id})),
    );
    Ok(true)
}

#[tauri::command]
pub fn save_task_checkpoint(
    state: tauri::State<'_, AppState>,
    task_id: String,
    state_json: serde_json::Value,
) -> Result<Checkpoint, String> {
    let conn = lock_db(&state)?;
    append_checkpoint(&conn, &task_id, &state_json)
}

#[tauri::command]
pub fn list_task_checkpoints(
    state: tauri::State<'_, AppState>,
    task_id: String,
) -> Result<Vec<Checkpoint>, String> {
    let conn = lock_db(&state)?;
    list_checkpoint_rows(&conn, &task_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;

    #[test]
    fn task_and_checkpoint_roundtrip() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let task = insert_task(
            &conn,
            CreateTaskInput {
                title: "测试任务".into(),
                working_dir: None,
            },
        )
        .unwrap();
        let state = serde_json::json!({"step": 1, "note": "已开始"});
        let cp = append_checkpoint(&conn, &task.id, &state).unwrap();
        conn.execute(
            "INSERT INTO messages(task_id, role, content, created_at) VALUES (?1, 'user', 'hi', ?2)",
            params![&task.id, now()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO pending_tool_calls(task_id, call_id, name, arguments, created_at) VALUES (?1, 'call-1', 'run_terminal', '{}', ?2)",
            params![&task.id, now()],
        )
        .unwrap();
        assert_eq!(cp.seq, 1);
        assert_eq!(
            list_checkpoint_rows(&conn, &task.id).unwrap()[0].state_json,
            state
        );
        let completed = set_task_status(&conn, &task.id, "done").unwrap();
        assert_eq!(completed.status, "done");

        delete_task_row(&conn, &task.id).unwrap();
        assert!(get_task_row(&conn, &task.id).unwrap().is_none());
        let checkpoint_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM task_checkpoints WHERE task_id = ?1",
                params![&task.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            checkpoint_count, 0,
            "task checkpoints must cascade on delete"
        );
        let child_count: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM messages WHERE task_id = ?1) + (SELECT COUNT(*) FROM pending_tool_calls WHERE task_id = ?1)",
                params![&task.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            child_count, 0,
            "messages and pending calls must cascade on delete"
        );
        assert!(delete_task_row(&conn, &task.id).is_err());
    }
}
