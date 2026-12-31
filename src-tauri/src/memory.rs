use crate::AppState;
use chrono::Utc;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const MEMORY_COLUMNS: &str = "id, name, content, enabled, source, created_at, updated_at";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub id: String,
    pub name: String,
    pub content: String,
    pub enabled: bool,
    pub source: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInput {
    pub name: Option<String>,
    pub content: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryPatch {
    pub name: Option<String>,
    pub content: Option<String>,
    pub enabled: Option<bool>,
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn validate_content(content: &str) -> Result<String, String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(crate::messages::memory::CONTENT_EMPTY.into());
    }
    if trimmed.chars().count() > 20_000 {
        return Err(crate::messages::memory::CONTENT_TOO_LONG.into());
    }
    Ok(trimmed.to_string())
}

pub fn default_memory_name(content: &str) -> String {
    let flat = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.is_empty() {
        return crate::messages::memory::DEFAULT_NAME.into();
    }
    if flat.chars().count() > 24 {
        format!("{}…", flat.chars().take(24).collect::<String>())
    } else {
        flat
    }
}

fn validate_name(name: Option<&str>, content: &str) -> Result<String, String> {
    let raw = name.unwrap_or_default().trim();
    let value = if raw.is_empty() {
        default_memory_name(content)
    } else {
        raw.to_string()
    };
    if value.chars().count() > 200 {
        return Err(crate::messages::memory::NAME_TOO_LONG.into());
    }
    Ok(value)
}

fn map_memory(row: &rusqlite::Row<'_>) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: row.get(0)?,
        name: row.get(1)?,
        content: row.get(2)?,
        enabled: row.get::<_, i64>(3)? != 0,
        source: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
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

pub(crate) fn insert_memory_with_source(
    conn: &Connection,
    input: MemoryInput,
    source: &str,
) -> Result<Memory, String> {
    let content = validate_content(&input.content)?;
    let name = validate_name(input.name.as_deref(), &content)?;
    let id = Uuid::new_v4().to_string();
    let ts = now();
    let sort_order: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM memories",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO memories (id, kind, scope, content, source_type, importance, confidence, created_at, updated_at, status, name, enabled, source, sort_order)
         VALUES (?1, 'fact', 'global', ?2, 'explicit', 0.5, 1.0, ?3, ?3, 'active', ?4, 1, ?5, ?6)",
        params![id, content, ts, name, source, sort_order],
    )
    .map_err(|e| e.to_string())?;
    let memory = get_memory_row(conn, &id)?
        .ok_or_else(|| crate::messages::memory::READBACK_FAILED.to_string())?;
    crate::knowledge::sync_knowledge_file(conn)?;
    Ok(memory)
}

/// Manual or UI-created memory item. Every memory write also updates the
/// derived knowledge file.
pub fn insert_memory(conn: &Connection, input: MemoryInput) -> Result<Memory, String> {
    insert_memory_with_source(conn, input, "manual")
}

pub fn insert_memory_from_tool(conn: &Connection, input: MemoryInput) -> Result<Memory, String> {
    insert_memory_with_source(conn, input, "tool")
}

fn memory_exists(conn: &Connection, id: &str) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM memories WHERE id = ?1)",
        params![id],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}

pub fn list_memory_rows(conn: &Connection, limit: i64) -> Result<Vec<Memory>, String> {
    let sql = format!(
        "SELECT {MEMORY_COLUMNS} FROM memories ORDER BY sort_order ASC, updated_at DESC, id ASC LIMIT ?1"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit.clamp(1, 500)], map_memory)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

