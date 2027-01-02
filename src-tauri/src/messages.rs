//! Centralized user-visible Chinese copy for backend errors, notices and tool
//! errors. Keeping these strings in one module lets future locale support swap
//! the catalog without touching business logic.
#![allow(dead_code)]

pub const CANCELLED: &str = "已取消";
pub const DB_LOCK_POISONED: &str = "数据库状态已损坏（锁被污染）";
pub const REDACTED_SECRET_MARKER: &str = "（已脱敏：原内容包含疑似凭据）";
pub const ERROR_DETAIL_REDACTED: &str = "（错误详情包含疑似敏感信息，已省略）";
pub const NO_VALID_CONTENT: &str = "服务商未返回有效内容";

pub fn http_client_create_failed(error: impl std::fmt::Display) -> String {
    format!("创建 HTTP 客户端失败：{error}")
}

pub fn provider_returned(status: impl std::fmt::Display, text: &str) -> String {
    format!("服务商接口返回 {status}：{text}")
}

pub fn terminal_task_failed(error: impl std::fmt::Display) -> String {
    format!("终端任务执行失败：{error}")
}

pub fn unknown_tool(name: &str) -> String {
    format!("未知工具：{name}")
}

pub const BASE_URL_NOT_CONFIGURED: &str = "尚未配置服务商 Base URL，请到「设置」配置。";
pub const API_KEY_NOT_CONFIGURED: &str = "尚未配置 API Key，请到「设置」保存。";

pub mod agent {
    pub const FILE_BACKUP_NOT_FOUND: &str = "文件备份不存在";
    pub const FILE_BACKUP_ALREADY_RESTORED: &str = "这次文件备份已经恢复过";
    pub const FILE_CHANGED_CANCEL_UNDO: &str =
        "文件在写入后已发生变化，已取消自动撤销；请手动处理当前文件。";
    pub const BACKUP_PREVIOUS_MISSING: &str = "备份中的原文件内容缺失，无法恢复";
    pub const DIAGNOSTICS_NOTE: &str = "仅包含运行元数据、估算 token、服务商返回的真实 token 用量、工具名与截断的错误摘要；不包含消息正文、工具参数、API 密钥或审计明细。";
    pub const ATTACHMENT_NAME_EMPTY: &str = "附件名称不能为空。";
    pub const ATTACHMENT_NAME_TOO_LONG: &str = "附件名称过长。";
    pub const TASK_NOT_FOUND: &str = "任务不存在";
    pub const MESSAGE_EMPTY: &str = "消息不能为空";
    pub const NEW_TASK_TITLE: &str = "新任务";
    pub const TASK_WORKSPACE_UNKNOWN: &str = "无法确定任务工作区";
    pub const PATH_EMPTY: &str = "路径不能为空";
    pub const PATH_INVALID: &str = "路径无效";
    pub const PATH_OUTSIDE_WORKSPACE: &str = "路径超出任务工作区，已拒绝";
    pub const TERMINAL_CWD_NOT_DIR: &str = "终端工作目录不是文件夹";
    pub const PARENT_PATH_LABEL: &str = "上级路径（..）";
    pub const PATH_NOT_DIR: &str = "路径不是目录";
    pub const MISSING_PATH_PARAM: &str = "缺少 path 参数";
    pub const PATH_NOT_FILE: &str = "路径不是文件";
    pub const FILE_TOO_LARGE: &str = "文件过大（最多 512 KB），请先搜索片段";
    pub const FILE_NOT_UTF8: &str = "文件不是 UTF-8 文本，暂不支持读取";
    pub const MISSING_QUERY_PARAM: &str = "缺少 query 参数";
    pub const PATH_NOT_EXIST: &str = "路径不存在";
    pub const FILE_CONTENT_TOO_LONG: &str = "文件内容过长（最多 500000 字）";
    pub const TARGET_PATH_IS_DIR: &str = "目标路径是目录";
    pub const TARGET_NOT_REGULAR_FILE: &str = "目标路径不是普通文件";
    pub const MISSING_SESSION_ID_PARAM: &str = "缺少 session_id 参数";
    pub const TERMINAL_SESSION_NOT_FOUND_OR_ENDED: &str = "终端会话不存在或已结束";
    pub const MISSING_CMD_PARAM: &str = "缺少 cmd 参数";
    pub const MISSING_COMMAND_PARAM: &str = "缺少 command 参数";
    pub const MISSING_CONTENT_PARAM: &str = "缺少 content 参数";
    pub const MEMORY_SECRET_REJECTED: &str =
        "内容疑似包含密码、密钥或令牌等敏感信息，已拒绝写入长期记忆。";
    pub const GOAL_PROGRESS_REQUIRED: &str = "goal 和 progress 不能为空";
    pub const TOOL_UNSUPPORTED_SYSTEM_NOTE: &str =
        "当前模型接口不支持工具调用；不要调用工具，直接用文字回答用户。";
    pub const ANTHROPIC_UNKNOWN_ERROR: &str = "未知错误";
    pub const MODEL_CHAT_DISABLED: &str = "服务商对话能力已在能力中心停用，请先启用。";
    pub const CHAT_MODEL_NOT_CONFIGURED: &str = "尚未配置对话服务标识，请到「设置」配置。";
    pub const MODEL_TOOLS_NOT_ACCEPTED: &str =
        "模型接口未接受工具调用，但回复中仍包含工具调用，已停止本次任务。";
    pub const AUTO_CHECKPOINT_REPLY_DONE: &str = "本轮回复完成";
    pub const WAITING_TOOL_APPROVAL: &str = "等待工具审批";
    pub const PENDING_NAMES_SEPARATOR: &str = "、";
    pub const TOOL_APPROVAL_NOT_FOUND: &str = "没有找到待审批的工具调用";
    pub const PENDING_TOOL_UNKNOWN: &str = "待审批工具未知，已拒绝。";
    pub const USER_DENIED_TOOL_CALL: &str = "用户拒绝了这次工具调用。";
    pub const CANCEL_STATE_CORRUPTED: &str = "取消状态已损坏";
    pub const PAUSE_STATE_CORRUPTED: &str = "暂停状态已损坏";
    pub const NO_RETRYABLE_USER_MESSAGE: &str = "没有可重试的用户消息";

