use crate::AppState;
use crate::audit::append_audit;
use crate::messages::capabilities as caps;
use crate::settings::{get_api_key, get_config_row};
use crate::terminal::resolve_shell_program;
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: String,
    pub source: String,
    pub risk: String,
    pub permissions: Vec<String>,
    pub input_schema: Value,
    pub config: Value,
    pub enabled: bool,
    pub builtin: bool,
    pub runtime_available: bool,
    pub health: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct CapabilityRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: String,
    pub source: String,
    pub risk: String,
    pub permissions: Vec<String>,
    pub input_schema: Value,
    pub config: Value,
    pub enabled: bool,
    pub builtin: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityPatch {
    pub name: Option<String>,
    pub description: Option<String>,
    pub risk: Option<String>,
    pub permissions: Option<Vec<String>>,
    pub input_schema: Option<Value>,
    pub config: Option<Value>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityInput {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub risk: Option<String>,
    pub permissions: Option<Vec<String>>,
    pub input_schema: Option<Value>,
    pub config: Option<Value>,
    pub enabled: Option<bool>,
}

struct Seed {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    risk: &'static str,
    permissions: &'static [&'static str],
    input_schema: Value,
    config: Value,
}

fn seeds() -> Vec<Seed> {
    vec![
        Seed {
            id: "terminal.exec",
            name: caps::TERMINAL_NAME,
            description: caps::TERMINAL_DESCRIPTION,
            risk: "L2",
            permissions: &["shell.exec"],
            input_schema: json!({
                "type": "object",
                "properties": {
                    "command": {"type": "string"},
                    "shell": {"type": "string", "enum": ["powershell", "pwsh", "cmd", "wsl"]},
                    "distro": {"type": "string"},
                    "cwd": {"type": "string"}
                },
                "required": ["command"]
            }),
            config: json!({"timeoutMs": 120000, "maxOutputChars": 12000, "allowedPaths": []}),
        },
        Seed {
            id: "memory.manage",
            name: caps::MEMORY_NAME,
            description: caps::MEMORY_DESCRIPTION,
            risk: "L1",
            permissions: &["memory.read", "memory.write"],
            input_schema: json!({"type": "object"}),
            config: json!({"defaultImportance": 0.5}),
        },
        Seed {
            id: "filesystem.read",
            name: caps::FS_READ_NAME,
            description: caps::FS_READ_DESCRIPTION,
            risk: "L0",
            permissions: &["filesystem.read"],
            input_schema: json!({"type": "object"}),
            config: json!({"maxReadBytes": 524288, "searchLimit": 20}),
        },
        Seed {
            id: "filesystem.write",
            name: caps::FS_WRITE_NAME,
            description: caps::FS_WRITE_DESCRIPTION,
            risk: "L1",
            permissions: &["filesystem.write"],
            input_schema: json!({"type": "object"}),
            config: json!({"maxWriteChars": 500000}),
        },
        Seed {
            id: "task.checkpoint",
            name: caps::CHECKPOINT_NAME,
            description: caps::CHECKPOINT_DESCRIPTION,
            risk: "L1",
            permissions: &["task.read", "task.write"],
            input_schema: json!({"type": "object"}),
            config: json!({"maxCheckpoints": 50}),
        },
        Seed {
            id: "model.chat",
            name: caps::MODEL_NAME,
            description: caps::MODEL_DESCRIPTION,
            risk: "L2",
            permissions: &["model.network", "model.chat"],
            input_schema: json!({"type": "object"}),
            config: json!({
                "maxToolSteps": 12,
                "contextTokenBudget": 16000,
                "runTokenBudget": 80000,
                "timeLimitMs": 300000,
                "toolRepeatLimit": 3
            }),
        },
    ]
}

