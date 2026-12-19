use crate::AppState;
use chrono::Utc;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSummary {
    pub id: String,
    pub title: String,
    pub chunk_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentInput {
    pub title: String,
    pub content: String,
    pub source_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeHit {
    pub chunk_id: String,
    pub document_id: String,
    pub title: String,
    pub content: String,
}

const MAX_CHUNK_CHARS: usize = 1200;

/// Simple paragraph-aware chunking. A long paragraph is split by characters;
/// final tokenizer/chunking selection will be benchmarked in v1.0.
pub fn chunk_text(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;

    let push_chunk = |chunks: &mut Vec<String>, current: &mut String, current_len: &mut usize| {
        let trimmed = current.trim();
        if !trimmed.is_empty() {
            chunks.push(trimmed.to_string());
        }
        current.clear();
        *current_len = 0;
    };

    for raw_para in text.split('\n') {
        let para = raw_para.trim();
        if para.is_empty() {
            continue;
        }
        let para_len = para.chars().count();

        if para_len > MAX_CHUNK_CHARS {
            push_chunk(&mut chunks, &mut current, &mut current_len);
            let chars: Vec<char> = para.chars().collect();
            for window in chars.chunks(MAX_CHUNK_CHARS) {
                chunks.push(window.iter().collect());
            }
            continue;
        }

        let separator = if current_len == 0 { 0 } else { 1 };
        if current_len + separator + para_len > MAX_CHUNK_CHARS {
            push_chunk(&mut chunks, &mut current, &mut current_len);
        }
        if current_len > 0 {
            current.push('\n');
            current_len += 1;
        }
        current.push_str(para);
        current_len += para_len;
    }
    push_chunk(&mut chunks, &mut current, &mut current_len);
    chunks
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

pub fn insert_document(
    conn: &mut Connection,
    input: DocumentInput,
) -> Result<DocumentSummary, String> {
    let title = input.title.trim();
    let title = if title.is_empty() {
        "未命名资料"
    } else {
        title
    };
    let content = input.content.trim();
    if content.is_empty() {
        return Err("文档内容不能为空".into());
    }
    let chunks = chunk_text(content);
    if chunks.is_empty() {
        return Err("没有可索引的正文".into());
    }

    let id = Uuid::new_v4().to_string();
    let ts = now();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO documents (id, title, source_path, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![id, title, input.source_path, ts],
    )
    .map_err(|e| e.to_string())?;
    for (ord, chunk) in chunks.iter().enumerate() {
        tx.execute(
            "INSERT INTO doc_chunks (id, document_id, ord, content, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![Uuid::new_v4().to_string(), id, ord as i64, chunk, ts],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(DocumentSummary {
        id,
        title: title.to_string(),
        chunk_count: chunks.len() as i64,
        created_at: ts.clone(),
        updated_at: ts,
    })
}

pub fn list_document_rows(conn: &Connection) -> Result<Vec<DocumentSummary>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT d.id, d.title, d.created_at, d.updated_at,
                    (SELECT count(*) FROM doc_chunks c WHERE c.document_id = d.id) AS chunk_count
             FROM documents d ORDER BY d.updated_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(DocumentSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
                chunk_count: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn delete_document_row(conn: &Connection, id: &str) -> Result<bool, String> {
    conn.execute("DELETE FROM documents WHERE id = ?1", params![id])
        .map(|n| n > 0)
        .map_err(|e| e.to_string())
}

fn search_fts(conn: &Connection, query: &str, limit: i64) -> rusqlite::Result<Vec<KnowledgeHit>> {
    let fts_query = format!("\"{}\"", query.replace('"', "\"\""));
    let mut stmt = conn.prepare(
        "SELECT c.id, c.document_id, d.title, c.content
         FROM doc_chunks_fts
         JOIN doc_chunks c ON c.rowid = doc_chunks_fts.rowid
         JOIN documents d ON d.id = c.document_id
         WHERE doc_chunks_fts MATCH ?1
         ORDER BY bm25(doc_chunks_fts)
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![fts_query, limit], |row| {
        Ok(KnowledgeHit {
            chunk_id: row.get(0)?,
            document_id: row.get(1)?,
            title: row.get(2)?,
            content: row.get(3)?,
        })
    })?;
    rows.collect()
}

fn search_like(conn: &Connection, query: &str, limit: i64) -> rusqlite::Result<Vec<KnowledgeHit>> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.document_id, d.title, c.content
         FROM doc_chunks c JOIN documents d ON d.id = c.document_id
         WHERE c.content LIKE '%' || ?1 || '%' COLLATE NOCASE
         ORDER BY c.rowid DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![query, limit], |row| {
        Ok(KnowledgeHit {
            chunk_id: row.get(0)?,
            document_id: row.get(1)?,
            title: row.get(2)?,
            content: row.get(3)?,
        })
    })?;
    rows.collect()
}

pub fn search_knowledge_rows(
    conn: &Connection,
    query: &str,
    limit: i64,
) -> Result<Vec<KnowledgeHit>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, 100);
    match search_fts(conn, trimmed, limit) {
        Ok(rows) if !rows.is_empty() => Ok(rows),
        _ => search_like(conn, trimmed, limit).map_err(|e| e.to_string()),
    }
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
pub fn list_documents(state: tauri::State<'_, AppState>) -> Result<Vec<DocumentSummary>, String> {
    let conn = lock_db(&state)?;
    list_document_rows(&conn)
}

#[tauri::command]
pub fn add_document(
    state: tauri::State<'_, AppState>,
    input: DocumentInput,
) -> Result<DocumentSummary, String> {
    let mut conn = lock_db(&state)?;
    insert_document(&mut conn, input)
}

#[tauri::command]
pub fn delete_document(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    let conn = lock_db(&state)?;
    delete_document_row(&conn, &id)
}

#[tauri::command]
pub fn search_knowledge(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<i64>,
) -> Result<Vec<KnowledgeHit>, String> {
    let conn = lock_db(&state)?;
    search_knowledge_rows(&conn, &query, limit.unwrap_or(10))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        conn
    }

    #[test]
    fn chunks_long_text() {
        let text = "a".repeat(3000);
        let chunks = chunk_text(&text);
        assert_eq!(chunks.len(), 3);
        assert!(chunks.iter().all(|c| c.chars().count() <= MAX_CHUNK_CHARS));
    }

    #[test]
    fn add_search_delete_document() {
        let mut c = conn();
        let doc = insert_document(
            &mut c,
            DocumentInput {
                title: "测试资料".into(),
                content: "Rust 所有权与借用检查器。\n\n桌面 Agent 需要可审计的记忆。".into(),
                source_path: None,
            },
        )
        .unwrap();
        assert_eq!(doc.chunk_count, 1);
        let hits = search_knowledge_rows(&c, "借用检查器", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "测试资料");
        assert!(delete_document_row(&c, &doc.id).unwrap());
        assert!(
            search_knowledge_rows(&c, "借用检查器", 10)
                .unwrap()
                .is_empty()
        );
        assert!(list_document_rows(&c).unwrap().is_empty());
    }
}