    pub fn read_current_file_for_undo_failed(error: impl std::fmt::Display) -> String {
        format!("读取当前文件失败，已取消撤销：{error}")
    }
    pub fn restore_previous_file_failed(error: impl std::fmt::Display) -> String {
        format!("恢复原文件失败：{error}")
    }
    pub fn delete_new_file_failed(error: impl std::fmt::Display) -> String {
        format!("删除新建文件失败：{error}")
    }
    pub fn create_diagnostics_export_dir_failed(error: impl std::fmt::Display) -> String {
        format!("创建诊断导出目录失败：{error}")
    }
    pub fn write_diagnostics_package_failed(error: impl std::fmt::Display) -> String {
        format!("写入诊断包失败：{error}")
    }
    pub fn too_many_attachments(limit: usize) -> String {
        format!("一条消息最多添加 {limit} 个文件。")
    }
    pub fn attachment_too_large(name: &str, limit: usize) -> String {
        format!("附件「{name}」超过 {limit} 字符，无法添加。")
    }
    pub fn attachment_total_too_large(limit: usize) -> String {
        format!("附件总字符数不能超过 {limit}。")
    }
    pub fn file_title(name: &str) -> String {
        format!("文件：{name}")
    }
    pub fn task_workspace_missing(path: impl std::fmt::Display) -> String {
        format!("任务工作区不存在：{path}")
    }
    pub fn task_workspace_read_failed(error: impl std::fmt::Display) -> String {
        format!("无法读取任务工作区：{error}")
    }
    pub fn path_resolve_failed(error: impl std::fmt::Display) -> String {
        format!("无法解析路径：{error}")
    }
    pub fn directory_missing(error: impl std::fmt::Display) -> String {
        format!("目录不存在：{error}")
    }
    pub fn read_file_failed(error: impl std::fmt::Display) -> String {
        format!("读取文件失败：{error}")
    }
    pub fn original_file_too_large_for_backup(limit_mb: usize) -> String {
        format!("原文件超过 {limit_mb} MB 的备份上限，已拒绝覆盖，避免留下无法撤销的写入。")
    }
    pub fn read_original_file_cancel_write_failed(error: impl std::fmt::Display) -> String {
        format!("读取原文件失败，已取消写入：{error}")
    }
    pub fn write_cancelled_backup_failed(error: impl std::fmt::Display) -> String {
        format!("写入已取消：无法保存覆盖前备份（{error}）")
    }
    pub fn write_file_failed_with_backup(backup_id: i64, error: impl std::fmt::Display) -> String {
        format!("写入文件失败（覆盖前备份 #{backup_id} 已保留）：{error}")
    }
    pub fn create_tool_output_dir_failed(error: impl std::fmt::Display) -> String {
        format!("创建工具输出目录失败：{error}")
    }
    pub fn save_tool_output_failed(error: impl std::fmt::Display) -> String {
        format!("保存完整工具输出失败：{error}")
    }
    pub fn stream_not_json(error: impl std::fmt::Display) -> String {
        format!("流式响应不是 JSON：{error}")
    }
    pub fn provider_stream_error(error: impl std::fmt::Display) -> String {
        format!("服务商流式错误：{error}")
    }
    pub fn request_anthropic_failed(error: impl std::fmt::Display) -> String {
        format!("请求 Anthropic 接口失败：{error}")
    }
    pub fn anthropic_returned(status: impl std::fmt::Display, text: &str) -> String {
        format!("Anthropic 接口返回 {status}：{text}")
    }
    pub fn read_anthropic_stream_failed(error: impl std::fmt::Display) -> String {
        format!("读取 Anthropic 流式响应失败：{error}")
    }
    pub fn anthropic_error(error: impl std::fmt::Display) -> String {
        format!("Anthropic 错误：{error}")
    }
    pub fn gemini_error(error: impl std::fmt::Display) -> String {
        format!("Gemini 错误：{error}")
    }
    pub fn gemini_refused(reason: &str) -> String {
        format!("Gemini 拒绝请求：{reason}")
    }
    pub fn request_gemini_failed(error: impl std::fmt::Display) -> String {
        format!("请求 Gemini 接口失败：{error}")
    }
    pub fn gemini_returned(status: impl std::fmt::Display, text: &str) -> String {
        format!("Gemini 接口返回 {status}：{text}")
    }
    pub fn read_gemini_stream_failed(error: impl std::fmt::Display) -> String {
        format!("读取 Gemini 流式响应失败：{error}")
    }
    pub fn request_chat_failed(error: impl std::fmt::Display) -> String {
        format!("请求聊天接口失败：{error}")
    }
    pub fn read_stream_failed(error: impl std::fmt::Display) -> String {
        format!("读取流式响应失败：{error}")
    }
    pub fn provider_returned_error(error: impl std::fmt::Display) -> String {
        format!("服务商返回错误：{error}")
    }
    pub fn run_token_budget_exceeded(used: usize, limit: usize) -> String {
        format!("本次运行已超过 token 预算（估算 {used} / {limit} token），已停止。")
    }
    pub fn time_budget_exceeded(seconds: u64) -> String {
        format!("本次任务已超过时间预算（{seconds} 秒），已停止。")
    }
    pub fn tool_unsupported_error(detail: &str) -> String {
        format!("服务商接口不支持工具调用：{detail}")
    }
    pub fn max_tool_steps_exceeded(max_steps: i64) -> String {
        format!("工具调用步数超过上限（{max_steps} 步），已停止本次任务。")
    }
    pub fn repeated_tool_loop(repeat_limit: usize) -> String {
        format!("检测到重复的工具调用（连续 {repeat_limit} 次），已停止本次任务。")
    }
    pub fn capability_disabled(capability: &str) -> String {
        format!("能力 {capability} 已停用，请到能力中心启用。")
    }
    pub fn tool_no_permission_definition(name: &str) -> String {
        format!("工具 {name} 没有对应的权限定义，已阻止执行。")
    }
    pub fn capability_permission_missing(capability: &str, permission: &str) -> String {
        format!("能力 {capability} 缺少所需权限 {permission}，请到能力中心启用该权限。")
    }
    pub fn command_outside_workspace_blocked(outside: &str) -> String {
        format!(
            "命令包含任务工作区之外的路径：{outside}。已阻止执行；请改用工作区相对路径，或在「设置 → 能力 → 终端执行」参数 allowedPaths 中加入允许的目录。"
        )
    }
    pub fn waiting_approval(names: &str) -> String {
        format!("等待批准：{names}")
    }
    pub fn capability_disabled_for_approval(capability: &str) -> String {
        format!("能力 {capability} 已在能力中心停用，请先启用。")
    }
    pub fn tool_no_permission_definition_denied(name: &str) -> String {
        format!("工具 {name} 没有对应的权限定义，已拒绝。")
    }
    pub fn capability_permission_missing_approval(capability: &str, permission: &str) -> String {
        format!("能力 {capability} 缺少所需权限 {permission}，请到能力中心恢复后再批准。")
    }
    pub fn command_outside_workspace_reapprove(outside: &str) -> String {
        format!(
            "命令包含任务工作区之外的路径：{outside}。请在能力中心的 terminal.exec 参数 allowedPaths 中允许该目录后重新批准。"
        )
    }
}

