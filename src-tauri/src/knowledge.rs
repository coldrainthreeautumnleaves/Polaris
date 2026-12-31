//! Single-file, memory-derived knowledge base.
//!
//! The user-facing memory table is the only source of truth. `KNOWLEDGE.md`
//! is a derived Markdown mirror: every memory create/update/delete rewrites
//! the file from the table, so each memory is exactly one entry in the file
//! and deleting a memory removes its entry. There is no separate document
//! table, document editor, upload flow or vector index anymore.

use crate::memory::{Memory, list_enabled_memory_rows, list_memory_rows};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const INJECT_K: usize = 5;
pub const INJECT_MAX_CHARS: usize = 4000;
const KNOWLEDGE_PATH_KEY: &str = "knowledge_file_path";
const FILE_HEADER: &str = crate::messages::knowledge::FILE_HEADER;
const ENTRY_START: &str = "<!-- polaris-memory";
const ENTRY_END: &str = "<!-- /polaris-memory -->";
const KB_KEYWORD_MIN_RATIO: f64 = 0.2;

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

#[derive(Debug, Clone)]
struct ChunkRecord {
    chunk_id: String,
    document_id: String,
    title: String,
    content: String,
    seq: i64,
}

fn path_setting(conn: &Connection) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![KNOWLEDGE_PATH_KEY],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Set the knowledge file path and rebuild the file from current memories.
pub fn configure(conn: &Connection, path: &Path) -> Result<(), String> {
    let raw = path.to_string_lossy().into_owned();
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![KNOWLEDGE_PATH_KEY, raw],
    )
    .map_err(|e| e.to_string())?;
    sync_knowledge_file(conn)?;
    Ok(())
}

pub fn knowledge_file_path(conn: &Connection) -> Result<Option<PathBuf>, String> {
    Ok(path_setting(conn)?
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from))
}

fn render_entry(memory: &Memory) -> String {
    let title = memory.name.replace(['\r', '\n'], " ");
    format!(
        "\n{ENTRY_START} id=\"{}\" enabled=\"{}\" -->\n## {}\n\n{}\n\n{ENTRY_END}\n",
        memory.id,
        if memory.enabled { 1 } else { 0 },
        title.trim(),
        memory.content.trim()
    )
}

pub fn render_knowledge_markdown(memories: &[Memory]) -> String {
    let mut out = String::from(FILE_HEADER);
    for memory in memories {
        out.push_str(&render_entry(memory));
    }
    out
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(crate::messages::knowledge::create_dir_failed)?;
    }
    let tmp = path.with_extension("md.tmp");
    std::fs::write(&tmp, content).map_err(crate::messages::knowledge::write_temp_failed)?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            // Windows can refuse to replace an existing file in some states;
            // remove the old target and retry once.
            if path.exists() {
                let _ = std::fs::remove_file(path);
                if std::fs::rename(&tmp, path).is_ok() {
                    return Ok(());
                }
            }
            let _ = std::fs::remove_file(&tmp);
            Err(crate::messages::knowledge::update_failed(first_error))
        }
    }
}

/// Rewrite the derived knowledge file from the memory table. No-op when no
/// file path has been configured (for example in isolated unit tests).
pub fn sync_knowledge_file(conn: &Connection) -> Result<Option<PathBuf>, String> {
    let Some(path) = knowledge_file_path(conn)? else {
        return Ok(None);
    };
    let memories = list_memory_rows(conn, 100_000)?;
    let content = render_knowledge_markdown(&memories);
    write_atomic(&path, &content)?;
    Ok(Some(path))
}

