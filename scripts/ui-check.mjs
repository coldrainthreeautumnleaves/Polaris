import { chromium } from "playwright-core";
import fs from "node:fs/promises";
import path from "node:path";

const edge = process.env.EDGE_PATH ?? "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const outDir = process.env.UI_SHOT_DIR ?? path.join(process.cwd(), "ui-shots");
await fs.mkdir(outDir, { recursive: true });

const now = "2026-12-19T16:30:00+08:00";
const memories = [
  {
    id: "a1b2c3d4-0000-4000-8000-000000000001",
    name: "回答偏好",
    content: "回答时优先给出结论，再补充依据。",
    enabled: true,
    source: "manual",
    createdAt: now,
    updatedAt: now,
  },
  {
    id: "a1b2c3d4-0000-4000-8000-000000000002",
    name: "周报时间",
    content: "周报每周五下午提交。",
    enabled: false,
    source: "tool",
    createdAt: now,
    updatedAt: now,
  },
];

const documents = [
  {
    id: "doc-demo-1",
    title: "团队周报模板",
    bytes: 32,
    chunkCount: 2,
    indexed: 2,
    source: "manual",
    keywords: ["周报", "模板"],
    createdAt: now,
    updatedAt: now,
  },
];

const documentDetails = {
  "doc-demo-1": {
    id: "doc-demo-1",
    title: "团队周报模板",
    content: "本周完成：\n\n下周计划：",
    bytes: 32,
    chunks: [
      { seq: 0, text: "本周完成：", chars: 5 },
      { seq: 1, text: "下周计划：", chars: 5 },
    ],
    source: "manual",
    sourceId: null,
    keywords: ["周报", "模板"],
    createdAt: now,
    updatedAt: now,
  },
};

const capabilities = [
  {
    id: "terminal.exec",
    name: "终端执行",
    description: "通过系统级 ConPTY 运行 PowerShell / PowerShell 7 / cmd 命令",
    kind: "builtin",
    source: "builtin",
    risk: "L2",
    permissions: ["shell.exec"],
    inputSchema: {},
    config: { timeoutMs: 120000, maxOutputChars: 12000 },
    enabled: true,
    builtin: true,
    runtimeAvailable: true,
    health: "ok",
    createdAt: now,
    updatedAt: now,
  },
  {
    id: "model.chat",
    name: "模型对话与工具调用",
    description: "OpenAI 兼容 BYOK 对话；模型可请求终端工具，每次执行必须经用户批准",
    kind: "builtin",
    source: "builtin",
    risk: "L2",
    permissions: ["model.network", "model.chat"],
    inputSchema: {},
    config: { maxToolSteps: 12, contextTokenBudget: 16000 },
    enabled: true,
    builtin: true,
    runtimeAvailable: true,
    health: "ok",
    createdAt: now,
    updatedAt: now,
  },
  {
    id: "custom.demo",
    name: "示例登记能力",
    description: "只登记，尚未接线。",
    kind: "custom",
    source: "user",
    risk: "L1",
    permissions: ["demo.read"],
    inputSchema: {},
    config: {},
    enabled: true,
    builtin: false,
    runtimeAvailable: false,
    health: "not_wired",
    createdAt: now,
    updatedAt: now,
  },
];

function makeMocks(overrides = {}) {
  return {
    get_overview: {
      version: "0.1.0",
      dbPath: "C:\\Users\\demo\\AppData\\Roaming\\com.desktopagent.platform\\agent.db",
      memoryCount: memories.length,
      documentCount: 1,
      taskCount: 0,
      defaultCwd: "C:\\Users\\demo",
    },
    get_model_config: {
      baseUrl: "https://api.example.com/v1",
      embeddingBaseUrl: "https://embedding.example.com/v1",
      chatModel: "deepseek-chat",
      embeddingModel: "text-embedding-3-small",
      hasApiKey: true,
      hasEmbeddingApiKey: true,
      keyringAvailable: true,
      reasoningEffort: "high",
      apiFormat: "openai",
    },
    list_chat_models: [
      { id: "deepseek-chat", label: "DeepSeek Chat" },
      { id: "deepseek-reasoner", label: "DeepSeek Reasoner" },
    ],
    embedding_status: {
      configured: true,
      embeddingModel: "text-embedding-3-small",
      hasApiKey: true,
      docs: documents.length,
      docsIndexed: documents.length,
      docsMissing: 0,
      chunks: 2,
      indexed: 2,
      model: "text-embedding-3-small",
      dim: 1536,
      updatedAt: now,
      indexStale: false,
      autoIndexing: false,
      lastAutoIndexError: null,
    },
    get_auto_memory_status: {
      enabled: true,
      idleMinutes: 30,
      maxTurns: 40,
      distillModel: "",
      currentChatModel: "deepseek-chat",
      distillReady: true,
      lastRunAt: "2026-12-19T15:30:00+08:00",
      lastResult: "已整理 1 个会话，写入 1 条知识库摘要。",
      pendingSessions: 2,
      archiveCount: 3,
    },
    list_audit_log: [],
    list_backups: [
      { fileName: "agent-20261219-163000-123.db", createdAt: now, sizeBytes: 122880 },
    ],
    list_file_backups: [],
    list_agent_runs: [],
    list_background_terminal_tasks: [],
    list_tasks: [],
    list_memories: memories,
    list_documents: documents,
    documents_detail: documentDetails,
    add_document_index_note: "已写入向量索引。",
    update_document_index_note: "向量索引已更新。",
    list_capabilities: capabilities,
    list_shells: [
      { id: "powershell", label: "Windows PowerShell", available: true },
      { id: "cmd", label: "cmd", available: true },
      { id: "pwsh", label: "PowerShell 7", available: false },
    ],
    ...overrides,
  };
}

