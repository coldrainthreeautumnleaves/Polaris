use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

pub const SCHEMA_VERSION: i64 = 2;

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
            tool_calls_json TEXT,
            tool_call_id TEXT,
            name TEXT,
            model TEXT,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_agent_messages_task ON agent_messages(task_id, id);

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

        CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(content, tokenize='unicode61');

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

        CREATE VIRTUAL TABLE IF NOT EXISTS doc_chunks_fts USING fts5(content, tokenize='unicode61');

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
        "#,
    )?;
    ensure_column(
        conn,
        "agent_messages",
        "reasoning_content",
        "reasoning_content TEXT NOT NULL DEFAULT ''",
    )?;
    conn.execute(
        "INSERT INTO schema_meta(key, value) VALUES ('schema_version', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![SCHEMA_VERSION.to_string()],
    )?;
    Ok(())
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
}