pub mod audit {
    pub fn create_export_dir_failed(error: impl std::fmt::Display) -> String {
        format!("创建审计导出目录失败：{error}")
    }
    pub fn write_export_failed(error: impl std::fmt::Display) -> String {
        format!("写入审计导出失败：{error}")
    }
}

pub mod backup {
    pub const NOT_APP_BACKUP: &str = "该文件不是本应用的数据库备份（缺少核心表）";
    pub const INVALID_FILE_NAME: &str = "无效的备份文件名";
    pub const FILE_MISSING: &str = "备份文件不存在";
    pub fn read_info_failed(error: impl std::fmt::Display) -> String {
        format!("读取备份信息失败：{error}")
    }
    pub fn create_dir_failed(error: impl std::fmt::Display) -> String {
        format!("创建备份目录失败：{error}")
    }
    pub fn create_db_backup_failed(error: impl std::fmt::Display) -> String {
        format!("创建数据库备份失败：{error}")
    }
    pub fn open_file_failed(error: impl std::fmt::Display) -> String {
        format!("打开备份文件失败：{error}")
    }
    pub fn check_integrity_failed(error: impl std::fmt::Display) -> String {
        format!("无法检查备份完整性：{error}")
    }
    pub fn integrity_check_failed(integrity: &str) -> String {
        format!("备份完整性检查失败：{integrity}")
    }
    pub fn restore_failed(error: impl std::fmt::Display) -> String {
        format!("恢复备份失败：{error}")
    }
    pub fn reinit_schema_failed(error: impl std::fmt::Display) -> String {
        format!("恢复后初始化 schema 失败：{error}")
    }
}