async function open(mocks, viewport = { width: 1280, height: 820 }, path = "/") {
  const browser = await chromium.launch({ executablePath: edge, headless: true });
  const page = await browser.newPage({ viewport });
  const errors = [];
  page.on("pageerror", (error) => errors.push(`pageerror: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(`console: ${message.text()}`);
  });
  await page.addInitScript((mockData) => {
    const callbacks = new Map();
    const eventListeners = new Map();
    let nextCallback = 1;
    let nextEvent = 1;
    const emitTauri = (event, payload) => {
      for (const [id, listener] of eventListeners) {
        if (listener.event === event) {
          const callback = callbacks.get(listener.handlerId);
          if (callback) callback({ event, id, payload });
        }
      }
    };
    let cancelFlag = false;
    let terminalCancelled = false;
    window.__uiCalls = [];
    const recordCall = (cmd, args = {}) => {
      window.__uiCalls.push({ cmd, args });
    };
    const chunkText = (text) => {
      const source = String(text ?? "");
      const chunks = [];
      for (let offset = 0; offset < source.length; offset += 500) {
        const piece = source.slice(offset, offset + 500);
        chunks.push({ seq: chunks.length, text: piece, chars: piece.length });
      }
      return chunks;
    };
    const ensureDocs = () => {
      if (!Array.isArray(window.__docs)) {
        window.__docs = (Array.isArray(mockData.list_documents) ? mockData.list_documents : []).map((item) => ({
          ...item,
          keywords: [...(item.keywords ?? [])],
        }));
      }
      if (!window.__docDetails) {
        window.__docDetails = {};
        for (const [id, detail] of Object.entries(mockData.documents_detail ?? {})) {
          window.__docDetails[id] = {
            ...detail,
            chunks: (detail.chunks ?? []).map((chunk) => ({ ...chunk })),
            keywords: [...(detail.keywords ?? [])],
          };
        }
      }
    };
    window.__speechTranscript = "这是语音测试";
    class MockSpeechRecognition {
      constructor() {
        this.lang = "";
        this.continuous = false;
        this.interimResults = false;
        this.onresult = null;
        this.onerror = null;
        this.onend = null;
      }
      start() {
        window.__speechStarted = Number(window.__speechStarted ?? 0) + 1;
        setTimeout(() => {
          this.onresult?.({
            resultIndex: 0,
            results: [{ isFinal: true, 0: { transcript: window.__speechTranscript } }],
          });
          this.onend?.();
        }, 20);
      }
      stop() { this.onend?.(); }
      abort() { this.onend?.(); }
    }
    window.SpeechRecognition = MockSpeechRecognition;
    window.webkitSpeechRecognition = MockSpeechRecognition;
    window.__notifications = [];
    try {
      Object.defineProperty(window, "Notification", {
        configurable: true,
        value: class MockNotification {
          static permission = "granted";
          static requestPermission = async () => "granted";
          constructor(title, options = {}) {
            window.__notifications.push({ title, body: String(options.body ?? "") });
          }
        },
      });
    } catch { /* keep the browser's Notification if it cannot be replaced */ }
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "main" } },
      transformCallback: (callback) => {
        const id = nextCallback++;
        callbacks.set(id, callback);
        return id;
      },
      unregisterCallback: (id) => {
        callbacks.delete(id);
      },
      invoke: async (cmd, args = {}) => {
        if (cmd === "plugin:event|listen") {
          const id = nextEvent++;
          eventListeners.set(id, { event: args.event, handlerId: args.handler });
          return id;
        }
        if (cmd === "plugin:event|unlisten") {
          eventListeners.delete(args.eventId);
          return null;
        }
        if (cmd === "agent_send") {
          const taskId = args.taskId ?? "stream-task";
          const streamId = `stream-${Date.now()}`;
          const nowIso = new Date().toISOString();
          const attachmentViews = (Array.isArray(args.attachments) ? args.attachments : []).map((item) => ({
            name: String(item?.name ?? ""),
            chars: Array.from(String(item?.content ?? "")).length,
          }));
          window.__lastAgentSend = {
            content: args.content,
            attachments: Array.isArray(args.attachments) ? args.attachments : [],
          };
          if (!args.taskId) {
            const titleSource = args.content && String(args.content).trim()
              ? String(args.content).split(/\r?\n/, 1)[0]
              : (attachmentViews[0]?.name ?? "新任务");
            const title = Array.from(titleSource).slice(0, 80).join("");
            mockData.list_tasks = [
              { id: taskId, title, status: "active", workingDir: null, createdAt: nowIso, updatedAt: nowIso },
              ...(Array.isArray(mockData.list_tasks) ? mockData.list_tasks : []),
            ];
          }
          const reasoning = "先确认用户想要流式输出，再把思考过程单独显示在回复上方。\n";
          const answer = "这是流式输出的正文，正在逐字显示。";
          const cancelledView = () => ({
            taskId,
            status: "cancelled",
            messages: [
              { id: 101, role: "user", content: args.content, reasoningContent: "", attachments: attachmentViews, toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
            ],
            pending: [],
            memoryReferences: [],
            knowledgeReferences: [],
          });
          cancelFlag = false;
          emitTauri("agent-stream", { taskId, streamId, kind: "start", delta: "" });
          await new Promise((resolve) => setTimeout(resolve, 120));
          if (cancelFlag) return cancelledView();
          emitTauri("agent-stream", { taskId, streamId, kind: "reasoning_delta", delta: reasoning });
          await new Promise((resolve) => setTimeout(resolve, 120));
          if (cancelFlag) return cancelledView();
          emitTauri("agent-stream", { taskId, streamId, kind: "content_delta", delta: "这是流式输出的正文，" });
          await new Promise((resolve) => setTimeout(resolve, 500));
          if (cancelFlag) return cancelledView();
          emitTauri("agent-stream", { taskId, streamId, kind: "content_delta", delta: "正在逐字显示。" });
          await new Promise((resolve) => setTimeout(resolve, 250));
          return {
            taskId,
            status: "completed",
            messages: [
              { id: 101, role: "user", content: args.content, reasoningContent: "", attachments: attachmentViews, toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
              { id: 102, role: "assistant", content: answer, reasoningContent: reasoning, attachments: [], toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
            ],
            pending: [],
            memoryReferences: [],
            knowledgeReferences: [],
          };
        }
        if (cmd === "agent_cancel") {
          cancelFlag = true;
          return true;
        }
        if (cmd === "plugin:updater|check") {
          return null;
        }
        if (cmd === "delete_task") {
          const list = Array.isArray(mockData.list_tasks) ? mockData.list_tasks : [];
          const index = list.findIndex((task) => task.id === args.id);
          if (index < 0) throw new Error("任务不存在");
          mockData.list_tasks = list.filter((task) => task.id !== args.id);
          if (mockData.agent_get_state?.taskId === args.id) mockData.agent_get_state = null;
          return true;
        }
        if (cmd === "restore_file_backup") {
          const list = Array.isArray(mockData.list_file_backups) ? mockData.list_file_backups : [];
          const row = list.find((item) => item.id === args.id);
          if (!row) throw new Error("文件备份不存在");
          row.restoredAt = new Date().toISOString();
          return {
            backupId: args.id,
            path: row.path,
            restoredExistingFile: row.previousExisted,
          };
        }
        if (cmd === "export_diagnostics") {
          const runs = Array.isArray(mockData.list_agent_runs) ? mockData.list_agent_runs : [];
          return {
            fileName: "diagnostics-test.json",
            path: "C:\\Users\\demo\\AppData\\Roaming\\com.desktopagent.platform\\exports\\diagnostics-test.json",
            runCount: runs.length,
            exportedAt: new Date().toISOString(),
          };
        }
        if (cmd === "export_audit_log") {
          const entries = Array.isArray(mockData.list_audit_log) ? mockData.list_audit_log : [];
          return {
            fileName: "audit-export-test.json",
            path: "C:\\Users\\demo\\AppData\\Roaming\\com.desktopagent.platform\\exports\\audit-export-test.json",
            entryCount: entries.length,
            redactedEntries: entries.length > 0 ? 1 : 0,
            exportedAt: new Date().toISOString(),
          };
        }
        if (cmd === "run_terminal_command") {
          terminalCancelled = false;
          const command = args.request?.command ?? "";
          if (command.includes("long task")) {
            for (let i = 0; i < 100; i += 1) {
              if (terminalCancelled) {
                return {
                  output: "partial output before cancel",
                  exitCode: null,
                  timedOut: false,
                  cancelled: true,
                  durationMs: (i + 1) * 50,
                };
              }
              await new Promise((resolve) => setTimeout(resolve, 50));
            }
          }
          return {
            output: `mock output: ${command}`,
            exitCode: 0,
            timedOut: false,
            cancelled: false,
            durationMs: 10,
          };
        }
        if (cmd === "cancel_terminal_command") {
          terminalCancelled = true;
          return true;
        }
        if (cmd === "run_terminal_command_background") {
          const request = args.request ?? {};
          const task = {
            id: `bg-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
            command: request.command ?? "",
            shell: request.shell ?? "powershell",
            cwd: request.cwd ?? "",
            status: "running",
            exitCode: null,
            timedOut: false,
            cancelled: false,
            output: "",
            outputTruncated: false,
            error: null,
            startedAt: new Date().toISOString(),
            finishedAt: null,
            durationMs: null,
          };
          mockData.list_background_terminal_tasks = [
            task,
            ...(Array.isArray(mockData.list_background_terminal_tasks) ? mockData.list_background_terminal_tasks : []),
          ];
          const isLong = task.command.includes("background long");
          setTimeout(
            () => {
              if (task.status !== "running") return;
              task.status = "completed";
              task.exitCode = 0;
              task.output = `background output: ${task.command}`;
              task.finishedAt = new Date().toISOString();
              task.durationMs = isLong ? 60000 : 60;
            },
            isLong ? 60000 : 80,
          );
          return { ...task };
        }
        if (cmd === "list_background_terminal_tasks") {
          const list = Array.isArray(mockData.list_background_terminal_tasks)
            ? mockData.list_background_terminal_tasks
            : [];
          return list.map((task) => ({ ...task }));
        }
        if (cmd === "cancel_background_terminal_task") {
          const list = Array.isArray(mockData.list_background_terminal_tasks)
            ? mockData.list_background_terminal_tasks
            : [];
          const task = list.find((item) => item.id === args.id);
          if (!task || task.status !== "running") return false;
          task.status = "cancelled";
          task.cancelled = true;
          task.exitCode = null;
          task.finishedAt = new Date().toISOString();
          task.durationMs = 100;
          return true;
        }
        if (cmd === "clear_finished_background_terminal_tasks") {
          const list = Array.isArray(mockData.list_background_terminal_tasks)
            ? mockData.list_background_terminal_tasks
            : [];
          const remaining = list.filter((task) => task.status === "running");
          mockData.list_background_terminal_tasks = remaining;
          return list.length - remaining.length;
        }
        if (cmd === "start_interactive_terminal") {
          window.__interactiveTerminalInputs = [];
          emitTauri("interactive-terminal-event", {
            sessionId: args.sessionId,
            kind: "output",
            data: Array.from(new TextEncoder().encode("Mock ConPTY ready\r\nPS> ")),
          });
          return {
            sessionId: args.sessionId,
            shell: args.shell ?? "powershell",
            cwd: args.cwd ?? "C:\\Users\\demo",
            pid: 4242,
          };
        }
        if (cmd === "write_interactive_terminal") {
          window.__interactiveTerminalInputs = [...(window.__interactiveTerminalInputs ?? []), args.data];
          emitTauri("interactive-terminal-event", {
            sessionId: args.sessionId,
            kind: "output",
            data: Array.from(new TextEncoder().encode(`\r\nmock-input:${JSON.stringify(args.data)}\r\nPS> `)),
          });
          return null;
        }
        if (cmd === "resize_interactive_terminal") return null;
        if (cmd === "close_interactive_terminal") return true;
        if (cmd === "save_model_config") {
          const input = args.input ?? {};
          const current = mockData.get_model_config ?? {};
          mockData.get_model_config = {
            ...current,
            baseUrl: input.baseUrl,
            embeddingBaseUrl: input.embeddingBaseUrl,
            chatModel: input.chatModel,
            embeddingModel: input.embeddingModel,
            hasApiKey: Boolean(current.hasApiKey || input.apiKey),
            hasEmbeddingApiKey: Boolean(current.hasEmbeddingApiKey || input.embeddingApiKey),
            reasoningEffort: input.reasoningEffort ?? current.reasoningEffort ?? "high",
            apiFormat: input.apiFormat ?? current.apiFormat ?? "openai",
          };
          return mockData.get_model_config;
        }
        if (cmd === "set_chat_preferences") {
          const current = mockData.get_model_config ?? {};
          mockData.get_model_config = {
            ...current,
            chatModel: args.model ?? current.chatModel,
            reasoningEffort: args.reasoningEffort !== null && args.reasoningEffort !== undefined
              ? args.reasoningEffort
              : current.reasoningEffort,
          };
          window.__chatPreferences = {
            chatModel: mockData.get_model_config.chatModel,
            reasoningEffort: mockData.get_model_config.reasoningEffort,
          };
          return mockData.get_model_config;
        }
        if (cmd === "test_model_provider") {
          window.__lastProviderTest = args.input;
          const kind = args.input?.kind ?? "chat";
          return {
            ok: true,
            kind,
            model: args.input?.model ?? "",
            latencyMs: kind === "embedding" ? 87 : 123,
            detail: kind === "embedding"
              ? "连接成功：返回向量维度 1536"
              : "连接成功：模型返回了 2 个字符",
          };
        }
        if (cmd === "list_memories") {
          if (!Array.isArray(window.__memories)) {
            window.__memories = (Array.isArray(mockData.list_memories) ? mockData.list_memories : []).map((item) => ({ ...item }));
          }
          return window.__memories.map((item) => ({ ...item }));
        }
        if (cmd === "create_memory") {
          if (!Array.isArray(window.__memories)) window.__memories = [];
          const input = args.input ?? {};
          const content = String(input.content ?? "").trim();
          if (!content) throw new Error("记忆内容不能为空");
          const chars = Array.from(content.split(/\s+/).join(" "));
          const fallbackName = chars.length > 24 ? `${chars.slice(0, 24).join("")}…` : chars.join("");
          const ts = new Date().toISOString();
          const memory = {
            id: `mem-${window.__memories.length + 1}`,
            name: String(input.name ?? "").trim() || fallbackName,
            content,
            enabled: true,
            source: "manual",
            createdAt: ts,
            updatedAt: ts,
          };
          window.__memories.push(memory);
          recordCall("create_memory", { input: { ...input } });
          return { ...memory };
        }
        if (cmd === "update_memory") {
          if (!Array.isArray(window.__memories)) window.__memories = [];
          recordCall("update_memory", args);
          const memory = window.__memories.find((item) => item.id === args.id);
          if (!memory) throw new Error("记忆不存在");
          const patch = args.patch ?? {};
          if (typeof patch.content === "string") {
            const content = patch.content.trim();
            if (!content) throw new Error("记忆内容不能为空");
            memory.content = content;
          }
          if (typeof patch.name === "string") {
            const chars = Array.from(memory.content.split(/\s+/).join(" "));
            const fallbackName = chars.length > 24 ? `${chars.slice(0, 24).join("")}…` : chars.join("");
            memory.name = patch.name.trim() || fallbackName;
          }
          if (typeof patch.enabled === "boolean") memory.enabled = patch.enabled;
          memory.updatedAt = new Date().toISOString();
          return { ...memory };
        }
        if (cmd === "delete_memory") {
          if (!Array.isArray(window.__memories)) window.__memories = [];
          recordCall("delete_memory", args);
          const before = window.__memories.length;
          window.__memories = window.__memories.filter((item) => item.id !== args.id);
          return window.__memories.length !== before;
        }
        if (cmd === "export_memories") {
          recordCall("export_memories", args);
          return "C:\\Users\\demo\\AppData\\Roaming\\com.desktopagent.platform\\exports\\memories-test.md";
        }
        if (cmd === "get_auto_memory_status") {
          if (!window.__autoMemory) window.__autoMemory = { ...(mockData.get_auto_memory_status ?? {}) };
          return { ...window.__autoMemory };
        }
        if (cmd === "save_auto_memory_config") {
          recordCall("save_auto_memory_config", args);
          if (!window.__autoMemory) window.__autoMemory = { ...(mockData.get_auto_memory_status ?? {}) };
          const input = args.input ?? {};
          const clamp = (value, min, max, fallback) => {
            const parsed = Number(value);
            if (!Number.isFinite(parsed)) return fallback;
            return Math.min(max, Math.max(min, Math.round(parsed)));
          };
          window.__autoMemory.enabled = Boolean(input.enabled);
          if (input.idleMinutes !== undefined) {
            window.__autoMemory.idleMinutes = clamp(input.idleMinutes, 1, 1440, window.__autoMemory.idleMinutes ?? 30);
          }
          if (input.maxTurns !== undefined) {
            window.__autoMemory.maxTurns = clamp(input.maxTurns, 1, 200, window.__autoMemory.maxTurns ?? 40);
          }
          if (input.distillModel !== undefined) {
            window.__autoMemory.distillModel = String(input.distillModel).trim();
          }
          const current = mockData.get_model_config ?? {};
          const resolved = window.__autoMemory.distillModel || String(current.chatModel ?? "");
          window.__autoMemory.currentChatModel = String(current.chatModel ?? "");
          window.__autoMemory.distillReady = Boolean(current.hasApiKey && String(current.baseUrl ?? "").trim() && resolved);
          return { ...window.__autoMemory };
        }
        if (cmd === "run_auto_memory_now") {
          recordCall("run_auto_memory_now", args);
          if (!window.__autoMemory) window.__autoMemory = { ...(mockData.get_auto_memory_status ?? {}) };
          if (!window.__autoMemory.enabled) throw new Error("自动记忆是关的，先在页面上打开");
          window.__autoMemory.lastRunAt = new Date().toISOString();
          window.__autoMemory.lastResult = "已整理 1 个会话，写入 1 条知识库摘要。";
          window.__autoMemory.pendingSessions = 1;
          window.__autoMemory.archiveCount = (window.__autoMemory.archiveCount ?? 0) + 1;
          return {
            ran: 1,
            failed: 0,
            message: "本次整理完成。",
            results: [{ taskId: "task-digest-1", ok: true, title: "周报整理", message: "已写入知识库《周报约定》" }],
          };
        }
        if (cmd === "list_documents") {
          ensureDocs();
          return window.__docs.map((item) => ({ ...item, keywords: [...(item.keywords ?? [])] }));
        }
        if (cmd === "get_document") {
          ensureDocs();
          const detail = window.__docDetails[args.id];
          if (!detail) throw new Error("没有这份文档（可能已经删了）");
          return { ...detail, chunks: detail.chunks.map((chunk) => ({ ...chunk })), keywords: [...(detail.keywords ?? [])] };
        }
        if (cmd === "add_document") {
          ensureDocs();
          recordCall("add_document", args);
          const input = args.input ?? {};
          const title = String(input.title ?? "").trim();
          const content = String(input.content ?? "");
          if (!title) throw new Error("标题不能为空");
          if (!content.trim()) throw new Error("正文不能为空");
          const duplicate = window.__docs.find((item) => item.title === title && window.__docDetails[item.id]?.content === content);
          if (duplicate) {
            window.__lastDocumentSave = { duplicate: true, indexNote: null };
            return { item: { ...duplicate, keywords: [...(duplicate.keywords ?? [])] }, duplicate: true, indexNote: null };
          }
          const chunks = chunkText(content);
          const bytes = new TextEncoder().encode(content).length;
          const ts = new Date().toISOString();
          const id = `doc-added-${window.__docs.length + 1}`;
          const indexed = mockData.embedding_status?.configured === false ? 0 : chunks.length;
          const summary = {
            id,
            title,
            bytes,
            chunkCount: chunks.length,
            indexed,
            source: "manual",
            keywords: [],
            createdAt: ts,
            updatedAt: ts,
          };
          window.__docs.push(summary);
          window.__docDetails[id] = {
            id,
            title,
            content,
            bytes,
            chunks,
            source: "manual",
            sourceId: null,
            keywords: [],
            createdAt: ts,
            updatedAt: ts,
          };
          const indexNote = String(mockData.add_document_index_note ?? "已写入向量索引。");
          window.__lastDocumentSave = { duplicate: false, indexNote };
          return { item: { ...summary, keywords: [] }, duplicate: false, indexNote };
        }
        if (cmd === "update_document") {
          ensureDocs();
          recordCall("update_document", args);
          const patch = args.patch ?? {};
          const summary = window.__docs.find((item) => item.id === args.id);
          const detail = window.__docDetails[args.id];
          if (!summary || !detail) throw new Error("没有这份文档（可能已经删了）");
          if (typeof patch.title === "string") {
            const nextTitle = patch.title.trim();
            if (!nextTitle) throw new Error("标题不能为空");
            summary.title = nextTitle;
            detail.title = nextTitle;
          }
          if (typeof patch.content === "string") {
            if (!patch.content.trim()) throw new Error("正文不能为空");
            const chunks = chunkText(patch.content);
            const bytes = new TextEncoder().encode(patch.content).length;
            detail.content = patch.content;
            detail.chunks = chunks;
            detail.bytes = bytes;
            summary.bytes = bytes;
            summary.chunkCount = chunks.length;
            summary.indexed = mockData.embedding_status?.configured === false ? 0 : chunks.length;
          }
          const ts = new Date().toISOString();
          summary.updatedAt = ts;
          detail.updatedAt = ts;
          const indexNote = String(mockData.update_document_index_note ?? "向量索引已更新。");
          window.__lastDocumentSave = { duplicate: false, indexNote };
          return { item: { ...summary, keywords: [...(summary.keywords ?? [])] }, duplicate: false, indexNote };
        }
        if (cmd === "delete_document") {
          ensureDocs();
          recordCall("delete_document", args);
          const before = window.__docs.length;
          window.__docs = window.__docs.filter((item) => item.id !== args.id);
          delete window.__docDetails[args.id];
          return window.__docs.length !== before;
        }
        if (cmd === "search_knowledge") {
          recordCall("search_knowledge", args);
          const query = String(args.query ?? "");
          const byQuery = mockData.knowledge_search_by_query ?? {};
          const fixture = Object.prototype.hasOwnProperty.call(byQuery, query)
            ? byQuery[query]
            : mockData.knowledge_search;
          if (fixture) {
            return {
              hits: (fixture.hits ?? []).map((hit) => ({ ...hit })),
              mode: fixture.mode ?? "hybrid",
              note: fixture.note ?? null,
            };
          }
          return { hits: [], mode: "hybrid", note: null };
        }
        if (cmd === "embedding_status") {
          if (!window.__embedding) window.__embedding = { ...(mockData.embedding_status ?? {}) };
          return { ...window.__embedding };
        }
        if (cmd === "rebuild_embeddings") {
          recordCall("rebuild_embeddings", args);
          if (!window.__embedding) window.__embedding = { ...(mockData.embedding_status ?? {}) };
          if (!window.__embedding.configured) throw new Error("向量接口未配置");
          ensureDocs();
          if (window.__docs.length === 0) throw new Error("没有可索引的内容");
          let chunks = 0;
          window.__docs = window.__docs.map((item) => {
            chunks += item.chunkCount ?? 0;
            return { ...item, indexed: item.chunkCount ?? 0 };
          });
          window.__embedding = {
            ...window.__embedding,
            docs: window.__docs.length,
            docsIndexed: window.__docs.length,
            docsMissing: 0,
            chunks,
            indexed: chunks,
            indexStale: false,
            updatedAt: new Date().toISOString(),
          };
          return {
            docsEmbedded: window.__docs.length,
            chunksEmbedded: chunks,
            model: window.__embedding.model || "text-embedding-3-small",
            dim: window.__embedding.dim || 1536,
            elapsedMs: 42,
          };
        }
        if (cmd === "clear_embedding_index") {
          recordCall("clear_embedding_index", args);
          if (!window.__embedding) window.__embedding = { ...(mockData.embedding_status ?? {}) };
          ensureDocs();
          const removed = Number(window.__embedding.indexed ?? 0);
          window.__docs = window.__docs.map((item) => ({ ...item, indexed: 0 }));
          const chunks = window.__docs.reduce((sum, item) => sum + (item.chunkCount ?? 0), 0);
          window.__embedding = {
            ...window.__embedding,
            docs: window.__docs.length,
            docsIndexed: 0,
            docsMissing: window.__docs.length,
            chunks,
            indexed: 0,
            indexStale: false,
          };
          return removed;
        }
        if (cmd === "get_partner_profile") {
          if (window.__partnerProfile === undefined) window.__partnerProfile = String(mockData.partner_profile ?? "");
          return window.__partnerProfile;
        }
        if (cmd === "save_partner_profile") {
          window.__partnerProfile = String(args.content ?? "");
          return window.__partnerProfile;
        }
        if (cmd === "list_reminders") {
          if (!Array.isArray(window.__reminders)) {
            window.__reminders = Array.isArray(mockData.reminders) ? mockData.reminders.map((item) => ({ ...item })) : [];
          }
          return window.__reminders.map((item) => ({ ...item }));
        }
        if (cmd === "create_reminder") {
          if (!Array.isArray(window.__reminders)) window.__reminders = [];
          const reminder = {
            id: `rem-${window.__reminders.length + 1}`,
            text: String(args.text ?? ""),
            dueAt: String(args.dueAt ?? ""),
            repeatKind: args.repeatKind === "daily" ? "daily" : "once",
            createdAt: new Date().toISOString(),
            status: "pending",
            lastNotifiedAt: null,
          };
          window.__reminders.push(reminder);
          return { ...reminder };
        }
        if (cmd === "delete_reminder") {
          if (!Array.isArray(window.__reminders)) window.__reminders = [];
          const before = window.__reminders.length;
          window.__reminders = window.__reminders.filter((item) => item.id !== args.id);
          return window.__reminders.length !== before;
        }
        if (cmd === "ack_reminder") {
          if (!Array.isArray(window.__reminders)) window.__reminders = [];
          const reminder = window.__reminders.find((item) => item.id === args.id);
          if (!reminder) return null;
          const nowMs = Date.parse(args.now ?? new Date().toISOString());
          if (reminder.repeatKind === "daily") {
            let dueMs = Date.parse(reminder.dueAt);
            if (dueMs <= nowMs) dueMs += Math.ceil((nowMs - dueMs + 1) / 86400000) * 86400000;
            reminder.dueAt = new Date(dueMs).toISOString();
            reminder.status = "pending";
          } else {
            reminder.status = "done";
          }
          reminder.lastNotifiedAt = args.now;
          return { ...reminder };
        }
        if (cmd === "list_tasks" && Array.isArray(mockData.list_tasks) && mockData.list_tasks.length === 0 && mockData.agent_get_state) {
          return [];
        }
        return Object.prototype.hasOwnProperty.call(mockData, cmd) ? mockData[cmd] : null;
      },
    };
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
      unregisterListener: (_event, eventId) => {
        eventListeners.delete(eventId);
      },
    };
    window.__tauriMockEmit = emitTauri;
  }, mocks);
  await page.goto(`http://localhost:1420${path}`, { waitUntil: "networkidle" });
  console.log("window controls:", await page.locator(".window-control").count());
  return { browser, page, errors };
}