/// Parse one memory entry from the derived Markdown file.
fn parse_entries(content: &str) -> Vec<ChunkRecord> {
    let mut entries = Vec::new();
    let mut current_id: Option<String> = None;
    let mut current_title = String::new();
    let mut current_body: Vec<&str> = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(ENTRY_START) && trimmed.ends_with("-->") {
            let id = trimmed
                .split("id=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_default()
                .to_string();
            current_id = Some(id);
            current_title.clear();
            current_body.clear();
            continue;
        }
        if trimmed == ENTRY_END {
            if let Some(id) = current_id.take() {
                let body = current_body.join("\n").trim().to_string();
                let seq = entries.len() as i64;
                entries.push(ChunkRecord {
                    chunk_id: format!("memory:{id}"),
                    document_id: id,
                    title: current_title.clone(),
                    content: body,
                    seq,
                });
            }
            continue;
        }
        if current_id.is_some() {
            if current_title.is_empty() {
                if let Some(title) = trimmed.strip_prefix("## ") {
                    current_title = title.trim().to_string();
                }
            } else {
                current_body.push(line);
            }
        }
    }
    entries
}

fn file_records(conn: &Connection) -> Result<Option<Vec<ChunkRecord>>, String> {
    let Some(path) = knowledge_file_path(conn)? else {
        return Ok(None);
    };
    let content = match std::fs::read_to_string(&path) {
        Ok(content) => content,
        Err(_) => return Ok(None),
    };
    let entries = parse_entries(&content);
    Ok(Some(entries))
}

fn memory_records(conn: &Connection) -> Result<Vec<ChunkRecord>, String> {
    let memories = list_enabled_memory_rows(conn)?;
    Ok(memories
        .into_iter()
        .enumerate()
        .map(|(index, memory)| ChunkRecord {
            chunk_id: format!("memory:{}", memory.id),
            document_id: memory.id,
            title: memory.name,
            content: memory.content,
            seq: index as i64,
        })
        .collect())
}

fn knowledge_records(conn: &Connection) -> Result<Vec<ChunkRecord>, String> {
    if let Some(entries) = file_records(conn)? {
        let enabled = list_enabled_memory_rows(conn)?;
        let enabled_ids: HashSet<String> = enabled.into_iter().map(|item| item.id).collect();
        return Ok(entries
            .into_iter()
            .filter(|entry| enabled_ids.contains(&entry.document_id))
            .collect());
    }
    memory_records(conn)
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

fn dedupe_hits(hits: Vec<KnowledgeHit>) -> Vec<KnowledgeHit> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for hit in hits {
        let key = if hit.content.is_empty() {
            format!("{}:{}", hit.document_id, hit.seq)
        } else {
            hit.content.clone()
        };
        if seen.insert(key) {
            out.push(hit);
        }
    }
    out
}

fn keyword_rank(records: &[ChunkRecord], query: &str, limit: usize) -> Vec<KnowledgeHit> {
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

/// Search the derived knowledge file (or enabled memories as fallback).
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
    let records = knowledge_records(conn)?;
    Ok(dedupe_hits(keyword_rank(&records, trimmed, limit)))
}