pub mod capabilities {
    pub const TERMINAL_NAME: &str = "终端执行";
    pub const TERMINAL_DESCRIPTION: &str = "通过系统级 ConPTY 运行 PowerShell / PowerShell 7 / cmd 命令，或通过 wsl.exe 在 WSL 发行版中运行 bash 命令";
    pub const MEMORY_NAME: &str = "长期记忆";
    pub const MEMORY_DESCRIPTION: &str = "查看、添加、修改、删除和搜索本地长期记忆";
    pub const FS_READ_NAME: &str = "文件读取";
    pub const FS_READ_DESCRIPTION: &str = "列出、读取和搜索任务工作区内的文本文件";
    pub const FS_WRITE_NAME: &str = "工作区文件写入";
    pub const FS_WRITE_DESCRIPTION: &str = "在任务工作区内新建或覆盖文本文件（每次需用户批准）";
    pub const CHECKPOINT_NAME: &str = "任务检查点";
    pub const CHECKPOINT_DESCRIPTION: &str = "保存与列出当前任务的状态快照，用于恢复";
    pub const MODEL_NAME: &str = "服务商对话与工具调用";
    pub const MODEL_DESCRIPTION: &str =
        "OpenAI 兼容 BYOK 对话；Agent 可请求终端工具，每次执行必须经用户批准";
    pub const LEGACY_MODEL_NAME: &str = "模型对话与工具调用";
    pub const NOT_FOUND: &str = "能力不存在";
    pub const NAME_EMPTY: &str = "能力名称不能为空";
    pub const INVALID_RISK: &str = "风险等级必须是 L0 / L1 / L2 / L3 / L4";
    pub const INPUT_SCHEMA_NOT_OBJECT: &str = "inputSchema 必须是一个 JSON 对象";
    pub const CONFIG_NOT_OBJECT: &str = "能力参数 config 必须是一个 JSON 对象";
    pub const INVALID_ID: &str =
        "能力 id 需为 2–64 个字符，仅含小写字母、数字、点、下划线或连字符，且以小写字母/数字开头";
    pub const READBACK_MISSING: &str = "写入能力后未能读回";
    pub const BUILTIN_CANNOT_DELETE: &str = "内置能力不能删除，只能停用";
    pub fn id_exists(id: &str) -> String {
        format!("能力 id 已存在：{id}")
    }
}

