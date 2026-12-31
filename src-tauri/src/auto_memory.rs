use crate::AppState;
use crate::settings::{ModelConfig, get_api_key, get_config_row};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const CONFIG_KEY: &str = "memory_auto_config";
const STATUS_KEY: &str = "memory_auto_status";
const DEFAULT_IDLE_MINUTES: u32 = 30;
const DEFAULT_MAX_TURNS: u32 = 40;
const MAX_TRANSCRIPT_CHARS: usize = 24_000;
const MAX_TURNS_LIMIT: u32 = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoMemoryConfig {
    pub enabled: bool,
    pub idle_minutes: u32,
    pub max_turns: u32,
    pub distill_model: String,
}

impl Default for AutoMemoryConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            idle_minutes: DEFAULT_IDLE_MINUTES,
            max_turns: DEFAULT_MAX_TURNS,
            distill_model: String::new(),
        }
    }
}

impl AutoMemoryConfig {
    fn normalized(mut self) -> Self {
        self.idle_minutes = self.idle_minutes.clamp(1, 1440);
        self.max_turns = self.max_turns.clamp(1, MAX_TURNS_LIMIT);
        self.distill_model = self.distill_model.trim().to_string();
        self
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoMemoryConfigInput {
    pub enabled: bool,
    pub idle_minutes: Option<u32>,
    pub max_turns: Option<u32>,
    pub distill_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AutoMemoryStatus {
    pub enabled: bool,
    pub idle_minutes: u32,
    pub max_turns: u32,
    pub distill_model: String,
    pub current_chat_model: String,
    pub distill_ready: bool,
    pub last_run_at: String,
    pub last_result: String,
    pub pending_sessions: usize,
    pub archive_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoMemoryRunItem {
    pub task_id: String,
    pub ok: bool,
    pub title: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoMemoryRunReport {
    pub ran: usize,
    pub failed: usize,
    pub message: Option<String>,
    pub results: Vec<AutoMemoryRunItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StatusRecord {
    last_run_at: String,
    last_result: String,
}

#[derive(Debug, Clone)]
struct PendingDigest {
    token: u64,
    #[allow(dead_code)]
    last_activity: Instant,
}

#[derive(Debug, Default)]
struct RuntimeState {
    pending: HashMap<String, PendingDigest>,
    running: HashSet<String>,
    next_token: u64,
}

#[derive(Debug, Default)]
pub struct AutoMemoryRuntime {
    inner: Mutex<RuntimeState>,
}

impl AutoMemoryRuntime {
    fn pending_count(&self) -> usize {
        self.inner
            .lock()
            .map(|state| state.pending.len())
            .unwrap_or(0)
    }

    fn clear_pending(&self) {
        if let Ok(mut state) = self.inner.lock() {
            state.pending.clear();
        }
    }

    fn cancel(&self, task_id: &str) {
        if let Ok(mut state) = self.inner.lock() {
            state.pending.remove(task_id);
        }
    }

    fn schedule(&self, task_id: String) -> u64 {
        if let Ok(mut state) = self.inner.lock() {
            state.next_token = state.next_token.wrapping_add(1);
            let token = state.next_token;
            state.pending.insert(
                task_id,
                PendingDigest {
                    token,
                    last_activity: Instant::now(),
                },
            );
            token
        } else {
            0
        }
    }

    fn is_current(&self, task_id: &str, token: u64) -> bool {
        if token == 0 {
            return false;
        }
        let Ok(mut state) = self.inner.lock() else {
            return false;
        };
        let matches = state
            .pending
            .get(task_id)
            .map(|pending| pending.token == token)
            .unwrap_or(false);
        if matches {
            state.pending.remove(task_id);
        }
        matches
    }

    fn take_pending(&self, limit: usize) -> Vec<String> {
        let Ok(mut state) = self.inner.lock() else {
            return Vec::new();
        };
        let ids: Vec<String> = state.pending.keys().take(limit).cloned().collect();
        for id in &ids {
            state.pending.remove(id);
        }
        ids
    }
}

fn read_config(conn: &Connection) -> Result<AutoMemoryConfig, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![CONFIG_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let config = raw
        .and_then(|text| serde_json::from_str::<AutoMemoryConfig>(&text).ok())
        .unwrap_or_default();
    Ok(config.normalized())
}

fn write_config(conn: &Connection, config: &AutoMemoryConfig) -> Result<(), String> {
    let raw = serde_json::to_string(config).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![CONFIG_KEY, raw],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn read_status_record(conn: &Connection) -> Result<StatusRecord, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![STATUS_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(raw
        .and_then(|text| serde_json::from_str::<StatusRecord>(&text).ok())
        .unwrap_or_default())
}

fn write_status_record(conn: &Connection, record: &StatusRecord) -> Result<(), String> {
    let raw = serde_json::to_string(record).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![STATUS_KEY, raw],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn record_status(
    conn: &Connection,
    cursor: Option<(&str, usize)>,
    last_result: &str,
) -> Result<(), String> {
    let ts = Utc::now().to_rfc3339();
    if let Some((task_id, next_cursor)) = cursor {
        conn.execute(
            "INSERT INTO auto_memory_cursors(task_id, processed_turns, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(task_id) DO UPDATE SET processed_turns = excluded.processed_turns, updated_at = excluded.updated_at",
            params![task_id, next_cursor as i64, ts],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM auto_memory_cursors WHERE task_id NOT IN
             (SELECT task_id FROM auto_memory_cursors ORDER BY updated_at DESC LIMIT 400)",
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    write_status_record(
        conn,
        &StatusRecord {
            last_run_at: ts,
            last_result: last_result.to_string(),
        },
    )
}

#[derive(Debug, Clone)]
pub(crate) struct TranscriptTurn {
    pub user: String,
    pub assistant: Vec<String>,
}

pub(crate) fn turns_from_messages(messages: &[(String, String)]) -> Vec<TranscriptTurn> {
    let mut turns = Vec::new();
    let mut current: Option<TranscriptTurn> = None;
    let flush = |turns: &mut Vec<TranscriptTurn>, current: &mut Option<TranscriptTurn>| {
        if let Some(turn) = current.take()
            && (!turn.user.is_empty() || !turn.assistant.is_empty())
        {
            turns.push(turn);
        }
    };
    for (role, raw) in messages {
        let text = raw.trim();
        if text.is_empty() {
            continue;
        }
        match role.as_str() {
            "user" => {
                if let Some(turn) = current.as_mut() {
                    if turn.user.is_empty() && turn.assistant.is_empty() {
                        turn.user = text.to_string();
                    } else if turn.assistant.is_empty() {
                        turn.user.push('\n');
                        turn.user.push_str(text);
                    } else {
                        flush(&mut turns, &mut current);
                        current = Some(TranscriptTurn {
                            user: text.to_string(),
                            assistant: Vec::new(),
                        });
                    }
                } else {
                    current = Some(TranscriptTurn {
                        user: text.to_string(),
                        assistant: Vec::new(),
                    });
                }
            }
            "assistant" => {
                let turn = current.get_or_insert_with(|| TranscriptTurn {
                    user: String::new(),
                    assistant: Vec::new(),
                });
                turn.assistant.push(text.to_string());
            }
            _ => {}
        }
    }
    flush(&mut turns, &mut current);
    turns
}

pub(crate) fn render_turns(turns: &[TranscriptTurn]) -> (String, usize) {
    let rendered: Vec<String> = turns
        .iter()
        .map(|turn| {
            let mut parts = Vec::new();
            if !turn.user.is_empty() {
                parts.push(format!("用户：{}", turn.user));
            }
            if !turn.assistant.is_empty() {
                parts.push(format!("助手：{}", turn.assistant.join("\n")));
            }
            parts.join("\n\n")
        })
        .filter(|part| !part.is_empty())
        .collect();
    let mut text = String::new();
    let mut used = 0usize;
    for part in rendered {
        let next = if text.is_empty() {
            part.clone()
        } else {
            format!("{text}\n\n{part}")
        };
        if next.chars().count() <= MAX_TRANSCRIPT_CHARS {
            text = next;
            used += 1;
            continue;
        }
        if used == 0 {
            let marker = "（前文省略）\n";
            let available = MAX_TRANSCRIPT_CHARS - marker.chars().count();
            let tail: String = part
                .chars()
                .rev()
                .take(available)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            return (format!("{marker}{tail}"), 1);
        }
        break;
    }
    (text, used)
}

pub(crate) fn distill_prompt(transcript: &str) -> String {
    format!(
        r#"下面是一段对话。判断其中有没有值得长期保留的内容。

**值得保留**：
- 用户明确表达的偏好、习惯、约定（「以后都用 pnpm」「不要动 X」）
- 做出的决定和原因
- 配置值、路径、命令、API 名称这类具体事实
- 踩过的坑和它的根因
- 用户纠正过的错误认知

**不值得保留**：
- 寒暄、确认、闲聊
- 一次性的任务细节（「帮我看看这个文件」）
- 失败的尝试和报错堆栈本身
- 助手自己的推理过程
- 已经在别处（比如项目文档）记录过的内容

如果有值得保留的，输出 JSON：
{{"worth": true, "title": "20 字内的标题", "summary": "200 字内的摘要，只写事实，不写「用户希望」这类套话", "keywords": ["3-5 个关键词"]}}

如果没有，输出：
{{"worth": false}}

只输出 JSON，不要别的。

对话：
{transcript}"#
    )
}

fn extract_json_object(text: &str) -> Option<Value> {
    for (start, _) in text.match_indices('{') {
        let mut depth = 0i32;
        let mut in_string = false;
        let mut escaped = false;
        for (offset, ch) in text[start..].char_indices() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            match ch {
                '"' => in_string = true,
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        let end = start + offset + ch.len_utf8();
                        if let Ok(value) = serde_json::from_str::<Value>(&text[start..end]) {
                            return Some(value);
                        }
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DistillOutcome {
    pub worth: bool,
    pub title: String,
    pub summary: String,
    pub keywords: Vec<String>,
}

impl DistillOutcome {
    fn not_worth() -> Self {
        Self {
            worth: false,
            title: String::new(),
            summary: String::new(),
            keywords: Vec::new(),
        }
    }
}

pub(crate) fn parse_distill_output(content: &str) -> Result<DistillOutcome, String> {
    let text = content.trim();
    if text.is_empty() {
        return Err(crate::messages::auto_memory::DISTILL_EMPTY.into());
    }
    let Some(parsed) = extract_json_object(text) else {
        return Err(crate::messages::auto_memory::DISTILL_NO_JSON.into());
    };
    if parsed.get("worth").and_then(|value| value.as_bool()) != Some(true) {
        return Ok(DistillOutcome::not_worth());
    }
    let title = parsed
        .get("title")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .trim();
    let summary = parsed
        .get("summary")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .trim();
    if title.is_empty() || summary.is_empty() {
        return Ok(DistillOutcome::not_worth());
    }
    let keywords = parsed
        .get("keywords")
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str())
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .take(8)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(DistillOutcome {
        worth: true,
        title: title.chars().take(120).collect(),
        summary: summary.chars().take(2000).collect(),
        keywords,
    })
}

pub(crate) async fn distill_transcript(
    config: &ModelConfig,
    key: &str,
    transcript: &str,
) -> Result<DistillOutcome, String> {
    let messages = vec![json!({"role": "user", "content": distill_prompt(transcript)})];
    let tools = json!([]);
    let cancel = AtomicBool::new(false);
    let paused = AtomicBool::new(false);
    let outcome = tokio::time::timeout(
        Duration::from_secs(120),
        crate::agent::call_chat_completion_stream(
            config,
            key,
            &messages,
            &tools,
            &cancel,
            &paused,
            |_: &str, _: &str| {},
        ),
    )
    .await
    .map_err(|_| crate::messages::auto_memory::DISTILL_TIMEOUT.to_string())??;
    if outcome.content.trim().is_empty() {
        return Err(crate::messages::auto_memory::DISTILL_EMPTY.into());
    }
    parse_distill_output(&outcome.content)
}

pub(crate) fn digest_memory_text(outcome: &DistillOutcome) -> String {
    let mut text = outcome.summary.trim().to_string();
    if !outcome.keywords.is_empty() {
        text.push_str(crate::messages::auto_memory::KEYWORDS_PREFIX);
        text.push_str(
            &outcome
                .keywords
                .join(crate::messages::auto_memory::KEYWORD_SEPARATOR),
        );
    }
    text
}

pub(crate) struct IngestResult {
    pub title: String,
    pub message: String,
}

pub(crate) fn apply_distill_success(
    conn: &Connection,
    task_id: &str,
    next_cursor: usize,
    outcome: &DistillOutcome,
) -> Result<IngestResult, String> {
    let text = digest_memory_text(outcome);
    let duplicate: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM memories WHERE content = ?1)",
            rusqlite::params![text],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if duplicate {
        let message = crate::messages::auto_memory::ALREADY_REMEMBERED.to_string();
        record_status(conn, Some((task_id, next_cursor)), &message)?;
        return Ok(IngestResult {
            title: outcome.title.clone(),
            message,
        });
    }
    let memory = crate::memory::insert_memory_with_source(
        conn,
        crate::memory::MemoryInput {
            name: Some(outcome.title.clone()),
            content: text,
        },
        "auto",
    )?;
    let message = crate::messages::auto_memory::remembered(&memory.name);
    record_status(conn, Some((task_id, next_cursor)), &message)?;
    Ok(IngestResult {
        title: memory.name,
        message,
    })
}

#[derive(Debug, Clone)]
struct DigestResult {
    ok: bool,
    skipped: bool,
    title: Option<String>,
    message: String,
}

impl DigestResult {
    fn skipped(message: &str) -> Self {
        Self {
            ok: true,
            skipped: true,
            title: None,
            message: message.to_string(),
        }
    }

    fn failed(message: String) -> Self {
        Self {
            ok: false,
            skipped: false,
            title: None,
            message,
        }
    }
}

fn db_lock_error(error: String) -> DigestResult {
    DigestResult::failed(crate::messages::auto_memory::db_unavailable(&error))
}

async fn digest_task(app: &AppHandle, task_id: &str) -> DigestResult {
    let runtime = app.state::<AppState>().auto_memory.clone();
    let inserted = runtime
        .inner
        .lock()
        .map(|mut state| state.running.insert(task_id.to_string()))
        .unwrap_or(false);
    if !inserted {
        return DigestResult::skipped(crate::messages::auto_memory::SESSION_BUSY);
    }
    let result = digest_task_inner(app, task_id).await;
    if let Ok(mut state) = runtime.inner.lock() {
        state.running.remove(task_id);
    }
    result
}

async fn digest_task_inner(app: &AppHandle, task_id: &str) -> DigestResult {
    let state = app.state::<AppState>();
    let config = {
        let Ok(conn) = state.db.lock() else {
            return db_lock_error(crate::messages::auto_memory::LOCK_POISONED.into());
        };
        match read_config(&conn) {
            Ok(config) => config,
            Err(error) => {
                return DigestResult::failed(crate::messages::auto_memory::read_config_failed(
                    error,
                ));
            }
        }
    };
    if !config.enabled {
        return DigestResult::skipped(crate::messages::auto_memory::DISABLED);
    }
    let (turns, cursor) = {
        let Ok(conn) = state.db.lock() else {
            return db_lock_error(crate::messages::auto_memory::LOCK_POISONED.into());
        };
        let mut stmt = match conn.prepare(
            "SELECT role, content FROM agent_messages
             WHERE task_id = ?1 AND role IN ('user', 'assistant') ORDER BY id ASC",
        ) {
            Ok(stmt) => stmt,
            Err(error) => {
                return DigestResult::failed(
                    crate::messages::auto_memory::read_conversation_failed(error),
                );
            }
        };
        let rows = match stmt.query_map(params![task_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) {
            Ok(rows) => rows,
            Err(error) => {
                return DigestResult::failed(
                    crate::messages::auto_memory::read_conversation_failed(error),
                );
            }
        };
        let messages: Vec<(String, String)> = match rows.collect::<rusqlite::Result<Vec<_>>>() {
            Ok(messages) => messages,
            Err(error) => {
                return DigestResult::failed(
                    crate::messages::auto_memory::read_conversation_failed(error),
                );
            }
        };
        let cursor: i64 = conn
            .query_row(
                "SELECT processed_turns FROM auto_memory_cursors WHERE task_id = ?1",
                params![task_id],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or(0);
        (turns_from_messages(&messages), cursor.max(0) as usize)
    };
    if turns.is_empty() {
        return DigestResult::skipped(crate::messages::auto_memory::NOTHING_TO_DIGEST);
    }
    let cursor = cursor.min(turns.len());
    if cursor >= turns.len() {
        return DigestResult::skipped(crate::messages::auto_memory::NO_NEW_TURNS);
    }
    let end = turns
        .len()
        .min(cursor.saturating_add(config.max_turns as usize));
    let slice = &turns[cursor..end];
    let (transcript, rendered_count) = render_turns(slice);
    if transcript.trim().is_empty() || rendered_count == 0 {
        return DigestResult::skipped(crate::messages::auto_memory::NO_NEW_TURNS);
    }
    let next_cursor = cursor + rendered_count;

    {
        let Ok(conn) = state.db.lock() else {
            return db_lock_error(crate::messages::auto_memory::LOCK_POISONED.into());
        };
        let ts = Utc::now().to_rfc3339();
        if let Err(error) = conn.execute(
            "INSERT INTO memory_archive(task_id, turns, transcript, archived_at) VALUES (?1, ?2, ?3, ?4)",
            params![task_id, rendered_count as i64, transcript, ts],
        ) {
            let message = crate::messages::auto_memory::archive_write_failed(error);
            let _ = record_status(&conn, None, &message);
            return DigestResult::failed(message);
        }
    }

    let (chat_config, key) = {
        let Ok(conn) = state.db.lock() else {
            return db_lock_error(crate::messages::auto_memory::LOCK_POISONED.into());
        };
        let chat = match get_config_row(&conn) {
            Ok(config) => config,
            Err(error) => {
                let message = crate::messages::auto_memory::read_model_config_failed(error);
                let _ = record_status(&conn, None, &message);
                return DigestResult::failed(message);
            }
        };
        (chat, get_api_key())
    };
    let Some(key) = key else {
        let message = crate::messages::auto_memory::MISSING_API_KEY.to_string();
        if let Ok(conn) = state.db.lock() {
            let _ = record_status(&conn, None, &message);
        }
        return DigestResult::failed(message);
    };
    let model = if config.distill_model.trim().is_empty() {
        chat_config.chat_model.trim().to_string()
    } else {
        config.distill_model.trim().to_string()
    };
    if chat_config.base_url.trim().is_empty() || model.is_empty() {
        let message = crate::messages::auto_memory::NO_DISTILL_MODEL.to_string();
        if let Ok(conn) = state.db.lock() {
            let _ = record_status(&conn, None, &message);
        }
        return DigestResult::failed(message);
    }
    let mut distill_config = chat_config.clone();
    distill_config.chat_model = model;
    let outcome = match distill_transcript(&distill_config, &key, &transcript).await {
        Ok(outcome) => outcome,
        Err(error) => {
            let message = crate::messages::auto_memory::failed(error);
            if let Ok(conn) = state.db.lock() {
                let _ = record_status(&conn, None, &message);
            }
            return DigestResult::failed(message);
        }
    };
    if !outcome.worth {
        let message = crate::messages::auto_memory::NO_WORTHY_CONTENT.to_string();
        if let Ok(conn) = state.db.lock() {
            if let Err(error) = record_status(&conn, Some((task_id, next_cursor)), &message) {
                return DigestResult::failed(crate::messages::auto_memory::save_progress_failed(
                    error,
                ));
            }
        } else {
            return db_lock_error(crate::messages::auto_memory::LOCK_POISONED.into());
        }
        return DigestResult {
            ok: true,
            skipped: false,
            title: None,
            message,
        };
    }
    let ingest = {
        let Ok(conn) = state.db.lock() else {
            return db_lock_error(crate::messages::auto_memory::LOCK_POISONED.into());
        };
        match apply_distill_success(&conn, task_id, next_cursor, &outcome) {
            Ok(result) => result,
            Err(error) => {
                let message = crate::messages::auto_memory::write_memory_failed(error);
                let _ = record_status(&conn, None, &message);
                return DigestResult::failed(message);
            }
        }
    };
    DigestResult {
        ok: true,
        skipped: false,
        title: Some(ingest.title),
        message: ingest.message,
    }
}

/// Cancel any armed timer for a conversation before a new model run starts.
pub fn begin_activity(app: &AppHandle, task_id: &str) {
    let state = app.state::<AppState>();
    state.auto_memory.cancel(task_id);
}

/// Arm the idle timer after a conversation activity. The newest token wins,
/// so stale timers are cheap no-ops.
pub fn touch(app: &AppHandle, task_id: &str) {
    if task_id.trim().is_empty() {
        return;
    }
    let state = app.state::<AppState>();
    let config = match state.db.lock() {
        Ok(conn) => read_config(&conn).unwrap_or_default(),
        Err(_) => return,
    };
    let runtime = state.auto_memory.clone();
    if !config.enabled {
        runtime.clear_pending();
        return;
    }
    let token = runtime.schedule(task_id.to_string());
    let idle = Duration::from_secs(config.idle_minutes as u64 * 60);
    let app = app.clone();
    let task_id = task_id.to_string();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(idle).await;
        if runtime.is_current(&task_id, token) {
            let _ = digest_task(&app, &task_id).await;
        }
    });
}

fn status_for(state: &AppState, conn: &Connection) -> Result<AutoMemoryStatus, String> {
    let config = read_config(conn)?;
    let record = read_status_record(conn)?;
    let chat = get_config_row(conn)?;
    let model = if config.distill_model.trim().is_empty() {
        chat.chat_model.trim().to_string()
    } else {
        config.distill_model.trim().to_string()
    };
    let archive_count: i64 = conn
        .query_row("SELECT count(*) FROM memory_archive", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    let distill_ready =
        get_api_key().is_some() && !chat.base_url.trim().is_empty() && !model.is_empty();
    Ok(AutoMemoryStatus {
        enabled: config.enabled,
        idle_minutes: config.idle_minutes,
        max_turns: config.max_turns,
        distill_model: config.distill_model,
        current_chat_model: chat.chat_model,
        distill_ready,
        last_run_at: record.last_run_at,
        last_result: record.last_result,
        pending_sessions: state.auto_memory.pending_count(),
        archive_count,
    })
}

#[tauri::command]
pub fn get_auto_memory_status(
    state: tauri::State<'_, AppState>,
) -> Result<AutoMemoryStatus, String> {
    let conn = state
        .db
        .lock()
        .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
    status_for(&state, &conn)
}

#[tauri::command]
pub fn save_auto_memory_config(
    state: tauri::State<'_, AppState>,
    input: AutoMemoryConfigInput,
) -> Result<AutoMemoryStatus, String> {
    let saved = {
        let conn = state
            .db
            .lock()
            .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
        let current = read_config(&conn)?;
        let next = AutoMemoryConfig {
            enabled: input.enabled,
            idle_minutes: input.idle_minutes.unwrap_or(current.idle_minutes),
            max_turns: input.max_turns.unwrap_or(current.max_turns),
            distill_model: input.distill_model.unwrap_or(current.distill_model),
        }
        .normalized();
        write_config(&conn, &next)?;
        next
    };
    if !saved.enabled {
        state.auto_memory.clear_pending();
    }
    let conn = state
        .db
        .lock()
        .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
    status_for(&state, &conn)
}

#[tauri::command]
pub async fn run_auto_memory_now(app: AppHandle) -> Result<AutoMemoryRunReport, String> {
    let config = {
        let state = app.state::<AppState>();
        let conn = state
            .db
            .lock()
            .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
        read_config(&conn)?
    };
    if !config.enabled {
        return Err(crate::messages::auto_memory::DISABLED_RUN.into());
    }
    let runtime = app.state::<AppState>().auto_memory.clone();
    let targets = runtime.take_pending(5);
    if targets.is_empty() {
        return Ok(AutoMemoryRunReport {
            ran: 0,
            failed: 0,
            message: Some(crate::messages::auto_memory::NO_PENDING_SESSION.into()),
            results: Vec::new(),
        });
    }
    let mut results = Vec::new();
    let mut ran = 0usize;
    let mut failed = 0usize;
    for task_id in targets {
        let result = digest_task(&app, &task_id).await;
        if result.ok && !result.skipped {
            ran += 1;
        }
        if !result.ok {
            failed += 1;
        }
        results.push(AutoMemoryRunItem {
            task_id,
            ok: result.ok,
            title: result.title,
            message: result.message,
        });
    }
    Ok(AutoMemoryRunReport {
        ran,
        failed,
        message: None,
        results,
    })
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
    fn config_defaults_off_and_clamps_values() {
        let c = conn();
        let default = read_config(&c).unwrap();
        assert!(!default.enabled);
        assert_eq!(default.idle_minutes, 30);
        assert_eq!(default.max_turns, 40);

        write_config(
            &c,
            &AutoMemoryConfig {
                enabled: true,
                idle_minutes: 0,
                max_turns: 999,
                distill_model: "  deepseek-chat  ".into(),
            }
            .normalized(),
        )
        .unwrap();
        let saved = read_config(&c).unwrap();
        assert!(saved.enabled);
        assert_eq!(saved.idle_minutes, 1);
        assert_eq!(saved.max_turns, 200);
        assert_eq!(saved.distill_model, "deepseek-chat");
    }

    #[test]
    fn turns_group_user_and_assistant_and_ignore_tool_output() {
        let rows = vec![
            ("user".into(), "第一问".into()),
            ("assistant".into(), "工具调用前的思考".into()),
            ("tool".into(), "工具输出不应进入蒸馏".into()),
            ("assistant".into(), "第一答".into()),
            ("user".into(), "第二问".into()),
            ("assistant".into(), "".into()),
        ];
        let turns = turns_from_messages(&rows);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].user, "第一问");
        assert_eq!(turns[0].assistant, vec!["工具调用前的思考", "第一答"]);
        assert_eq!(turns[1].user, "第二问");
        assert!(turns[1].assistant.is_empty());
        let (rendered, count) = render_turns(&turns);
        assert_eq!(count, 2);
        assert!(rendered.contains("用户：第一问"));
        assert!(!rendered.contains("工具输出"));
        assert!(rendered.contains("\n\n用户：第二问"));
    }

    #[test]
    fn oversized_first_turn_keeps_tail_and_marks_truncation() {
        let rows = vec![("user".into(), "前文".repeat(15_000))];
        let turns = turns_from_messages(&rows);
        let (rendered, count) = render_turns(&turns);
        assert_eq!(count, 1);
        assert_eq!(rendered.chars().count(), MAX_TRANSCRIPT_CHARS);
        assert!(rendered.starts_with("（前文省略）\n"));
    }

    #[test]
    fn parses_json_even_when_fenced_or_wrapped_in_prose() {
        let parsed = parse_distill_output(
            "结果如下：\n```json\n{\"worth\":true,\"title\":\"偏好\",\"summary\":\"回答先给结论，含 } 这个字符\",\"keywords\":[\"回答\",\"偏好\"]}\n```\n完成",
        )
        .unwrap();
        assert!(parsed.worth);
        assert_eq!(parsed.title, "偏好");
        assert!(parsed.summary.contains('}'));
        assert_eq!(parsed.keywords, vec!["回答", "偏好"]);
        assert!(!parse_distill_output("{\"worth\":false}").unwrap().worth);
        assert!(
            !parse_distill_output("{\"worth\":true,\"title\":\"只有标题\"}")
                .unwrap()
                .worth
        );
        assert!(parse_distill_output("no json").is_err());
        assert!(parse_distill_output("").is_err());
    }

    #[test]
    fn distill_success_writes_one_auto_memory_and_derives_the_knowledge_file() {
        let c = conn();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("KNOWLEDGE.md");
        crate::knowledge::configure(&c, &path).unwrap();
        let outcome = DistillOutcome {
            worth: true,
            title: "项目偏好".into(),
            summary: "回答先给结论，再补充依据。".into(),
            keywords: vec!["回答".into(), "偏好".into()],
        };
        let first = apply_distill_success(&c, "task-a", 3, &outcome).unwrap();
        assert_eq!(first.message, "已记住：项目偏好");
        let (id, name, content, source): (String, String, String, String) = c
            .query_row(
                "SELECT id, name, content, source FROM memories LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(name, "项目偏好");
        assert_eq!(source, "auto");
        assert!(content.starts_with("回答先给结论"));
        assert!(content.contains("关键词：回答、偏好"));
        let file = std::fs::read_to_string(&path).unwrap();
        assert!(file.contains("## 项目偏好"));
        assert!(file.contains("回答先给结论"));
        assert!(file.contains(&id));

        let status = read_status_record(&c).unwrap();
        assert_eq!(status.last_result, "已记住：项目偏好");
        let cursor: i64 = c
            .query_row(
                "SELECT processed_turns FROM auto_memory_cursors WHERE task_id = 'task-a'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(cursor, 3);

        let again = apply_distill_success(&c, "task-a", 4, &outcome).unwrap();
        assert_eq!(again.message, "这段内容已经记住，没有重复保存");
        assert_eq!(
            read_status_record(&c).unwrap().last_result,
            "这段内容已经记住，没有重复保存"
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM memories", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            std::fs::read_to_string(&path)
                .unwrap()
                .matches("<!-- polaris-memory")
                .count(),
            1
        );
    }

    #[test]
    fn distill_transcript_calls_configured_model_and_parses_fenced_json() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut raw = Vec::new();
            let mut temp = [0u8; 4096];
            let mut header_end: Option<usize> = None;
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
                    let headers = String::from_utf8_lossy(&raw[..pos]);
                    for line in headers.lines() {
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
            let body = json!({
                "choices": [{
                    "message": {
                        "role": "assistant",
                        "content": "```json\n{\"worth\":true,\"title\":\"包管理偏好\",\"summary\":\"用户以后都用 pnpm。\",\"keywords\":[\"pnpm\",\"包管理\"]}\n```"
                    }
                }]
            })
            .to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
            request
        });
        let config = ModelConfig {
            base_url: format!("http://127.0.0.1:{port}/v1"),
            chat_model: "mock-distill-model".into(),
            reasoning_effort: "off".into(),
            api_format: "openai".into(),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let outcome = runtime
            .block_on(distill_transcript(
                &config,
                "test-key",
                "用户：以后都用 pnpm，不用 npm。",
            ))
            .unwrap();
        let request = server.join().unwrap();
        assert_eq!(outcome.title, "包管理偏好");
        assert!(outcome.worth);
        assert_eq!(outcome.keywords, vec!["pnpm", "包管理"]);
        assert!(request.contains("mock-distill-model"));
        assert!(request.contains("以后都用 pnpm"));
        assert!(request.contains("值得保留"));
    }
}
