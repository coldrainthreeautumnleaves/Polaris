use crate::AppState;
use chrono::Utc;
use rusqlite::{Connection, Row, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const MEMORY_COLUMNS: &str = "id, kind, scope, content, source_type, source_id, importance, confidence, created_at, updated_at, expires_at, status, supersedes_id";
const MEMORY_COLUMNS_M: &str = "m.id, m.kind, m.scope, m.content, m.source_type, m.source_id, m.importance, m.confidence, m.created_at, m.updated_at, m.expires_at, m.status, m.supersedes_id";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub id: String,
    pub kind: String,
    pub scope: String,
    pub content: String,
    pub source_type: String,
    pub source_id: Option<String>,
    pub importance: f64,
    pub confidence: f64,
    pub created_at: String,
    pub updated_at: String,
    pub expires_at: Option<String>,
    pub status: String,
    pub supersedes_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInput {
    pub content: String,
    pub kind: Option<String>,
    pub scope: Option<String>,
    pub importance: Option<f64>,
    pub confidence: Option<f64>,
    pub source_type: Option<String>,
    pub source_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryPatch {
    pub content: Option<String>,
    pub kind: Option<String>,
    pub scope: Option<String>,
    pub importance: Option<f64>,
    pub confidence: Option<f64>,
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn clamp_unit(value: f64, default: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        default
    }
}

fn validate_content(content: &str) -> Result<String, String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err("记忆内容不能为空".into());
    }
    if trimmed.chars().count() > 20_000 {
        return Err("记忆内容过长（最多 20000 字）".into());
    }
    Ok(trimmed.to_string())
}

fn map_memory(row: &Row<'_>) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: row.get(0)?,
        kind: row.get(1)?,
        scope: row.get(2)?,
        content: row.get(3)?,
        source_type: row.get(4)?,
        source_id: row.get(5)?,
        importance: row.get(6)?,
        confidence: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        expires_at: row.get(10)?,
        status: row.get(11)?,
        supersedes_id: row.get(12)?,
    })
}

pub fn get_memory_row(conn: &Connection, id: &str) -> Result<Option<Memory>, String> {
    let sql = format!("SELECT {MEMORY_COLUMNS} FROM memories WHERE id = ?1");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map(params![id], map_memory)
        .map_err(|e| e.to_string())?;
    match rows.next() {
        Some(row) => row.map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

pub fn insert_memory(conn: &Connection, input: MemoryInput) -> Result<Memory, String> {
    let content = validate_content(&input.content)?;
    let kind = input.kind.unwrap_or_else(|| "fact".into());
    let scope = input.scope.unwrap_or_else(|| "global".into());
    let source_type = input.source_type.unwrap_or_else(|| "explicit".into());
    let importance = clamp_unit(input.importance.unwrap_or(0.5), 0.5);
    let confidence = clamp_unit(input.confidence.unwrap_or(1.0), 1.0);
    let id = Uuid::new_v4().to_string();
    let ts = now();
    conn.execute(
        "INSERT INTO memories (id, kind, scope, content, source_type, source_id, importance, confidence, created_at, updated_at, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, 'active')",
        params![
            id,
            kind,
            scope,
            content,
            source_type,
            input.source_id,
            importance,
            confidence,
            ts
        ],
    )
    .map_err(|e| e.to_string())?;
    get_memory_row(conn, &id)?.ok_or_else(|| "写入记忆后未能读回".into())
}

pub fn list_memory_rows(conn: &Connection, limit: i64) -> Result<Vec<Memory>, String> {
    let sql = format!(
        "SELECT {MEMORY_COLUMNS} FROM memories WHERE status = 'active' ORDER BY updated_at DESC LIMIT ?1"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit.clamp(1, 500)], map_memory)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

fn search_fts(conn: &Connection, query: &str, limit: i64) -> rusqlite::Result<Vec<Memory>> {
    let fts_query = format!("\"{}\"", query.replace('"', "\"\""));
    let sql = format!(
        "SELECT {MEMORY_COLUMNS_M}
         FROM memories_fts JOIN memories m ON m.rowid = memories_fts.rowid
         WHERE memories_fts MATCH ?1 AND m.status = 'active'
         ORDER BY bm25(memories_fts)
         LIMIT ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![fts_query, limit], map_memory)?;
    rows.collect()
}

fn search_like(conn: &Connection, query: &str, limit: i64) -> rusqlite::Result<Vec<Memory>> {
    let sql = format!(
        "SELECT {MEMORY_COLUMNS} FROM memories
         WHERE status = 'active' AND content LIKE '%' || ?1 || '%' COLLATE NOCASE
         ORDER BY updated_at DESC LIMIT ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![query, limit], map_memory)?;
    rows.collect()
}

/// FTS first; LIKE fallback keeps Chinese/user-typed substrings usable before
/// the tokenizer benchmark decides the final configuration.
pub fn search_memory_rows(
    conn: &Connection,
    query: &str,
    limit: i64,
) -> Result<Vec<Memory>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return list_memory_rows(conn, limit);
    }
    let limit = limit.clamp(1, 100);
    match search_fts(conn, trimmed, limit) {
        Ok(rows) if !rows.is_empty() => Ok(rows),
        Ok(_) => search_like(conn, trimmed, limit).map_err(|e| e.to_string()),
        Err(_) => search_like(conn, trimmed, limit).map_err(|e| e.to_string()),
    }
}

