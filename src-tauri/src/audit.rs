use crate::AppState;
use chrono::Utc;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntryView {
    pub id: i64,
    pub ts: String,
    pub task_id: Option<String>,
    pub actor: String,
    pub action: String,
    pub risk: Option<String>,
    pub decision: Option<String>,
    pub detail: Option<Value>,
}

pub fn append_audit(
    conn: &Connection,
    task_id: Option<&str>,
    actor: &str,
    action: &str,
    risk: Option<&str>,
    decision: Option<&str>,
    detail: Option<&Value>,
) -> Result<(), String> {
    let detail_text = detail.map(|value| value.to_string());
    conn.execute(
        "INSERT INTO audit_log(ts, task_id, actor, action, risk, decision, detail)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            Utc::now().to_rfc3339(),
            task_id,
            actor,
            action,
            risk,
            decision,
            detail_text
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn list_audit_rows(conn: &Connection, limit: i64) -> Result<Vec<AuditEntryView>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, ts, task_id, actor, action, risk, decision, detail
             FROM audit_log ORDER BY id DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit.clamp(1, 500)], |row| {
            let detail_raw: Option<String> = row.get(7)?;
            let detail = detail_raw.and_then(|raw| {
                serde_json::from_str::<Value>(&raw)
                    .ok()
                    .or(Some(Value::String(raw)))
            });
            Ok(AuditEntryView {
                id: row.get(0)?,
                ts: row.get(1)?,
                task_id: row.get(2)?,
                actor: row.get(3)?,
                action: row.get(4)?,
                risk: row.get(5)?,
                decision: row.get(6)?,
                detail,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_audit_log(
    state: tauri::State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<AuditEntryView>, String> {
    let conn = state
        .db
        .lock()
        .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())?;
    list_audit_rows(&conn, limit.unwrap_or(100))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;
    use serde_json::json;

    #[test]
    fn audit_is_append_only_from_api_perspective() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        append_audit(
            &conn,
            None,
            "user",
            "terminal.exec",
            Some("L2"),
            Some("allowed"),
            Some(&json!({"shell": "powershell"})),
        )
        .unwrap();
        append_audit(
            &conn,
            None,
            "user",
            "capability.update",
            Some("L1"),
            Some("allowed"),
            None,
        )
        .unwrap();
        let rows = list_audit_rows(&conn, 10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].action, "capability.update");
        assert_eq!(rows[1].detail.as_ref().unwrap()["shell"], "powershell");
    }

    #[test]
    fn audit_log_rejects_update_and_delete() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        append_audit(
            &conn,
            None,
            "user",
            "terminal.exec",
            Some("L2"),
            Some("allowed"),
            None,
        )
        .unwrap();
        assert!(
            conn.execute("UPDATE audit_log SET action = 'tampered' WHERE id = 1", [])
                .is_err()
        );
        assert!(
            conn.execute("DELETE FROM audit_log WHERE id = 1", [])
                .is_err()
        );
        let rows = list_audit_rows(&conn, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].action, "terminal.exec");
    }
}
