use crate::AppState;
use crate::knowledge::{KnowledgeHit, search_knowledge_rows};
use crate::memory::{Memory, get_memory_row, search_memory_rows};
use crate::settings::{get_config_row, get_embedding_api_key};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::HashSet;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingStatus {
    pub configured: bool,
    pub embedding_model: String,
    pub has_api_key: bool,
    pub memory_total: i64,
    pub memory_embedded: i64,
    pub chunk_total: i64,
    pub chunk_embedded: i64,
    pub index_stale: bool,
    pub stale_memory_embeddings: i64,
    pub stale_chunk_embeddings: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingBuildReport {
    pub memory_embedded: usize,
    pub chunks_embedded: usize,
    pub model: String,
    pub dim: usize,
}

fn lock_db<'a>(
    state: &'a tauri::State<'a, AppState>,
) -> Result<std::sync::MutexGuard<'a, Connection>, String> {
    state
        .db
        .lock()
        .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())
}

pub fn encode_vector(vector: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

pub fn decode_vector(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect()
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }
    let denom = (norm_a.sqrt() * norm_b.sqrt()).max(f32::EPSILON);
    dot / denom
}

fn embedding_credentials(
    state: &tauri::State<'_, AppState>,
) -> Result<(crate::settings::ModelConfig, String), String> {
    let config = {
        let conn = lock_db(state)?;
        get_config_row(&conn)?
    };
    let key = get_embedding_api_key()
        .ok_or_else(|| "尚未配置向量接口 API Key（Windows 凭据管理器）".to_string())?;
    if config.embedding_base_url.trim().is_empty() {
        return Err("尚未配置向量接口 Base URL".into());
    }
    if config.embedding_model.trim().is_empty() {
        return Err("尚未配置向量检索服务标识".into());
    }
    Ok((config, key))
}

pub(crate) async fn call_embeddings(
    base_url: &str,
    api_key: &str,
    model: &str,
    inputs: &[String],
) -> Result<Vec<Vec<f32>>, String> {
    if inputs.is_empty() {
        return Ok(Vec::new());
    }
    let base_url = base_url.trim().trim_end_matches('/');
    let url = if base_url.ends_with("/embeddings") {
        base_url.to_string()
    } else {
        format!("{base_url}/embeddings")
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败：{e}"))?;
    let body = serde_json::json!({ "model": model, "input": inputs });
    let response = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("请求 embedding 接口失败：{e}"))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| format!("读取 embedding 响应失败：{e}"))?;
    if !status.is_success() {
        let preview: String = text.chars().take(500).collect();
        return Err(format!("embedding 接口返回 {status}：{preview}"));
    }
    let parsed: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("embedding 响应不是 JSON：{e}"))?;
    let data = parsed
        .get("data")
        .and_then(|value| value.as_array())
        .ok_or_else(|| "embedding 响应缺少 data 数组".to_string())?;
    let mut ordered: Vec<Option<Vec<f32>>> = vec![None; inputs.len()];
    for (fallback_index, item) in data.iter().enumerate() {
        let index = item
            .get("index")
            .and_then(|value| value.as_u64())
            .map(|value| value as usize)
            .unwrap_or(fallback_index);
        let vector = item
            .get("embedding")
            .and_then(|value| value.as_array())
            .ok_or_else(|| "embedding 条目缺少 embedding".to_string())?
            .iter()
            .filter_map(|value| value.as_f64())
            .map(|value| value as f32)
            .collect::<Vec<f32>>();
        if vector.is_empty() {
            return Err("embedding 为空".into());
        }
        if index < ordered.len() {
            ordered[index] = Some(vector);
        }
    }
    ordered
        .into_iter()
        .map(|value| value.ok_or_else(|| "embedding 响应缺少部分输入".to_string()))
        .collect()
}

