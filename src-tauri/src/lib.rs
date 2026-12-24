mod agent;
mod audit;
mod backup;
mod capabilities;
mod db;
mod embeddings;
mod knowledge;
mod memory;
mod partner;
mod pet;
mod reminders;
mod settings;
mod tasks;
mod terminal;

use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use tauri::{Manager, State};

pub struct AppState {
    pub db: Mutex<Connection>,
    pub db_path: PathBuf,
    pub cancellations: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub pauses: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub terminal_cancellations: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub background_terminals: Mutex<HashMap<String, Arc<terminal::BackgroundTerminalHandle>>>,
    pub interactive_terminal: Mutex<Option<terminal::InteractiveTerminalSession>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppOverview {
    version: String,
    db_path: String,
    memory_count: i64,
    document_count: i64,
    task_count: i64,
    default_cwd: String,
}

#[tauri::command]
fn get_overview(state: State<'_, AppState>) -> Result<AppOverview, String> {
    let conn = state
        .db
        .lock()
        .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())?;
    let count = |sql: &str| -> Result<i64, String> {
        conn.query_row(sql, [], |row| row.get(0))
            .map_err(|e| e.to_string())
    };
    let default_cwd = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    Ok(AppOverview {
        version: env!("CARGO_PKG_VERSION").to_string(),
        db_path: state.db_path.to_string_lossy().into_owned(),
        memory_count: count("SELECT count(*) FROM memories WHERE status = 'active'")?,
        document_count: count("SELECT count(*) FROM documents")?,
        task_count: count("SELECT count(*) FROM tasks")?,
        default_cwd,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .on_permission_request(|_, kind| match kind {
            tauri::webview::PermissionKind::Microphone
            | tauri::webview::PermissionKind::Notifications => {
                tauri::webview::PermissionResponse::Allow
            }
            _ => tauri::webview::PermissionResponse::Default,
        })
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let db_path = data_dir.join("agent.db");
            let conn = db::open_database(&db_path)?;
            if let Err(error) = capabilities::ensure_registry(&conn) {
                return Err(std::io::Error::other(error).into());
            }
            app.manage(AppState {
                db: Mutex::new(conn),
                db_path,
                cancellations: Mutex::new(HashMap::new()),
                pauses: Mutex::new(HashMap::new()),
                terminal_cancellations: Mutex::new(HashMap::new()),
                background_terminals: Mutex::new(HashMap::new()),
                interactive_terminal: Mutex::new(None),
            });
            if let Err(error) = pet::restore_on_startup(app.handle()) {
                eprintln!("{error}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_overview,
            agent::agent_send,
            agent::agent_decide_tool,
            agent::agent_cancel,
            agent::agent_pause,
            agent::agent_retry,
            agent::agent_get_state,
            agent::list_file_backups,
            agent::restore_file_backup,
            agent::list_agent_runs,
            agent::export_diagnostics,
            capabilities::list_capabilities,
            capabilities::update_capability,
            capabilities::create_capability,
            capabilities::delete_capability,
            audit::list_audit_log,
            audit::export_audit_log,
            backup::create_backup,
            backup::list_backups,
            backup::restore_backup,
            memory::list_memories,
            memory::create_memory,
            memory::update_memory,
            memory::delete_memory,
            memory::export_memories,
            partner::get_partner_profile,
            partner::save_partner_profile,
            reminders::list_reminders,
            reminders::create_reminder,
            reminders::delete_reminder,
            reminders::ack_reminder,
            embeddings::search_memories,
            knowledge::list_documents,
            knowledge::add_document,
            knowledge::delete_document,
            embeddings::search_knowledge,
            embeddings::embedding_status,
            embeddings::rebuild_embeddings,
            settings::get_model_config,
            settings::save_model_config,
            settings::clear_model_api_key,
            settings::test_model_provider,
            pet::pet_get_state,
            pet::pet_set_visible,
            pet::pet_set_size,
            pet::pet_save_position,
            pet::pet_walk_step,
            pet::pet_drag_start,
            pet::pet_drag_state,
            pet::pet_cancel_fall,
            pet::pet_start_fall,
            pet::pet_set_click_through,
            pet::pet_set_move_frequency,
            pet::pet_set_skin,
            pet::pet_set_dialogue,
            tasks::list_tasks,
            tasks::create_task,
            tasks::update_task_status,
            tasks::delete_task,
            tasks::save_task_checkpoint,
            tasks::list_task_checkpoints,
            terminal::list_shells,
            terminal::run_terminal_command,
            terminal::cancel_terminal_command,
            terminal::run_terminal_command_background,
            terminal::list_background_terminal_tasks,
            terminal::cancel_background_terminal_task,
            terminal::clear_finished_background_terminal_tasks,
            terminal::start_interactive_terminal,
            terminal::write_interactive_terminal,
            terminal::resize_interactive_terminal,
            terminal::close_interactive_terminal,
        ])
        .run(tauri::generate_context!())
        .expect("error while running desk agent platform");
}