// 1) Empty chat state.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.screenshot({ path: path.join(outDir, "ui-01-chat-empty.png") });
  console.log("chat-empty:", (await page.locator("body").innerText()).slice(0, 500));
  console.log("errors:", errors);

  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(outDir, "ui-02-settings-provider.png") });
  console.log(
    "provider-list:",
    await page.locator(".provider-list-item").count(),
    JSON.stringify(await page.locator(".provider-list .provider-kind-badge").allTextContents()),
  );
  await page.locator(".provider-list-item").filter({ hasText: "向量服务商" }).click();
  await page.waitForTimeout(150);
  console.log(
    "provider-dialog-open:",
    await page.locator(".provider-dialog").count(),
    await page.locator("#provider-dialog-title").innerText(),
  );
  console.log(
    "provider-embedding-edit:",
    (await page.locator(".provider-fields").innerText()).includes("向量接口 Base URL"),
  );
  await page.screenshot({ path: path.join(outDir, "ui-02-settings-provider-embedding.png") });
  await page.locator(".provider-dialog .provider-kind-option").filter({ hasText: "对话模型" }).click();
  await page.waitForTimeout(150);
  console.log(
    "provider-dialog-switch-chat:",
    (await page.locator(".provider-fields").innerText()).includes("对话接口 Base URL"),
  );
  await page.screenshot({ path: path.join(outDir, "ui-02-settings-provider-dialog.png") });
  await page.keyboard.press("Escape");
  await page.waitForTimeout(200);
  console.log(
    "provider-dialog-escape:",
    await page.locator(".provider-dialog").count(),
    "settingsStillOpen:",
    await page.locator(".settings-modal").count(),
  );
  await page.getByRole("button", { name: "添加向量" }).click();
  await page.waitForTimeout(150);
  console.log(
    "provider-add-vector-dialog:",
    await page.locator("#provider-dialog-title").innerText(),
    (await page.locator(".provider-fields").innerText()).includes("向量接口 Base URL"),
  );
  await page.keyboard.press("Escape");
  await page.waitForTimeout(150);
  for (const tab of ["data", "memory", "terminal", "capabilities", "appearance"]) {
    await page.locator(".settings-tab").filter({ hasText: { data: "数据与审计", memory: "记忆", terminal: "终端", capabilities: "能力", appearance: "外观" }[tab] }).click();
    await page.waitForTimeout(250);
    await page.screenshot({ path: path.join(outDir, `ui-03-settings-${tab}.png`) });
    console.log(`tab ${tab}:`, (await page.locator(".settings-content").innerText()).slice(0, 300));
  }
  await page.locator(".settings-close-button").click();
  await page.waitForTimeout(200);
  console.log("settings closed:", (await page.locator(".settings-modal").count()) === 0);
  await browser.close();
}

// 2) Chat with a pending tool call and references.
{
  const taskId = "11111111-1111-4111-8111-111111111111";
  const agentView = {
    taskId,
    status: "awaiting_approval",
    messages: [
      { id: 1, role: "user", content: "帮我看看当前目录里有什么。", toolCalls: [], toolCallId: null, name: null, createdAt: now },
      { id: 2, role: "assistant", content: "我先列出当前目录的内容。", toolCalls: [{ id: "call_1", name: "run_terminal", arguments: { command: "Get-ChildItem" } }], toolCallId: null, name: null, createdAt: now },
    ],
    pending: [{ callId: "call_1", name: "run_terminal", arguments: { command: "Get-ChildItem", shell: "powershell" }, createdAt: now }],
    memoryReferences: memories,
    knowledgeReferences: [],
  };
  const { browser, page, errors } = await open(
    makeMocks({
      list_tasks: [{ id: taskId, title: "帮我看看当前目录里有什么", status: "active", workingDir: null, createdAt: now, updatedAt: now }],
      agent_get_state: agentView,
    }),
  );
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(outDir, "ui-04-chat-approval.png") });
  console.log("chat-approval errors:", errors);
  await browser.close();
}

// 3) A memory write pending approval.
{
  const taskId = "22222222-2222-4222-8222-222222222222";
  const agentView = {
    taskId,
    status: "awaiting_approval",
    messages: [
      { id: 1, role: "user", content: "帮我记住：周报每周五下午提交。", toolCalls: [], toolCallId: null, name: null, createdAt: now },
      {
        id: 2,
        role: "assistant",
        content: "",
        toolCalls: [{ id: "call_2", name: "remember_memory", arguments: { content: "周报每周五下午提交。", name: "周报时间" } }],
        toolCallId: null,
        name: null,
        createdAt: now,
      },
    ],
    pending: [
      {
        callId: "call_2",
        name: "remember_memory",
        arguments: { content: "周报每周五下午提交。", name: "周报时间" },
        createdAt: now,
      },
    ],
    memoryReferences: [],
    knowledgeReferences: [],
  };
  const { browser, page, errors } = await open(
    makeMocks({
      list_tasks: [{ id: taskId, title: "帮我记住：周报每周五下午提交", status: "active", workingDir: null, createdAt: now, updatedAt: now }],
      agent_get_state: agentView,
    }),
  );
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(outDir, "ui-05-chat-memory-approval.png") });
  console.log("chat-memory-approval errors:", errors);
  await browser.close();
}

// 4) Save the provider while chat is already mounted; model readiness must refresh.
{
  const mocks = makeMocks();
  mocks.get_model_config = {
    ...mocks.get_model_config,
    baseUrl: "",
    embeddingBaseUrl: "",
    chatModel: "",
    embeddingModel: "",
    hasApiKey: false,
    hasEmbeddingApiKey: false,
  };
  mocks.embedding_status = {
    ...mocks.embedding_status,
    configured: false,
    hasApiKey: false,
    embeddingModel: "",
    model: "",
    dim: 0,
    docs: 0,
    docsIndexed: 0,
    docsMissing: 0,
    chunks: 0,
    indexed: 0,
    indexStale: false,
    autoIndexing: false,
    lastAutoIndexError: null,
  };
  const { browser, page, errors } = await open(mocks);
  await page.waitForTimeout(250);
  const beforeNotice = await page.locator(".chat-main > .notice").count();
  await page.locator(".sidebar-settings-button").click();
  await page.getByRole("button", { name: "添加对话" }).click();
  await page.waitForTimeout(150);
  const chatFields = page.locator(".provider-fields");
  await chatFields.locator("input").nth(0).fill("http://127.0.0.1:3425/v1");
  await chatFields.locator("input").nth(1).fill("test-chat");
  await chatFields.locator("input").nth(2).fill("sk-test");
  await page.getByRole("button", { name: /保存服务商配置/ }).click();
  await page.waitForTimeout(200);
  const providerRows = await page.locator(".provider-list-item").count();
  const providerKinds = await page.locator(".provider-list .provider-kind-badge").allTextContents();
  await page.locator(".settings-close-button").click();
  await page.waitForTimeout(300);
  const afterNotice = await page.locator(".chat-main > .notice").count();
  await page.locator(".suggestion").first().click();
  const sendEnabled = await page.getByRole("button", { name: "发送" }).isEnabled();
  console.log(
    "provider-saved notice:",
    beforeNotice,
    "->",
    afterNotice,
    "sendEnabled:",
    sendEnabled,
    "providerRows:",
    providerRows,
    JSON.stringify(providerKinds),
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-06-chat-provider-saved.png") });
  await browser.close();
}

// 5) Live streaming reasoning + content in the chat stream.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.evaluate(() => {
    const emit = window.__tauriMockEmit;
    emit("agent-stream", { taskId: "stream-task", streamId: "stream-1", kind: "start", delta: "" });
    emit("agent-stream", {
      taskId: "stream-task",
      streamId: "stream-1",
      kind: "reasoning_delta",
      delta: "先确认用户想要流式输出，再把思考过程单独显示在回复上方。\n",
    });
    emit("agent-stream", {
      taskId: "stream-task",
      streamId: "stream-1",
      kind: "reasoning_delta",
      delta: "接着检查文字是否实时追加到聊天气泡里。",
    });
    emit("agent-stream", {
      taskId: "stream-task",
      streamId: "stream-1",
      kind: "content_delta",
      delta: "这是流式输出的正文，正在逐字显示。",
    });
  });
  await page.waitForTimeout(200);
  const liveText = (await page.locator(".live-bubble").innerText()).replace(/\s+/g, " ");
  const caretCount = await page.locator(".stream-caret").count();
  console.log("streaming visible:", liveText.slice(0, 260), "caret:", caretCount, "errors:", errors);
  await page.screenshot({ path: path.join(outDir, "ui-07-chat-streaming.png") });
  await browser.close();
}

