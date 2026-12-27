use crate::AppState;
use crate::knowledge::{
    ChunkRecord, KnowledgeHit, KnowledgeSearchResult, all_chunk_records, dedupe_hits, digest_text,
    keyword_rank,
};
use crate::memory::{Memory, search_memory_rows};
use crate::settings::{ModelConfig, get_config_row, get_embedding_api_key};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::Manager;

const EMBED_TIMEOUT: Duration = Duration::from_secs(20);
const EMBED_BATCH: usize = 16;
const EMBEDDING_COOLDOWN: Duration = Duration::from_secs(60);
const VECTOR_MIN_SCORE: f32 = 0.45;
const RRF_K: f64 = 60.0;
pub const INJECT_K: usize = 5;
pub const INJECT_BUDGET_MS: u64 = 300;
pub const INJECT_MAX_CHARS: usize = 4000;
pub const UI_SEARCH_BUDGET_MS: u64 = 8_000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingStatus {
    pub configured: bool,
    pub embedding_model: String,
    pub has_api_key: bool,
    pub docs: i64,
    pub docs_indexed: i64,
    pub docs_missing: i64,
    pub chunks: i64,
    pub indexed: i64,
    pub model: String,
    pub dim: i64,
    pub updated_at: String,
    pub index_stale: bool,
    pub auto_indexing: bool,
    pub last_auto_index_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingBuildReport {
    pub docs_embedded: usize,
    pub chunks_embedded: usize,
    pub model: String,
    pub dim: usize,
    pub elapsed_ms: u64,
}

struct PreparedVector {
    chunk_id: String,
    vector: Vec<f32>,
}

struct IndexSnapshotDoc {
    id: String,
    updated_at: String,
    digest: String,
    chunk_ids: Vec<String>,
}

fn lock_db<'a>(
    state: &'a tauri::State<'a, AppState>,
) -> Result<std::sync::MutexGuard<'a, Connection>, String> {
    state
        .db
        .lock()
        .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())
}

fn cooldown_slot() -> &'static Mutex<Option<Instant>> {
    static SLOT: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn last_error_slot() -> &'static Mutex<Option<String>> {
    static SLOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn auto_index_running_flag() -> &'static AtomicBool {
    static FLAG: OnceLock<AtomicBool> = OnceLock::new();
    FLAG.get_or_init(|| AtomicBool::new(false))
}

fn in_embedding_cooldown() -> bool {
    cooldown_slot()
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .map(|until| Instant::now() < until)
        .unwrap_or(false)
}

fn start_embedding_cooldown() {
    if let Ok(mut guard) = cooldown_slot().lock() {
        *guard = Some(Instant::now() + EMBEDDING_COOLDOWN);
    }
}