pub mod db {
    pub fn migration_backup_failed(error: impl std::fmt::Display) -> String {
        format!("迁移前备份失败，已停止迁移：{error}")
    }
    pub fn migration_backup_note(name: &str) -> String {
        format!("；迁移前备份：{name}")
    }
    pub fn schema_init_failed(backup_note: &str, error: impl std::fmt::Display) -> String {
        format!("schema 初始化/迁移失败{backup_note}：{error}")
    }
}

pub mod kernel_terminal {
    pub const INPUT_STATE_CORRUPTED: &str = "终端会话输入状态已损坏";
    pub const SESSION_ENDED: &str = "终端会话已结束";
    pub const COMMAND_EMPTY: &str = "命令不能为空";
    pub const CONVERSATION_ID_EMPTY: &str = "对话 ID 不能为空";
    pub const SESSION_STATE_CORRUPTED: &str = "内核终端会话状态已损坏";
    pub const SESSION_BUSY: &str = "终端会话正在执行上一条命令，请先等待其结束";
    pub const POWERSHELL_NOT_FOUND: &str = "找不到 PowerShell（当前系统未安装或不在 PATH）";
    pub const COMMAND_SESSION_STATE_CORRUPTED: &str = "终端会话状态已损坏";
    pub const SESSION_NOT_FOUND_OR_ENDED: &str = "终端会话不存在或已结束";
    pub const CAPABILITY_DISABLED: &str = "终端执行能力已在能力中心停用";
    pub const CANCEL_STATE_CORRUPTED: &str = "终端取消状态已损坏";
    pub fn open_failed(error: impl std::fmt::Display) -> String {
        format!("打开内核终端失败：{error}")
    }
    pub fn start_process_failed(error: impl std::fmt::Display) -> String {
        format!("启动内核终端进程失败：{error}")
    }
    pub fn connect_output_failed(error: impl std::fmt::Display) -> String {
        format!("连接内核终端输出失败：{error}")
    }
    pub fn connect_input_failed(error: impl std::fmt::Display) -> String {
        format!("连接内核终端输入失败：{error}")
    }
}

pub mod memory {
    pub const CONTENT_EMPTY: &str = "记忆内容不能为空";
    pub const CONTENT_TOO_LONG: &str = "记忆内容过长（最多 20000 字）";
    pub const DEFAULT_NAME: &str = "记忆";
    pub const NAME_TOO_LONG: &str = "记忆名称太长（最多 200 字）";
    pub const READBACK_FAILED: &str = "写入记忆后未能读回";
    pub const NOT_FOUND: &str = "记忆不存在";
    pub const UPDATE_READBACK_FAILED: &str = "更新记忆后未能读回";
    pub fn create_export_dir_failed(error: impl std::fmt::Display) -> String {
        format!("创建导出目录失败：{error}")
    }
    pub fn write_export_file_failed(error: impl std::fmt::Display) -> String {
        format!("写入导出文件失败：{error}")
    }
}

pub mod partner {
    pub fn profile_too_long(max: usize, count: usize) -> String {
        format!("自定义提示词最多 {max} 个字符（当前 {count} 个）")
    }
}

pub mod reminders {
    pub const INVALID_TIME: &str = "提醒时间格式无效";
    pub const TEXT_EMPTY: &str = "提醒内容不能为空";
    pub const INVALID_REPEAT: &str = "提醒重复类型无效";
    pub const INVALID_CURRENT_TIME: &str = "当前时间格式无效";
    pub fn text_too_long(max: usize) -> String {
        format!("提醒内容最多 {max} 个字符")
    }
}