// 6) Sending a message shows the user bubble immediately, morphs the primary
//    button into stop while streaming, and streams into the same chat stream.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".composer textarea").fill("测试流式发送");
  await page.locator(".composer button[type=submit]").click();
  await page.waitForTimeout(30);
  const earlyPending = await page.locator(".pending-user-bubble").count();
  const earlyLive = await page.locator(".live-bubble").count();
  const earlyButton = (await page.locator(".composer-actions .button-primary").innerText()).trim();
  const primaryButtons = await page.locator(".composer-actions .button-primary").count();
  const submitButtonsWhileRunning = await page.locator(".composer button[type=submit]").count();
  await page.waitForTimeout(300);
  const midLiveText = (await page.locator(".live-bubble").innerText()).replace(/\s+/g, " ");
  await page.screenshot({ path: path.join(outDir, "ui-08-chat-live-after-send.png") });
  await page.waitForTimeout(1000);
  const finalPending = await page.locator(".pending-user-bubble").count();
  const finalRows = await page.locator(".bubble-row").count();
  await page.screenshot({ path: path.join(outDir, "ui-09-chat-stream-done.png") });
  console.log(
    "send-streaming: pending",
    earlyPending,
    "live",
    earlyLive,
    "button",
    JSON.stringify(earlyButton),
    "primaryButtons",
    primaryButtons,
    "submitButtonsWhileRunning",
    submitButtonsWhileRunning,
    "mid:",
    midLiveText.slice(0, 180),
    "finalPending",
    finalPending,
    "finalRows",
    finalRows,
    "errors:",
    errors,
  );
  await browser.close();
}

// 7) Enter sends; holding Enter inserts a newline instead of sending.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  const textarea = page.locator(".composer textarea");
  await textarea.fill("第一行");
  await page.keyboard.down("Enter");
  await page.waitForTimeout(600);
  await page.keyboard.up("Enter");
  const longPressValue = await textarea.inputValue();
  const longPressSent = await page.locator(".pending-user-bubble").count();
  await page.keyboard.type("第二行");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(40);
  const enterSent = await page.locator(".pending-user-bubble").count();
  const sentText = enterSent ? await page.locator(".pending-user-bubble").innerText() : "";
  await page.waitForTimeout(1200);
  const finalRows = await page.locator(".bubble-row").count();
  console.log(
    "enter-key: longPressValue",
    JSON.stringify(longPressValue),
    "longPressSent",
    longPressSent,
    "enterSent",
    enterSent,
    "sentText",
    JSON.stringify(sentText.replace(/\s+/g, " ").trim()),
    "finalRows",
    finalRows,
    "errors:",
    errors,
  );
  await browser.close();
}

// 8) Appearance presets change the accent and persist via localStorage.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  const initialTheme = await page.locator(".app-shell").getAttribute("data-theme");
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "外观" }).click();
  await page.waitForTimeout(200);
  const cardCount = await page.locator(".theme-card").count();
  await page.screenshot({ path: path.join(outDir, "ui-10-settings-appearance.png") });
  await page.locator(".theme-card").filter({ hasText: "陶土" }).click();
  await page.waitForTimeout(150);
  const clayTheme = await page.locator(".app-shell").getAttribute("data-theme");
  const clayAccent = await page
    .locator(".app-shell")
    .evaluate((element) => getComputedStyle(element).getPropertyValue("--accent").trim());
  await page.screenshot({ path: path.join(outDir, "ui-11-appearance-clay.png") });
  await page.locator(".theme-card").filter({ hasText: "墨黑" }).click();
  await page.waitForTimeout(150);
  const inkTheme = await page.locator(".app-shell").getAttribute("data-theme");
  await page.locator(".settings-close-button").click();
  await page.reload({ waitUntil: "networkidle" });
  await page.waitForTimeout(250);
  const persistedTheme = await page.locator(".app-shell").getAttribute("data-theme");
  console.log(
    "themes:",
    "initial",
    initialTheme,
    "cards",
    cardCount,
    "clay",
    clayTheme,
    clayAccent,
    "ink",
    inkTheme,
    "persisted",
    persistedTheme,
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-12-theme-persisted-ink.png") });
  await browser.close();
}

// 9) Stop a live model response; it returns to Send with no Retry button.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".composer textarea").fill("测试取消");
  await page.locator(".composer button[type=submit]").click();
  await page.waitForTimeout(160);
  const stopButton = page.locator(".composer-actions .button-primary.composer-stop");
  const stopCount = await stopButton.count();
  if (stopCount > 0) await stopButton.click();
  await page.waitForTimeout(450);
  const cancelledLabel = (await page.locator(".chat-title .eyebrow").innerText()).trim();
  const retryCount = await page.getByRole("button", { name: "重试" }).count();
  const primaryAfterStop = (await page.locator(".composer-actions .button-primary").innerText()).trim();
  const composerCompactAfterStop = ((await page.locator(".composer").getAttribute("class")) ?? "").split(/\s+/).includes("composer-compact");
  await page.screenshot({ path: path.join(outDir, "ui-13-chat-cancelled.png") });
  console.log(
    "cancel-stop: stop",
    stopCount,
    "cancelled",
    cancelledLabel,
    "retryButtons",
    retryCount,
    "primary",
    primaryAfterStop,
    "composerCompact",
    composerCompactAfterStop,
    "errors:",
    errors,
  );
  await browser.close();
}

// 10) Settings dialog traps keyboard focus, locks scrolling, and restores focus on close.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(200);
  const modalInfo = await page.evaluate(() => {
    const modal = document.querySelector(".settings-modal");
    if (!modal) return null;
    const focusables = Array.from(
      modal.querySelectorAll(
        'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
      ),
    ).filter((element) => element.getClientRects().length > 0);
    focusables[0]?.focus();
    return {
      count: focusables.length,
      closeIsFirst: focusables[0] === modal.querySelector(".settings-close-button"),
      overflow: document.body.style.overflow,
    };
  });
  await page.keyboard.press("Shift+Tab");
  const shiftTabWraps = await page.evaluate(() => {
    const modal = document.querySelector(".settings-modal");
    if (!modal) return false;
    const focusables = Array.from(
      modal.querySelectorAll(
        'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
      ),
    ).filter((element) => element.getClientRects().length > 0);
    return document.activeElement === focusables[focusables.length - 1];
  });
  await page.keyboard.press("Tab");
  const tabWraps = await page.evaluate(() => document.activeElement === document.querySelector(".settings-close-button"));
  await page.keyboard.press("Escape");
  await page.waitForTimeout(150);
  const afterClose = await page.evaluate(() => ({
    dialogClosed: !document.querySelector(".settings-modal"),
    overflow: document.body.style.overflow,
    focusRestored: document.activeElement?.classList.contains("sidebar-settings-button") ?? false,
  }));
  console.log(
    "a11y-modal:",
    JSON.stringify(modalInfo),
    "shiftTabWraps",
    shiftTabWraps,
    "tabWraps",
    tabWraps,
    "closed",
    afterClose.dialogClosed,
    "overflowRestored",
    afterClose.overflow === "",
    "focusRestored",
    afterClose.focusRestored,
    "errors:",
    errors,
  );
  await browser.close();
}

// 11) While a response is running, the primary button becomes Stop; Enter no
//     longer pauses or resumes the run.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".composer textarea").fill("测试停止按钮");
  await page.locator(".composer button[type=submit]").click();
  await page.waitForTimeout(140);
  const primary = page.locator(".composer-actions .button-primary");
  const runningLabel = (await primary.innerText()).trim();
  const runningType = await primary.getAttribute("type");
  const primaryButtons = await primary.count();
  const stopButtons = await page.locator(".composer-actions .composer-stop").count();
  const smallStopButtons = await page.locator(".composer-actions .button-small.composer-stop").count();
  const submitButtonsWhileRunning = await page.locator(".composer button[type=submit]").count();
  const pauseControls = await page.locator(".composer-pause").count();
  const beforeText = await page.locator(".live-bubble").innerText();
  await page.locator(".composer textarea").focus();
  await page.locator(".composer textarea").press("Enter");
  await page.waitForTimeout(220);
  const afterEnterText = await page.locator(".live-bubble").innerText();
  const labelAfterEnter = (await primary.innerText()).trim();
  const pausedBadge = (await page.locator(".chat-title .eyebrow").allInnerTexts()).some((text) => text.trim() === "已暂停");
  const advanced = afterEnterText.length > beforeText.length && afterEnterText.includes("这是流式输出的正文，");
  await primary.click();
  await page.waitForTimeout(500);
  const cancelledLabel = (await page.locator(".chat-title .eyebrow").innerText()).trim();
  const retryCount = await page.getByRole("button", { name: "重试" }).count();
  const primaryAfterStop = (await primary.innerText()).trim();
  console.log(
    "stop-button: runningLabel",
    runningLabel,
    "type",
    runningType,
    "primaryButtons",
    primaryButtons,
    "stopButtons",
    stopButtons,
    "smallStopButtons",
    smallStopButtons,
    "submitButtonsWhileRunning",
    submitButtonsWhileRunning,
    "pauseControls",
    pauseControls,
    "beforeLength",
    beforeText.length,
    "afterLength",
    afterEnterText.length,
    "labelAfterEnter",
    labelAfterEnter,
    "pausedBadge",
    pausedBadge,
    "enterDidNotPause",
    advanced && labelAfterEnter === "停止" && !pausedBadge,
    "stopped",
    cancelledLabel,
    "retryButtons",
    retryCount,
    "primaryAfterStop",
    primaryAfterStop,
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-16-chat-stopped.png") });
  await browser.close();
}

// 12) A local text file can be read into the knowledge import form.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "记忆" }).click();
  await page.locator(".memory-section-tab").filter({ hasText: "知识库" }).click();
  await page.waitForTimeout(150);
  await page.locator(".file-import-input").setInputFiles({
    name: "本地资料.md",
    mimeType: "text/markdown",
    buffer: Buffer.from("# 本地资料\n\n这是从本地文件读取的知识库测试内容。"),
  });
  await page.waitForFunction(() => {
    const input = document.querySelector(".settings-modal .field input");
    const textarea = document.querySelector(".settings-modal .field textarea");
    return Boolean(input && input.value && textarea && textarea.value.includes("本地文件读取"));
  });
  const loadedTitle = await page.locator(".settings-modal .field input").first().inputValue();
  const loadedBody = await page.locator(".settings-modal .field textarea").inputValue();
  await page.screenshot({ path: path.join(outDir, "ui-16-knowledge-file-import.png") });
  await page.getByRole("button", { name: "导入知识库" }).click();
  await page.waitForTimeout(250);
  const afterTitle = await page.locator(".settings-modal .field input").first().inputValue();
  const afterBody = await page.locator(".settings-modal .field textarea").inputValue();
  const addCall = await page.evaluate(() => {
    const calls = (window.__uiCalls ?? []).filter((call) => call.cmd === "add_document");
    return calls[calls.length - 1] ?? null;
  });
  const imported = addCall?.args?.input ?? {};
  const noticeText = (await page.locator(".knowledge-page > .notice").allInnerTexts()).join(" ").replace(/\s+/g, " ");
  console.log(
    "knowledge-file-import: title",
    JSON.stringify(loadedTitle),
    "bodyLoaded",
    loadedBody.includes("本地文件读取"),
    "cleared",
    afterTitle === "" && afterBody === "",
    "addTitle",
    JSON.stringify(imported.title),
    "addBodyHasText",
    String(imported.content ?? "").includes("本地文件读取"),
    "sourcePathNull",
    imported.sourcePath === null,
    "noticeShown",
    noticeText.includes("已保存文档「本地资料」。") && noticeText.includes("已写入向量索引。"),
    "errors:",
    errors,
  );
  await browser.close();
}