fn last_auto_index_error() -> Option<String> {
    last_error_slot()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

pub(crate) fn set_auto_index_error(error: Option<String>) {
    if let Ok(mut guard) = last_error_slot().lock() {
        *guard = error;
    }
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

fn redact_secret(text: &str, secret: &str) -> String {
    let trimmed = secret.trim();
    let mut out = if trimmed.len() >= 4 {
        text.replace(trimmed, "***")
    } else {
        text.to_string()
    };
    if let Some(position) = out.find("Bearer ") {
        let suffix = &out[position + 7..];
        let token_len = suffix.chars().take_while(|ch| !ch.is_whitespace()).count();
        if token_len >= 6 {
            let end = position
                + 7
                + suffix
                    .char_indices()
                    .nth(token_len)
                    .map(|(index, _)| index)
                    .unwrap_or(suffix.len());
            out.replace_range(position + 7..end, "***");
        }
    }
    out
}

fn provider_message(parsed: &serde_json::Value, raw: &str) -> String {
    if let Some(message) = parsed
        .get("error")
        .and_then(|value| value.get("message"))
        .and_then(|value| value.as_str())
    {
        return message.to_string();
    }
    if let Some(message) = parsed.get("error").and_then(|value| value.as_str()) {
        return message.to_string();
    }
    if let Some(message) = parsed.get("message").and_then(|value| value.as_str()) {
        return message.to_string();
    }
    let trimmed = raw.trim();
    trimmed.chars().take(300).collect()
}

fn embedding_endpoint_error(status: u16, detail: &str) -> String {
    let suffix = if detail.trim().is_empty() {
        String::new()
    } else {
        format!("：{detail}")
    };
    match status {
        401 | 403 => format!("密钥无效或没有权限（HTTP {status}），检查一下 key{suffix}"),
        404 => format!("地址不对（HTTP 404）：请检查向量接口 Base URL{suffix}"),
        400 | 422 => format!("请求被拒绝（HTTP {status}），通常是模型名不对{suffix}"),
        429 => format!("调用太频繁或额度不足（HTTP {status}）{suffix}"),
        500..=599 => format!("embedding 服务自己出错了（HTTP {status}）{suffix}"),
        _ => format!("embedding 请求失败（HTTP {status}）{suffix}"),
    }
}

fn embeddings_endpoint(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.ends_with("/embeddings") {
        base.to_string()
    } else {
        format!("{base}/embeddings")
    }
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
    let url = embeddings_endpoint(base_url);
    if base_url.trim().is_empty() {
        return Err("还没有配置 embedding 接口地址".into());
    }
    if model.trim().is_empty() {
        return Err("还没有配置 embedding 模型".into());
    }
    let client = reqwest::Client::builder()
        .timeout(EMBED_TIMEOUT)
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败：{e}"))?;
    let body = serde_json::json!({ "model": model, "input": inputs });
    let response = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| redact_secret(&format!("embedding 请求失败：{e}"), api_key))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| redact_secret(&format!("读取 embedding 响应失败：{e}"), api_key))?;
    if !status.is_success() {
        let parsed = serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default();
        let detail = provider_message(&parsed, &text);
        let error = redact_secret(&embedding_endpoint_error(status.as_u16(), &detail), api_key);
        return Err(error);
    }
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| redact_secret(&format!("embedding 响应不是 JSON：{e}"), api_key))?;
    let rows = parsed
        .get("data")
        .and_then(|value| value.as_array())
        .ok_or_else(|| redact_secret("embedding 接口没有返回 data 数组", api_key))?;
    if rows.len() != inputs.len() {
        return Err(format!(
            "embedding 返回条数不对：发了 {} 条，回来 {} 条",
            inputs.len(),
            rows.len()
        ));
    }
    let by_index = rows.iter().all(|row| {
        row.get("index")
            .and_then(|value| value.as_u64())
            .map(|index| (index as usize) < inputs.len())
            .unwrap_or(false)
    });
    let mut vectors: Vec<Option<Vec<f32>>> = vec![None; inputs.len()];
    for (at, row) in rows.iter().enumerate() {
        let values = row
            .get("embedding")
            .and_then(|value| value.as_array())
            .ok_or_else(|| "embedding 条目缺少 embedding 数字数组".to_string())?;
        if values.is_empty() {
            return Err("embedding 为空".into());
        }
        let mut vector = Vec::with_capacity(values.len());
        for value in values {
            let Some(number) = value.as_f64() else {
                return Err("embedding 向量包含非数字".into());
            };
            if !number.is_finite() {
                return Err("embedding 向量包含非有限数字".into());
            }
            vector.push(number as f32);
        }
        let position = if by_index {
            row.get("index")
                .and_then(|value| value.as_u64())
                .map(|value| value as usize)
                .unwrap_or(at)
        } else {
            at
        };
        if position >= vectors.len() || vectors[position].is_some() {
            return Err("embedding 返回的 index 重复或不完整".into());
        }
        vectors[position] = Some(vector);
    }
    let vectors: Vec<Vec<f32>> = vectors
        .into_iter()
        .map(|value| value.ok_or_else(|| "embedding 返回的 index 不完整".to_string()))
        .collect::<Result<_, _>>()?;
    let dim = vectors.first().map(Vec::len).unwrap_or(0);
    if vectors.iter().any(|vector| vector.len() != dim) {
        return Err("embedding 返回的向量维度不一致".into());
    }
    Ok(vectors)
}

fn embedding_credentials(
    state: &tauri::State<'_, AppState>,
) -> Result<(ModelConfig, String), String> {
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

async fn query_embedding_within(
    config: &ModelConfig,
    key: &str,
    query: &str,
    budget: Duration,
) -> Result<Vec<f32>, String> {
    if in_embedding_cooldown() {
        return Err("embedding 服务处于失败冷却期".into());
    }
    let inputs = [query.to_string()];
    let work = call_embeddings(
        &config.embedding_base_url,
        key,
        &config.embedding_model,
        &inputs,
    );
    let result = tokio::time::timeout(budget, work).await;
    let vector = match result {
        Ok(Ok(mut vectors)) => vectors
            .pop()
            .ok_or_else(|| "embedding 接口没有返回查询向量".to_string()),
        Ok(Err(error)) => {
            start_embedding_cooldown();
            Err(error)
        }
        Err(_) => {
            start_embedding_cooldown();
            Err("查询向量超时".into())
        }
    }?;
    if vector.is_empty() {
        start_embedding_cooldown();
        return Err("查询向量为空".into());
    }
    Ok(vector)
}

fn load_index_vectors(conn: &Connection, model: &str) -> Result<HashMap<String, Vec<f32>>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT e.chunk_id, e.dim, e.vector FROM doc_chunk_embeddings e
             JOIN doc_chunks c ON c.id = e.chunk_id
             WHERE e.model = ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![model], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Vec<u8>>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut vectors = HashMap::new();
    for row in rows {
        let (chunk_id, dim, blob) = row.map_err(|e| e.to_string())?;
        let vector = decode_vector(&blob);
        if vector.len() as i64 == dim && !vector.is_empty() {
            vectors.insert(chunk_id, vector);
        }
    }
    Ok(vectors)
}

