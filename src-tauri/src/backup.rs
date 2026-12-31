use crate::AppState;
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub file_name: String,
    pub created_at: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub restored_from: String,
    pub safety_backup: String,
}

pub fn backup_dir(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backups")
}

fn info_from_path(path: &Path) -> Result<BackupInfo, String> {
    let metadata = std::fs::metadata(path).map_err(crate::messages::backup::read_info_failed)?;
    let created: DateTime<Utc> = metadata
        .modified()
        .map(DateTime::from)
        .unwrap_or_else(|_| Utc::now());
    Ok(BackupInfo {
        file_name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        created_at: created.to_rfc3339(),
        size_bytes: metadata.len(),
    })
}

pub fn create_backup_to(
    conn: &Connection,
    directory: &Path,
    prefix: &str,
) -> Result<BackupInfo, String> {
    std::fs::create_dir_all(directory).map_err(crate::messages::backup::create_dir_failed)?;
    let file_name = format!("{prefix}-{}.db", Utc::now().format("%Y%m%d-%H%M%S-%3f"));
    let path = directory.join(file_name);
    conn.backup(
        rusqlite::MAIN_DB,
        &path,
        None::<fn(rusqlite::backup::Progress)>,
    )
    .map_err(crate::messages::backup::create_db_backup_failed)?;
    info_from_path(&path)
}

pub fn list_backup_files(db_path: &Path) -> Result<Vec<BackupInfo>, String> {
    let directory = backup_dir(db_path);
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let mut backups = Vec::new();
    for entry in std::fs::read_dir(&directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) == Some("db") {
            backups.push(info_from_path(&path)?);
        }
    }
    backups.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(backups)
}

fn validate_backup_file(path: &Path) -> Result<(), String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(crate::messages::backup::open_file_failed)?;
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(crate::messages::backup::check_integrity_failed)?;
    if integrity != "ok" {
        return Err(crate::messages::backup::integrity_check_failed(&integrity));
    }
    let table_count: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN ('schema_meta', 'memories', 'tasks')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if table_count < 3 {
        return Err(crate::messages::backup::NOT_APP_BACKUP.into());
    }
    Ok(())
}

pub fn restore_backup_conn(
    conn: &mut Connection,
    db_path: &Path,
    file_name: &str,
) -> Result<RestoreReport, String> {
    if file_name.is_empty() || file_name.contains(['/', '\\']) || !file_name.ends_with(".db") {
        return Err(crate::messages::backup::INVALID_FILE_NAME.into());
    }
    let directory = backup_dir(db_path);
    let target = directory.join(file_name);
    if !target.is_file() {
        return Err(crate::messages::backup::FILE_MISSING.into());
    }
    validate_backup_file(&target)?;
    // Keep a safety copy of the current data before replacing it.
    let safety = create_backup_to(conn, &directory, "agent-before-restore")?;
    conn.restore(
        rusqlite::MAIN_DB,
        &target,
        None::<fn(rusqlite::backup::Progress)>,
    )
    .map_err(crate::messages::backup::restore_failed)?;
    crate::db::init_schema(conn).map_err(crate::messages::backup::reinit_schema_failed)?;
    crate::capabilities::ensure_registry(conn)?;
    Ok(RestoreReport {
        restored_from: file_name.to_string(),
        safety_backup: safety.file_name,
    })
}

#[tauri::command]
pub fn create_backup(state: tauri::State<'_, AppState>) -> Result<BackupInfo, String> {
    let conn = state
        .db
        .lock()
        .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
    let info = create_backup_to(&conn, &backup_dir(&state.db_path), "agent")?;
    let _ = crate::audit::append_audit(
        &conn,
        None,
        "user",
        "database.backup",
        Some("L1"),
        Some("allowed"),
        Some(&json!({"fileName": info.file_name, "sizeBytes": info.size_bytes})),
    );
    Ok(info)
}

#[tauri::command]
pub fn list_backups(state: tauri::State<'_, AppState>) -> Result<Vec<BackupInfo>, String> {
    list_backup_files(&state.db_path)
}

#[tauri::command]
pub fn restore_backup(
    state: tauri::State<'_, AppState>,
    file_name: String,
) -> Result<RestoreReport, String> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
    let report = restore_backup_conn(&mut conn, &state.db_path, &file_name)?;
    let _ = crate::audit::append_audit(
        &conn,
        None,
        "user",
        "database.restore",
        Some("L4"),
        Some("allowed"),
        Some(&json!({
            "restoredFrom": report.restored_from,
            "safetyBackup": report.safety_backup
        })),
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_database;
    use crate::memory::{MemoryInput, insert_memory, list_memory_rows};

    fn memory(content: &str) -> MemoryInput {
        MemoryInput {
            content: content.into(),
            name: None,
        }
    }

    #[test]
    fn backup_and_restore_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("agent.db");
        let mut conn = open_database(&db_path).unwrap();
        insert_memory(&conn, memory("必须保留的记忆")).unwrap();
        let info = create_backup_to(&conn, &backup_dir(&db_path), "agent").unwrap();
        let memory = list_memory_rows(&conn, 10).unwrap().pop().unwrap();
        assert!(crate::memory::delete_memory_row(&conn, &memory.id).unwrap());
        assert!(list_memory_rows(&conn, 10).unwrap().is_empty());

        let report = restore_backup_conn(&mut conn, &db_path, &info.file_name).unwrap();
        assert_eq!(report.restored_from, info.file_name);
        assert!(report.safety_backup.starts_with("agent-before-restore-"));
        let restored = list_memory_rows(&conn, 10).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].content, "必须保留的记忆");
        let backups = list_backup_files(&db_path).unwrap();
        assert!(backups.len() >= 2);
    }

    #[test]
    fn rejects_path_traversal_and_missing_backup() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("agent.db");
        let mut conn = open_database(&db_path).unwrap();
        assert!(restore_backup_conn(&mut conn, &db_path, "../agent.db").is_err());
        assert!(restore_backup_conn(&mut conn, &db_path, "missing.db").is_err());
    }
}
