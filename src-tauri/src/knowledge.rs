use crate::AppState;
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::time::Instant;
use uuid::Uuid;

pub const CHUNK_TARGET: usize = 500;
pub const CHUNK_MAX: usize = 600;
pub const CHUNK_OVERLAP: usize = 80;
const MAX_TITLE_CHARS: usize = 300;
const MAX_TEXT_BYTES: usize = 8_000_000;
const KB_KEYWORD_MIN_RATIO: f64 = 0.2;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSummary {
    pub id: String,
    pub title: String,
    pub bytes: usize,
    pub chunk_count: i64,
    pub indexed: i64,
    pub source: String,
    pub keywords: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChunkView {
    pub seq: i64,
    pub text: String,
    pub chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentDetail {
    pub id: String,
    pub title: String,
    pub content: String,
    pub bytes: usize,
    pub chunks: Vec<ChunkView>,
    pub source: String,
    pub source_id: Option<String>,
    pub keywords: Vec<String>,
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

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentPatch {
    pub title: Option<String>,
    pub content: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSaveResult {
    pub item: DocumentSummary,
    pub duplicate: bool,
    pub index_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeHit {
    pub chunk_id: String,
    pub document_id: String,
    pub title: String,
    pub content: String,
    pub score: f64,
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeSearchResult {
    pub hits: Vec<KnowledgeHit>,
    pub mode: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ChunkRecord {
    pub chunk_id: String,
    pub document_id: String,
    pub title: String,
    pub content: String,
    pub seq: i64,
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

pub(crate) fn digest_text(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn validate_title(title: &str) -> Result<String, String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err("文档标题不能为空".into());
    }
    if trimmed.chars().count() > MAX_TITLE_CHARS {
        return Err(format!("文档标题太长（最多 {MAX_TITLE_CHARS} 字）"));
    }
    Ok(trimmed.to_string())
}

fn validate_content(content: &str) -> Result<String, String> {
    if content.trim().is_empty() {
        return Err("文档内容不能为空".into());
    }
    if content.len() > MAX_TEXT_BYTES {
        return Err("文档内容太大（最多 8 MB）".into());
    }
    Ok(content.to_string())
}

fn is_sentence_punctuation(ch: char) -> bool {
    matches!(ch, '。' | '！' | '？' | '；' | '…' | '!' | '?')
}

fn is_closing_mark(ch: char) -> bool {
    matches!(ch, '”' | '’' | '"' | '\'' | '）' | ')' | '」' | '』' | '】')
}

fn split_sentence_parts(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let mut ends = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if is_sentence_punctuation(ch) {
            let mut end = i + 1;
            while end < chars.len() && is_sentence_punctuation(chars[end]) {
                end += 1;
            }
            while end < chars.len() && is_closing_mark(chars[end]) {
                end += 1;
            }
            ends.push(end);
            i = end;
            continue;
        }
        if ch == '.' {
            let mut end = i + 1;
            while end < chars.len() && is_closing_mark(chars[end]) {
                end += 1;
            }
            if end >= chars.len() || chars[end].is_whitespace() {
                ends.push(end);
                i = end;
                continue;
            }
        }
        i += 1;
    }
    if ends.is_empty() {
        let only = source.trim();
        return if only.is_empty() {
            Vec::new()
        } else {
            vec![only.to_string()]
        };
    }
    let mut parts = Vec::new();
    let mut cursor = 0usize;
    for end in ends {
        if end > cursor {
            let piece: String = chars[cursor..end].iter().collect();
            let trimmed = piece.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        }
        cursor = end;
    }
    if cursor < chars.len() {
        let tail: String = chars[cursor..].iter().collect();
        let trimmed = tail.trim();
        if !trimmed.is_empty() {
            parts.push(trimmed.to_string());
        }
    }
    parts
}

fn cap_sentence(sentence: &str) -> Vec<String> {
    let value = sentence.trim();
    if value.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= CHUNK_MAX {
        return vec![value.to_string()];
    }
    let mut pieces = Vec::new();
    let mut cursor = 0usize;
    while cursor < chars.len() {
        let mut end = (cursor + CHUNK_MAX).min(chars.len());
        if end < chars.len() {
            let minimum = cursor + CHUNK_TARGET / 2;
            if let Some(relative) = chars[cursor..end]
                .iter()
                .rposition(|ch| *ch == ' ')
                .filter(|relative| cursor + *relative > minimum)
            {
                end = cursor + relative;
            }
        }
        let piece: String = chars[cursor..end].iter().collect();
        let trimmed = piece.trim();
        if !trimmed.is_empty() {
            pieces.push(trimmed.to_string());
        }
        if end <= cursor {
            break;
        }
        cursor = end;
    }
    pieces
}

fn collect_sentences(text: &str) -> Vec<String> {
    let source = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{a0}', " ");
    let mut sentences = Vec::new();
    for paragraph in source.split("\n\n") {
        let trimmed = paragraph.trim();
        if trimmed.is_empty() {
            continue;
        }
        for sentence in split_sentence_parts(trimmed) {
            sentences.extend(cap_sentence(&sentence));
        }
    }
    sentences
}

fn join_sentences(sentences: &[String]) -> String {
    let mut out = String::new();
    for sentence in sentences {
        if out.is_empty() {
            out.push_str(sentence);
            continue;
        }
        if let Some(last) = out.chars().last()
            && matches!(
                last,
                '.' | '!'
                    | '?'
                    | ':'
                    | ';'
                    | '”'
                    | '’'
                    | '"'
                    | '\''
                    | '）'
                    | ')'
                    | '」'
                    | '』'
                    | '】'
            )
        {
            out.push(' ');
        }
        out.push_str(sentence);
    }
    out
}

/// Sentence-boundary chunks: greedy up to 600 chars, target 500, and at least
/// 80 chars of whole-sentence overlap before the next chunk starts.
pub fn chunk_text(text: &str) -> Vec<String> {
    let sentences = collect_sentences(text);
    if sentences.is_empty() {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < sentences.len() {
        let mut end = start;
        let mut size = 0usize;
        while end < sentences.len() {
            let sentence_len = sentences[end].chars().count();
            let next = if size == 0 {
                sentence_len
            } else {
                size + 1 + sentence_len
            };
            if size > 0 && next > CHUNK_MAX {
                break;
            }
            size = next;
            end += 1;
            if size >= CHUNK_TARGET {
                break;
            }
        }
        let chunk = join_sentences(&sentences[start..end]);
        if !chunk.trim().is_empty() {
            chunks.push(chunk);
        }
        if end >= sentences.len() {
            break;
        }
        let mut next_start = end;
        let mut overlap = 0usize;
        while next_start > start + 1 && overlap < CHUNK_OVERLAP {
            next_start -= 1;
            overlap += sentences[next_start].chars().count();
        }
        start = next_start;
    }
    chunks
}

fn parse_keywords(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

fn config_embedding_model(conn: &Connection) -> String {
    crate::settings::get_config_row(conn)
        .map(|config| config.embedding_model)
        .unwrap_or_default()
}

fn document_summary_by_id(
    conn: &Connection,
    id: &str,
    embedding_model: &str,
) -> Result<DocumentSummary, String> {
    let mut stmt = conn
        .prepare(
            "SELECT d.id, d.title, d.content, d.source, d.keywords_json, d.created_at, d.updated_at,
                (SELECT count(*) FROM doc_chunks c WHERE c.document_id = d.id) AS chunk_count,
                (SELECT count(*) FROM doc_chunk_embeddings e
                 JOIN doc_chunks c ON c.id = e.chunk_id
                 WHERE c.document_id = d.id AND e.model = ?2) AS indexed
             FROM documents d WHERE d.id = ?1",
        )
        .map_err(|e| e.to_string())?;
    stmt.query_row(params![id, embedding_model], |row| {
        let content: String = row.get(2)?;
        let keywords_json: String = row.get(4)?;
        Ok(DocumentSummary {
            id: row.get(0)?,
            title: row.get(1)?,
            bytes: content.len(),
            source: row.get(3)?,
            keywords: parse_keywords(&keywords_json),
            created_at: row.get(5)?,
            updated_at: row.get(6)?,
            chunk_count: row.get(7)?,
            indexed: row.get(8)?,
        })
    })
    .map_err(|e| e.to_string())
}

pub fn list_document_rows(conn: &Connection) -> Result<Vec<DocumentSummary>, String> {
    let embedding_model = config_embedding_model(conn);
    list_document_rows_for_model(conn, &embedding_model)
}

pub(crate) fn list_document_rows_for_model(
    conn: &Connection,
    embedding_model: &str,
) -> Result<Vec<DocumentSummary>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT d.id, d.title, d.content, d.source, d.keywords_json, d.created_at, d.updated_at,
                (SELECT count(*) FROM doc_chunks c WHERE c.document_id = d.id) AS chunk_count,
                (SELECT count(*) FROM doc_chunk_embeddings e
                 JOIN doc_chunks c ON c.id = e.chunk_id
                 WHERE c.document_id = d.id AND e.model = ?1) AS indexed
             FROM documents d ORDER BY d.updated_at DESC, d.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![embedding_model], |row| {
            let content: String = row.get(2)?;
            let keywords_json: String = row.get(4)?;
            Ok(DocumentSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                bytes: content.len(),
                source: row.get(3)?,
                keywords: parse_keywords(&keywords_json),
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
                chunk_count: row.get(7)?,
                indexed: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn get_document_row(conn: &Connection, id: &str) -> Result<Option<DocumentDetail>, String> {
    let base = conn
        .query_row(
            "SELECT id, title, content, source, source_id, keywords_json, created_at, updated_at
             FROM documents WHERE id = ?1",
            params![id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((id, title, content, source, source_id, keywords_json, created_at, updated_at)) = base
    else {
        return Ok(None);
    };
    let mut stmt = conn
        .prepare("SELECT ord, content FROM doc_chunks WHERE document_id = ?1 ORDER BY ord")
        .map_err(|e| e.to_string())?;
    let chunks = stmt
        .query_map(params![id], |row| {
            let text: String = row.get(1)?;
            Ok(ChunkView {
                seq: row.get(0)?,
                chars: text.chars().count(),
                text,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    Ok(Some(DocumentDetail {
        id,
        title,
        bytes: content.len(),
        content,
        chunks,
        source,
        source_id,
        keywords: parse_keywords(&keywords_json),
        created_at,
        updated_at,
    }))
}

pub fn insert_document_with_meta(
    conn: &Connection,
    title: &str,
    content: &str,
    source_path: Option<String>,
    source: &str,
    source_id: Option<&str>,
    keywords: &[String],
) -> Result<(DocumentSummary, bool), String> {
    let title = validate_title(title)?;
    let content = validate_content(content)?;
    let chunks = chunk_text(&content);
    if chunks.is_empty() {
        return Err("没有可索引的正文".into());
    }
    let hash = digest_text(&content);
    let embedding_model = config_embedding_model(conn);
    if let Some(existing_id) = conn
        .query_row(
            "SELECT id FROM documents WHERE content_hash = ?1 LIMIT 1",
            params![hash],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
    {
        return Ok((
            document_summary_by_id(conn, &existing_id, &embedding_model)?,
            true,
        ));
    }
    let id = Uuid::new_v4().to_string();
    let ts = now();
    let keywords_json = serde_json::to_string(keywords).map_err(|e| e.to_string())?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO documents (id, title, source_path, content_hash, created_at, updated_at, content, source, source_id, keywords_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7, ?8, ?9)",
        params![
            id,
            title,
            source_path,
            hash,
            ts,
            content,
            source,
            source_id,
            keywords_json
        ],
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
    Ok((document_summary_by_id(conn, &id, &embedding_model)?, false))
}

#[cfg(test)]
pub fn insert_document(conn: &Connection, input: DocumentInput) -> Result<DocumentSummary, String> {
    insert_document_with_meta(
        conn,
        &input.title,
        &input.content,
        input.source_path,
        "manual",
        None,
        &[],
    )
    .map(|(summary, _)| summary)
}

pub fn insert_distilled_document(
    conn: &Connection,
    title: &str,
    content: &str,
    task_id: &str,
    keywords: &[String],
) -> Result<(DocumentSummary, bool), String> {
    insert_document_with_meta(conn, title, content, None, "auto", Some(task_id), keywords)
}

pub fn update_document_row(
    conn: &Connection,
    id: &str,
    patch: DocumentPatch,
) -> Result<DocumentSummary, String> {
    let previous =
        get_document_row(conn, id)?.ok_or_else(|| "没有这份文档（可能已经删了）".to_string())?;
    let title = match patch.title {
        Some(value) => validate_title(&value)?,
        None => previous.title.clone(),
    };
    let content = match patch.content {
        Some(value) => validate_content(&value)?,
        None => previous.content.clone(),
    };
    let chunks = chunk_text(&content);
    if chunks.is_empty() {
        return Err("切块后没有内容，检查一下正文".into());
    }
    let hash = digest_text(&content);
    let ts = now();
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE documents SET title = ?1, content = ?2, content_hash = ?3, updated_at = ?4 WHERE id = ?5",
        params![title, content, hash, ts, id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM doc_chunk_embeddings WHERE chunk_id IN (SELECT id FROM doc_chunks WHERE document_id = ?1)",
        params![id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM doc_chunks WHERE document_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    for (ord, chunk) in chunks.iter().enumerate() {
        tx.execute(
            "INSERT INTO doc_chunks (id, document_id, ord, content, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![Uuid::new_v4().to_string(), id, ord as i64, chunk, ts],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    let embedding_model = config_embedding_model(conn);
    document_summary_by_id(conn, id, &embedding_model)
}

pub fn delete_document_row(conn: &Connection, id: &str) -> Result<bool, String> {
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE id = ?1)",
            params![id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !exists {
        return Ok(false);
    }
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM doc_chunk_embeddings WHERE chunk_id IN (SELECT id FROM doc_chunks WHERE document_id = ?1)",
        params![id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM doc_chunks WHERE document_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM documents WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

pub(crate) fn all_chunk_records(conn: &Connection) -> Result<Vec<ChunkRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.document_id, d.title, c.content, c.ord
             FROM doc_chunks c JOIN documents d ON d.id = c.document_id
             ORDER BY d.updated_at DESC, d.id ASC, c.ord ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ChunkRecord {
                chunk_id: row.get(0)?,
                document_id: row.get(1)?,
                title: row.get(2)?,
                content: row.get(3)?,
                seq: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x3400..=0x9fff | 0x3040..=0x30ff)
}

fn alphanumeric_words(text: &str) -> Vec<String> {
    let lowered = text.to_lowercase();
    let mut words = Vec::new();
    let mut current = String::new();
    for ch in lowered.chars() {
        if ch.is_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn query_terms(query: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut terms = Vec::new();
    let mut push = |term: String| {
        if !term.is_empty() && seen.insert(term.clone()) && terms.len() < 60 {
            terms.push(term);
        }
    };
    for part in alphanumeric_words(query) {
        let chars: Vec<char> = part.chars().collect();
        let has_cjk = chars.iter().any(|ch| is_cjk(*ch));
        if has_cjk {
            for ch in &chars {
                push(ch.to_string());
            }
            for pair in chars.windows(2) {
                push(pair.iter().collect());
            }
        } else {
            if chars.len() >= 2 {
                push(part.clone());
            }
            if chars.len() >= 7 {
                let prefix_len = 6usize.min(chars.len() - 1);
                push(chars[..prefix_len].iter().collect());
            }
        }
    }
    terms
}

struct CorpusStats {
    df: HashMap<String, usize>,
    total: usize,
    avg_len: f64,
}

fn corpus_stats(records: &[ChunkRecord]) -> CorpusStats {
    let mut df: HashMap<String, usize> = HashMap::new();
    let mut total_len = 0usize;
    for record in records {
        let lowered = record.content.to_lowercase();
        total_len += lowered.chars().count();
        let mut seen = HashSet::new();
        for word in alphanumeric_words(&lowered) {
            let chars: Vec<char> = word.chars().collect();
            if chars.iter().any(|ch| is_cjk(*ch)) {
                for ch in &chars {
                    seen.insert(ch.to_string());
                }
                for pair in chars.windows(2) {
                    seen.insert(pair.iter().collect::<String>());
                }
            } else if chars.len() >= 2 {
                seen.insert(word.clone());
                if chars.len() >= 7 {
                    let prefix_len = 6usize.min(chars.len() - 1);
                    seen.insert(chars[..prefix_len].iter().collect());
                }
            }
        }
        for term in seen {
            *df.entry(term).or_insert(0) += 1;
        }
    }
    CorpusStats {
        df,
        total: records.len(),
        avg_len: if records.is_empty() {
            0.0
        } else {
            total_len as f64 / records.len() as f64
        },
    }
}

fn bm25_score(terms: &[String], text: &str, stats: &CorpusStats) -> f64 {
    if terms.is_empty() {
        return 0.0;
    }
    let hay = text.to_lowercase();
    if hay.is_empty() {
        return 0.0;
    }
    const K1: f64 = 1.2;
    const B: f64 = 0.75;
    let len = hay.chars().count() as f64;
    let avg_len = if stats.avg_len > 0.0 {
        stats.avg_len
    } else {
        len.max(1.0)
    };
    let mut score = 0.0f64;
    for term in terms {
        let count = hay.match_indices(term.as_str()).take(32).count();
        if count == 0 {
            continue;
        }
        let df = *stats.df.get(term).unwrap_or(&0) as f64;
        let idf = (1.0 + ((stats.total as f64 - df + 0.5) / (df + 0.5))).ln();
        let tf =
            (count as f64 * (K1 + 1.0)) / (count as f64 + K1 * (1.0 - B + B * (len / avg_len)));
        score += idf * tf;
    }
    score
}

fn round_score(score: f64) -> f64 {
    (score * 10000.0).round() / 10000.0
}

fn hit_from_record(record: &ChunkRecord, score: f64) -> KnowledgeHit {
    KnowledgeHit {
        chunk_id: record.chunk_id.clone(),
        document_id: record.document_id.clone(),
        title: record.title.clone(),
        content: record.content.clone(),
        score: round_score(score),
        seq: record.seq,
    }
}

pub(crate) fn keyword_rank(
    records: &[ChunkRecord],
    query: &str,
    limit: usize,
    deadline: Option<Instant>,
) -> Vec<KnowledgeHit> {
    let terms = query_terms(query);
    if records.is_empty() || terms.is_empty() || limit == 0 {
        return Vec::new();
    }
    let stats = corpus_stats(records);
    let mut scored: Vec<(usize, f64)> = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let score = bm25_score(&terms, &record.content, &stats);
        if score > 0.0 {
            scored.push((index, score));
        }
        if let Some(deadline) = deadline
            && (index + 1).is_multiple_of(512)
            && Instant::now() > deadline
        {
            break;
        }
    }
    if scored.is_empty() {
        return Vec::new();
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let floor = scored[0].1 * KB_KEYWORD_MIN_RATIO;
    scored
        .into_iter()
        .filter(|(_, score)| *score >= floor)
        .take(limit)
        .map(|(index, score)| hit_from_record(&records[index], score))
        .collect()
}

pub(crate) fn dedupe_hits(hits: Vec<KnowledgeHit>) -> Vec<KnowledgeHit> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for hit in hits {
        let key = if hit.content.is_empty() {
            format!("{}:{}", hit.document_id, hit.seq)
        } else {
            digest_text(&hit.content)
        };
        if seen.insert(key) {
            out.push(hit);
        }
    }
    out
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
    let limit = limit.clamp(1, 100) as usize;
    let records = all_chunk_records(conn)?;
    Ok(dedupe_hits(keyword_rank(&records, trimmed, limit, None)))
}

fn lock_db<'a>(
    state: &'a tauri::State<'a, AppState>,
) -> Result<std::sync::MutexGuard<'a, Connection>, String> {
    state
        .db
        .lock()
        .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())
}

async fn index_note_for(state: &tauri::State<'_, AppState>, document_id: &str) -> Option<String> {
    match crate::embeddings::ensure_documents_indexed(state, &[document_id.to_string()]).await {
        Ok(_) => None,
        Err(error) => Some(format!(
            "已保存到知识库，但向量索引没补上：{error}。仍可按关键词检索；配置修复后可重建索引。"
        )),
    }
}

#[tauri::command]
pub fn list_documents(state: tauri::State<'_, AppState>) -> Result<Vec<DocumentSummary>, String> {
    let conn = lock_db(&state)?;
    list_document_rows(&conn)
}

#[tauri::command]
pub fn get_document(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<DocumentDetail, String> {
    let conn = lock_db(&state)?;
    get_document_row(&conn, &id)?.ok_or_else(|| "没有这份文档（可能已经删了）".to_string())
}

#[tauri::command]
pub async fn add_document(
    state: tauri::State<'_, AppState>,
    input: DocumentInput,
) -> Result<DocumentSaveResult, String> {
    let (item, duplicate) = {
        let conn = lock_db(&state)?;
        insert_document_with_meta(
            &conn,
            &input.title,
            &input.content,
            input.source_path,
            "manual",
            None,
            &[],
        )?
    };
    let index_note = if duplicate {
        None
    } else {
        index_note_for(&state, &item.id).await
    };
    Ok(DocumentSaveResult {
        item,
        duplicate,
        index_note,
    })
}

#[tauri::command]
pub async fn update_document(
    state: tauri::State<'_, AppState>,
    id: String,
    patch: DocumentPatch,
) -> Result<DocumentSaveResult, String> {
    let item = {
        let conn = lock_db(&state)?;
        update_document_row(&conn, &id, patch)?
    };
    let index_note = index_note_for(&state, &id).await;
    Ok(DocumentSaveResult {
        item,
        duplicate: false,
        index_note,
    })
}

#[tauri::command]
pub fn delete_document(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    let conn = lock_db(&state)?;
    delete_document_row(&conn, &id)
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
    fn long_unbroken_text_is_hard_split_at_six_hundred_chars() {
        let text = "a".repeat(3000);
        let chunks = chunk_text(&text);
        assert_eq!(chunks.len(), 5);
        assert!(
            chunks
                .iter()
                .all(|chunk| chunk.chars().count() <= CHUNK_MAX)
        );
    }

    #[test]
    fn chunks_keep_sentence_boundaries_and_overlap() {
        let mut text = String::new();
        for index in 1..=28 {
            text.push_str(&format!(
                "第{index}句说明了一个具体规则，并且带有足够长度，确保这一句不会被错误地从中间切开。"
            ));
        }
        let chunks = chunk_text(&text);
        assert!(
            chunks.len() >= 3,
            "expected multiple chunks, got {chunks:?}"
        );
        assert!(
            chunks
                .iter()
                .all(|chunk| chunk.chars().count() <= CHUNK_MAX && chunk.starts_with('第'))
        );
        let first_tail = chunks[0]
            .chars()
            .rev()
            .take(CHUNK_OVERLAP)
            .collect::<String>();
        let second_head = chunks[1].chars().take(CHUNK_OVERLAP).collect::<String>();
        let first_tail: String = first_tail.chars().rev().collect();
        let observed = chunks[1].contains(&first_tail)
            || second_head.chars().any(|ch| first_tail.contains(ch));
        assert!(observed, "adjacent chunks should share sentence overlap");
        let rebuilt_overlap = chunks.windows(2).all(|pair| {
            let earlier = pair[0].chars().collect::<Vec<_>>();
            let later = pair[1].chars().collect::<Vec<_>>();
            (1..=CHUNK_OVERLAP.min(earlier.len()))
                .rev()
                .any(|len| later.starts_with(&earlier[earlier.len() - len..]))
        });
        assert!(
            rebuilt_overlap,
            "each next chunk must start with an earlier suffix"
        );
    }

    #[test]
    fn add_search_duplicate_update_delete_document() {
        let c = conn();
        let doc = insert_document(
            &c,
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
        assert!(hits[0].score > 0.0);

        let (duplicate, was_duplicate) = insert_document_with_meta(
            &c,
            "另一个标题",
            "Rust 所有权与借用检查器。\n\n桌面 Agent 需要可审计的记忆。",
            None,
            "manual",
            None,
            &[],
        )
        .unwrap();
        assert!(was_duplicate);
        assert_eq!(duplicate.id, doc.id);
        assert_eq!(list_document_rows(&c).unwrap().len(), 1);

        let updated = update_document_row(
            &c,
            &doc.id,
            DocumentPatch {
                title: Some("改名后的资料".into()),
                content: Some("新的正文只讨论句柄泄漏排查。".into()),
            },
        )
        .unwrap();
        assert_eq!(updated.title, "改名后的资料");
        assert_eq!(updated.chunk_count, 1);
        assert!(search_knowledge_rows(&c, "所有权", 10).unwrap().is_empty());
        assert_eq!(search_knowledge_rows(&c, "句柄泄漏", 10).unwrap().len(), 1);
        let detail = get_document_row(&c, &doc.id).unwrap().unwrap();
        assert!(detail.content.contains("句柄泄漏"));
        assert_eq!(detail.chunks.len(), 1);

        assert!(delete_document_row(&c, &doc.id).unwrap());
        assert!(get_document_row(&c, &doc.id).unwrap().is_none());
        assert_eq!(
            c.query_row("SELECT count(*) FROM doc_chunks", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert!(list_document_rows(&c).unwrap().is_empty());
    }

    #[test]
    fn rejects_empty_title_or_content() {
        let c = conn();
        assert!(
            insert_document(
                &c,
                DocumentInput {
                    title: " ".into(),
                    content: "正文".into(),
                    source_path: None,
                }
            )
            .is_err()
        );
        assert!(
            insert_document(
                &c,
                DocumentInput {
                    title: "标题".into(),
                    content: "   ".into(),
                    source_path: None,
                }
            )
            .is_err()
        );
    }

    #[test]
    fn query_terms_cover_chinese_single_and_bigrams_and_english_prefixes() {
        let terms = query_terms("知识库 retrieval");
        for expected in ["知", "识", "库", "知识", "识库", "retrieval", "retrie"] {
            assert!(terms.contains(&expected.to_string()), "missing {expected}");
        }
    }

    #[test]
    fn keyword_threshold_drops_unrelated_tail() {
        let c = conn();
        insert_document(
            &c,
            DocumentInput {
                title: "甲".into(),
                content: "唯一主题是量子纠缠与贝尔不等式。".into(),
                source_path: None,
            },
        )
        .unwrap();
        insert_document(
            &c,
            DocumentInput {
                title: "乙".into(),
                content: "这段只随口出现了量子两个字。".into(),
                source_path: None,
            },
        )
        .unwrap();
        let hits = search_knowledge_rows(&c, "量子纠缠与贝尔不等式", 10).unwrap();
        assert!(!hits.is_empty());
        assert_eq!(hits[0].title, "甲");
    }
}
