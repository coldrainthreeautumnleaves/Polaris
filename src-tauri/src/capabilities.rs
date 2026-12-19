use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: String,
    pub risk: String,
    pub permissions: Vec<String>,
    pub available: bool,
}

/// Capability list for the current development slice.
///
/// Only capabilities that actually have a working backend entry point are
/// shown. More entries (model chat, MCP, Skill, ...) are added when their
/// implementations land in later versions.
pub fn current_capabilities() -> Vec<CapabilityView> {
    vec![
        CapabilityView {
            id: "terminal.exec".into(),
            name: "终端执行".into(),
            description: "通过系统级 ConPTY 运行 PowerShell / PowerShell 7 / cmd 命令".into(),
            kind: "builtin".into(),
            risk: "L2".into(),
            permissions: vec!["shell.exec".into()],
            available: true,
        },
        CapabilityView {
            id: "memory.manage".into(),
            name: "长期记忆".into(),
            description: "查看、添加、修改、删除和搜索本地长期记忆".into(),
            kind: "builtin".into(),
            risk: "L1".into(),
            permissions: vec!["memory.read".into(), "memory.write".into()],
            available: true,
        },
        CapabilityView {
            id: "knowledge.search".into(),
            name: "知识库".into(),
            description: "导入资料、切块、全文检索并带出处引用".into(),
            kind: "builtin".into(),
            risk: "L1".into(),
            permissions: vec!["knowledge.read".into(), "knowledge.write".into()],
            available: true,
        },
        CapabilityView {
            id: "task.checkpoint".into(),
            name: "任务检查点".into(),
            description: "保存与列出当前任务的状态快照，用于恢复".into(),
            kind: "builtin".into(),
            risk: "L1".into(),
            permissions: vec!["task.read".into(), "task.write".into()],
            available: true,
        },
        CapabilityView {
            id: "model.chat".into(),
            name: "模型对话与工具调用".into(),
            description: "OpenAI 兼容 BYOK 对话；模型可请求终端工具，每次执行必须经用户批准".into(),
            kind: "builtin".into(),
            risk: "L2".into(),
            permissions: vec![
                "model.network".into(),
                "model.chat".into(),
                "approval.required".into(),
            ],
            available: true,
        },
    ]
}

#[tauri::command]
pub fn list_capabilities() -> Vec<CapabilityView> {
    current_capabilities()
}