/// Seed the built-in entries if they do not exist yet. Existing rows (including
/// user edits to permissions / config / enabled) are left untouched.
pub fn ensure_registry(conn: &Connection) -> Result<(), String> {
    let ts = Utc::now().to_rfc3339();
    for seed in seeds() {
        conn.execute(
            "INSERT OR IGNORE INTO capabilities
             (id, name, description, kind, source, risk, permissions_json, input_schema_json,
              config_json, enabled, builtin, created_at, updated_at)
             VALUES (?1, ?2, ?3, 'builtin', 'builtin', ?4, ?5, ?6, ?7, 1, 1, ?8, ?8)",
            params![
                seed.id,
                seed.name,
                seed.description,
                seed.risk,
                serde_json::to_string(
                    &seed
                        .permissions
                        .iter()
                        .map(|value| value.to_string())
                        .collect::<Vec<_>>()
                )
                .map_err(|e| e.to_string())?,
                seed.input_schema.to_string(),
                seed.config.to_string(),
                ts
            ],
        )
        .map_err(|e| e.to_string())?;
    }
    // One-time terminology update for existing databases whose built-in entry
    // still has the previous default label (user-customized labels are kept).
    conn.execute(
        "UPDATE capabilities SET name = ?1, description = ?2, updated_at = ?3
         WHERE id = 'model.chat' AND builtin = 1 AND name = ?4",
        params![
            caps::MODEL_NAME,
            caps::MODEL_DESCRIPTION,
            ts,
            caps::LEGACY_MODEL_NAME
        ],
    )
    .map_err(|e| e.to_string())?;
    // The knowledge base is now derived from memories and has no independent
    // capability of its own.
    conn.execute(
        "DELETE FROM capabilities WHERE id = 'knowledge.search' AND builtin = 1",
        [],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn parse_permissions(raw: &str) -> Vec<String> {
    serde_json::from_str(raw).unwrap_or_default()
}

fn parse_json_object(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| json!({}))
}

fn record_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CapabilityRecord> {
    Ok(CapabilityRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        kind: row.get(3)?,
        source: row.get(4)?,
        risk: row.get(5)?,
        permissions: parse_permissions(&row.get::<_, String>(6)?),
        input_schema: parse_json_object(&row.get::<_, String>(7)?),
        config: parse_json_object(&row.get::<_, String>(8)?),
        enabled: row.get::<_, i64>(9)? != 0,
        builtin: row.get::<_, i64>(10)? != 0,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

fn get_record(conn: &Connection, id: &str) -> Result<Option<CapabilityRecord>, String> {
    conn.query_row(
        "SELECT id, name, description, kind, source, risk, permissions_json,
                input_schema_json, config_json, enabled, builtin, created_at, updated_at
         FROM capabilities WHERE id = ?1",
        params![id],
        record_from_row,
    )
    .optional()
    .map_err(|e| e.to_string())
}

fn list_records(conn: &Connection) -> Result<Vec<CapabilityRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, description, kind, source, risk, permissions_json,
                    input_schema_json, config_json, enabled, builtin, created_at, updated_at
             FROM capabilities ORDER BY builtin DESC, id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], record_from_row)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

fn valid_risk(risk: &str) -> bool {
    matches!(risk, "L0" | "L1" | "L2" | "L3" | "L4")
}

fn runtime_health(conn: &Connection, record: &CapabilityRecord) -> (bool, String) {
    if !record.enabled {
        return (false, "disabled".into());
    }
    if !record.builtin {
        return (false, "not_wired".into());
    }
    match record.id.as_str() {
        "terminal.exec" => {
            if resolve_shell_program("powershell").is_some()
                || resolve_shell_program("cmd").is_some()
            {
                (true, "ok".into())
            } else {
                (false, "no_shell".into())
            }
        }
        "model.chat" => match get_config_row(conn) {
            Ok(config) => {
                let ready = !config.base_url.trim().is_empty()
                    && !config.chat_model.trim().is_empty()
                    && get_api_key().is_some();
                if ready {
                    (true, "ok".into())
                } else {
                    (false, "unconfigured".into())
                }
            }
            Err(_) => (false, "error".into()),
        },
        "memory.manage" | "filesystem.read" | "filesystem.write" | "task.checkpoint" => {
            (true, "ok".into())
        }
        _ => (false, "not_wired".into()),
    }
}

fn view_from_record(conn: &Connection, record: &CapabilityRecord) -> CapabilityView {
    let (runtime_available, health) = runtime_health(conn, record);
    CapabilityView {
        id: record.id.clone(),
        name: record.name.clone(),
        description: record.description.clone(),
        kind: record.kind.clone(),
        source: record.source.clone(),
        risk: record.risk.clone(),
        permissions: record.permissions.clone(),
        input_schema: record.input_schema.clone(),
        config: record.config.clone(),
        enabled: record.enabled,
        builtin: record.builtin,
        runtime_available,
        health,
        created_at: record.created_at.clone(),
        updated_at: record.updated_at.clone(),
    }
}

fn list_views(conn: &Connection) -> Result<Vec<CapabilityView>, String> {
    ensure_registry(conn)?;
    Ok(list_records(conn)?
        .iter()
        .map(|record| view_from_record(conn, record))
        .collect())
}

fn update_record(
    conn: &Connection,
    id: &str,
    patch: &CapabilityPatch,
) -> Result<CapabilityRecord, String> {
    let mut record = get_record(conn, id)?.ok_or_else(|| caps::NOT_FOUND.to_string())?;
    if let Some(name) = &patch.name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(caps::NAME_EMPTY.into());
        }
        record.name = trimmed.to_string();
    }
    if let Some(description) = &patch.description {
        record.description = description.trim().to_string();
    }
    if let Some(risk) = &patch.risk {
        if !valid_risk(risk) {
            return Err(caps::INVALID_RISK.into());
        }
        record.risk = risk.clone();
    }
    if let Some(permissions) = &patch.permissions {
        record.permissions = permissions
            .iter()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(|value| value.to_string())
            .collect();
    }
    if let Some(input_schema) = &patch.input_schema {
        if !input_schema.is_object() {
            return Err(caps::INPUT_SCHEMA_NOT_OBJECT.into());
        }
        record.input_schema = input_schema.clone();
    }
    if let Some(config) = &patch.config {
        if !config.is_object() {
            return Err(caps::CONFIG_NOT_OBJECT.into());
        }
        record.config = config.clone();
    }
    if let Some(enabled) = patch.enabled {
        record.enabled = enabled;
    }
    record.updated_at = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE capabilities SET name = ?1, description = ?2, risk = ?3, permissions_json = ?4,
            input_schema_json = ?5, config_json = ?6, enabled = ?7, updated_at = ?8
         WHERE id = ?9",
        params![
            record.name,
            record.description,
            record.risk,
            serde_json::to_string(&record.permissions).map_err(|e| e.to_string())?,
            record.input_schema.to_string(),
            record.config.to_string(),
            if record.enabled { 1i64 } else { 0i64 },
            record.updated_at,
            record.id
        ],
    )
    .map_err(|e| e.to_string())?;
    append_audit(
        conn,
        None,
        "user",
        "capability.update",
        Some(&record.risk),
        Some("allowed"),
        Some(&json!({
            "id": record.id,
            "enabled": record.enabled,
            "permissions": record.permissions
        })),
    )?;
    Ok(record)
}