// 13) The data settings page can check for updates (mock reports up-to-date).
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "数据与审计" }).click();
  await page.waitForTimeout(150);
  await page.getByRole("button", { name: "检查更新" }).click();
  await page.waitForTimeout(200);
  const updateText = (await page.locator(".update-panel").innerText()).replace(/\s+/g, " ").trim();
  await page.screenshot({ path: path.join(outDir, "ui-17-update-panel.png") });
  console.log(
    "update-check:",
    updateText.includes("当前已是最新版本"),
    JSON.stringify(updateText.slice(0, 140)),
    "errors:",
    errors,
  );
  await browser.close();
}

// 14) Delete a saved conversation from the sidebar (cancel then confirm).
{
  const taskId = "33333333-3333-4333-8333-333333333333";
  const keepId = "44444444-4444-4444-8444-444444444444";
  const task = (id, title) => ({
    id,
    title,
    status: "done",
    workingDir: null,
    createdAt: now,
    updatedAt: now,
  });
  const { browser, page, errors } = await open(
    makeMocks({
      list_tasks: [task(taskId, "待删除对话"), task(keepId, "保留对话")],
      agent_get_state: {
        taskId,
        status: "completed",
        messages: [
          { id: 1, role: "user", content: "待删除对话", toolCalls: [], toolCallId: null, name: null, createdAt: now },
          { id: 2, role: "assistant", content: "这条会话稍后会被删除。", toolCalls: [], toolCallId: null, name: null, createdAt: now },
        ],
        pending: [],
        memoryReferences: [],
        knowledgeReferences: [],
      },
    }),
  );
  await page.waitForTimeout(300);
  const before = await page.locator(".session-row").count();
  await page.locator(".session-delete").first().click();
  const confirmDialog = page.getByRole("alertdialog");
  await confirmDialog.waitFor();
  const viewport = page.viewportSize();
  const dialogBox = await confirmDialog.boundingBox();
  const centered =
    Boolean(dialogBox && viewport) &&
    Math.abs(dialogBox.x + dialogBox.width / 2 - viewport.width / 2) <= 2 &&
    Math.abs(dialogBox.y + dialogBox.height / 2 - viewport.height / 2) <= 2;
  const dialogText = (await confirmDialog.innerText()).replace(/\s+/g, " ");
  const dialogNamed =
    dialogText.includes("删除对话「待删除对话」？") &&
    dialogText.includes("消息、待批准工具调用和任务检查点会一并删除，无法恢复。");
  await page.screenshot({ path: path.join(outDir, "ui-18-session-delete-dialog.png") });
  await confirmDialog.getByRole("button", { name: "取消", exact: true }).click();
  await page.waitForTimeout(120);
  const afterDismiss = await page.locator(".session-row").count();
  const dialogClosed = await page.getByRole("alertdialog").count();
  await page.locator(".session-delete").first().click();
  await page.getByRole("alertdialog").getByRole("button", { name: "删除", exact: true }).click();
  await page.waitForTimeout(350);
  const afterDelete = await page.locator(".session-row").count();
  const remaining = await page.locator(".session-list").innerText();
  const welcome = await page.locator(".chat-welcome").count();
  await page.screenshot({ path: path.join(outDir, "ui-18-session-deleted.png") });
  console.log(
    "delete-session:",
    before,
    "centered:",
    centered,
    "dialogNamed:",
    dialogNamed,
    "dialogClosed:",
    dialogClosed === 0,
    "dismiss:",
    afterDismiss,
    "confirm:",
    afterDelete,
    "keptRow:",
    remaining.includes("保留对话") && !remaining.includes("待删除对话"),
    "welcome:",
    welcome,
    "errors:",
    errors,
  );
  await browser.close();
}

// 15) A changed embedding model marks the old index as stale on the knowledge page;
//     the provider page no longer carries the old memory/chunk index card.
{
  const mocks = makeMocks();
  mocks.embedding_status = {
    ...mocks.embedding_status,
    indexStale: true,
    docs: 2,
    docsIndexed: 0,
    docsMissing: 2,
    chunks: 4,
    indexed: 0,
  };
  const { browser, page, errors } = await open(mocks);
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(200);
  await page.locator(".settings-tab").filter({ hasText: "记忆" }).click();
  await page.locator(".memory-section-tab").filter({ hasText: "知识库" }).click();
  await page.waitForTimeout(300);
  const panelText = (await page.locator(".settings-content").innerText()).replace(/\s+/g, " ");
  const rebuildButton = page.getByRole("button", { name: "重建向量索引" });
  const rebuildEnabled = await rebuildButton.isEnabled();
  await page.screenshot({ path: path.join(outDir, "ui-15-embedding-stale-knowledge.png") });
  await rebuildButton.click();
  await page.waitForTimeout(300);
  const rebuiltText = (await page.locator(".settings-content").innerText()).replace(/\s+/g, " ");
  const rebuildCalled = await page.evaluate(() => (window.__uiCalls ?? []).some((call) => call.cmd === "rebuild_embeddings"));
  await page.locator(".settings-tab").filter({ hasText: "服务商" }).click();
  await page.waitForTimeout(250);
  const providerText = (await page.locator(".settings-content").innerText()).replace(/\s+/g, " ");
  console.log(
    "embedding-stale:",
    "staleHint:",
    panelText.includes("索引由旧模型生成"),
    "missingShown:",
    panelText.includes("2 篇") && panelText.includes("缺失文档"),
    "rebuildEnabled:",
    rebuildEnabled,
    "rebuilt:",
    rebuildCalled &&
      rebuiltText.includes("向量索引已重建：1 篇文档、2 个知识块") &&
      rebuiltText.includes("用时 42 ms") &&
      !rebuiltText.includes("索引由旧模型生成"),
    "providerOldCardRemoved:",
    !providerText.includes("重建向量索引") && !providerText.includes("内存向量"),
    "errors:",
    errors,
  );
  await browser.close();
}

// 16) Undo a file overwrite from Data & Audit.
{
  const mocks = makeMocks();
  mocks.list_file_backups = [
    {
      id: 77,
      taskId: null,
      path: "notes/readme.txt",
      previousExisted: true,
      sizeBytes: 6,
      createdAt: now,
      restoredAt: null,
    },
  ];
  const { browser, page, errors } = await open(mocks);
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "数据与审计" }).click();
  await page.waitForTimeout(300);
  const panel = page.locator(".settings-content");
  const visible = (await panel.innerText()).includes("文件覆盖备份");
  const undoButton = page.getByRole("button", { name: "撤销覆盖" });
  const enabledBefore = await undoButton.isEnabled();
  page.once("dialog", async (dialog) => {
    console.log("file-backup-dialog:", dialog.message().split("\n")[0]);
    await dialog.accept();
  });
  await undoButton.click();
  await page.waitForTimeout(350);
  const afterText = (await panel.innerText()).replace(/\s+/g, " ");
  console.log(
    "file-backup-undo:",
    visible,
    "enabledBefore:",
    enabledBefore,
    "notice:",
    afterText.includes("已恢复「notes/readme.txt」的写入前内容。"),
    "restoredDisabled:",
    await page.getByRole("button", { name: "已撤销" }).isDisabled(),
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-19-file-backup-restored.png") });
  await browser.close();
}

// 16b) The terminal page is one panel with two tabs: interactive and single command.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "终端" }).click();
  await page.waitForTimeout(250);
  const singlePanel = (await page.locator(".terminal-workspace").count()) === 1;
  const tabLabels = await page.locator(".terminal-tabs [role=tab]").allInnerTexts();
  const interactiveBefore = await page.locator(".terminal-interactive-pane").isVisible();
  const commandBefore = await page.locator(".terminal-command-pane").isVisible();
  await page.screenshot({ path: path.join(outDir, "ui-03-settings-terminal.png") });
  await page.getByRole("tab", { name: "单次命令" }).click();
  await page.waitForTimeout(150);
  const interactiveAfter = await page.locator(".terminal-interactive-pane").isVisible();
  const commandAfter = await page.locator(".terminal-command-pane").isVisible();
  await page.screenshot({ path: path.join(outDir, "ui-20a-terminal-command-tab.png") });
  await page.getByRole("tab", { name: "交互式终端" }).click();
  await page.waitForTimeout(150);
  const interactiveAgain = await page.locator(".terminal-interactive-pane").isVisible();
  console.log(
    "terminal-tabs:",
    "singlePanel:", singlePanel,
    "tabs:", JSON.stringify(tabLabels),
    "defaultInteractive:", interactiveBefore && !commandBefore,
    "commandTab:", !interactiveAfter && commandAfter,
    "backToInteractive:", interactiveAgain,
    "errors:", errors,
  );
  await browser.close();
}

// 17) Cancel a running terminal command from the Settings terminal page.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "终端" }).click();
  await page.waitForTimeout(200);
  await page.getByRole("tab", { name: "单次命令" }).click();
  await page.waitForTimeout(150);
  await page.locator(".terminal-command-pane textarea").fill("long task");
  await page.getByRole("button", { name: "运行", exact: true }).click();
  await page.waitForTimeout(200);
  const cancelVisible = await page.getByRole("button", { name: "取消运行" }).isVisible();
  await page.getByRole("button", { name: "取消运行" }).click();
  await page.waitForTimeout(500);
  const panelText = (await page.locator(".settings-content").innerText()).replace(/\s+/g, " ");
  console.log(
    "terminal-cancel:",
    "buttonVisible:",
    cancelVisible,
    "resultCancelled:",
    panelText.includes("已取消"),
    "runAgainEnabled:",
    await page.getByRole("button", { name: "运行", exact: true }).isEnabled(),
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-20-terminal-cancelled.png") });
  await browser.close();
}

// 18) Background terminal tasks complete and can be cancelled.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "终端" }).click();
  await page.waitForTimeout(200);
  await page.getByRole("tab", { name: "单次命令" }).click();
  await page.waitForTimeout(150);
  await page.locator(".terminal-command-pane textarea").fill("background finish");
  await page.getByRole("button", { name: "后台运行" }).click();
  await page.waitForTimeout(220);
  const startedCard = page.locator(".background-task").filter({ hasText: "background finish" });
  const startedText = (await startedCard.innerText()).replace(/\s+/g, " ");
  await page.waitForTimeout(1100);
  const finishedText = (await startedCard.innerText()).replace(/\s+/g, " ");
  await page.locator(".terminal-command-pane textarea").fill("background long");
  await page.getByRole("button", { name: "后台运行" }).click();
  await page.waitForTimeout(300);
  const runningCard = page.locator(".background-task").filter({ hasText: "background long" });
  const cancelButton = runningCard.getByRole("button", { name: "取消后台任务" });
  const cancelVisible = await cancelButton.isVisible();
  await cancelButton.click();
  await page.waitForTimeout(1000);
  const cancelledText = (await runningCard.innerText()).replace(/\s+/g, " ");
  await page.screenshot({ path: path.join(outDir, "ui-21-terminal-background.png") });
  const clearButton = page.getByRole("button", { name: "清理已结束" });
  const clearVisible = await clearButton.isVisible();
  await clearButton.click();
  await page.waitForTimeout(1000);
  const remainingCards = await page.locator(".background-task").count();
  console.log(
    "terminal-background:",
    "startedRunning:",
    startedText.includes("运行中"),
    "finished:",
    finishedText.includes("已完成") && finishedText.includes("background output: background finish"),
    "cancelVisible:",
    cancelVisible,
    "cancelled:",
    cancelledText.includes("已取消"),
    "clearVisible:",
    clearVisible,
    "remainingAfterClear:",
    remainingCards,
    "errors:",
    errors,
  );
  await browser.close();
}

// 19) Narrow viewport (equivalent to 200% zoom of the 1280px window) should reflow.
{
  const { browser, page, errors } = await open(makeMocks(), { width: 640, height: 410 });
  await page.waitForTimeout(300);
  const chatMetrics = await page.evaluate(() => ({
    viewport: window.innerWidth,
    docScroll: document.documentElement.scrollWidth,
    bodyScroll: document.body.scrollWidth,
  }));
  await page.screenshot({ path: path.join(outDir, "ui-22-reflow-640-chat.png") });
  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(300);
  let maxTabScroll = 0;
  let worstTab = "";
  const tabContentOverflow = {};
  let modalWidth = 0;
  let modalWithinViewport = true;
  let modalBottomWithinViewport = true;
  for (const tab of ["服务商", "数据与审计", "记忆", "终端", "能力", "外观"]) {
    await page.locator(".settings-tab").filter({ hasText: tab }).click();
    await page.waitForTimeout(160);
    const metrics = await page.evaluate(() => {
      const modal = document.querySelector(".settings-modal");
      const rect = modal?.getBoundingClientRect();
      const content = document.querySelector(".settings-content");
      return {
        viewport: window.innerWidth,
        docScroll: document.documentElement.scrollWidth,
        contentOverflow: content ? content.scrollWidth - content.clientWidth : 0,
        modalWidth: rect ? Math.round(rect.width) : 0,
        modalWithinViewport: rect ? rect.right <= window.innerWidth + 1 : false,
        modalBottomWithinViewport: rect ? rect.bottom <= window.innerHeight + 1 : false,
      };
    });
    tabContentOverflow[tab] = metrics.contentOverflow;
    if (metrics.docScroll > maxTabScroll) {
      maxTabScroll = metrics.docScroll;
      worstTab = tab;
    }
    modalWidth = metrics.modalWidth;
    modalWithinViewport &&= metrics.modalWithinViewport;
    modalBottomWithinViewport &&= metrics.modalBottomWithinViewport;
  }
  const settingsMetrics = {
    viewport: 640,
    maxTabScroll,
    worstTab,
    modalWidth,
    modalWithinViewport,
    modalBottomWithinViewport,
  };
  await page.screenshot({ path: path.join(outDir, "ui-23-reflow-640-settings.png") });
  await page.locator(".settings-tab").filter({ hasText: "记忆" }).click();
  await page.waitForTimeout(160);
  await page.screenshot({ path: path.join(outDir, "ui-23-reflow-640-memory.png") });
  await page.locator(".memory-section-tab").filter({ hasText: "知识库" }).click();
  await page.waitForTimeout(160);
  await page.screenshot({ path: path.join(outDir, "ui-23-reflow-640-knowledge.png") });
  console.log("reflow-640:", JSON.stringify(chatMetrics), JSON.stringify({ ...settingsMetrics, contentOverflow: tabContentOverflow }), "errors:", errors);
  await browser.close();
}