/// Model retrieval used before each model step. The knowledge base is the
/// derived file, so retrieval is a pure local keyword pass over its entries.
pub fn retrieve_knowledge(conn: &Connection, query: &str, k: usize) -> Vec<KnowledgeHit> {
    search_knowledge_rows(conn, query, k.clamp(1, 20) as i64).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;
    use crate::memory::{MemoryInput, MemoryPatch, insert_memory, update_memory_row};

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        conn
    }

    #[test]
    fn memory_writes_add_update_and_delete_one_entry_in_the_file() {
        let c = conn();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("KNOWLEDGE.md");
        configure(&c, &path).unwrap();
        let first = insert_memory(
            &c,
            MemoryInput {
                name: Some("语言偏好".into()),
                content: "回答默认使用简体中文。".into(),
            },
        )
        .unwrap();
        let second = insert_memory(
            &c,
            MemoryInput {
                name: Some("周报约定".into()),
                content: "周报每周五下午提交。".into(),
            },
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("## 语言偏好"));
        assert!(text.contains("回答默认使用简体中文。"));
        assert!(text.contains("## 周报约定"));
        assert!(text.contains(&first.id));
        assert_eq!(text.matches(ENTRY_START).count(), 2);

        update_memory_row(
            &c,
            &first.id,
            MemoryPatch {
                name: Some("回答偏好".into()),
                content: Some("回答先给结论，再补充依据。".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let updated = std::fs::read_to_string(&path).unwrap();
        assert!(updated.contains("## 回答偏好"));
        assert!(updated.contains("回答先给结论，再补充依据。"));
        assert!(!updated.contains("回答默认使用简体中文。"));
        assert_eq!(updated.matches(ENTRY_START).count(), 2);

        crate::memory::delete_memory_row(&c, &first.id).unwrap();
        let after_delete = std::fs::read_to_string(&path).unwrap();
        assert!(!after_delete.contains("回答偏好"));
        assert!(!after_delete.contains(&first.id));
        assert!(after_delete.contains("## 周报约定"));
        assert_eq!(after_delete.matches(ENTRY_START).count(), 1);

        crate::memory::delete_memory_row(&c, &second.id).unwrap();
        let empty = std::fs::read_to_string(&path).unwrap();
        assert_eq!(empty, FILE_HEADER);
    }

    #[test]
    fn file_search_reads_the_derived_file_and_respects_enabled() {
        let c = conn();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("KNOWLEDGE.md");
        configure(&c, &path).unwrap();
        let item = insert_memory(
            &c,
            MemoryInput {
                name: Some("Rust 笔记".into()),
                content: "Rust 借用检查器保证内存安全。".into(),
            },
        )
        .unwrap();
        let hits = search_knowledge_rows(&c, "借用检查器", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Rust 笔记");
        assert_eq!(hits[0].document_id, item.id);
        assert!(hits[0].score > 0.0);

        update_memory_row(
            &c,
            &item.id,
            MemoryPatch {
                enabled: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            search_knowledge_rows(&c, "借用检查器", 10)
                .unwrap()
                .is_empty()
        );
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("enabled=\"0\"")
        );
    }

    #[test]
    fn without_configured_file_search_falls_back_to_enabled_memories() {
        let c = conn();
        let item = insert_memory(
            &c,
            MemoryInput {
                name: Some("偏好".into()),
                content: "回答先给结论。".into(),
            },
        )
        .unwrap();
        let hits = search_knowledge_rows(&c, "结论", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].document_id, item.id);
    }

    #[test]
    fn parser_handles_multiline_content_and_empty_entries() {
        let memories = vec![Memory {
            id: "m1".into(),
            name: "多行\n标题".into(),
            content: "第一行\n\n第二行".into(),
            enabled: true,
            source: "manual".into(),
            created_at: "t".into(),
            updated_at: "t".into(),
        }];
        let rendered = render_knowledge_markdown(&memories);
        let parsed = parse_entries(&rendered);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "多行 标题");
        assert!(parsed[0].content.contains("第一行\n\n第二行"));
    }

    #[test]
    fn query_terms_cover_chinese_and_english_and_threshold_drops_noise() {
        let terms = query_terms("知识库 retrieval");
        for expected in ["知", "识", "库", "知识", "识库", "retrieval", "retrie"] {
            assert!(terms.contains(&expected.to_string()), "missing {expected}");
        }
        let c = conn();
        insert_memory(
            &c,
            MemoryInput {
                name: Some("甲".into()),
                content: "唯一主题是量子纠缠与贝尔不等式。".into(),
            },
        )
        .unwrap();
        insert_memory(
            &c,
            MemoryInput {
                name: Some("乙".into()),
                content: "这段只随口出现了量子两个字。".into(),
            },
        )
        .unwrap();
        let hits = search_knowledge_rows(&c, "量子纠缠与贝尔不等式", 10).unwrap();
        assert!(!hits.is_empty());
        assert_eq!(hits[0].title, "甲");
    }
}