fn create_record(conn: &Connection, input: &CapabilityInput) -> Result<CapabilityRecord, String> {
    let id = input.id.trim();
    let valid_id = (2..=64).contains(&id.len())
        && id.chars().all(|ch| {
            ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | '-')
        })
        && id
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit());
    if !valid_id {
        return Err(caps::INVALID_ID.into());
    }
    if get_record(conn, id)?.is_some() {
        return Err(caps::id_exists(id));
    }
    let name = input.name.trim();
    if name.is_empty() {
        return Err(caps::NAME_EMPTY.into());
    }
    let risk = input.risk.clone().unwrap_or_else(|| "L1".into());
    if !valid_risk(&risk) {
        return Err(caps::INVALID_RISK.into());
    }
    let input_schema = input
        .input_schema
        .clone()
        .unwrap_or_else(|| json!({"type": "object"}));
    if !input_schema.is_object() {
        return Err(caps::INPUT_SCHEMA_NOT_OBJECT.into());
    }
    let config = input.config.clone().unwrap_or_else(|| json!({}));
    if !config.is_object() {
        return Err(caps::CONFIG_NOT_OBJECT.into());
    }
    let permissions = input
        .permissions
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    let ts = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO capabilities
         (id, name, description, kind, source, risk, permissions_json, input_schema_json,
          config_json, enabled, builtin, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'custom', 'user', ?4, ?5, ?6, ?7, ?8, 0, ?9, ?9)",
        params![
            id,
            name,
            input.description.clone().unwrap_or_default().trim(),
            risk,
            serde_json::to_string(&permissions).map_err(|e| e.to_string())?,
            input_schema.to_string(),
            config.to_string(),
            if input.enabled.unwrap_or(true) {
                1i64
            } else {
                0i64
            },
            ts
        ],
    )
    .map_err(|e| e.to_string())?;
    append_audit(
        conn,
        None,
        "user",
        "capability.create",
        Some(&risk),
        Some("allowed"),
        Some(&json!({"id": id, "name": name})),
    )?;
    get_record(conn, id)?.ok_or_else(|| caps::READBACK_MISSING.into())
}

/// Returns whether a capability is enabled. Missing rows count as disabled.
pub fn capability_enabled(conn: &Connection, id: &str) -> Result<bool, String> {
    Ok(get_record(conn, id)?
        .map(|record| record.enabled)
        .unwrap_or(false))
}