fn rank_by_vector(
    records: &[ChunkRecord],
    vectors: &HashMap<String, Vec<f32>>,
    query: &[f32],
    limit: usize,
    deadline: Instant,
) -> Vec<KnowledgeHit> {
    let mut scored: Vec<(&ChunkRecord, f32)> = Vec::new();
    let mut scanned = 0usize;
    for record in records {
        scanned += 1;
        if scanned.is_multiple_of(512) && Instant::now() > deadline {
            break;
        }
        let Some(vector) = vectors.get(&record.chunk_id) else {
            continue;
        };
        if vector.len() != query.len() {
            continue;
        }
        let score = cosine_similarity(query, vector);
        if score >= VECTOR_MIN_SCORE {
            scored.push((record, score));
        }
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored
        .into_iter()
        .take(limit)
        .map(|(record, score)| KnowledgeHit {
            chunk_id: record.chunk_id.clone(),
            document_id: record.document_id.clone(),
            title: record.title.clone(),
            content: record.content.clone(),
            score: (score as f64 * 10000.0).round() / 10000.0,
            seq: record.seq,
        })
        .collect()
}

fn fuse_hits(
    vector_hits: Vec<KnowledgeHit>,
    keyword_hits: Vec<KnowledgeHit>,
    k: usize,
) -> Vec<KnowledgeHit> {
    let mut scores: HashMap<String, f64> = HashMap::new();
    let mut by_key: HashMap<String, KnowledgeHit> = HashMap::new();
    let mut add = |hits: Vec<KnowledgeHit>| {
        for (rank, hit) in hits.into_iter().enumerate() {
            let key = if hit.content.is_empty() {
                format!("{}:{}", hit.document_id, hit.seq)
            } else {
                digest_text(&hit.content)
            };
            let gain = 1.0 / (RRF_K + rank as f64 + 1.0);
            *scores.entry(key.clone()).or_insert(0.0) += gain;
            by_key.entry(key).or_insert(hit);
        }
    };
    add(vector_hits);
    add(keyword_hits);
    let mut rows: Vec<(String, f64)> = scores.into_iter().collect();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    rows.into_iter()
        .take(k)
        .filter_map(|(key, score)| {
            by_key.remove(&key).map(|mut hit| {
                hit.score = ((score * 100.0) * 10000.0).round() / 10000.0;
                hit
            })
        })
        .collect()
}

async fn retrieve_knowledge_inner(
    state: &tauri::State<'_, AppState>,
    query: &str,
    k: usize,
    deadline: Instant,
) -> KnowledgeSearchResult {
    let (config, records, vectors) = {
        let Ok(conn) = lock_db(state) else {
            return KnowledgeSearchResult {
                hits: Vec::new(),
                mode: "keyword".into(),
                note: Some("数据库状态不可用".into()),
            };
        };
        let config = get_config_row(&conn).unwrap_or_default();
        let records = all_chunk_records(&conn).unwrap_or_default();
        let vectors = if config.embedding_model.trim().is_empty() {
            HashMap::new()
        } else {
            load_index_vectors(&conn, &config.embedding_model).unwrap_or_default()
        };
        (config, records, vectors)
    };
    if records.is_empty() {
        return KnowledgeSearchResult {
            hits: Vec::new(),
            mode: "keyword".into(),
            note: Some("知识库还是空的".into()),
        };
    }
    let keyword_hits = keyword_rank(&records, query, k * 2, Some(deadline));
    let key = get_embedding_api_key();
    let configured = !config.embedding_base_url.trim().is_empty()
        && !config.embedding_model.trim().is_empty()
        && key.is_some();
    let mut vector_hits: Vec<KnowledgeHit> = Vec::new();
    let mut mode = "keyword";
    let mut note = None;
    if configured {
        if vectors.is_empty() {
            note = Some("向量索引为空，本次使用关键词匹配".into());
        } else {
            let remaining = deadline.saturating_duration_since(Instant::now());
            // Keep a small slice of the paragraph's budget for the local BM25
            // pass and RRF fusion even when the embedding request times out.
            let budget = remaining.saturating_sub(Duration::from_millis(40));
            if budget > Duration::from_millis(5) {
                match query_embedding_within(
                    &config,
                    key.as_deref().unwrap_or_default(),
                    query,
                    budget,
                )
                .await
                {
                    Ok(query_vector) => {
                        vector_hits = dedupe_hits(rank_by_vector(
                            &records,
                            &vectors,
                            &query_vector,
                            k * 2,
                            deadline,
                        ));
                        if vector_hits.is_empty() {
                            note = Some("向量检索没有命中，本次使用关键词匹配".into());
                        }
                    }
                    Err(error) => {
                        note = Some(format!("向量检索不可用（{error}），本次使用关键词匹配"));
                    }
                }
            } else {
                note = Some("本轮检索预算不足，跳过向量检索并改用关键词匹配".into());
            }
        }
    } else {
        note = Some("还没有配置 embedding，本次使用关键词匹配".into());
    }
    let hits = if !vector_hits.is_empty() && !keyword_hits.is_empty() {
        mode = "hybrid";
        fuse_hits(vector_hits, keyword_hits, k)
    } else if !vector_hits.is_empty() {
        mode = "vector";
        vector_hits.into_iter().take(k).collect()
    } else {
        keyword_hits.into_iter().take(k).collect()
    };
    KnowledgeSearchResult {
        hits: dedupe_hits(hits),
        mode: mode.to_string(),
        note,
    }
}

/// Hybrid retrieval used by chat injection and the knowledge-base search UI.
/// Chat passes a strict 300 ms budget; the UI may wait a little longer.
pub async fn retrieve_knowledge(
    state: &tauri::State<'_, AppState>,
    query: &str,
    k: usize,
    budget_ms: u64,
) -> KnowledgeSearchResult {
    let started = Instant::now();
    let deadline = started + Duration::from_millis(budget_ms.max(1));
    let work = retrieve_knowledge_inner(state, query, k.clamp(1, 20), deadline);
    match tokio::time::timeout(Duration::from_millis(budget_ms.max(1)), work).await {
        Ok(result) => result,
        Err(_) => KnowledgeSearchResult {
            hits: Vec::new(),
            mode: "keyword".into(),
            note: Some("检索超过本轮预算，已跳过".into()),
        },
    }
}

#[tauri::command]
pub async fn search_knowledge(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<i64>,
) -> Result<KnowledgeSearchResult, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("检索内容不能为空".into());
    }
    let k = limit.unwrap_or(5).clamp(1, 20) as usize;
    Ok(retrieve_knowledge(&state, trimmed, k, UI_SEARCH_BUDGET_MS).await)
}