pub mod settings {
    pub const API_FORMAT_INVALID: &str = "对话接口类型只支持 openai / anthropic / gemini";
    pub const REASONING_EFFORT_INVALID: &str =
        "思考强度必须是 minimal / low / medium / high / max，或留空关闭";
    pub const BASE_URL_SCHEME_INVALID: &str = "对话接口 Base URL 必须以 http:// 或 https:// 开头";
    pub const CHAT_MODEL_REQUIRED: &str = "请填写对话服务标识";
    pub const BASE_URL_REQUIRED: &str = "请填写对话接口 Base URL";
    pub const MODEL_ID_REQUIRED: &str = "模型标识不能为空";
    pub const NO_MODELS_RETURNED: &str = "服务商没有返回可用模型";
    pub const BASE_URL_REQUIRED_FIRST: &str = "请先填写 Base URL";
    pub const BASE_URL_SCHEME_INVALID_FIRST: &str = "Base URL 必须以 http:// 或 https:// 开头";
    pub const MODEL_NAME_REQUIRED_FIRST: &str = "请先填写模型名";
    pub const UNKNOWN_TEST_TYPE: &str = "未知的测试类型";
    pub const NO_API_KEY_PROVIDED_OR_SAVED: &str = "还没有填写 API Key，也没有保存过 Key";
    pub const CONNECTION_TEST_TIMEOUT: &str = "连接测试超时（45 秒）";
    pub const EMPTY_PROVIDER_RESPONSE: &str = "接口返回成功，但没有文本内容";
    pub fn credential_manager_unavailable(error: impl std::fmt::Display) -> String {
        format!("Windows 凭据管理器不可用：{error}")
    }
    pub fn save_api_key_failed(error: impl std::fmt::Display) -> String {
        format!("保存 API Key 失败：{error}")
    }
    pub fn provider_config_corrupted(error: impl std::fmt::Display) -> String {
        format!("服务商配置损坏：{error}")
    }
    pub fn list_models_request_failed(error: impl std::fmt::Display) -> String {
        format!("请求模型列表失败：{error}")
    }
    pub fn parse_model_list_failed(error: impl std::fmt::Display) -> String {
        format!("解析模型列表失败：{error}")
    }
    pub fn connection_success_thinking_only(chars: usize) -> String {
        format!("连接成功：模型只返回了思考内容（{chars} 字符）")
    }
    pub fn connection_success_chars(chars: usize) -> String {
        format!("连接成功：模型返回了 {chars} 个字符")
    }
}

pub mod tasks {
    pub const TITLE_EMPTY: &str = "任务标题不能为空";
    pub const READBACK_MISSING: &str = "写入任务后未能读回";
    pub const INVALID_STATUS: &str = "任务状态必须是 active / paused / done / cancelled";
    pub const NOT_FOUND: &str = "任务不存在";
    pub const UPDATE_READBACK_MISSING: &str = "更新任务后未能读回";
}

pub mod terminal {
    pub const COMMAND_EMPTY: &str = "命令不能为空";
    pub const CAPABILITY_DISABLED: &str = "终端执行能力已在能力中心停用";
    pub const CANCEL_STATE_CORRUPTED: &str = "终端取消状态已损坏";
    pub const BACKGROUND_STATE_CORRUPTED: &str = "后台任务状态已损坏";
    pub const INTERACTIVE_STATE_CORRUPTED: &str = "交互式终端状态已损坏";
    pub const INTERACTIVE_NOT_RUNNING: &str = "交互式终端未运行";
    pub const INTERACTIVE_INPUT_CORRUPTED: &str = "终端输入状态已损坏";
    pub const INTERACTIVE_SESSION_ID_INVALID: &str = "终端会话 ID 无效";
    pub fn omitted_prefix(omitted: usize) -> String {
        format!("……前 {omitted} 个字符已省略")
    }
    pub fn unsupported_shell(shell: &str) -> String {
        format!("不支持的终端类型：{shell}")
    }
    pub fn shell_program_not_found(shell: &str) -> String {
        format!("找不到终端程序：{shell}（当前系统未安装或不在 PATH）")
    }
    pub fn cwd_missing(path: impl std::fmt::Display) -> String {
        format!("工作目录不存在：{path}")
    }
    pub fn open_conpty_failed(error: impl std::fmt::Display) -> String {
        format!("打开 ConPTY 失败：{error}")
    }
    pub fn start_process_failed(error: impl std::fmt::Display) -> String {
        format!("启动终端进程失败：{error}")
    }
    pub fn connect_output_failed(error: impl std::fmt::Display) -> String {
        format!("连接终端输出失败：{error}")
    }
    pub fn connect_input_failed(error: impl std::fmt::Display) -> String {
        format!("连接终端输入失败：{error}")
    }
    pub fn wait_process_failed(error: impl std::fmt::Display) -> String {
        format!("等待终端进程失败：{error}")
    }
    pub fn interactive_write_failed(error: impl std::fmt::Display) -> String {
        format!("写入终端失败：{error}")
    }
    pub fn interactive_flush_failed(error: impl std::fmt::Display) -> String {
        format!("刷新终端输入失败：{error}")
    }
    pub fn interactive_resize_failed(error: impl std::fmt::Display) -> String {
        format!("调整终端大小失败：{error}")
    }
}