pub fn update_memory_row(
    conn: &Connection,
    id: &str,
    patch: MemoryPatch,
) -> Result<Memory, String> {
    let current = get_memory_row(conn, id)?.ok_or_else(|| "记忆不存在".to_string())?;
    let content = match patch.content {
        Some(value) => validate_content(&value)?,
        None => current.content,
    };
    let kind = patch.kind.unwrap_or(current.kind);
    let scope = patch.scope.unwrap_or(current.scope);
    let importance = patch
        .importance
        .map(|v| clamp_unit(v, current.importance))
        .unwrap_or(current.importance);
    let confidence = patch
        .confidence
        .map(|v| clamp_unit(v, current.confidence))
        .unwrap_or(current.confidence);
    conn.execute(
        "UPDATE memories SET content = ?1, kind = ?2, scope = ?3, importance = ?4, confidence = ?5, updated_at = ?6 WHERE id = ?7",
        params![content, kind, scope, importance, confidence, now(), id],
    )
    .map_err(|e| e.to_string())?;
    get_memory_row(conn, id)?.ok_or_else(|| "更新记忆后未能读回".into())
}

pub fn delete_memory_row(conn: &Connection, id: &str) -> Result<bool, String> {
    conn.execute("DELETE FROM memories WHERE id = ?1", params![id])
        .map(|n| n > 0)
        .map_err(|e| e.to_string())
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
pub fn list_memories(state: tauri::State<'_, AppState>) -> Result<Vec<Memory>, String> {
    let conn = lock_db(&state)?;
    list_memory_rows(&conn, 200)
}

#[tauri::command]
pub fn create_memory(
    state: tauri::State<'_, AppState>,
    input: MemoryInput,
) -> Result<Memory, String> {
    let conn = lock_db(&state)?;
    insert_memory(&conn, input)
}

#[tauri::command]
pub fn update_memory(
    state: tauri::State<'_, AppState>,
    id: String,
    patch: MemoryPatch,
) -> Result<Memory, String> {
    let conn = lock_db(&state)?;
    update_memory_row(&conn, &id, patch)
}

#[tauri::command]
pub fn delete_memory(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    let conn = lock_db(&state)?;
    delete_memory_row(&conn, &id)
}

pub fn export_memories_to(
    conn: &Connection,
    directory: &std::path::Path,
) -> Result<(String, usize), String> {
    let sql = format!("SELECT {MEMORY_COLUMNS} FROM memories ORDER BY updated_at DESC");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], map_memory).map_err(|e| e.to_string())?;
    let memories = rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(directory).map_err(|e| format!("创建导出目录失败：{e}"))?;
    let filename = format!("memories-{}.json", Utc::now().format("%Y%m%d-%H%M%S"));
    let path = directory.join(filename);
    let payload = serde_json::json!({
        "exportedAt": now(),
        "schema": "desktop-agent-platform/memories-v1",
        "count": memories.len(),
        "memories": memories,
    });
    let pretty = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    std::fs::write(&path, pretty).map_err(|e| format!("写入导出文件失败：{e}"))?;
    Ok((path.to_string_lossy().into_owned(), memories.len()))
}

#[tauri::command]
pub fn export_memories(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let conn = lock_db(&state)?;
    let directory = state
        .db_path
        .parent()
        .map(|parent| parent.join("exports"))
        .unwrap_or_else(|| std::path::PathBuf::from("exports"));
    let (path, count) = export_memories_to(&conn, &directory)?;
    let _ = crate::audit::append_audit(
        &conn,
        None,
        "user",
        "memory.export",
        Some("L1"),
        Some("allowed"),
        Some(&serde_json::json!({"path": path, "count": count})),
    );
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        conn
    }

    fn input(content: &str) -> MemoryInput {
        MemoryInput {
            content: content.into(),
            kind: None,
            scope: None,
            importance: None,
            confidence: None,
            source_type: None,
            source_id: None,
        }
    }

    #[test]
    fn create_search_update_delete_memory() {
        let conn = test_conn();
        let created = insert_memory(&conn, input("alpha beta")).unwrap();
        assert_eq!(created.kind, "fact");
        let hits = search_memory_rows(&conn, "alpha", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, created.id);

        let updated = update_memory_row(
            &conn,
            &created.id,
            MemoryPatch {
                content: Some("gamma delta".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(updated.content, "gamma delta");
        assert!(search_memory_rows(&conn, "alpha", 10).unwrap().is_empty());
        assert_eq!(search_memory_rows(&conn, "gamma", 10).unwrap().len(), 1);

        assert!(delete_memory_row(&conn, &created.id).unwrap());
        assert!(search_memory_rows(&conn, "gamma", 10).unwrap().is_empty());
        assert!(get_memory_row(&conn, &created.id).unwrap().is_none());
    }

    #[test]
    fn chinese_substring_falls_back_to_like() {
        let conn = test_conn();
        insert_memory(&conn, input("我喜欢在周末看纪录片")).unwrap();
        assert_eq!(search_memory_rows(&conn, "纪录片", 10).unwrap().len(), 1);
    }

    #[test]
    fn rejects_empty_memory() {
        let conn = test_conn();
        assert!(insert_memory(&conn, input("   ")).is_err());
    }

    #[test]
    fn exports_memories_to_json_file() {
        let conn = test_conn();
        let created = insert_memory(&conn, input("需要导出的记忆")).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let (path, count) = export_memories_to(&conn, directory.path()).unwrap();
        assert_eq!(count, 1);
        let text = std::fs::read_to_string(path).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["count"], 1);
        assert_eq!(value["memories"][0]["id"], created.id);
        assert_eq!(value["memories"][0]["content"], "需要导出的记忆");
    }
}