#[tauri::command]
pub fn search_memories(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<i64>,
) -> Result<Vec<Memory>, String> {
    let conn = lock_db(&state)?;
    search_memory_rows(&conn, &query, limit.unwrap_or(10).clamp(1, 100))
}

fn embedding_status_for(
    conn: &Connection,
    config: &ModelConfig,
    has_key: bool,
) -> Result<EmbeddingStatus, String> {
    let docs = crate::knowledge::list_document_rows_for_model(conn, &config.embedding_model)?;
    let docs_count = docs.len() as i64;
    let docs_indexed = docs
        .iter()
        .filter(|doc| doc.chunk_count > 0 && doc.indexed == doc.chunk_count)
        .count() as i64;
    let chunks: i64 = docs.iter().map(|doc| doc.chunk_count).sum();
    let configured = !config.embedding_base_url.trim().is_empty()
        && !config.embedding_model.trim().is_empty()
        && has_key;
    let indexed: i64 = if config.embedding_model.trim().is_empty() {
        0
    } else {
        conn.query_row(
            "SELECT count(*) FROM doc_chunk_embeddings WHERE model = ?1",
            params![config.embedding_model],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?
    };
    let stale: i64 = conn
        .query_row(
            "SELECT count(*) FROM doc_chunk_embeddings WHERE model <> ?1",
            params![config.embedding_model],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let dim: i64 = conn
        .query_row(
            "SELECT dim FROM doc_chunk_embeddings WHERE model = ?1 ORDER BY rowid DESC LIMIT 1",
            params![config.embedding_model],
            |row| row.get::<_, Option<i64>>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .flatten()
        .unwrap_or(0);
    let updated_at: String = conn
        .query_row(
            "SELECT COALESCE(MAX(created_at), '') FROM doc_chunk_embeddings WHERE model = ?1",
            params![config.embedding_model],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(EmbeddingStatus {
        configured,
        embedding_model: config.embedding_model.clone(),
        has_api_key: has_key,
        docs: docs_count,
        docs_indexed: if config.embedding_model.trim().is_empty() {
            0
        } else {
            docs_indexed
        },
        docs_missing: if config.embedding_model.trim().is_empty() {
            docs_count
        } else {
            docs_count - docs_indexed
        },
        chunks,
        indexed,
        model: config.embedding_model.clone(),
        dim,
        updated_at,
        index_stale: stale > 0,
        auto_indexing: auto_index_running_flag().load(Ordering::SeqCst),
        last_auto_index_error: last_auto_index_error(),
    })
}

#[tauri::command]
pub fn embedding_status(state: tauri::State<'_, AppState>) -> Result<EmbeddingStatus, String> {
    let conn = lock_db(&state)?;
    let config = get_config_row(&conn)?;
    let has_key = get_embedding_api_key().is_some();
    embedding_status_for(&conn, &config, has_key)
}

fn prepare_document_tasks(
    conn: &Connection,
    ids: &[String],
) -> Result<(Vec<ChunkRecord>, Vec<IndexSnapshotDoc>), String> {
    let mut records = Vec::new();
    let mut snapshots = Vec::new();
    for id in ids {
        let Some(detail) = crate::knowledge::get_document_row(conn, id)? else {
            return Err("没有这份文档（可能已经删了）".into());
        };
        let doc_records: Vec<ChunkRecord> = all_chunk_records(conn)?
            .into_iter()
            .filter(|record| record.document_id == *id)
            .collect();
        if doc_records.is_empty() {
            return Err(format!("文档《{}》没有可索引的分块", detail.title));
        }
        let digest = digest_text(&detail.content);
        snapshots.push(IndexSnapshotDoc {
            id: id.clone(),
            updated_at: detail.updated_at.clone(),
            digest,
            chunk_ids: doc_records
                .iter()
                .map(|record| record.chunk_id.clone())
                .collect(),
        });
        records.extend(doc_records);
    }
    Ok((records, snapshots))
}

async fn embed_records(
    config: &ModelConfig,
    key: &str,
    records: &[ChunkRecord],
) -> Result<(Vec<PreparedVector>, usize), String> {
    let mut prepared = Vec::with_capacity(records.len());
    let mut dim = 0usize;
    for batch in records.chunks(EMBED_BATCH) {
        let inputs: Vec<String> = batch.iter().map(|record| record.content.clone()).collect();
        let vectors = call_embeddings(
            &config.embedding_base_url,
            key,
            &config.embedding_model,
            &inputs,
        )
        .await?;
        if vectors.len() != batch.len() {
            return Err("embedding 数量与请求数量不一致".into());
        }
        for (record, vector) in batch.iter().zip(vectors) {
            if dim == 0 {
                dim = vector.len();
            } else if vector.len() != dim {
                return Err("embedding 返回的向量维度不一致".into());
            }
            prepared.push(PreparedVector {
                chunk_id: record.chunk_id.clone(),
                vector,
            });
        }
    }
    Ok((prepared, dim))
}

fn stale_index_error(conn: &Connection, config: &ModelConfig) -> Result<(), String> {
    let stale: i64 = conn
        .query_row(
            "SELECT count(*) FROM doc_chunk_embeddings WHERE model <> ?1",
            params![config.embedding_model],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if stale > 0 {
        return Err("embedding 模型变了，需要重建索引".into());
    }
    Ok(())
}

/// Incremental indexing: embed only the requested documents, then verify that
/// the documents and embedding configuration have not changed before writing.
pub async fn ensure_documents_indexed(
    state: &tauri::State<'_, AppState>,
    ids: &[String],
) -> Result<usize, String> {
    let mut unique_ids = Vec::new();
    let mut seen = HashSet::new();
    for id in ids {
        if seen.insert(id.clone()) {
            unique_ids.push(id.clone());
        }
    }
    if unique_ids.is_empty() {
        return Ok(0);
    }
    let (config, key) = embedding_credentials(state)?;
    let (records, snapshots) = {
        let conn = lock_db(state)?;
        stale_index_error(&conn, &config)?;
        let (records, snapshots) = prepare_document_tasks(&conn, &unique_ids)?;
        (records, snapshots)
    };
    let (prepared, dim) = embed_records(&config, &key, &records).await?;
    if dim == 0 {
        return Err("embedding 返回空向量".into());
    }
    let ts = Utc::now().to_rfc3339();
    let conn = lock_db(state)?;
    let fresh_config = get_config_row(&conn)?;
    if fresh_config.embedding_base_url != config.embedding_base_url
        || fresh_config.embedding_model != config.embedding_model
    {
        return Err("embedding 配置在索引期间改变了，请重试".into());
    }
    stale_index_error(&conn, &fresh_config)?;
    let existing_dim: Option<i64> = conn
        .query_row(
            "SELECT dim FROM doc_chunk_embeddings WHERE model = ?1 ORDER BY rowid DESC LIMIT 1",
            params![fresh_config.embedding_model],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(existing) = existing_dim
        && existing as usize != dim
    {
        return Err("embedding 维度变了，需要重建索引".into());
    }
    let mut valid_docs = Vec::new();
    for snapshot in &snapshots {
        let Some(current) = crate::knowledge::get_document_row(&conn, &snapshot.id)? else {
            continue;
        };
        if current.updated_at != snapshot.updated_at
            || digest_text(&current.content) != snapshot.digest
        {
            continue;
        }
        valid_docs.push(snapshot.id.clone());
    }
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    for doc_id in &valid_docs {
        let Some(snapshot) = snapshots.iter().find(|item| item.id == *doc_id) else {
            continue;
        };
        for chunk_id in &snapshot.chunk_ids {
            tx.execute(
                "DELETE FROM doc_chunk_embeddings WHERE chunk_id = ?1",
                params![chunk_id],
            )
            .map_err(|e| e.to_string())?;
        }
        for chunk_id in &snapshot.chunk_ids {
            let Some(vector) = prepared.iter().find(|item| item.chunk_id == *chunk_id) else {
                continue;
            };
            tx.execute(
                "INSERT OR REPLACE INTO doc_chunk_embeddings(chunk_id, model, dim, vector, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    vector.chunk_id,
                    fresh_config.embedding_model,
                    dim as i64,
                    encode_vector(&vector.vector),
                    ts
                ],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    if valid_docs.len() != snapshots.len() {
        return Err("部分文档在索引期间发生了变化，请重试".into());
    }
    Ok(valid_docs.len())
}

fn missing_documents(conn: &Connection, config: &ModelConfig) -> Result<Vec<String>, String> {
    if config.embedding_base_url.trim().is_empty()
        || config.embedding_model.trim().is_empty()
        || get_embedding_api_key().is_none()
    {
        return Ok(Vec::new());
    }
    let stale: i64 = conn
        .query_row(
            "SELECT count(*) FROM doc_chunk_embeddings WHERE model <> ?1",
            params![config.embedding_model],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if stale > 0 {
        // A model switch needs a full rebuild; adding new vectors beside old
        // ones would produce a mixed, misleading index.
        return Err("embedding 模型变了，需要重建索引".into());
    }
    Ok(crate::knowledge::list_document_rows(conn)?
        .into_iter()
        .filter(|doc| doc.chunk_count > 0 && doc.indexed != doc.chunk_count)
        .map(|doc| doc.id)
        .collect())
}

async fn index_missing_documents(app: &tauri::AppHandle) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let missing = {
        let conn = lock_db(&state)?;
        let config = get_config_row(&conn)?;
        missing_documents(&conn, &config)?
    };
    if missing.is_empty() {
        return Ok(0);
    }
    ensure_documents_indexed(&state, &missing).await
}

/// Best-effort background repair for documents written by model tools. UI
/// writes still await their own incremental indexing result.
pub fn spawn_missing_indexer(app: &tauri::AppHandle) {
    if auto_index_running_flag().swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match index_missing_documents(&app).await {
            Ok(_) => set_auto_index_error(None),
            Err(error) => set_auto_index_error(Some(error)),
        }
        auto_index_running_flag().store(false, Ordering::SeqCst);
    });
}

#[tauri::command]
pub async fn rebuild_embeddings(
    state: tauri::State<'_, AppState>,
) -> Result<EmbeddingBuildReport, String> {
    let started = Instant::now();
    let (config, key) = embedding_credentials(&state)?;
    let (records, snapshots) = {
        let conn = lock_db(&state)?;
        let records = all_chunk_records(&conn)?;
        if records.is_empty() {
            return Err("知识库还没有内容，先添加文档".into());
        }
        let mut snapshots = Vec::new();
        let mut stmt = conn
            .prepare("SELECT id, updated_at, content FROM documents ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (id, updated_at, content) = row.map_err(|e| e.to_string())?;
            snapshots.push(IndexSnapshotDoc {
                id,
                updated_at,
                digest: digest_text(&content),
                chunk_ids: Vec::new(),
            });
        }
        (records, snapshots)
    };
    let (prepared, dim) = embed_records(&config, &key, &records).await?;
    if dim == 0 {
        return Err("embedding 返回空向量".into());
    }
    let fresh_config = {
        let conn = lock_db(&state)?;
        get_config_row(&conn)?
    };
    if fresh_config.embedding_base_url != config.embedding_base_url
        || fresh_config.embedding_model != config.embedding_model
    {
        return Err("embedding 配置在重建期间改变了，请重试".into());
    }
    let ts = Utc::now().to_rfc3339();
    let conn = lock_db(&state)?;
    let mut pruned_docs = HashSet::new();
    for snapshot in &snapshots {
        let Some(current) = crate::knowledge::get_document_row(&conn, &snapshot.id)? else {
            continue;
        };
        if current.updated_at == snapshot.updated_at
            && digest_text(&current.content) == snapshot.digest
        {
            pruned_docs.insert(snapshot.id.clone());
        }
    }
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM doc_chunk_embeddings", [])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM memory_embeddings", [])
        .map_err(|e| e.to_string())?;
    let mut chunks_embedded = 0usize;
    let mut embedded_docs = HashSet::new();
    for vector in &prepared {
        let record = records
            .iter()
            .find(|record| record.chunk_id == vector.chunk_id)
            .ok_or_else(|| "索引任务与知识库分块不一致".to_string())?;
        if !pruned_docs.contains(&record.document_id) {
            continue;
        }
        tx.execute(
            "INSERT OR REPLACE INTO doc_chunk_embeddings(chunk_id, model, dim, vector, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                record.chunk_id,
                fresh_config.embedding_model,
                dim as i64,
                encode_vector(&vector.vector),
                ts
            ],
        )
        .map_err(|e| e.to_string())?;
        embedded_docs.insert(record.document_id.clone());
        chunks_embedded += 1;
    }
    tx.commit().map_err(|e| e.to_string())?;
    set_auto_index_error(None);
    Ok(EmbeddingBuildReport {
        docs_embedded: embedded_docs.len(),
        chunks_embedded,
        model: fresh_config.embedding_model,
        dim,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

#[tauri::command]
pub fn clear_embedding_index(state: tauri::State<'_, AppState>) -> Result<usize, String> {
    let conn = lock_db(&state)?;
    let removed: i64 = conn
        .query_row("SELECT count(*) FROM doc_chunk_embeddings", [], |row| {
            row.get(0)
        })
        .map_err(|e| e.to_string())?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM doc_chunk_embeddings", [])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM memory_embeddings", [])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    set_auto_index_error(None);
    Ok(removed.max(0) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;
    use crate::knowledge::{DocumentInput, DocumentPatch, insert_document, update_document_row};
    use crate::memory::{MemoryInput, insert_memory};

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        init_schema(&c).unwrap();
        c
    }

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
    fn vector_ranking_applies_threshold_and_deduplicates() {
        let c = conn();
        let doc = insert_document(
            &c,
            DocumentInput {
                title: "资料".into(),
                content: "第一段讨论量子纠缠。".into(),
                source_path: None,
            },
        )
        .unwrap();
        let records = all_chunk_records(&c).unwrap();
        let mut vectors = HashMap::new();
        let chunk_id = records[0].chunk_id.clone();
        vectors.insert(chunk_id, vec![1.0f32, 0.0]);
        let deadline = Instant::now() + Duration::from_secs(5);
        let hits = rank_by_vector(&records, &vectors, &[1.0, 0.0], 5, deadline);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].document_id, doc.id);
        assert!(hits[0].score >= 0.45);
        assert!(
            rank_by_vector(&records, &vectors, &[0.0, 1.0], 5, deadline).is_empty(),
            "orthogonal vectors are below the minimum score"
        );
    }

    #[test]
    fn rrf_prefers_items_ranked_by_both_paths() {
        let mk = |id: &str, text: &str, seq: i64| KnowledgeHit {
            chunk_id: format!("c-{id}"),
            document_id: id.into(),
            title: id.into(),
            content: text.into(),
            score: 1.0,
            seq,
        };
        let vector = vec![mk("a", "相同正文", 0), mk("b", "仅向量靠前", 0)];
        let keyword = vec![mk("a", "相同正文", 1), mk("b", "仅关键词靠后", 1)];
        let fused = fuse_hits(vector, keyword, 2);
        assert_eq!(fused.len(), 2);
        assert_eq!(fused[0].document_id, "a");
        assert!(fused[0].score > fused[1].score);
    }

    #[test]
    fn status_separates_documents_chunks_and_stale_vectors() {
        let c = conn();
        let doc = insert_document(
            &c,
            DocumentInput {
                title: "资料".into(),
                content: "有内容的文档。".into(),
                source_path: None,
            },
        )
        .unwrap();
        let chunk_id: String = c
            .query_row(
                "SELECT id FROM doc_chunks WHERE document_id = ?1",
                params![doc.id],
                |row| row.get(0),
            )
            .unwrap();
        c.execute(
            "INSERT INTO doc_chunk_embeddings(chunk_id, model, dim, vector, created_at) VALUES (?1, 'bge-m3', 2, ?2, 'now')",
            params![chunk_id, encode_vector(&[1.0f32, 0.0])],
        )
        .unwrap();
        let mut config = ModelConfig {
            embedding_base_url: "https://embed.example/v1".into(),
            embedding_model: "bge-m3".into(),
            ..ModelConfig::default()
        };
        let status = embedding_status_for(&c, &config, true).unwrap();
        assert_eq!(status.docs, 1);
        assert_eq!(status.docs_indexed, 1);
        assert_eq!(status.docs_missing, 0);
        assert_eq!(status.chunks, 1);
        assert_eq!(status.indexed, 1);
        assert!(!status.index_stale);
        assert_eq!(status.dim, 2);

        config.embedding_model = "text-embedding-3-small".into();
        let stale = embedding_status_for(&c, &config, true).unwrap();
        assert_eq!(stale.docs_indexed, 0);
        assert_eq!(stale.docs_missing, 1);
        assert_eq!(stale.indexed, 0);
        assert!(stale.index_stale);
    }

    #[test]
    fn update_document_removes_old_chunk_vectors() {
        let c = conn();
        let doc = insert_document(
            &c,
            DocumentInput {
                title: "资料".into(),
                content: "旧正文的第一句话。".into(),
                source_path: None,
            },
        )
        .unwrap();
        let old_chunk: String = c
            .query_row(
                "SELECT id FROM doc_chunks WHERE document_id = ?1",
                params![doc.id],
                |row| row.get(0),
            )
            .unwrap();
        c.execute(
            "INSERT INTO doc_chunk_embeddings(chunk_id, model, dim, vector, created_at) VALUES (?1, 'm', 2, ?2, 'now')",
            params![old_chunk, encode_vector(&[1.0f32, 0.0])],
        )
        .unwrap();
        update_document_row(
            &c,
            &doc.id,
            DocumentPatch {
                title: None,
                content: Some("新正文的第二句话。".into()),
            },
        )
        .unwrap();
        let leftover: i64 = c
            .query_row("SELECT count(*) FROM doc_chunk_embeddings", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(leftover, 0, "old vectors must not survive a document edit");
        assert_eq!(
            crate::knowledge::search_knowledge_rows(&c, "第二句话", 5)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn memory_crud_still_works_without_memory_embeddings() {
        let c = conn();
        insert_memory(
            &c,
            MemoryInput {
                name: None,
                content: "用户偏好 pnpm".into(),
            },
        )
        .unwrap();
        let hits = search_memory_rows(&c, "pnpm", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(list_memory_rows_enabled(&c));
    }

    fn list_memory_rows_enabled(c: &Connection) -> bool {
        crate::memory::list_enabled_memory_rows(c)
            .map(|rows| rows.len() == 1)
            .unwrap_or(false)
    }

    #[test]
    fn embedding_response_is_reordered_by_data_index() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut raw = Vec::new();
            let mut temp = [0u8; 4096];
            let mut header_end = None;
            let mut content_length = 0usize;
            loop {
                let read = stream.read(&mut temp).unwrap();
                if read == 0 {
                    break;
                }
                raw.extend_from_slice(&temp[..read]);
                if header_end.is_none()
                    && let Some(pos) = raw.windows(4).position(|window| window == b"\r\n\r\n")
                {
                    header_end = Some(pos + 4);
                    for line in String::from_utf8_lossy(&raw[..pos]).lines() {
                        if let Some((key, value)) = line.split_once(':')
                            && key.eq_ignore_ascii_case("content-length")
                        {
                            content_length = value.trim().parse().unwrap_or(0);
                        }
                    }
                }
                if let Some(end) = header_end
                    && raw.len() >= end + content_length
                {
                    break;
                }
            }
            let request = String::from_utf8_lossy(&raw).into_owned();
            let body = r#"{"data":[{"index":1,"embedding":[0,2]},{"index":0,"embedding":[1,0]}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
            request
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let vectors = runtime
            .block_on(call_embeddings(
                &format!("http://127.0.0.1:{port}/v1"),
                "test-embedding-key",
                "test-model",
                &["first".to_string(), "second".to_string()],
            ))
            .unwrap();
        let request = server.join().unwrap();
        assert!(request.contains("/v1/embeddings"));
        assert!(request.contains("test-model"));
        assert_eq!(vectors[0], vec![1.0, 0.0]);
        assert_eq!(vectors[1], vec![0.0, 2.0]);
    }
}