// 20) Run diagnostics show trace/token/tool metadata and export.
{
  const mocks = makeMocks();
  mocks.list_agent_runs = [
    {
      id: 11,
      taskId: "task-1",
      taskTitle: "健康检查",
      traceId: "tr-test-001",
      model: "test-model",
      startedAt: now,
      finishedAt: now,
      status: "completed",
      estimatedTokens: 321,
      messageCount: 4,
      tools: ["run_terminal"],
      error: null,
    },
  ];
  const { browser, page, errors } = await open(mocks);
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "数据与审计" }).click();
  await page.waitForTimeout(300);
  const content = page.locator(".settings-content");
  const before = (await content.innerText()).replace(/\s+/g, " ");
  const hasRun =
    before.includes("运行诊断") &&
    before.includes("tr-test-001") &&
    before.includes("321 tokens") &&
    before.includes("run_terminal");
  await page.getByRole("button", { name: "导出诊断包" }).click();
  await page.waitForTimeout(300);
  const after = (await content.innerText()).replace(/\s+/g, " ");
  console.log(
    "diagnostics:",
    "hasRun:",
    hasRun,
    "exported:",
    after.includes("已导出诊断包：diagnostics-test.json"),
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-24-diagnostics.png") });
  await browser.close();
}

// 21) Export the append-only audit log with a redaction report.
{
  const mocks = makeMocks();
  mocks.list_audit_log = [
    {
      id: 9,
      ts: now,
      taskId: null,
      actor: "user",
      action: "terminal.exec",
      risk: "L2",
      decision: "allowed",
      detail: { command: "Get-ChildItem" },
    },
  ];
  const { browser, page, errors } = await open(mocks);
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "数据与审计" }).click();
  await page.waitForTimeout(300);
  const content = page.locator(".settings-content");
  const before = (await content.innerText()).replace(/\s+/g, " ");
  await page.getByRole("button", { name: "导出审计" }).click();
  await page.waitForTimeout(300);
  const after = (await content.innerText()).replace(/\s+/g, " ");
  console.log(
    "audit-export:",
    "rowVisible:",
    before.includes("terminal.exec"),
    "exported:",
    after.includes("已导出审计日志：audit-export-test.json（1 条，脱敏 1 条）。"),
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-25-audit-export.png") });
  await browser.close();
}

// 22) A brand-new conversation appears in the sidebar immediately, before agent_send resolves.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(300);
  await page.locator(".chat-panel textarea").fill("新对话侧栏即时显示");
  const started = Date.now();
  await page.locator('.chat-panel button[type="submit"]').click();
  const optimistic = page.locator(".session-item-optimistic");
  await optimistic.waitFor({ timeout: 800 });
  const optimisticMs = Date.now() - started;
  const duringText = (await optimistic.innerText()).replace(/\s+/g, " ");
  const duringRows = await page.locator(".session-row").count();
  await page.screenshot({ path: path.join(outDir, "ui-26-optimistic-sidebar.png") });
  await optimistic.waitFor({ state: "detached", timeout: 5000 });
  await page.waitForTimeout(150);
  const afterText = (await page.locator(".session-list").innerText()).replace(/\s+/g, " ");
  console.log(
    "optimistic-sidebar:",
    "shownInMs:",
    optimisticMs,
    "during:",
    duringText.includes("新对话侧栏即时显示") && duringRows === 1,
    "persisted:",
    afterText.includes("新对话侧栏即时显示") && (await optimistic.count()) === 0,
    "errors:",
    errors,
  );
  await browser.close();
}

// 23) Persistent interactive terminal renders xterm content and forwards keyboard input.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(300);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "终端" }).click();
  await page.waitForTimeout(250);
  const xterm = page.locator(".interactive-terminal-host .xterm");
  await xterm.waitFor({ timeout: 3000 });
  await page.getByRole("button", { name: "启动终端" }).click();
  await page.waitForTimeout(500);
  const panelText = (await page.locator(".interactive-terminal-panel").innerText()).replace(/\s+/g, " ");
  const hostText = await page.locator(".interactive-terminal-host").innerText();
  await page.locator(".xterm-helper-textarea").focus();
  await page.keyboard.type("dir");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(400);
  const inputs = await page.evaluate(() => window.__interactiveTerminalInputs ?? []);
  const echoed = await page.locator(".interactive-terminal-host").innerText();
  await page.screenshot({ path: path.join(outDir, "ui-27-interactive-terminal.png") });
  await page.getByRole("button", { name: "关闭终端" }).click();
  await page.waitForTimeout(200);
  console.log(
    "interactive-terminal:",
    "xterm:",
    (await xterm.count()) === 1,
    "started:",
    panelText.includes("当前 Shell：powershell"),
    "banner:",
    hostText.includes("Mock ConPTY ready"),
    "forwarded:",
    inputs.join("").includes("dir"),
    "echoed:",
    echoed.includes("mock-input:"),
    "closed:",
    (await page.getByRole("button", { name: "启动终端" }).count()) === 1,
    "errors:",
    errors,
  );
  await browser.close();
}

// 24) Chat stream auto-anchors at the bottom and uses the slim custom scrollbar.
{
  const mocks = makeMocks();
  const taskId = "55555555-5555-4555-8555-555555555555";
  const messages = Array.from({ length: 24 }, (_, index) => ({
    id: index + 1,
    role: index % 2 === 0 ? "user" : "assistant",
    content: `滚动测试消息 ${index + 1}：` + "这是一段用来撑开聊天区域的内容。".repeat(3),
    reasoningContent: "",
    toolCalls: [],
    toolCallId: null,
    name: null,
    createdAt: now,
  }));
  mocks.list_tasks = [{ id: taskId, title: "滚动条测试", status: "completed", workingDir: null, createdAt: now, updatedAt: now }];
  mocks.agent_get_state = {
    taskId,
    status: "completed",
    messages,
    pending: [],
    memoryReferences: [],
    knowledgeReferences: [],
  };
  const { browser, page, errors } = await open(mocks);
  await page.waitForTimeout(500);
  const metrics = await page.evaluate(() => {
    const stream = document.querySelector(".chat-panel");
    const style = stream ? getComputedStyle(stream) : null;
    const composer = document.querySelector(".composer")?.getBoundingClientRect();
    const panel = stream?.getBoundingClientRect();
    return stream
      ? {
          top: Math.round(stream.scrollTop),
          height: stream.clientHeight,
          scrollHeight: stream.scrollHeight,
        scrollbarWidth: style?.scrollbarWidth,
        panelAtRightEdge: Boolean(panel && Math.abs(panel.right - window.innerWidth) <= 1),
        composerBottomFlush: Boolean(panel && composer && Math.abs(panel.bottom - composer.bottom) <= 1),
        composerViewportGap: composer ? Math.round(window.innerHeight - composer.bottom) : null,
        }
      : null;
  });
  await page.screenshot({ path: path.join(outDir, "ui-28-chat-scrollbar.png") });
  console.log(
    "chat-scroll:",
    "overflow:",
    Boolean(metrics && metrics.scrollHeight > metrics.height),
    "atBottom:",
    Boolean(metrics && Math.abs(metrics.top + metrics.height - metrics.scrollHeight) <= 2),
    "scrollbarWidth:",
    metrics?.scrollbarWidth,
    "panelAtRightEdge:",
    metrics?.panelAtRightEdge,
    "composerBottomFlush:",
    metrics?.composerBottomFlush,
    "composerViewportGap:",
    metrics?.composerViewportGap,
    "errors:",
    errors,
  );
  await browser.close();
}

// 25) Provider dialog test-connection sends the draft values and reports success.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(300);
  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(200);
  await page.locator(".provider-list-item").first().click();
  const dialog = page.locator(".provider-dialog");
  await dialog.waitFor();
  await dialog.locator('.provider-fields input[type="password"]').fill("sk-draft-test-key");
  await dialog.getByRole("button", { name: "测试连接" }).click();
  await page.waitForTimeout(350);
  const dialogText = (await dialog.innerText()).replace(/\s+/g, " ");
  const sent = await page.evaluate(() => window.__lastProviderTest);
  console.log(
    "provider-test:",
    "success:",
    dialogText.includes("连接成功：deepseek-chat · 123 ms"),
    "sentKind:",
    sent?.kind,
    "sentModel:",
    sent?.model,
    "sentBaseUrl:",
    sent?.baseUrl,
    "draftKeyUsed:",
    sent?.apiKey === "sk-draft-test-key",
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-29-provider-test.png") });
  await dialog.locator(".provider-fields select").first().selectOption("anthropic");
  await page.waitForTimeout(120);
  const clearedOnChange = !(await dialog.innerText()).includes("连接成功");
  const anthropicPlaceholder = await dialog.locator(".provider-fields input").first().getAttribute("placeholder");
  const anthropicThinkingVisible = (await dialog.locator(".provider-fields select").count()) >= 2
    && (await dialog.innerText()).includes("思考强度");
  await dialog.getByRole("button", { name: "测试连接" }).click();
  await page.waitForTimeout(350);
  const sentAfterSwitch = await page.evaluate(() => window.__lastProviderTest);
  console.log(
    "provider-api-switch:",
    "clearedOnChange:",
    clearedOnChange,
    "sentApiFormat:",
    sentAfterSwitch?.apiFormat,
    "anthropicPlaceholder:",
    anthropicPlaceholder === "https://api.anthropic.com/v1",
    "anthropicThinkingVisible:",
    anthropicThinkingVisible,
    "errors:",
    errors,
  );
  await browser.close();
}

