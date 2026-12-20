const APP_COMMANDS: &[&str] = &[
    "get_overview",
    "agent_send",
    "agent_decide_tool",
    "agent_cancel",
    "agent_pause",
    "agent_retry",
    "agent_get_state",
    "list_file_backups",
    "restore_file_backup",
    "list_capabilities",
    "update_capability",
    "create_capability",
    "delete_capability",
    "list_audit_log",
    "create_backup",
    "list_backups",
    "restore_backup",
    "list_memories",
    "create_memory",
    "update_memory",
    "delete_memory",
    "export_memories",
    "search_memories",
    "list_documents",
    "add_document",
    "delete_document",
    "search_knowledge",
    "embedding_status",
    "rebuild_embeddings",
    "get_model_config",
    "save_model_config",
    "clear_model_api_key",
    "list_tasks",
    "create_task",
    "update_task_status",
    "delete_task",
    "save_task_checkpoint",
    "list_task_checkpoints",
    "list_shells",
    "run_terminal_command",
    "cancel_terminal_command",
    "run_terminal_command_background",
    "list_background_terminal_tasks",
    "cancel_background_terminal_task",
];

fn main() {
    // Generate explicit allow/deny permissions for every application command.
    // The main-window capability lists only the allow-* identifiers it needs.
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(APP_COMMANDS));
    tauri_build::try_build(attributes).expect("failed to run tauri-build");
}