pub fn capability_risk(conn: &Connection, id: &str) -> Option<String> {
    get_record(conn, id)
        .ok()
        .flatten()
        .map(|record| record.risk)
}

/// The capability registry is the single source of truth for tool access:
/// a tool may run only when its capability explicitly grants the required
/// permission.
pub fn capability_permits(conn: &Connection, id: &str, permission: &str) -> Result<bool, String> {
    Ok(get_record(conn, id)?
        .map(|record| record.permissions.iter().any(|value| value == permission))
        .unwrap_or(false))
}

pub fn capability_config(conn: &Connection, id: &str, key: &str) -> Option<Value> {
    get_record(conn, id)
        .ok()
        .flatten()
        .and_then(|record| record.config.get(key).cloned())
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
pub fn list_capabilities(state: tauri::State<'_, AppState>) -> Result<Vec<CapabilityView>, String> {
    let conn = lock_db(&state)?;
    list_views(&conn)
}

#[tauri::command]
pub fn update_capability(
    state: tauri::State<'_, AppState>,
    id: String,
    patch: CapabilityPatch,
) -> Result<CapabilityView, String> {
    let conn = lock_db(&state)?;
    ensure_registry(&conn)?;
    let record = update_record(&conn, &id, &patch)?;
    Ok(view_from_record(&conn, &record))
}

#[tauri::command]
pub fn create_capability(
    state: tauri::State<'_, AppState>,
    input: CapabilityInput,
) -> Result<CapabilityView, String> {
    let conn = lock_db(&state)?;
    ensure_registry(&conn)?;
    let record = create_record(&conn, &input)?;
    Ok(view_from_record(&conn, &record))
}

#[tauri::command]
pub fn delete_capability(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    let conn = lock_db(&state)?;
    let record = get_record(&conn, &id)?.ok_or_else(|| caps::NOT_FOUND.to_string())?;
    if record.builtin {
        return Err(caps::BUILTIN_CANNOT_DELETE.into());
    }
    let changed = conn
        .execute("DELETE FROM capabilities WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    if changed > 0 {
        append_audit(
            &conn,
            None,
            "user",
            "capability.delete",
            Some(&record.risk),
            Some("allowed"),
            Some(&json!({"id": record.id})),
        )?;
    }
    Ok(changed > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        ensure_registry(&conn).unwrap();
        conn
    }

    #[test]
    fn registry_seeds_builtins_and_allows_toggle() {
        let conn = conn();
        let views = list_views(&conn).unwrap();
        assert!(views.iter().any(|view| view.id == "terminal.exec"));
        assert!(views.iter().any(|view| view.id == "model.chat"));

        let record = update_record(
            &conn,
            "terminal.exec",
            &CapabilityPatch {
                enabled: Some(false),
                permissions: Some(vec!["shell.exec".into(), "shell.admin".into()]),
                config: Some(json!({"timeoutMs": 5000})),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!record.enabled);
        assert_eq!(record.permissions.len(), 2);
        assert!(!capability_enabled(&conn, "terminal.exec").unwrap());
        assert!(capability_permits(&conn, "terminal.exec", "shell.exec").unwrap());
        assert!(!capability_permits(&conn, "terminal.exec", "memory.read").unwrap());
        assert!(!capability_permits(&conn, "missing.capability", "shell.exec").unwrap());
        let audit = crate::audit::list_audit_rows(&conn, 10).unwrap();
        assert_eq!(audit[0].action, "capability.update");
    }

    #[test]
    fn custom_capability_is_not_reported_as_runtime_ready() {
        let conn = conn();
        let record = create_record(
            &conn,
            &CapabilityInput {
                id: "custom.demo".into(),
                name: "示例能力".into(),
                description: Some("仅登记".into()),
                risk: Some("L0".into()),
                permissions: Some(vec!["demo.read".into()]),
                input_schema: None,
                config: None,
                enabled: Some(true),
            },
        )
        .unwrap();
        let view = view_from_record(&conn, &record);
        assert!(!view.runtime_available);
        assert_eq!(view.health, "not_wired");
        assert!(
            create_record(
                &conn,
                &CapabilityInput {
                    id: "custom.demo".into(),
                    name: "重复".into(),
                    description: None,
                    risk: None,
                    permissions: None,
                    input_schema: None,
                    config: None,
                    enabled: None,
                }
            )
            .is_err()
        );
    }
}