// 27) Voice input still fills the composer; read-aloud is gone.
{
  const nowIso = new Date().toISOString();
  const taskId = "33333333-3333-4333-8333-333333333333";
  const voiceView = {
    taskId,
    status: "completed",
    messages: [
      { id: 501, role: "user", content: "你好", reasoningContent: "", toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
      { id: 502, role: "assistant", content: "你好，这是测试回复。", reasoningContent: "", toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
    ],
    pending: [],
    memoryReferences: [],
    knowledgeReferences: [],
  };
  const voiceMocks = makeMocks({
    list_tasks: [{ id: taskId, title: "语音测试", status: "completed", workingDir: null, createdAt: nowIso, updatedAt: nowIso }],
    agent_get_state: voiceView,
  });
  const { browser, page, errors } = await open(voiceMocks);
  await page.waitForTimeout(350);
  await page.getByRole("button", { name: "语音输入" }).click();
  await page.waitForTimeout(150);
  const voiceDraft = await page.locator(".composer textarea").inputValue();
  const speechStarted = await page.evaluate(() => window.__speechStarted ?? 0);
  const speakButtons = await page.getByRole("button", { name: "朗读回复" }).count();
  console.log("voice-input:", "draft:", voiceDraft, "started:", speechStarted, "filled:", voiceDraft === "这是语音测试", "readAloudButtons:", speakButtons, "errors:", errors);
  await page.screenshot({ path: path.join(outDir, "ui-32-voice-input.png") });
  await browser.close();
}

// 27b) Composer file picker, model switch and reasoning-effort controls.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(450);
  const composer = page.locator(".composer");
  const addButton = page.getByRole("button", { name: "添加文件" });
  const preferenceTrigger = page.getByRole("button", { name: "模型与思考强度" });
  const triggerInitial = (await preferenceTrigger.innerText()).replace(/\s+/g, " ").trim();
  await composer.locator('input[type="file"]').setInputFiles({
    name: "notes.txt",
    mimeType: "text/plain",
    buffer: Buffer.from("附件第一行\n附件第二行", "utf8"),
  });
  await page.waitForTimeout(200);
  const chipVisible = (await composer.locator(".composer-attachment").count()) === 1;
  const addDisabled = await addButton.isDisabled();
  await page.screenshot({ path: path.join(outDir, "ui-35-composer-attachments.png") });
  await preferenceTrigger.click();
  const menu = page.locator(".composer-preferences-menu");
  await menu.waitFor();
  const modelOptionTexts = await menu.locator(".composer-menu-option").allInnerTexts();
  const effortOptionTexts = await menu.locator(".composer-effort-option").allInnerTexts();
  await menu.locator(".composer-menu-option").filter({ hasText: "DeepSeek Reasoner" }).click();
  await page.waitForTimeout(300);
  const menuOpenAfterModel = await menu.count();
  await page.screenshot({ path: path.join(outDir, "ui-37-composer-preferences.png") });
  await menu.locator(".composer-effort-option").filter({ hasText: /^Max$/ }).click();
  await page.waitForTimeout(300);
  const preferences = await page.evaluate(() => window.__chatPreferences ?? null);
  const triggerAfter = (await preferenceTrigger.innerText()).replace(/\s+/g, " ").trim();
  const menuClosedAfterEffort = (await page.locator(".composer-preferences-menu").count()) === 0;
  await page.locator(".composer textarea").fill("请阅读附件并回答");
  await page.getByRole("button", { name: "发送" }).click();
  await page.waitForTimeout(1700);
  const sent = await page.evaluate(() => window.__lastAgentSend ?? null);
  const chipCountInChat = await page.locator(".chat-stream .attachment-pill").count();
  const chipText = chipCountInChat > 0
    ? await page.locator(".chat-stream .attachment-pill").first().innerText()
    : "";
  await page.screenshot({ path: path.join(outDir, "ui-36-chat-attachments.png") });
  console.log(
    "composer-attachments:",
    "addFileButton:", (await addButton.count()) === 1,
    "addDisabledAtLimit:", addDisabled,
    "triggerInitial:", JSON.stringify(triggerInitial),
    "triggerAfter:", JSON.stringify(triggerAfter),
    "modelOptions:", JSON.stringify(modelOptionTexts),
    "effortOptions:", JSON.stringify(effortOptionTexts),
    "chip:", chipVisible,
    "model:", triggerAfter.includes("DeepSeek Reasoner"),
    "effort:", triggerAfter.includes("Max"),
    "menuOpenAfterModel:", menuOpenAfterModel === 1,
    "menuClosedAfterEffort:", menuClosedAfterEffort,
    "prefs:", JSON.stringify(preferences),
    "sentFiles:", JSON.stringify((sent?.attachments ?? []).map((item) => item.name)),
    "sentFirst:", JSON.stringify(sent?.attachments?.[0]?.content ?? ""),
    "chatChip:", chipCountInChat >= 1,
    "chipText:", JSON.stringify(chipText),
    "errors:", errors,
  );
  await browser.close();
}

// 28) The custom prompt can be viewed, edited, saved, imported, and exported unchanged.
{
  const initialPartner = "# 初始提示词\n回答简短直接。\n";
  const importedPartner = "# 自定义提示词\n- 语气：简洁\n- 保留空行与标点。\n\n";
  const { browser, page, errors } = await open(makeMocks({ partner_profile: initialPartner }));
  await page.waitForTimeout(300);
  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(150);
  await page.locator(".settings-tab").filter({ hasText: "记忆" }).click();
  await page.waitForTimeout(250);
  const partnerPanel = page.locator(".partner-panel");
  await partnerPanel.waitFor();
  const editor = partnerPanel.locator(".partner-editor");
  const partnerLoaded = (await editor.inputValue()) === initialPartner;
  await editor.fill("# 新提示词\n回答使用简体中文。\n");
  await partnerPanel.getByRole("button", { name: "保存提示词" }).click();
  await page.waitForTimeout(150);
  const savedPartner = await page.evaluate(() => window.__partnerProfile ?? "");
  const saved = savedPartner === "# 新提示词\n回答使用简体中文。\n";
  const noticeText = await partnerPanel.innerText();
  await partnerPanel.locator('input[type="file"]').setInputFiles({
    name: "CUSTOM_PROMPT.md",
    mimeType: "text/markdown",
    buffer: Buffer.from(importedPartner, "utf8"),
  });
  await page.waitForTimeout(120);
  const importedDraft = await editor.inputValue();
  await partnerPanel.getByRole("button", { name: "保存提示词" }).click();
  await page.waitForTimeout(120);
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    partnerPanel.getByRole("button", { name: "导出提示词" }).click(),
  ]);
  const exported = await fs.readFile(await download.path(), "utf8");
  console.log(
    "partner-profile:",
    "loaded:", partnerLoaded,
    "saved:", saved,
    "imported:", importedDraft === importedPartner && (await page.evaluate(() => window.__partnerProfile)) === importedPartner,
    "exportRoundtrip:", exported === importedPartner,
    "downloadName:", download.suggestedFilename(),
    "contextNote:", noticeText.includes("会送进模型"),
    "errors:", errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-33-partner-profile.png") });
  await browser.close();
}

// 29) Reminders: due catch-up sets a notification/banner and advances a daily alarm; settings can create one.
{
  const nowMs = Date.now();
  const overdue = {
    id: "rem-due",
    text: "喝水时间",
    dueAt: new Date(nowMs - 60000).toISOString(),
    repeatKind: "daily",
    createdAt: new Date(nowMs - 3600000).toISOString(),
    status: "pending",
    lastNotifiedAt: null,
  };
  const { browser, page, errors } = await open(makeMocks({ reminders: [overdue] }));
  await page.waitForTimeout(500);
  const notification = await page.evaluate(() => window.__notifications?.[0] ?? null);
  const reminderBannerText = await page.locator(".reminder-banner").allInnerTexts();
  const acked = await page.evaluate(() => window.__reminders?.[0] ?? null);
  console.log(
    "reminder-due:",
    "notification:", notification?.body === "喝水时间",
    "banner:", reminderBannerText.join(" ").includes("喝水时间"),
    "dailyAdvanced:", acked?.status === "pending" && Date.parse(acked.dueAt) > Date.now(),
    "errors:", errors,
  );
  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(150);
  await page.locator(".settings-tab").filter({ hasText: "提醒" }).click();
  await page.waitForTimeout(250);
  const reminderPanel = page.locator(".reminders-panel");
  await reminderPanel.waitFor();
  await reminderPanel.locator('input:not([type="datetime-local"])').first().fill("站起来休息");
  await reminderPanel.getByRole("button", { name: "创建提醒" }).click();
  await page.waitForTimeout(250);
  const reminderCount = await page.evaluate(() => window.__reminders.length);
  const reminderList = await page.locator(".reminders-page").innerText();
  console.log(
    "reminder-create:",
    "count:", reminderCount,
    "hasNew:", reminderList.includes("站起来休息"),
    "errors:", errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-34-reminders.png") });
  await browser.close();
}

// 30) Auto memory: status summary, config save, run-now digest, and disable.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "记忆" }).click();
  await page.locator(".memory-section-tab").filter({ hasText: "自动记忆" }).click();
  await page.waitForTimeout(300);
  const panel = page.locator(".auto-memory-panel");
  await panel.waitFor();
  const initialText = (await panel.innerText()).replace(/\s+/g, " ");
  const select = panel.locator("select");
  const initialModelOption = await select.locator("option").first().innerText();
  const form = panel.locator(".auto-memory-form");
  const numberInputs = form.locator('input[type="number"]');
  await numberInputs.nth(0).fill("45");
  await numberInputs.nth(1).fill("25");
  await select.selectOption("deepseek-reasoner");
  await panel.getByRole("button", { name: "保存自动记忆设置" }).click();
  await page.waitForTimeout(250);
  const saveCall = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "save_auto_memory_config").at(-1) ?? null);
  const afterSaveText = (await panel.innerText()).replace(/\s+/g, " ");
  const savedInput = saveCall?.args?.input ?? {};
  const runButton = panel.getByRole("button", { name: "立即整理一次" });
  const runEnabledBefore = await runButton.isEnabled();
  await runButton.click();
  await page.waitForTimeout(300);
  const runCall = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "run_auto_memory_now").at(-1) ?? null);
  const afterRunText = (await panel.innerText()).replace(/\s+/g, " ");
  const statusAfterRun = await page.evaluate(() => ({ ...(window.__autoMemory ?? {}) }));
  await page.screenshot({ path: path.join(outDir, "ui-35-auto-memory.png") });
  await form.locator('input[type="checkbox"]').uncheck();
  await panel.getByRole("button", { name: "保存自动记忆设置" }).click();
  await page.waitForTimeout(250);
  const afterDisableText = (await panel.innerText()).replace(/\s+/g, " ");
  const runDisabledAfterOff = await panel.getByRole("button", { name: "立即整理一次" }).isDisabled();
  const saveCalls = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "save_auto_memory_config"));
  console.log(
    "auto-memory:",
    "initial:",
    initialText.includes("静默等待的会话") && initialText.includes("原文归档") && initialText.includes("蒸馏模型就绪"),
    "followOption:",
    JSON.stringify(initialModelOption),
    "saved:",
    JSON.stringify(savedInput),
    "saveNotice:",
    afterSaveText.includes("自动记忆设置已保存"),
    "runEnabled:",
    runEnabledBefore,
    "runCalled:",
    Boolean(runCall),
    "runSummary:",
    afterRunText.includes("本次整理 1 个会话，失败 0 个"),
    "runResultItem:",
    afterRunText.includes("已写入知识库《周报约定》"),
    "statusRefreshed:",
    statusAfterRun.pendingSessions === 1 && statusAfterRun.archiveCount === 4,
    "disabledTag:",
    afterDisableText.includes("已关闭") && runDisabledAfterOff,
    "secondSaveEnabled:",
    saveCalls.at(-1)?.args?.input?.enabled === false,
    "errors:",
    errors,
  );
  await browser.close();
}

// 31) Global memory: create, disable, edit name+content, export, and delete.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "记忆" }).click();
  await page.locator(".memory-section-tab").filter({ hasText: "全局记忆" }).click();
  await page.waitForTimeout(300);
  const panel = page.locator(".global-memory-panel");
  await panel.waitFor();
  const initialText = (await panel.innerText()).replace(/\s+/g, " ");
  const initialCards = await panel.locator(".memory-card").count();
  const form = panel.locator(".global-memory-form");
  await form.locator("input").fill("语言偏好");
  await form.locator("textarea").fill("默认用简体中文回答。");
  await panel.getByRole("button", { name: "新增全局记忆" }).click();
  await page.waitForTimeout(250);
  const created = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "create_memory").at(-1) ?? null);
  const afterAddText = (await panel.innerText()).replace(/\s+/g, " ");
  const formCleared = (await form.locator("input").inputValue()) === "" && (await form.locator("textarea").inputValue()) === "";
  let card = panel.locator(".memory-card").filter({ hasText: "语言偏好" });
  const newVisible = (await card.count()) === 1;
  await card.getByRole("switch").click();
  await page.waitForTimeout(250);
  const toggled = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "update_memory").at(-1) ?? null);
  card = panel.locator(".memory-card").filter({ hasText: "语言偏好" });
  const disabledText = (await card.innerText()).replace(/\s+/g, " ");
  await card.getByRole("button", { name: "编辑" }).click();
  await page.waitForTimeout(120);
  const editor = card.locator(".edit-block");
  await editor.locator("input").fill("语言偏好-改");
  await editor.locator("textarea").fill("回答默认使用简体中文。");
  await editor.getByRole("button", { name: "保存" }).click();
  await page.waitForTimeout(300);
  const edited = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "update_memory").at(-1) ?? null);
  card = panel.locator(".memory-card").filter({ hasText: "语言偏好-改" });
  const editedText = (await card.innerText()).replace(/\s+/g, " ");
  await panel.getByRole("button", { name: /导出记忆/ }).click();
  await page.waitForTimeout(200);
  const exportCalled = await page.evaluate(() => (window.__uiCalls ?? []).some((call) => call.cmd === "export_memories"));
  const exportNoticeText = (await panel.innerText()).replace(/\s+/g, " ");
  let confirmMessage = "";
  page.once("dialog", async (dialog) => {
    confirmMessage = dialog.message();
    await dialog.accept();
  });
  const deleteCard = panel.locator(".memory-card").filter({ hasText: "周报时间" });
  await deleteCard.getByRole("button", { name: "删除" }).click();
  await page.waitForTimeout(300);
  const deleted = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "delete_memory").at(-1) ?? null);
  const afterDeleteText = (await panel.innerText()).replace(/\s+/g, " ");
  await page.screenshot({ path: path.join(outDir, "ui-36-global-memory.png") });
  console.log(
    "global-memory:",
    "initialCards:",
    initialCards,
    "sources:",
    initialText.includes("回答偏好") && initialText.includes("手动") && initialText.includes("助手写入"),
    "createInput:",
    JSON.stringify(created?.args?.input ?? null),
    "createdVisible:",
    newVisible && afterAddText.includes("全局记忆已添加"),
    "formCleared:",
    formCleared,
    "togglePatch:",
    JSON.stringify(toggled?.args?.patch ?? null),
    "disabledUi:",
    disabledText.includes("已停用"),
    "editPatch:",
    JSON.stringify(edited?.args?.patch ?? null),
    "editedUi:",
    editedText.includes("回答默认使用简体中文"),
    "exportCalled:",
    exportCalled && exportNoticeText.includes("memories-test.md"),
    "deleteId:",
    JSON.stringify(deleted?.args?.id ?? null),
    "deletedUi:",
    !afterDeleteText.includes("周报时间") && confirmMessage.includes("删除这条记忆"),
    "errors:",
    errors,
  );
  await browser.close();
}