pub mod wsl {
    pub const NOT_INSTALLED: &str = "未检测到 WSL 或无法读取发行版列表";
    pub const NO_DISTROS: &str = "WSL 尚未安装任何发行版，请先在终端执行 wsl --install 安装发行版";
    pub const STATUS_FAILED: &str = "查询 WSL 状态失败";
    pub fn unknown_distro(name: &str) -> String {
        format!("未找到 WSL 发行版：{name}")
    }
    pub fn list_failed(detail: &str) -> String {
        if detail.is_empty() {
            NOT_INSTALLED.to_string()
        } else {
            format!("无法读取 WSL 发行版列表：{detail}")
        }
    }
    pub fn launch_failed(error: impl std::fmt::Display) -> String {
        format!("启动 WSL 失败：{error}")
    }
}

pub mod auto_memory {
    pub const DISTILL_EMPTY: &str = "蒸馏返回空内容";
    pub const DISTILL_NO_JSON: &str = "蒸馏返回里没有可解析的 JSON";
    pub const DISTILL_TIMEOUT: &str = "蒸馏请求超时（120 秒）";
    pub const KEYWORDS_PREFIX: &str = "\n\n关键词：";
    pub const KEYWORD_SEPARATOR: &str = "、";
    pub const ALREADY_REMEMBERED: &str = "这段内容已经记住，没有重复保存";
    pub const SESSION_BUSY: &str = "这个会话正在整理中";
    pub const DISABLED: &str = "自动记忆是关的";
    pub const DISABLED_RUN: &str = "自动记忆是关的，先在页面上打开";
    pub const NO_PENDING_SESSION: &str = "当前没有正在计时的会话，聊几句之后再来。";
    pub const NOTHING_TO_DIGEST: &str = "这段对话还没有可整理的内容";
    pub const NO_NEW_TURNS: &str = "没有新增对话";
    pub const NO_WORTHY_CONTENT: &str = "这段对话没有值得长期保留的内容";
    pub const LOCK_POISONED: &str = "锁被污染";
    pub const MISSING_API_KEY: &str = "失败：尚未配置对话 API Key，无法调用蒸馏模型";
    pub const NO_DISTILL_MODEL: &str = "失败：还没有可用的蒸馏模型，请先配置对话模型或选择蒸馏模型";
    pub fn remembered(name: &str) -> String {
        format!("已记住：{name}")
    }
    pub fn failed(error: impl std::fmt::Display) -> String {
        format!("失败：{error}")
    }
    pub fn db_unavailable(error: &str) -> String {
        format!("失败：数据库不可用：{error}")
    }
    pub fn read_config_failed(error: impl std::fmt::Display) -> String {
        format!("失败：读取配置失败：{error}")
    }
    pub fn read_conversation_failed(error: impl std::fmt::Display) -> String {
        format!("失败：读取对话失败：{error}")
    }
    pub fn archive_write_failed(error: impl std::fmt::Display) -> String {
        format!("失败：原文归档写入失败：{error}")
    }
    pub fn read_model_config_failed(error: impl std::fmt::Display) -> String {
        format!("失败：读取模型配置失败：{error}")
    }
    pub fn save_progress_failed(error: impl std::fmt::Display) -> String {
        format!("失败：保存进度失败：{error}")
    }
    pub fn write_memory_failed(error: impl std::fmt::Display) -> String {
        format!("失败：写入记忆失败：{error}")
    }
}

pub mod knowledge {
    pub const FILE_HEADER: &str = "# 知识库\n\n> 本文件由 Polaris 的记忆自动生成；请通过「记忆」页面增删改，不要手动编辑本文件。\n";
    pub fn create_dir_failed(error: impl std::fmt::Display) -> String {
        format!("创建知识库目录失败：{error}")
    }
    pub fn write_temp_failed(error: impl std::fmt::Display) -> String {
        format!("写入知识库临时文件失败：{error}")
    }
    pub fn update_failed(first_error: impl std::fmt::Display) -> String {
        format!("更新知识库文件失败：{first_error}")
    }
}