async fn query_embedding(
    state: &tauri::State<'_, AppState>,
    query: &str,
) -> Option<(String, Vec<f32>)> {
    let config = {
        let conn = lock_db(state).ok()?;
        get_config_row(&conn).ok()?
    };
    if config.embedding_base_url.trim().is_empty() || config.embedding_model.trim().is_empty() {
        return None;
    }
    let key = get_embedding_api_key()?;
    call_embeddings(
        &config.embedding_base_url,
        &key,
        &config.embedding_model,
        &[query.to_string()],
    )
    .await
    .ok()
    .and_then(|mut vectors| vectors.pop())
    .map(|vector| (config.embedding_model, vector))
}

pub fn vector_memory_hits(
    conn: &Connection,
    model: &str,
    query: &[f32],
    limit: i64,
) -> Result<Vec<Memory>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT e.memory_id, e.vector FROM memory_embeddings e
             JOIN memories m ON m.id = e.memory_id
             WHERE m.status = 'active' AND e.model = ?1 AND e.dim = ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![model, query.len() as i64], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut scored = Vec::new();
    for row in rows {
        let (id, blob) = row.map_err(|e| e.to_string())?;
        let score = cosine_similarity(query, &decode_vector(&blob));
        if score.is_finite() {
            scored.push((id, score));
        }
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out = Vec::new();
    for (id, _) in scored.into_iter().take(limit.max(0) as usize) {
        if let Some(memory) = get_memory_row(conn, &id)? {
            out.push(memory);
        }
    }
    Ok(out)
}