/// Every enabled memory is injected on every turn, in the user's display order.
pub fn list_enabled_memory_rows(conn: &Connection) -> Result<Vec<Memory>, String> {
    let sql = format!(
        "SELECT {MEMORY_COLUMNS} FROM memories WHERE enabled = 1 ORDER BY sort_order ASC, updated_at DESC, id ASC"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], map_memory).map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn search_memory_rows(
    conn: &Connection,
    query: &str,
    limit: i64,
) -> Result<Vec<Memory>, String> {
    let trimmed = query.trim();
    let limit = limit.clamp(1, 100);
    if trimmed.is_empty() {
        return list_enabled_memory_rows(conn).map(|mut rows| {
            rows.truncate(limit as usize);
            rows
        });
    }
    let sql = format!(
        "SELECT {MEMORY_COLUMNS} FROM memories
         WHERE enabled = 1 AND (name LIKE '%' || ?1 || '%' COLLATE NOCASE OR content LIKE '%' || ?1 || '%' COLLATE NOCASE)
         ORDER BY sort_order ASC, updated_at DESC, id ASC LIMIT ?2"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![trimmed, limit], map_memory)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn update_memory_row(
    conn: &Connection,
    id: &str,
    patch: MemoryPatch,
) -> Result<Memory, String> {
    let current =
        get_memory_row(conn, id)?.ok_or_else(|| crate::messages::memory::NOT_FOUND.to_string())?;
    let MemoryPatch {
        name: patch_name,
        content: patch_content,
        enabled: patch_enabled,
    } = patch;
    let content_changed = patch_content.is_some();
    let content = match patch_content {
        Some(value) => validate_content(&value)?,
        None => current.content.clone(),
    };
    let name = match patch_name {
        Some(value) => validate_name(Some(&value), &content)?,
        None if content_changed && current.name == default_memory_name(&current.content) => {
            validate_name(None, &content)?
        }
        None => current.name.clone(),
    };
    let enabled = patch_enabled.unwrap_or(current.enabled);
    let changed = content != current.content || name != current.name || enabled != current.enabled;
    if !changed {
        return Ok(current);
    }
    conn.execute(
        "UPDATE memories SET name = ?1, content = ?2, enabled = ?3, updated_at = ?4 WHERE id = ?5",
        params![name, content, if enabled { 1 } else { 0 }, now(), id],
    )
    .map_err(|e| e.to_string())?;
    let memory = get_memory_row(conn, id)?
        .ok_or_else(|| crate::messages::memory::UPDATE_READBACK_FAILED.to_string())?;
    crate::knowledge::sync_knowledge_file(conn)?;
    Ok(memory)
}

pub fn delete_memory_row(conn: &Connection, id: &str) -> Result<bool, String> {
    if !memory_exists(conn, id)? {
        return Ok(false);
    }
    let deleted = conn
        .execute("DELETE FROM memories WHERE id = ?1", params![id])
        .map(|n| n > 0)
        .map_err(|e| e.to_string())?;
    if deleted {
        crate::knowledge::sync_knowledge_file(conn)?;
    }
    Ok(deleted)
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
pub fn list_memories(state: tauri::State<'_, AppState>) -> Result<Vec<Memory>, String> {
    let conn = lock_db(&state)?;
    list_memory_rows(&conn, 500)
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
    let sql =
        format!("SELECT {MEMORY_COLUMNS} FROM memories ORDER BY sort_order ASC, updated_at DESC");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], map_memory).map_err(|e| e.to_string())?;
    let memories = rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(directory)
        .map_err(crate::messages::memory::create_export_dir_failed)?;
    let filename = format!("memories-{}.json", Utc::now().format("%Y%m%d-%H%M%S"));
    let path = directory.join(filename);
    let payload = serde_json::json!({
        "exportedAt": now(),
        "schema": "desktop-agent-platform/memories-v2",
        "count": memories.len(),
        "memories": memories,
    });
    let pretty = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    std::fs::write(&path, pretty).map_err(crate::messages::memory::write_export_file_failed)?;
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
            name: None,
            content: content.into(),
        }
    }

    #[test]
    fn create_search_update_toggle_delete_memory() {
        let conn = test_conn();
        let created = insert_memory(&conn, input("alpha beta")).unwrap();
        assert_eq!(created.name, "alpha beta");
        assert_eq!(created.source, "manual");
        assert!(created.enabled);
        let hits = search_memory_rows(&conn, "alpha", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, created.id);

        let updated = update_memory_row(
            &conn,
            &created.id,
            MemoryPatch {
                content: Some("gamma delta".into()),
                name: Some("代号规则".into()),
                enabled: Some(false),
            },
        )
        .unwrap();
        assert_eq!(updated.name, "代号规则");
        assert_eq!(updated.content, "gamma delta");
        assert!(!updated.enabled);
        assert!(search_memory_rows(&conn, "gamma", 10).unwrap().is_empty());
        assert!(list_enabled_memory_rows(&conn).unwrap().is_empty());
        assert_eq!(list_memory_rows(&conn, 10).unwrap().len(), 1);

        let enabled = update_memory_row(
            &conn,
            &created.id,
            MemoryPatch {
                enabled: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(enabled.enabled);
        assert_eq!(search_memory_rows(&conn, "gamma", 10).unwrap().len(), 1);

        assert!(delete_memory_row(&conn, &created.id).unwrap());
        assert!(search_memory_rows(&conn, "gamma", 10).unwrap().is_empty());
        assert!(get_memory_row(&conn, &created.id).unwrap().is_none());
    }

    #[test]
    fn default_name_is_shortened_and_chinese_search_works() {
        let conn = test_conn();
        let long = insert_memory(
            &conn,
            input("这是一条非常非常长的记忆内容用于测试短标题截断行为不会匹配其他关键词"),
        )
        .unwrap();
        assert!(long.name.ends_with('…'));
        assert_eq!(long.name.chars().count(), 25);
        let doc = insert_memory(&conn, input("我喜欢在周末看纪录片")).unwrap();
        assert_eq!(
            search_memory_rows(&conn, "纪录片", 10).unwrap()[0].id,
            doc.id
        );
    }

    #[test]
    fn rejects_empty_memory_and_overlong_name() {
        let conn = test_conn();
        assert!(insert_memory(&conn, input("   ")).is_err());
        assert!(
            insert_memory(
                &conn,
                MemoryInput {
                    name: Some("长".repeat(201)),
                    content: "正文".into(),
                }
            )
            .is_err()
        );
    }

    #[test]
    fn tool_source_is_recorded() {
        let conn = test_conn();
        let item = insert_memory_from_tool(&conn, input("用户偏好 pnpm")).unwrap();
        assert_eq!(item.source, "tool");
        assert!(item.enabled);
    }

    #[test]
    fn enabled_order_survives_disable_and_reenable() {
        let conn = test_conn();
        let a = insert_memory(&conn, input("第一条")).unwrap();
        let b = insert_memory(&conn, input("第二条")).unwrap();
        let c = insert_memory(&conn, input("第三条")).unwrap();
        update_memory_row(
            &conn,
            &b.id,
            MemoryPatch {
                enabled: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        let enabled: Vec<String> = list_enabled_memory_rows(&conn)
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(enabled, vec![a.id.clone(), c.id.clone()]);
        update_memory_row(
            &conn,
            &b.id,
            MemoryPatch {
                enabled: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        let again: Vec<String> = list_enabled_memory_rows(&conn)
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(again, vec![a.id, b.id, c.id]);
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
        assert_eq!(value["schema"], "desktop-agent-platform/memories-v2");
        assert_eq!(value["count"], 1);
        assert_eq!(value["memories"][0]["id"], created.id);
        assert_eq!(value["memories"][0]["content"], "需要导出的记忆");
        assert_eq!(value["memories"][0]["enabled"], true);
    }
}
