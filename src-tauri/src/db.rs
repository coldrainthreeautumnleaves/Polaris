use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

pub const SCHEMA_VERSION: i64 = 8;

/// Open the local SQLite database and apply the schema.
///
/// The data lives under the app data directory; tests pass a temporary path or
/// an in-memory connection to `init_schema` directly.
pub fn open_database(path: &Path) -> Result<Connection, Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
    let has_schema_meta: i64 = conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_meta'",
        [],
        |row| row.get(0),
    )?;
    let mut pre_migration_backup: Option<String> = None;
    if has_schema_meta > 0 {
        let current_version: Option<String> = conn
            .query_row(
                "SELECT value FROM schema_meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let current_version = current_version
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0);
        if current_version < SCHEMA_VERSION {
            let directory = crate::backup::backup_dir(path);
            let backup =
                crate::backup::create_backup_to(&conn, &directory, "agent-before-migration")
                    .map_err(|error| {
                        std::io::Error::other(format!("迁移前备份失败，已停止迁移：{error}"))
                    })?;
            pre_migration_backup = Some(backup.file_name);
        }
    }
    if let Err(error) = init_schema(&conn) {
        let backup_note = pre_migration_backup
            .as_deref()
            .map(|name| format!("；迁移前备份：{name}"))
            .unwrap_or_default();
        return Err(
            std::io::Error::other(format!("schema 初始化/迁移失败{backup_note}：{error}")).into(),
        );
    }
    if let Some(file_name) = pre_migration_backup {
        conn.execute(
            "INSERT OR REPLACE INTO schema_meta(key, value) VALUES ('last_migration_backup', ?1)",
            params![file_name],
        )?;
    }
    Ok(conn)
}

