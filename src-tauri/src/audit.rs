use crate::AppState;
use chrono::Utc;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditExportReport {
    pub file_name: String,
    pub path: String,
    pub entry_count: usize,
    pub redacted_entries: usize,
    pub exported_at: String,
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

fn audit_entry_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AuditEntryView> {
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
}

pub fn list_audit_rows(conn: &Connection, limit: i64) -> Result<Vec<AuditEntryView>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, ts, task_id, actor, action, risk, decision, detail
             FROM audit_log ORDER BY id DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit.clamp(1, 500)], audit_entry_from_row)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

fn redact_value(value: &Value) -> (Value, bool) {
    match value {
        Value::String(text) => {
            if crate::agent::contains_sensitive_secret(text) {
                (
                    Value::String(crate::messages::REDACTED_SECRET_MARKER.into()),
                    true,
                )
            } else {
                (value.clone(), false)
            }
        }
        Value::Array(items) => {
            let mut redacted = false;
            let mapped = items
                .iter()
                .map(|item| {
                    let (value, changed) = redact_value(item);
                    redacted |= changed;
                    value
                })
                .collect();
            (Value::Array(mapped), redacted)
        }
        Value::Object(map) => {
            let mut redacted = false;
            let mut output = serde_json::Map::new();
            for (key, item) in map {
                let (value, changed) = redact_value(item);
                redacted |= changed;
                output.insert(key.clone(), value);
            }
            (Value::Object(output), redacted)
        }
        _ => (value.clone(), false),
    }
}

fn export_audit_to(conn: &Connection, directory: &Path) -> Result<AuditExportReport, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, ts, task_id, actor, action, risk, decision, detail
             FROM audit_log ORDER BY id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], audit_entry_from_row)
        .map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    let mut redacted_entries = 0usize;
    for row in rows {
        let entry = row.map_err(|e| e.to_string())?;
        let (detail, redacted) = entry
            .detail
            .as_ref()
            .map(redact_value)
            .unwrap_or((Value::Null, false));
        if redacted {
            redacted_entries += 1;
        }
        entries.push(json!({
            "id": entry.id,
            "ts": entry.ts,
            "taskId": entry.task_id,
            "actor": entry.actor,
            "action": entry.action,
            "risk": entry.risk,
            "decision": entry.decision,
            "detail": detail
        }));
    }
    let exported_at = Utc::now().to_rfc3339();
    let payload = json!({
        "schema": "polaris/audit-export-v1",
        "exportedAt": exported_at,
        "appVersion": env!("CARGO_PKG_VERSION"),
        "note": "append-only audit log export; any detail value that looks like a credential is replaced with a redaction marker.",
        "count": entries.len(),
        "redactedEntries": redacted_entries,
        "entries": entries
    });
    fs::create_dir_all(directory).map_err(crate::messages::audit::create_export_dir_failed)?;
    let file_name = format!("audit-{}.json", Utc::now().format("%Y%m%d-%H%M%S-%3f"));
    let path = directory.join(&file_name);
    let text = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(crate::messages::audit::write_export_failed)?;
    Ok(AuditExportReport {
        file_name,
        path: path.to_string_lossy().into_owned(),
        entry_count: entries.len(),
        redacted_entries,
        exported_at,
    })
}

#[tauri::command]
pub fn export_audit_log(state: tauri::State<'_, AppState>) -> Result<AuditExportReport, String> {
    let conn = state
        .db
        .lock()
        .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
    let directory = state
        .db_path
        .parent()
        .map(|parent| parent.join("exports"))
        .unwrap_or_else(|| std::path::PathBuf::from("exports"));
    let report = export_audit_to(&conn, &directory)?;
    let _ = append_audit(
        &conn,
        None,
        "user",
        "audit.export",
        Some("L1"),
        Some("allowed"),
        Some(&json!({
            "fileName": report.file_name,
            "entryCount": report.entry_count,
            "redactedEntries": report.redacted_entries
        })),
    );
    Ok(report)
}

#[tauri::command]
pub fn list_audit_log(
    state: tauri::State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<AuditEntryView>, String> {
    let conn = state
        .db
        .lock()
        .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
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

    #[test]
    fn audit_export_redacts_credentials_and_keeps_history() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        append_audit(
            &conn,
            None,
            "user",
            "terminal.exec",
            Some("L2"),
            Some("allowed"),
            Some(&json!({"command": "echo ok"})),
        )
        .unwrap();
        append_audit(
            &conn,
            None,
            "model",
            "tool.requested",
            Some("L1"),
            Some("pending"),
            Some(&json!({"arguments": {"content": "key sk-1234567890abcdefghijkl"}})),
        )
        .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let report = export_audit_to(&conn, directory.path()).unwrap();
        assert_eq!(report.entry_count, 2);
        assert_eq!(report.redacted_entries, 1);
        let raw = fs::read_to_string(&report.path).unwrap();
        assert!(raw.contains("polaris/audit-export-v1"));
        assert!(raw.contains("echo ok"));
        assert!(!raw.contains("sk-1234567890abcdefghijkl"));
        assert!(raw.contains("已脱敏"));
    }
}