fn get_knowledge_hit(conn: &Connection, chunk_id: &str) -> Result<Option<KnowledgeHit>, String> {
    conn.query_row(
        "SELECT c.id, c.document_id, d.title, c.content
         FROM doc_chunks c JOIN documents d ON d.id = c.document_id
         WHERE c.id = ?1",
        params![chunk_id],
        |row| {
            Ok(KnowledgeHit {
                chunk_id: row.get(0)?,
                document_id: row.get(1)?,
                title: row.get(2)?,
                content: row.get(3)?,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn vector_knowledge_hits(
    conn: &Connection,
    model: &str,
    query: &[f32],
    limit: i64,
) -> Result<Vec<KnowledgeHit>, String> {
    let mut stmt = conn
        .prepare("SELECT chunk_id, vector FROM doc_chunk_embeddings WHERE model = ?1 AND dim = ?2")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![model, query.len() as i64], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut scored = Vec::new();
    for row in rows {
        let (id, blob) = row.map_err(|e| e.to_string())?;
        let score = cosine_similarity(query, &decode_vector(&blob));
        if score.is_finite() {
            scored.push((id, score));
        }
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out = Vec::new();
    for (chunk_id, _) in scored.into_iter().take(limit.max(0) as usize) {
        if let Some(hit) = get_knowledge_hit(conn, &chunk_id)? {
            out.push(hit);
        }
    }
    Ok(out)
}

fn merge_memories(keyword: Vec<Memory>, vector: Vec<Memory>, limit: usize) -> Vec<Memory> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for memory in keyword.into_iter().chain(vector) {
        if seen.insert(memory.id.clone()) {
            out.push(memory);
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

fn merge_knowledge(
    keyword: Vec<KnowledgeHit>,
    vector: Vec<KnowledgeHit>,
    limit: usize,
) -> Vec<KnowledgeHit> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for hit in keyword.into_iter().chain(vector) {
        if seen.insert(hit.chunk_id.clone()) {
            out.push(hit);
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

#[tauri::command]
pub fn embedding_status(state: tauri::State<'_, AppState>) -> Result<EmbeddingStatus, String> {
    let conn = lock_db(&state)?;
    let config = get_config_row(&conn)?;
    let key = get_embedding_api_key();
    let has_embedding_model = !config.embedding_model.trim().is_empty();
    let count = |sql: &str| -> Result<i64, String> {
        conn.query_row(sql, [], |row| row.get(0))
            .map_err(|e| e.to_string())
    };
    let memory_embedded = conn
        .query_row(
            "SELECT count(*) FROM memory_embeddings e JOIN memories m ON m.id = e.memory_id WHERE m.status = 'active' AND e.model = ?1",
            params![&config.embedding_model],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let chunk_embedded = conn
        .query_row(
            "SELECT count(*) FROM doc_chunk_embeddings WHERE model = ?1",
            params![&config.embedding_model],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let stale_memory_embeddings = conn
        .query_row(
            "SELECT count(*) FROM memory_embeddings e JOIN memories m ON m.id = e.memory_id WHERE m.status = 'active' AND e.model <> ?1",
            params![&config.embedding_model],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let stale_chunk_embeddings = conn
        .query_row(
            "SELECT count(*) FROM doc_chunk_embeddings WHERE model <> ?1",
            params![&config.embedding_model],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(EmbeddingStatus {
        configured: !config.embedding_base_url.trim().is_empty()
            && !config.embedding_model.trim().is_empty()
            && key.is_some(),
        embedding_model: config.embedding_model,
        has_api_key: key.is_some(),
        memory_total: count("SELECT count(*) FROM memories WHERE status = 'active'")?,
        memory_embedded,
        chunk_total: count("SELECT count(*) FROM doc_chunks")?,
        chunk_embedded,
        index_stale: has_embedding_model
            && (stale_memory_embeddings > 0 || stale_chunk_embeddings > 0),
        stale_memory_embeddings,
        stale_chunk_embeddings,
    })
}

#[tauri::command]
pub async fn rebuild_embeddings(
    state: tauri::State<'_, AppState>,
) -> Result<EmbeddingBuildReport, String> {
    let (config, key) = embedding_credentials(&state)?;
    let (memory_items, chunk_items) = {
        let conn = lock_db(&state)?;
        let mut memories = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT id, content FROM memories WHERE status = 'active' ORDER BY rowid")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|e| e.to_string())?;
            for row in rows {
                memories.push(row.map_err(|e| e.to_string())?);
            }
        }
        let mut chunks = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT id, content FROM doc_chunks ORDER BY rowid")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|e| e.to_string())?;
            for row in rows {
                chunks.push(row.map_err(|e| e.to_string())?);
            }
        }
        (memories, chunks)
    };

    async fn embed_items(
        base_url: &str,
        key: &str,
        model: &str,
        items: &[(String, String)],
    ) -> Result<Vec<(String, Vec<f32>)>, String> {
        let mut out = Vec::with_capacity(items.len());
        for batch in items.chunks(32) {
            let inputs: Vec<String> = batch.iter().map(|(_, content)| content.clone()).collect();
            let vectors = call_embeddings(base_url, key, model, &inputs).await?;
            if vectors.len() != batch.len() {
                return Err("embedding 数量与请求数量不一致".into());
            }
            for ((id, _), vector) in batch.iter().zip(vectors) {
                out.push((id.clone(), vector));
            }
        }
        Ok(out)
    }

    if memory_items.is_empty() && chunk_items.is_empty() {
        return Ok(EmbeddingBuildReport {
            memory_embedded: 0,
            chunks_embedded: 0,
            model: config.embedding_model,
            dim: 0,
        });
    }

    let memory_vectors = embed_items(
        &config.embedding_base_url,
        &key,
        &config.embedding_model,
        &memory_items,
    )
    .await?;
    let chunk_vectors = embed_items(
        &config.embedding_base_url,
        &key,
        &config.embedding_model,
        &chunk_items,
    )
    .await?;
    let dim = memory_vectors
        .first()
        .or_else(|| chunk_vectors.first())
        .map(|(_, vector)| vector.len())
        .unwrap_or(0);
    let ts = Utc::now().to_rfc3339();

    let mut conn = lock_db(&state)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM memory_embeddings", [])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM doc_chunk_embeddings", [])
        .map_err(|e| e.to_string())?;
    for (id, vector) in &memory_vectors {
        tx.execute(
            "INSERT INTO memory_embeddings(memory_id, model, dim, vector, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id,
                config.embedding_model,
                vector.len() as i64,
                encode_vector(vector),
                ts
            ],
        )
        .map_err(|e| e.to_string())?;
    }
    for (id, vector) in &chunk_vectors {
        tx.execute(
            "INSERT INTO doc_chunk_embeddings(chunk_id, model, dim, vector, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id,
                config.embedding_model,
                vector.len() as i64,
                encode_vector(vector),
                ts
            ],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;

    Ok(EmbeddingBuildReport {
        memory_embedded: memory_vectors.len(),
        chunks_embedded: chunk_vectors.len(),
        model: config.embedding_model,
        dim,
    })
}

#[tauri::command]
pub async fn search_memories(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<i64>,
) -> Result<Vec<Memory>, String> {
    let limit = limit.unwrap_or(10).clamp(1, 100) as usize;
    let keyword = {
        let conn = lock_db(&state)?;
        search_memory_rows(&conn, &query, limit as i64)?
    };
    let plus = match query_embedding(&state, &query).await {
        Some((model, query_vec)) => {
            let conn = lock_db(&state)?;
            vector_memory_hits(&conn, &model, &query_vec, limit as i64)?
        }
        None => Vec::new(),
    };
    Ok(merge_memories(keyword, plus, limit))
}

#[tauri::command]
pub async fn search_knowledge(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<i64>,
) -> Result<Vec<KnowledgeHit>, String> {
    let limit = limit.unwrap_or(10).clamp(1, 100) as usize;
    let keyword = {
        let conn = lock_db(&state)?;
        search_knowledge_rows(&conn, &query, limit as i64)?
    };
    let plus = match query_embedding(&state, &query).await {
        Some((model, query_vec)) => {
            let conn = lock_db(&state)?;
            vector_knowledge_hits(&conn, &model, &query_vec, limit as i64)?
        }
        None => Vec::new(),
    };
    Ok(merge_knowledge(keyword, plus, limit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;
    use crate::memory::{MemoryInput, insert_memory};

    #[test]
    fn vector_roundtrip_and_cosine() {
        let a = vec![1.0f32, 0.0, 1.0];
        let b = vec![0.0f32, 1.0, 0.0];
        let blobs = encode_vector(&a);
        assert_eq!(decode_vector(&blobs), a);
        assert!((cosine_similarity(&a, &a) - 1.0).abs() < 0.0001);
        assert!(cosine_similarity(&a, &b).abs() < 0.0001);
        assert_eq!(cosine_similarity(&a, &[1.0, 2.0]), 0.0);
    }

    #[test]
    fn vector_ranking_uses_stored_embeddings() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let alpha = insert_memory(
            &conn,
            MemoryInput {
                content: "alpha".into(),
                kind: None,
                scope: None,
                importance: None,
                confidence: None,
                source_type: None,
                source_id: None,
            },
        )
        .unwrap();
        let beta = insert_memory(
            &conn,
            MemoryInput {
                content: "beta".into(),
                kind: None,
                scope: None,
                importance: None,
                confidence: None,
                source_type: None,
                source_id: None,
            },
        )
        .unwrap();
        let ts = "2026-01-01T00:00:00Z";
        conn.execute(
            "INSERT INTO memory_embeddings(memory_id, model, dim, vector, created_at) VALUES (?1, 'm', 2, ?2, ?3)",
            params![alpha.id, encode_vector(&[1.0f32, 0.0]), ts],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO memory_embeddings(memory_id, model, dim, vector, created_at) VALUES (?1, 'legacy-model', 2, ?2, ?3)",
            params![beta.id, encode_vector(&[0.0f32, 1.0]), ts],
        )
        .unwrap();
        let hits = vector_memory_hits(&conn, "m", &[1.0f32, 0.0], 10).unwrap();
        assert_eq!(
            hits.len(),
            1,
            "vectors from another embedding model must be ignored"
        );
        assert_eq!(hits[0].id, alpha.id);
        let previous = vector_memory_hits(&conn, "legacy-model", &[1.0f32, 0.0], 10).unwrap();
        assert_eq!(previous[0].id, beta.id);
    }
}