// 32) Knowledge: hybrid search, empty-note, document edit/chunks, duplicate add, and index clearing.
{
  const detail = {
    id: "doc-1",
    title: "周报模板",
    content: "第一段正文。\n\n第二段正文，写清楚本周完成与下周计划。",
    bytes: 77,
    chunks: [
      { seq: 0, text: "第一段正文。", chars: 6 },
      { seq: 1, text: "第二段正文，写清楚本周完成与下周计划。", chars: 19 },
    ],
    source: "auto",
    sourceId: "task-digest-9",
    keywords: ["周报", "计划"],
    createdAt: now,
    updatedAt: now,
  };
  const summary = {
    id: "doc-1",
    title: "周报模板",
    bytes: 77,
    chunkCount: 2,
    indexed: 2,
    source: "auto",
    keywords: ["周报", "计划"],
    createdAt: now,
    updatedAt: now,
  };
  const mocks = makeMocks({
    list_documents: [summary],
    documents_detail: { "doc-1": detail },
    knowledge_search_by_query: {
      "周报": {
        hits: [
          { chunkId: "doc-1:1", documentId: "doc-1", title: "周报模板", content: "第二段正文，写清楚本周完成与下周计划。", score: 0.914, seq: 1 },
        ],
        mode: "hybrid",
        note: null,
      },
      "不存在": {
        hits: [],
        mode: "keyword",
        note: "向量索引为空，本次使用关键词匹配。",
      },
    },
  });
  mocks.embedding_status = {
    ...mocks.embedding_status,
    docs: 1,
    docsIndexed: 1,
    docsMissing: 0,
    chunks: 2,
    indexed: 2,
    model: "text-embedding-3-small",
    dim: 1536,
  };
  const { browser, page, errors } = await open(mocks);
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "记忆" }).click();
  await page.locator(".memory-section-tab").filter({ hasText: "知识库" }).click();
  await page.waitForTimeout(300);
  const pageRoot = page.locator(".knowledge-page");
  const indexPanel = pageRoot.locator(".index-panel");
  const indexText = (await indexPanel.innerText()).replace(/\s+/g, " ");
  const indexOk =
    indexText.includes("已索引文档") &&
    indexText.includes("1/1 篇") &&
    indexText.includes("缺失文档") &&
    indexText.includes("0 篇") &&
    indexText.includes("2/2 块") &&
    indexText.includes("text-embedding-3-small") &&
    indexText.includes("1536 维");
  const searchInput = pageRoot.locator(".search-row input");
  await searchInput.fill("周报");
  await pageRoot.getByRole("button", { name: "检索" }).click();
  await page.waitForTimeout(250);
  const searchCalls = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "search_knowledge"));
  const hybridText = (await pageRoot.innerText()).replace(/\s+/g, " ");
  const hitText = (await pageRoot.locator(".hit-card").first().innerText()).replace(/\s+/g, " ");
  await pageRoot.locator(".hit-list").scrollIntoViewIfNeeded();
  await page.screenshot({ path: path.join(outDir, "ui-37-knowledge-search.png") });
  await searchInput.fill("不存在");
  await pageRoot.getByRole("button", { name: "检索" }).click();
  await page.waitForTimeout(250);
  const emptyText = (await pageRoot.innerText()).replace(/\s+/g, " ");
  const emptyCardCount = await pageRoot.locator(".hit-card").count();
  await pageRoot.locator(".search-row").getByRole("button", { name: "清空", exact: true }).click();
  await page.waitForTimeout(150);
  const docCard = pageRoot.locator(".doc-card-item").filter({ hasText: "周报模板" });
  const docCardText = (await docCard.innerText()).replace(/\s+/g, " ");
  await docCard.getByRole("button", { name: "查看 / 编辑" }).click();
  await page.waitForTimeout(250);
  const editor = docCard.locator(".doc-editor");
  await editor.waitFor();
  const editorOpened = (await editor.locator(".chunk-card").count()) === 2;
  const initialEditorText = (await editor.innerText()).replace(/\s+/g, " ");
  const initialTitleValue = await editor.locator(".field input").inputValue();
  await editor.scrollIntoViewIfNeeded();
  await page.screenshot({ path: path.join(outDir, "ui-39-knowledge-editor.png") });
  await editor.locator(".field input").fill("周报模板（新版）");
  await editor.locator(".field textarea").fill("整合后的周报说明，只剩一个分块。");
  await editor.getByRole("button", { name: "保存修改" }).click();
  await page.waitForTimeout(350);
  const updateCall = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "update_document").at(-1) ?? null);
  const afterUpdateText = (await pageRoot.innerText()).replace(/\s+/g, " ");
  const editedCard = pageRoot.locator(".doc-card-item").filter({ hasText: "周报模板（新版）" });
  const updatedEditorText = (await editedCard.locator(".doc-editor").innerText()).replace(/\s+/g, " ");
  const updatedChunkCount = await editedCard.locator(".chunk-card").count();
  const updatedMeta = (await editedCard.locator(".doc-editor-meta").innerText()).replace(/\s+/g, " ");
  const addForm = pageRoot.locator(".knowledge-add-form");
  await addForm.locator(".field input").fill("重复资料");
  await addForm.locator("textarea").fill("重复的正文内容。");
  await pageRoot.getByRole("button", { name: "导入知识库" }).click();
  await page.waitForTimeout(300);
  const firstAdd = await page.evaluate(() => ({ ...(window.__lastDocumentSave ?? {}) }));
  const firstNotice = (await page.locator(".knowledge-page > .notice").allInnerTexts()).join(" ").replace(/\s+/g, " ");
  const countAfterFirst = await pageRoot.locator(".doc-card-item").count();
  await addForm.locator(".field input").fill("重复资料");
  await addForm.locator("textarea").fill("重复的正文内容。");
  await pageRoot.getByRole("button", { name: "导入知识库" }).click();
  await page.waitForTimeout(300);
  const secondAdd = await page.evaluate(() => ({ ...(window.__lastDocumentSave ?? {}) }));
  const secondNotice = (await page.locator(".knowledge-page > .notice").allInnerTexts()).join(" ").replace(/\s+/g, " ");
  const countAfterSecond = await pageRoot.locator(".doc-card-item").count();
  const addCalls = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "add_document"));
  let clearConfirm = "";
  page.once("dialog", async (dialog) => {
    clearConfirm = dialog.message();
    await dialog.accept();
  });
  await indexPanel.getByRole("button", { name: "清空向量索引" }).click();
  await page.waitForTimeout(300);
  const clearCall = await page.evaluate(() => (window.__uiCalls ?? []).filter((call) => call.cmd === "clear_embedding_index").at(-1) ?? null);
  const afterClearText = (await pageRoot.innerText()).replace(/\s+/g, " ");
  await indexPanel.scrollIntoViewIfNeeded();
  await page.screenshot({ path: path.join(outDir, "ui-38-knowledge-edit-index.png") });
  console.log(
    "knowledge-redesign:",
    "indexStats:", indexOk,
    "searchHybrid:", hybridText.includes("混合检索") && hybridText.includes("命中 1 个片段") && hitText.includes("周报模板") && hitText.includes("第 2 块") && hitText.includes("分数 0.914"),
    "searchCall:", JSON.stringify(searchCalls[0]?.args ?? null),
    "emptyNote:", emptyText.includes("没有命中") && emptyText.includes("向量索引为空，本次使用关键词匹配。") && emptyText.includes("关键词检索") && emptyCardCount === 0,
    "docCard:", docCardText.includes("自动整理") && docCardText.includes("已索引 2/2 块") && docCardText.includes("关键词") && docCardText.includes("周报"),
    "editorOpened:", editorOpened && initialTitleValue === "周报模板" && initialEditorText.includes("分块数：2 · 字符数：27") && initialEditorText.includes("第 1 块") && initialEditorText.includes("6 字符"),
    "updatePatch:", JSON.stringify(updateCall?.args?.patch ?? null),
    "updateNotice:", afterUpdateText.includes("文档已更新：周报模板（新版）") && afterUpdateText.includes("向量索引已更新。"),
    "chunksRefreshed:", updatedChunkCount === 1 && updatedMeta.includes("分块数：1 · 字符数：16") && updatedEditorText.includes("整合后的周报说明"),
    "addFirst:", firstAdd.duplicate === false && firstNotice.includes("已保存文档「重复资料」。") && firstNotice.includes("已写入向量索引。") && countAfterFirst === 2,
    "addDuplicate:", secondAdd.duplicate === true && secondNotice.includes("文档已存在，未重复导入：重复资料") && countAfterSecond === 2,
    "addInputs:", JSON.stringify(addCalls.map((call) => call.args?.input?.sourcePath)),
    "clearConfirm:", clearConfirm.includes("只删除向量数据"),
    "clearCalled:", Boolean(clearCall),
    "clearNotice:", afterClearText.includes("已清空向量索引：删除 2 条向量") && afterClearText.includes("已索引 0/1 块"),
    "errors:",
    errors,
  );
  await browser.close();
}

// 39b) Memory and knowledge base share one settings entry with sub-tabs.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-modal").waitFor();
  const topLabels = (await page.locator(".settings-tab").allInnerTexts()).map((text) => text.trim().split("\n")[0].trim());
  const knowledgeTopTabs = await page.locator(".settings-tab").filter({ hasText: "知识库" }).count();
  const memoryTopTabs = await page.locator(".settings-tab").filter({ hasText: "记忆" }).count();
  await page.locator(".settings-tab").filter({ hasText: "记忆" }).click();
  await page.waitForTimeout(200);
  const subLabels = (await page.locator(".memory-sections [role=tab]").allInnerTexts()).map((text) => text.trim());
  const promptVisible = await page.locator(".partner-panel").isVisible();
  const autoHiddenByDefault = (await page.locator(".auto-memory-panel").count()) === 0;
  const globalHiddenByDefault = (await page.locator(".global-memory-panel").count()) === 0;
  const knowledgeHiddenByDefault = (await page.locator(".knowledge-page").count()) === 0;
  await page.locator(".memory-section-tab").filter({ hasText: "自动记忆" }).click();
  await page.waitForTimeout(150);
  const autoVisible = await page.locator(".auto-memory-panel").isVisible();
  await page.locator(".memory-section-tab").filter({ hasText: "全局记忆" }).click();
  await page.waitForTimeout(150);
  const globalVisible = await page.locator(".global-memory-panel").isVisible();
  await page.locator(".memory-section-tab").filter({ hasText: "知识库" }).click();
  await page.waitForTimeout(200);
  const knowledgeVisible = await page.locator(".knowledge-page").isVisible();
  const knowledgeInsideMemory = (await page.locator(".memory-page .knowledge-page").count()) === 1;
  const selectedTab = (await page.locator(".memory-sections [role=tab][aria-selected=true]").innerText()).trim();
  await page.screenshot({ path: path.join(outDir, "ui-39b-unified-memory-knowledge.png") });
  console.log(
    "memory-knowledge-merged:",
    "topTabs", JSON.stringify(topLabels),
    "singleTopEntry", memoryTopTabs === 1 && knowledgeTopTabs === 0,
    "subTabs", JSON.stringify(subLabels),
    "subTabsOrder", JSON.stringify(subLabels) === JSON.stringify(["自定义提示词", "全局记忆", "自动记忆", "知识库"]),
    "defaultPromptOnly", promptVisible && autoHiddenByDefault && globalHiddenByDefault && knowledgeHiddenByDefault,
    "auto", autoVisible,
    "global", globalVisible,
    "knowledge", knowledgeVisible && knowledgeInsideMemory,
    "selected", JSON.stringify(selectedTab),
    "errors:", errors,
  );
  await browser.close();
}

// 40) Window chrome buttons stay visible and hit-testable above settings backdrops.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-modal").waitFor();
  await page.waitForTimeout(150);
  const controls = await page.evaluate(() =>
    Array.from(document.querySelectorAll(".window-control")).map((element) => {
      const rect = element.getBoundingClientRect();
      const style = getComputedStyle(element);
      const hit = document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2);
      const chrome = document.querySelector(".window-chrome")?.getBoundingClientRect();
      const backdrop = document.querySelector(".settings-backdrop");
      return {
        label: element.getAttribute("aria-label"),
        hitSelf: hit === element || element.contains(hit),
        visible:
          rect.width > 0 &&
          rect.height > 0 &&
          rect.left >= 0 &&
          rect.top >= 0 &&
          rect.right <= window.innerWidth &&
          rect.bottom <= window.innerHeight &&
          Boolean(chrome && rect.top >= chrome.top && rect.bottom <= chrome.bottom),
        color: style.color,
        opacity: style.opacity,
        chromeZ: Number(getComputedStyle(document.querySelector(".window-chrome")).zIndex),
        backdropZ: backdrop ? Number(getComputedStyle(backdrop).zIndex) : 0,
      };
    }),
  );
  const labels = controls.map((item) => item.label);
  const allVisible = controls.length === 3 && controls.every((item) => item.visible);
  const allHit = controls.length === 3 && controls.every((item) => item.hitSelf);
  const aboveBackdrop = controls.length === 3 && controls.every((item) => item.chromeZ > item.backdropZ);
  const visibleColor = controls.length === 3 && controls.every((item) => item.opacity === "1" && item.color !== "rgba(0, 0, 0, 0)");
  const chromeStyle = await page.evaluate(() => {
    const chrome = document.querySelector(".window-chrome");
    const backdrop = document.querySelector(".settings-backdrop");
    return {
      chromeBackground: getComputedStyle(chrome).backgroundImage,
      backdropBackground: backdrop ? getComputedStyle(backdrop).backgroundColor : "",
    };
  });
  const dimmed = chromeStyle.chromeBackground.includes("rgb(167, 167, 168)") && chromeStyle.chromeBackground.includes("rgb(164, 164, 165)");
  await page.screenshot({ path: path.join(outDir, "ui-40-window-controls-visible.png") });
  console.log(
    "window-controls-visible:",
    "labels", JSON.stringify(labels),
    "visible", allVisible,
    "hit", allHit,
    "aboveBackdrop", aboveBackdrop,
    "visibleColor", visibleColor,
    "dimmedWithBackdrop", dimmed,
    "controls", JSON.stringify(controls),
    "errors:", errors,
  );
  await browser.close();
}

console.log("done");