/// Initial schema for v1.0 development.
///
/// `memories_fts` / `doc_chunks_fts` are content-synced FTS5 tables. The
/// triggers keep the FTS index in step with the normal tables, so code paths
/// only need to write the ordinary rows.
pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS schema_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        INSERT OR IGNORE INTO schema_meta(key, value) VALUES ('schema_version', '1');

        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS capabilities (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            kind TEXT NOT NULL DEFAULT 'builtin',
            source TEXT NOT NULL DEFAULT 'builtin',
            risk TEXT NOT NULL DEFAULT 'L1',
            permissions_json TEXT NOT NULL DEFAULT '[]',
            input_schema_json TEXT NOT NULL DEFAULT '{}',
            config_json TEXT NOT NULL DEFAULT '{}',
            enabled INTEGER NOT NULL DEFAULT 1,
            builtin INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS tasks (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'active',
            working_dir TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS task_checkpoints (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
            seq INTEGER NOT NULL,
            state_json TEXT NOT NULL,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
            role TEXT NOT NULL,
            content TEXT NOT NULL,
            created_at TEXT NOT NULL,
            model TEXT,
            token_usage_json TEXT
        );

        CREATE TABLE IF NOT EXISTS agent_messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
            role TEXT NOT NULL,
            content TEXT NOT NULL,
            reasoning_content TEXT NOT NULL DEFAULT '',
            attachments_json TEXT NOT NULL DEFAULT '[]',
            tool_calls_json TEXT,
            tool_call_id TEXT,
            name TEXT,
            model TEXT,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_agent_messages_task ON agent_messages(task_id, id);

        CREATE TABLE IF NOT EXISTS agent_runs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
            trace_id TEXT NOT NULL,
            model TEXT NOT NULL DEFAULT '',
            started_at TEXT NOT NULL,
            finished_at TEXT,
            status TEXT NOT NULL DEFAULT 'running',
            estimated_tokens INTEGER NOT NULL DEFAULT 0,
            message_count INTEGER NOT NULL DEFAULT 0,
            tools_json TEXT NOT NULL DEFAULT '[]',
            error TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_agent_runs_task ON agent_runs(task_id, id);

        CREATE TABLE IF NOT EXISTS file_backups (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            task_id TEXT,
            workspace_dir TEXT NOT NULL,
            relative_path TEXT NOT NULL,
            previous_existed INTEGER NOT NULL DEFAULT 0,
            previous_content BLOB,
            previous_size INTEGER NOT NULL DEFAULT 0,
            written_sha256 TEXT NOT NULL,
            created_at TEXT NOT NULL,
            restored_at TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_file_backups_created ON file_backups(id DESC);

        CREATE TABLE IF NOT EXISTS pending_tool_calls (
            task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
            call_id TEXT NOT NULL,
            name TEXT NOT NULL,
            arguments TEXT NOT NULL,
            created_at TEXT NOT NULL,
            PRIMARY KEY (task_id, call_id)
        );

        CREATE TABLE IF NOT EXISTS memories (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL DEFAULT 'fact',
            scope TEXT NOT NULL DEFAULT 'global',
            content TEXT NOT NULL,
            source_type TEXT NOT NULL DEFAULT 'explicit',
            source_id TEXT,
            importance REAL NOT NULL DEFAULT 0.5,
            confidence REAL NOT NULL DEFAULT 1.0,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            expires_at TEXT,
            status TEXT NOT NULL DEFAULT 'active',
            supersedes_id TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_memories_status ON memories(status);

        CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(content, tokenize='trigram');

        DROP TRIGGER IF EXISTS memories_ai;
        DROP TRIGGER IF EXISTS memories_ad;
        DROP TRIGGER IF EXISTS memories_au;
        CREATE TRIGGER IF NOT EXISTS memories_ai AFTER INSERT ON memories BEGIN
            INSERT INTO memories_fts(rowid, content) VALUES (new.rowid, new.content);
        END;
        CREATE TRIGGER IF NOT EXISTS memories_ad AFTER DELETE ON memories BEGIN
            DELETE FROM memories_fts WHERE rowid = old.rowid;
        END;
        CREATE TRIGGER IF NOT EXISTS memories_au AFTER UPDATE OF content ON memories BEGIN
            DELETE FROM memories_fts WHERE rowid = old.rowid;
            INSERT INTO memories_fts(rowid, content) VALUES (new.rowid, new.content);
        END;

        CREATE TABLE IF NOT EXISTS documents (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            source_path TEXT,
            content_hash TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS doc_chunks (
            id TEXT PRIMARY KEY,
            document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
            ord INTEGER NOT NULL,
            content TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_doc_chunks_document ON doc_chunks(document_id);

        CREATE VIRTUAL TABLE IF NOT EXISTS doc_chunks_fts USING fts5(content, tokenize='trigram');

        DROP TRIGGER IF EXISTS doc_chunks_ai;
        DROP TRIGGER IF EXISTS doc_chunks_ad;
        DROP TRIGGER IF EXISTS doc_chunks_au;
        CREATE TRIGGER IF NOT EXISTS doc_chunks_ai AFTER INSERT ON doc_chunks BEGIN
            INSERT INTO doc_chunks_fts(rowid, content) VALUES (new.rowid, new.content);
        END;
        CREATE TRIGGER IF NOT EXISTS doc_chunks_ad AFTER DELETE ON doc_chunks BEGIN
            DELETE FROM doc_chunks_fts WHERE rowid = old.rowid;
        END;
        CREATE TRIGGER IF NOT EXISTS doc_chunks_au AFTER UPDATE OF content ON doc_chunks BEGIN
            DELETE FROM doc_chunks_fts WHERE rowid = old.rowid;
            INSERT INTO doc_chunks_fts(rowid, content) VALUES (new.rowid, new.content);
        END;

        CREATE TABLE IF NOT EXISTS audit_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ts TEXT NOT NULL,
            task_id TEXT,
            actor TEXT NOT NULL,
            action TEXT NOT NULL,
            risk TEXT,
            decision TEXT,
            detail TEXT
        );
        CREATE TRIGGER IF NOT EXISTS audit_log_no_update BEFORE UPDATE ON audit_log BEGIN
            SELECT RAISE(ABORT, 'audit_log is append-only');
        END;
        CREATE TRIGGER IF NOT EXISTS audit_log_no_delete BEFORE DELETE ON audit_log BEGIN
            SELECT RAISE(ABORT, 'audit_log is append-only');
        END;

        CREATE TABLE IF NOT EXISTS memory_embeddings (
            memory_id TEXT PRIMARY KEY REFERENCES memories(id) ON DELETE CASCADE,
            model TEXT NOT NULL,
            dim INTEGER NOT NULL,
            vector BLOB NOT NULL,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS doc_chunk_embeddings (
            chunk_id TEXT PRIMARY KEY REFERENCES doc_chunks(id) ON DELETE CASCADE,
            model TEXT NOT NULL,
            dim INTEGER NOT NULL,
            vector BLOB NOT NULL,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS memory_archive (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            task_id TEXT NOT NULL,
            turns INTEGER NOT NULL DEFAULT 0,
            transcript TEXT NOT NULL,
            archived_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_memory_archive_task ON memory_archive(task_id, id);
        CREATE INDEX IF NOT EXISTS idx_memory_archive_at ON memory_archive(archived_at DESC);

        CREATE TABLE IF NOT EXISTS auto_memory_cursors (
            task_id TEXT PRIMARY KEY,
            processed_turns INTEGER NOT NULL DEFAULT 0,
            updated_at TEXT NOT NULL
        );
        "#,
    )?;
    ensure_column(
        conn,
        "agent_messages",
        "reasoning_content",
        "reasoning_content TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        conn,
        "agent_messages",
        "attachments_json",
        "attachments_json TEXT NOT NULL DEFAULT '[]'",
    )?;
    ensure_column(conn, "memories", "name", "name TEXT NOT NULL DEFAULT ''")?;
    ensure_column(
        conn,
        "memories",
        "enabled",
        "enabled INTEGER NOT NULL DEFAULT 1",
    )?;
    ensure_column(
        conn,
        "memories",
        "source",
        "source TEXT NOT NULL DEFAULT 'manual'",
    )?;
    ensure_column(
        conn,
        "memories",
        "sort_order",
        "sort_order INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "documents",
        "content",
        "content TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        conn,
        "documents",
        "source",
        "source TEXT NOT NULL DEFAULT 'manual'",
    )?;
    ensure_column(conn, "documents", "source_id", "source_id TEXT")?;
    ensure_column(
        conn,
        "documents",
        "keywords_json",
        "keywords_json TEXT NOT NULL DEFAULT '[]'",
    )?;
    ensure_fts_trigram(conn)?;
    backfill_memory_items(conn)?;
    backfill_document_content(conn)?;
    conn.execute(
        "INSERT INTO schema_meta(key, value) VALUES ('schema_version', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![SCHEMA_VERSION.to_string()],
    )?;
    Ok(())
}

fn backfill_memory_items(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
        UPDATE memories
        SET name = CASE
            WHEN length(trim(content)) > 24 THEN substr(trim(content), 1, 24) || '…'
            ELSE trim(content)
        END
        WHERE trim(name) = '';
        UPDATE memories SET sort_order = rowid WHERE sort_order = 0;
        "#,
    )
}

fn backfill_document_content(conn: &Connection) -> rusqlite::Result<()> {
    use sha2::{Digest, Sha256};
    let mut stmt = conn.prepare(
        "SELECT id, content FROM documents
         WHERE (trim(content) = '' OR content_hash IS NULL OR content_hash = '')
           AND EXISTS (SELECT 1 FROM doc_chunks c WHERE c.document_id = documents.id)",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    for (id, existing_content) in rows {
        let content = if existing_content.trim().is_empty() {
            let mut chunks_stmt =
                conn.prepare("SELECT content FROM doc_chunks WHERE document_id = ?1 ORDER BY ord")?;
            let chunks = chunks_stmt
                .query_map(params![id], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            chunks.join("\n\n")
        } else {
            existing_content
        };
        let hash: String = Sha256::digest(content.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        conn.execute(
            "UPDATE documents SET content = ?1, content_hash = ?2, keywords_json = COALESCE(keywords_json, '[]') WHERE id = ?3",
            params![content, hash, id],
        )?;
    }
    Ok(())
}

fn fts_table_uses_trigram(conn: &Connection, table: &str) -> rusqlite::Result<bool> {
    let sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
            params![table],
            |row| row.get(0),
        )
        .optional()?;
    Ok(sql
        .unwrap_or_default()
        .to_ascii_lowercase()
        .contains("trigram"))
}

/// Rebuild both content-synced FTS tables with the Chinese-friendly trigram
/// tokenizer. Existing databases created before the tokenizer benchmark used
/// unicode61; triggers are dropped first, contents are backfilled from the base
/// tables, and the whole rebuild runs in one transaction.
fn ensure_fts_trigram(conn: &Connection) -> rusqlite::Result<()> {
    let memories_ready = fts_table_uses_trigram(conn, "memories_fts")?;
    let chunks_ready = fts_table_uses_trigram(conn, "doc_chunks_fts")?;
    if memories_ready && chunks_ready {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    if !memories_ready {
        tx.execute_batch(
            r#"
            DROP TRIGGER IF EXISTS memories_ai;
            DROP TRIGGER IF EXISTS memories_ad;
            DROP TRIGGER IF EXISTS memories_au;
            DROP TABLE IF EXISTS memories_fts;
            CREATE VIRTUAL TABLE memories_fts USING fts5(content, tokenize='trigram');
            INSERT INTO memories_fts(rowid, content) SELECT rowid, content FROM memories;
            CREATE TRIGGER memories_ai AFTER INSERT ON memories BEGIN
                INSERT INTO memories_fts(rowid, content) VALUES (new.rowid, new.content);
            END;
            CREATE TRIGGER memories_ad AFTER DELETE ON memories BEGIN
                DELETE FROM memories_fts WHERE rowid = old.rowid;
            END;
            CREATE TRIGGER memories_au AFTER UPDATE OF content ON memories BEGIN
                DELETE FROM memories_fts WHERE rowid = old.rowid;
                INSERT INTO memories_fts(rowid, content) VALUES (new.rowid, new.content);
            END;
            "#,
        )?;
    }
    if !chunks_ready {
        tx.execute_batch(
            r#"
            DROP TRIGGER IF EXISTS doc_chunks_ai;
            DROP TRIGGER IF EXISTS doc_chunks_ad;
            DROP TRIGGER IF EXISTS doc_chunks_au;
            DROP TABLE IF EXISTS doc_chunks_fts;
            CREATE VIRTUAL TABLE doc_chunks_fts USING fts5(content, tokenize='trigram');
            INSERT INTO doc_chunks_fts(rowid, content) SELECT rowid, content FROM doc_chunks;
            CREATE TRIGGER doc_chunks_ai AFTER INSERT ON doc_chunks BEGIN
                INSERT INTO doc_chunks_fts(rowid, content) VALUES (new.rowid, new.content);
            END;
            CREATE TRIGGER doc_chunks_ad AFTER DELETE ON doc_chunks BEGIN
                DELETE FROM doc_chunks_fts WHERE rowid = old.rowid;
            END;
            CREATE TRIGGER doc_chunks_au AFTER UPDATE OF content ON doc_chunks BEGIN
                DELETE FROM doc_chunks_fts WHERE rowid = old.rowid;
                INSERT INTO doc_chunks_fts(rowid, content) VALUES (new.rowid, new.content);
            END;
            "#,
        )?;
    }
    tx.commit()
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let mut found = false;
    for name in rows {
        if name? == column {
            found = true;
        }
    }
    if !found {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {definition}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn schema_creates_core_tables() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('memories','documents','tasks')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 3);
    }

    #[test]
    fn migration_adds_reasoning_content_to_existing_agent_messages() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE agent_messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                task_id TEXT NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                tool_calls_json TEXT,
                tool_call_id TEXT,
                name TEXT,
                model TEXT,
                created_at TEXT NOT NULL
            );",
        )
        .unwrap();
        init_schema(&conn).unwrap();
        let has_column: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('agent_messages') WHERE name = 'reasoning_content'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(has_column, 1);
    }

    #[test]
    fn open_database_backs_up_before_schema_migration() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.db");
        {
            let conn = Connection::open(&path).unwrap();
            init_schema(&conn).unwrap();
            conn.execute(
                "UPDATE schema_meta SET value = '1' WHERE key = 'schema_version'",
                [],
            )
            .unwrap();
        }

        let conn = open_database(&path).unwrap();
        let version: String = conn
            .query_row(
                "SELECT value FROM schema_meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION.to_string());

        let backup_name: String = conn
            .query_row(
                "SELECT value FROM schema_meta WHERE key = 'last_migration_backup'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(backup_name.starts_with("agent-before-migration-"));
        let backup = Connection::open(dir.path().join("backups").join(&backup_name)).unwrap();
        let old_version: String = backup
            .query_row(
                "SELECT value FROM schema_meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(old_version, "1");

        let reopened = open_database(&path).unwrap();
        let backups = std::fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with("agent-before-migration-") && name.ends_with(".db")
            })
            .count();
        assert_eq!(backups, 1);
        drop(reopened);
    }

    #[test]
    fn fresh_database_does_not_get_migration_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.db");
        let _conn = open_database(&path).unwrap();
        assert!(!dir.path().join("backups").exists());
    }

    #[test]
    fn init_schema_rebuilds_unicode61_indexes_as_trigram() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        conn.execute(
            "INSERT INTO memories(id, kind, scope, content, source_type, importance, confidence, created_at, updated_at, status)
             VALUES ('m1', 'fact', 'global', '借用检查器保证内存安全', 'explicit', 0.5, 1.0, 'now', 'now', 'active')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO documents(id, title, created_at, updated_at) VALUES ('d1', 'Rust 笔记', 'now', 'now')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO doc_chunks(id, document_id, ord, content, created_at)
             VALUES ('c1', 'd1', 0, '借用检查器保证内存安全', 'now')",
            [],
        )
        .unwrap();
        let query = "\"借用检查器\"";
        let count_memories = |conn: &Connection| -> i64 {
            conn.query_row(
                "SELECT count(*) FROM memories_fts WHERE memories_fts MATCH ?1",
                [query],
                |row| row.get(0),
            )
            .unwrap()
        };
        let count_chunks = |conn: &Connection| -> i64 {
            conn.query_row(
                "SELECT count(*) FROM doc_chunks_fts WHERE doc_chunks_fts MATCH ?1",
                [query],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert_eq!(count_memories(&conn), 1);
        assert_eq!(count_chunks(&conn), 1);

        conn.execute_batch(
            r#"
            DROP TRIGGER memories_ai;
            DROP TRIGGER memories_ad;
            DROP TRIGGER memories_au;
            DROP TABLE memories_fts;
            CREATE VIRTUAL TABLE memories_fts USING fts5(content, tokenize='unicode61');
            INSERT INTO memories_fts(rowid, content) SELECT rowid, content FROM memories;
            CREATE TRIGGER memories_ai AFTER INSERT ON memories BEGIN
                INSERT INTO memories_fts(rowid, content) VALUES (new.rowid, new.content);
            END;
            CREATE TRIGGER memories_ad AFTER DELETE ON memories BEGIN
                DELETE FROM memories_fts WHERE rowid = old.rowid;
            END;
            CREATE TRIGGER memories_au AFTER UPDATE OF content ON memories BEGIN
                DELETE FROM memories_fts WHERE rowid = old.rowid;
                INSERT INTO memories_fts(rowid, content) VALUES (new.rowid, new.content);
            END;
            DROP TRIGGER doc_chunks_ai;
            DROP TRIGGER doc_chunks_ad;
            DROP TRIGGER doc_chunks_au;
            DROP TABLE doc_chunks_fts;
            CREATE VIRTUAL TABLE doc_chunks_fts USING fts5(content, tokenize='unicode61');
            INSERT INTO doc_chunks_fts(rowid, content) SELECT rowid, content FROM doc_chunks;
            CREATE TRIGGER doc_chunks_ai AFTER INSERT ON doc_chunks BEGIN
                INSERT INTO doc_chunks_fts(rowid, content) VALUES (new.rowid, new.content);
            END;
            CREATE TRIGGER doc_chunks_ad AFTER DELETE ON doc_chunks BEGIN
                DELETE FROM doc_chunks_fts WHERE rowid = old.rowid;
            END;
            CREATE TRIGGER doc_chunks_au AFTER UPDATE OF content ON doc_chunks BEGIN
                DELETE FROM doc_chunks_fts WHERE rowid = old.rowid;
                INSERT INTO doc_chunks_fts(rowid, content) VALUES (new.rowid, new.content);
            END;
            "#,
        )
        .unwrap();
        assert_eq!(count_memories(&conn), 0);
        assert_eq!(count_chunks(&conn), 0);

        init_schema(&conn).unwrap();
        let memory_sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'memories_fts'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let chunk_sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'doc_chunks_fts'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(memory_sql.contains("trigram"));
        assert!(chunk_sql.contains("trigram"));
        assert_eq!(count_memories(&conn), 1);
        assert_eq!(count_chunks(&conn), 1);
    }

    #[test]
    fn schema_v8_backfills_memory_names_and_document_text() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let long = "长期保留的记忆内容".repeat(5);
        conn.execute(
            "INSERT INTO memories(id, content, created_at, updated_at) VALUES ('m1', ?1, 'now', 'now')",
            params![long],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO documents(id, title, created_at, updated_at) VALUES ('d1', '旧文档', 'now', 'now')",
            [],
        )
        .unwrap();
        conn.execute_batch(
            "INSERT INTO doc_chunks(id, document_id, ord, content, created_at) VALUES ('c1', 'd1', 0, '第一段。', 'now');
             INSERT INTO doc_chunks(id, document_id, ord, content, created_at) VALUES ('c2', 'd1', 1, '第二段。', 'now');",
        )
        .unwrap();
        init_schema(&conn).unwrap();

        let (name, enabled, source): (String, i64, String) = conn
            .query_row(
                "SELECT name, enabled, source FROM memories WHERE id = 'm1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(name.chars().count(), 25);
        assert!(name.ends_with('…'));
        assert_eq!(enabled, 1, "legacy active memories stay enabled");
        assert_eq!(source, "manual");

        let (content, hash): (String, String) = conn
            .query_row(
                "SELECT content, content_hash FROM documents WHERE id = 'd1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(content, "第一段。\n\n第二段。");
        assert_eq!(hash.len(), 64);
        for table in [
            "memory_archive",
            "auto_memory_cursors",
            "doc_chunk_embeddings",
        ] {
            let exists: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    params![table],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(exists, 1, "{table} should exist");
        }
    }
}
