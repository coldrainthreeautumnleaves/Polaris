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
    kind: "preference",
    scope: "global",
    content: "回答时优先给出结论，再补充依据。",
    sourceType: "explicit",
    sourceId: null,
    importance: 0.8,
    confidence: 1,
    createdAt: now,
    updatedAt: now,
    expiresAt: null,
    status: "active",
    supersedesId: null,
  },
  {
    id: "a1b2c3d4-0000-4000-8000-000000000002",
    kind: "fact",
    scope: "work",
    content: "周报每周五下午提交。",
    sourceType: "explicit",
    sourceId: null,
    importance: 0.6,
    confidence: 0.9,
    createdAt: now,
    updatedAt: now,
    expiresAt: null,
    status: "active",
    supersedesId: null,
  },
];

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
    embedding_status: {
      configured: true,
      embeddingModel: "text-embedding-3-small",
      hasApiKey: true,
      memoryTotal: memories.length,
      memoryEmbedded: memories.length,
      chunkTotal: 1,
      chunkEmbedded: 1,
      indexStale: false,
      staleMemoryEmbeddings: 0,
      staleChunkEmbeddings: 0,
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
    list_documents: [],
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
    let pauseFlag = false;
    let terminalCancelled = false;
    window.__speechTranscript = "这是语音测试";
    window.__spoken = [];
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
    if (!window.speechSynthesis) {
      Object.defineProperty(window, "speechSynthesis", { value: { speak() { }, cancel() { } }, configurable: true });
    }
    if (typeof window.SpeechSynthesisUtterance === "undefined") {
      window.SpeechSynthesisUtterance = class {
        constructor(text) { this.text = text; this.lang = ""; }
      };
    }
    if (window.speechSynthesis) {
      window.speechSynthesis.speak = (utterance) => {
        window.__spoken.push(utterance.text);
      };
      window.speechSynthesis.cancel = () => { };
    }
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
        if (cmd === "pet_get_state") {
          if (window.__petSkin === undefined) window.__petSkin = String(mockData.petSkin ?? "star");
          return { visible: Boolean(window.__petVisible), size: Number(window.__petSize ?? 176), clickThrough: Boolean(window.__petClickThrough), moveFrequency: window.__petMoveFrequency ?? "medium", skin: window.__petSkin ?? "star" };
        }
        if (cmd === "pet_set_visible") {
          window.__petVisible = Boolean(args.visible);
          return { visible: window.__petVisible, size: Number(window.__petSize ?? 176), clickThrough: Boolean(window.__petClickThrough), moveFrequency: window.__petMoveFrequency ?? "medium", skin: window.__petSkin ?? "star" };
        }
        if (cmd === "pet_set_size") {
          window.__petSize = Number(args.size);
          return { visible: Boolean(window.__petVisible), size: window.__petSize, clickThrough: Boolean(window.__petClickThrough), moveFrequency: window.__petMoveFrequency ?? "medium", skin: window.__petSkin ?? "star" };
        }
        if (cmd === "pet_set_click_through") {
          window.__petClickThrough = Boolean(args.enabled);
          return { visible: Boolean(window.__petVisible), size: Number(window.__petSize ?? 176), clickThrough: window.__petClickThrough, moveFrequency: window.__petMoveFrequency ?? "medium", skin: window.__petSkin ?? "star" };
        }
        if (cmd === "pet_set_move_frequency") {
          window.__petMoveFrequency = String(args.frequency ?? "medium");
          return { visible: Boolean(window.__petVisible), size: Number(window.__petSize ?? 176), clickThrough: Boolean(window.__petClickThrough), moveFrequency: window.__petMoveFrequency, skin: window.__petSkin ?? "star" };
        }
        if (cmd === "pet_set_skin") {
          window.__petSkin = String(args.skin ?? "star");
          return { visible: Boolean(window.__petVisible), size: Number(window.__petSize ?? 176), clickThrough: Boolean(window.__petClickThrough), moveFrequency: window.__petMoveFrequency ?? "medium", skin: window.__petSkin };
        }
        if (cmd === "pet_save_position") {
          return null;
        }
        if (cmd === "pet_start_fall") {
          window.__lastFallArgs = args ?? {};
          return true;
        }
        if (cmd === "pet_cancel_fall") {
          return null;
        }
        if (cmd === "pet_drag_start") {
          window.__petDragStartedAt = performance.now();
          return null;
        }
        if (cmd === "pet_drag_state") {
          const elapsed = performance.now() - Number(window.__petDragStartedAt ?? 0);
          if (!Number.isFinite(elapsed) || elapsed < 0) return { active: false, done: false, revolutions: 0, signedDegrees: 0, direction: 0 };
          if (elapsed < 950) {
            const revolutions = Math.min(1.499, elapsed / 600);
            return { active: true, done: false, revolutions, signedDegrees: revolutions * 360, direction: 1 };
          }
          return { active: false, done: true, revolutions: 1.5, signedDegrees: 540, direction: 1 };
        }
        if (cmd === "pet_walk_step") {
          window.__petWalks = Number(window.__petWalks ?? 0) + 1;
          window.__lastPetWalkDirection = args.direction ?? 1;
          return args.direction ?? 1;
        }
        if (cmd === "agent_send") {
          const taskId = args.taskId ?? "stream-task";
          const streamId = `stream-${Date.now()}`;
          const nowIso = new Date().toISOString();
          if (!args.taskId) {
            const title = Array.from((args.content ?? "").split(/\r?\n/, 1)[0] ?? "新任务").slice(0, 80).join("");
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
              { id: 101, role: "user", content: args.content, reasoningContent: "", toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
            ],
            pending: [],
            memoryReferences: [],
            knowledgeReferences: [],
          });
          cancelFlag = false;
          pauseFlag = false;
          const waitWhilePaused = async () => {
            while (pauseFlag) {
              if (cancelFlag) return false;
              await new Promise((resolve) => setTimeout(resolve, 20));
            }
            return !cancelFlag;
          };
          emitTauri("agent-stream", { taskId, streamId, kind: "start", delta: "" });
          await new Promise((resolve) => setTimeout(resolve, 120));
          if (!(await waitWhilePaused())) return cancelledView();
          emitTauri("agent-stream", { taskId, streamId, kind: "reasoning_delta", delta: reasoning });
          await new Promise((resolve) => setTimeout(resolve, 120));
          if (!(await waitWhilePaused())) return cancelledView();
          emitTauri("agent-stream", { taskId, streamId, kind: "content_delta", delta: "这是流式输出的正文，" });
          await new Promise((resolve) => setTimeout(resolve, 500));
          if (!(await waitWhilePaused())) return cancelledView();
          emitTauri("agent-stream", { taskId, streamId, kind: "content_delta", delta: "正在逐字显示。" });
          await new Promise((resolve) => setTimeout(resolve, 250));
          if (!(await waitWhilePaused())) return cancelledView();
          return {
            taskId,
            status: "completed",
            messages: [
              { id: 101, role: "user", content: args.content, reasoningContent: "", toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
              { id: 102, role: "assistant", content: answer, reasoningContent: reasoning, toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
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
        if (cmd === "agent_pause") {
          pauseFlag = Boolean(args.paused);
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
        if (cmd === "agent_retry") {
          const nowIso = new Date().toISOString();
          return {
            taskId: args.taskId,
            status: "completed",
            messages: [
              { id: 301, role: "user", content: "测试取消", reasoningContent: "", toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
              { id: 302, role: "assistant", content: "重试成功", reasoningContent: "", toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
            ],
            pending: [],
            memoryReferences: [],
            knowledgeReferences: [],
          };
        }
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
        if (cmd === "create_task") {
          const task = {
            id: `companion-task-${Date.now()}`,
            title: args.input?.title ?? "伙伴",
            status: "active",
            workingDir: args.input?.workingDir ?? null,
            createdAt: new Date().toISOString(),
            updatedAt: new Date().toISOString(),
          };
          window.__companionTaskId = task.id;
          window.__companionView = { taskId: task.id, status: "idle", messages: [], pending: [], memoryReferences: [], knowledgeReferences: [] };
          mockData.list_tasks = Array.isArray(mockData.list_tasks) ? [task, ...mockData.list_tasks] : [task];
          return task;
        }
        if (cmd === "agent_get_state" && args.taskId === window.__companionTaskId) {
          return window.__companionView ?? null;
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
  for (const tab of ["data", "memory", "knowledge", "terminal", "capabilities", "appearance"]) {
    await page.locator(".settings-tab").filter({ hasText: { data: "数据与审计", memory: "记忆", knowledge: "知识库", terminal: "终端", capabilities: "能力", appearance: "外观" }[tab] }).click();
    await page.waitForTimeout(250);
    await page.screenshot({ path: path.join(outDir, `ui-03-settings-${tab}.png`) });
    console.log(`tab ${tab}:`, (await page.locator(".settings-content").innerText()).slice(0, 300));
  }
  await page.locator(".settings-close-button").click();
  await page.waitForTimeout(200);
  console.log("settings closed:", (await page.locator(".settings-modal").count()) === 0);
  await browser.close();
}

{
  const { browser, page, errors } = await open(makeMocks({ petSkin: "dafeiyu" }), { width: 280, height: 280 }, "/pet.html");
  const rig = page.locator(".pet-rig");
  await page.locator(".pet-rig[data-rig='walk']").waitFor();
  await page.waitForFunction(() => (window.__petWalks ?? 0) > 0);
  await page.locator("svg.pet-whale-svg").waitFor();
  await page.waitForTimeout(350);
  const rigInfo = await rig.evaluate((element) => {
    const svg = element.querySelector("svg.pet-whale-svg");
    return { engine: element.dataset.rigEngine, viewBox: svg?.getAttribute("viewBox") ?? "", nodes: svg ? svg.querySelectorAll("*").length : 0 };
  });
  const kitLayout = await rig.evaluate((element) => {
    const rect = element.getBoundingClientRect();
    const canvas = element.querySelector("canvas");
    const cr = canvas?.getBoundingClientRect();
    const style = getComputedStyle(element);
    return { rect: [Math.round(rect.x), Math.round(rect.y), Math.round(rect.width), Math.round(rect.height)], canvasRect: cr ? [Math.round(cr.width), Math.round(cr.height)] : null, scale: style.scale, aspect: style.aspectRatio };
  });
  const frameA = await page.locator(".pet-sprite").screenshot();
  await page.waitForTimeout(220);
  const frameB = await page.locator(".pet-sprite").screenshot();
  const framesChanged = Buffer.compare(frameA, frameB) !== 0;
  await page.waitForTimeout(100);
  const facingDirection = await page.evaluate(() => window.__lastPetWalkDirection);
  const clipId = await rig.getAttribute("data-clip-id");
  const mirrored = await rig.getAttribute("data-mirrored");
  const facingOk = clipId === "walk" && mirrored === String(facingDirection === -1);
  console.log("pet-skin-dafeiyu:", "rig:", "walk", "engine:", rigInfo.engine, "svgNodes:", rigInfo.nodes, "viewBox:", rigInfo.viewBox, "clip:", clipId, "layout:", JSON.stringify(kitLayout), "framesChanged:", framesChanged, "facingDirection:", facingDirection, "facingOk:", facingOk, "errors:", errors);
  await page.screenshot({ path: path.join(outDir, "ui-37-pet-dafeiyu.png") });
  if (process.env.UI_RIG_SEQUENCE) {
    for (let i = 0; i < 12; i++) {
      await page.screenshot({ path: path.join(outDir, `rig-seq-${String(i).padStart(2, "0")}.png`) });
      await page.waitForTimeout(70);
    }
  }
  // Force the leftward branch (the rig is drawn facing right).
  await page.addInitScript(() => { Math.random = () => 0.1; });
  await page.reload({ waitUntil: "networkidle" });
  await page.locator(".pet-rig[data-rig='walk']").waitFor();
  await page.waitForFunction(() => (window.__petWalks ?? 0) > 0);
  const leftDirection = await page.evaluate(() => window.__lastPetWalkDirection);
  const leftClip = await rig.getAttribute("data-clip-id");
  const leftMirrored = await rig.getAttribute("data-mirrored");
  console.log("pet-skin-dafeiyu-left:", "facingDirection:", leftDirection, "clip:", leftClip, "mirrored:", leftMirrored, "facingOk:", leftDirection === -1 && leftClip === "walk" && leftMirrored === "true", "errors:", errors);
  // Force the rightward branch too.
  await page.addInitScript(() => { Math.random = () => 0.9; });
  await page.reload({ waitUntil: "networkidle" });
  await page.locator(".pet-rig[data-rig='walk']").waitFor();
  await page.waitForFunction(() => (window.__petWalks ?? 0) > 0);
  const rightDirection = await page.evaluate(() => window.__lastPetWalkDirection);
  const rightClip = await rig.getAttribute("data-clip-id");
  const rightMirrored = await rig.getAttribute("data-mirrored");
  console.log("pet-skin-dafeiyu-right:", "facingDirection:", rightDirection, "clip:", rightClip, "mirrored:", rightMirrored, "facingOk:", rightDirection === 1 && rightClip === "walk" && rightMirrored === "false", "errors:", errors);
  await page.screenshot({ path: path.join(outDir, "ui-37-pet-dafeiyu-right.png") });
  // A mid-walk pause shows the self-made idle rig instead of the walk pose.
  await page.waitForFunction(() => document.querySelector(".pet-shell")?.dataset.action === "pause", null, { timeout: 6000 });
  await page.waitForTimeout(120);
  const pauseRigCount = await page.locator(".pet-rig[data-rig='idle']").count();
  const pauseVideoCount = await page.locator(".pet-art-clip").count();
  console.log("pet-action-pause:", "idleRig:", pauseRigCount === 1, "videoGone:", pauseVideoCount === 0, "errors:", errors);
  await page.screenshot({ path: path.join(outDir, "ui-38-pet-pause.png") });
  // Click reactions drive the GPT animation sheet player through wave/cheer.
  await page.locator(".pet-sprite").click();
  await page.waitForFunction(() => document.querySelector(".pet-shell")?.dataset.clip === "wave", null, { timeout: 2000 });
  await page.locator(".pet-rig[data-rig='wave']").waitFor();
  await page.waitForTimeout(250);
  const waveFrame = await page.locator(".pet-sprite").screenshot();
  await page.waitForTimeout(140);
  const waveFrame2 = await page.locator(".pet-sprite").screenshot();
  console.log("pet-action-wave:", "rig:", "wave", "framesChanged:", Buffer.compare(waveFrame, waveFrame2) !== 0, "errors:", errors);
  await page.screenshot({ path: path.join(outDir, "ui-38-pet-wave.png") });
  await page.locator(".pet-sprite").click();
  await page.waitForFunction(() => document.querySelector(".pet-shell")?.dataset.clip === "cheer", null, { timeout: 2000 });
  await page.locator(".pet-rig[data-rig='cheer']").waitFor();
  await page.waitForTimeout(250);
  const cheerFrame = await page.locator(".pet-sprite").screenshot();
  await page.waitForTimeout(140);
  const cheerFrame2 = await page.locator(".pet-sprite").screenshot();
  console.log("pet-action-cheer:", "rig:", "cheer", "framesChanged:", Buffer.compare(cheerFrame, cheerFrame2) !== 0, "errors:", errors);
  await page.screenshot({ path: path.join(outDir, "ui-38-pet-cheer.png") });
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
        toolCalls: [{ id: "call_2", name: "remember_memory", arguments: { content: "周报每周五下午提交。", kind: "fact", scope: "work" } }],
        toolCallId: null,
        name: null,
        createdAt: now,
      },
    ],
    pending: [
      {
        callId: "call_2",
        name: "remember_memory",
        arguments: { content: "周报每周五下午提交。", kind: "fact", scope: "work", importance: 0.7 },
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
    indexStale: false,
    staleMemoryEmbeddings: 0,
    staleChunkEmbeddings: 0,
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

// 6) Sending a message shows the user bubble immediately, keeps the button label
//    stable and streams the answer into the same chat stream.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".composer textarea").fill("测试流式发送");
  await page.locator(".composer button[type=submit]").click();
  await page.waitForTimeout(30);
  const earlyPending = await page.locator(".pending-user-bubble").count();
  const earlyLive = await page.locator(".live-bubble").count();
  const earlyButton = (await page.locator(".composer button[type=submit]").innerText()).trim();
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

// 9) Stop a live model response and retry the last user message.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".composer textarea").fill("测试取消");
  await page.locator(".composer button[type=submit]").click();
  await page.waitForTimeout(160);
  const stopCount = await page.locator(".composer-stop").count();
  if (stopCount > 0) await page.locator(".composer-stop").click();
  await page.waitForTimeout(450);
  const cancelledLabel = (await page.locator(".chat-title .eyebrow").innerText()).trim();
  const retryCount = await page.getByRole("button", { name: "重试" }).count();
  await page.screenshot({ path: path.join(outDir, "ui-13-chat-cancelled.png") });
  if (retryCount > 0) {
    await page.getByRole("button", { name: "重试" }).click();
  }
  await page.waitForTimeout(300);
  const retriedLabel =
    (await page.locator(".chat-title .eyebrow").count()) > 0
      ? (await page.locator(".chat-title .eyebrow").innerText()).trim()
      : "对话";
  const retriedRows = await page.locator(".bubble-row").count();
  console.log(
    "cancel-retry: stop",
    stopCount,
    "cancelled",
    cancelledLabel,
    "retry",
    retryCount,
    "afterRetry",
    retriedLabel,
    "rows",
    retriedRows,
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-14-chat-retried.png") });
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

// 11) Pause freezes the live stream and continue lets it finish.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".composer textarea").fill("测试暂停继续");
  await page.locator(".composer button[type=submit]").click();
  await page.waitForTimeout(140);
  await page.locator(".composer-pause").click();
  await page.waitForTimeout(200);
  const pausedLabel = (await page.locator(".chat-title .eyebrow").innerText()).trim();
  const pausedButton = (await page.locator(".composer-pause").innerText()).trim();
  const beforeText = await page.locator(".live-bubble").innerText();
  await page.waitForTimeout(450);
  const duringText = await page.locator(".live-bubble").innerText();
  await page.locator(".composer-pause").click();
  await page.waitForTimeout(100);
  const resumedLabel = (await page.locator(".composer-pause").innerText()).trim();
  await page.waitForTimeout(1400);
  const finalRows = await page.locator(".bubble-row").count();
  const finalLabel =
    (await page.locator(".chat-title .eyebrow").count()) > 0
      ? (await page.locator(".chat-title .eyebrow").innerText()).trim()
      : "对话";
  console.log(
    "pause-resume: paused",
    pausedLabel,
    "button",
    pausedButton,
    "frozen",
    beforeText === duringText,
    "resumedButton",
    resumedLabel,
    "final",
    finalLabel,
    "rows",
    finalRows,
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-15-chat-paused-resumed.png") });
  await browser.close();
}

// 12) A local text file can be read into the knowledge import form.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "知识库" }).click();
  await page.waitForTimeout(150);
  await page.locator(".file-import-input").setInputFiles({
    name: "本地资料.md",
    mimeType: "text/markdown",
    buffer: Buffer.from("# 本地资料\n\n这是从本地文件读取的知识库测试内容。"),
  });
  const loadedTitle = await page.locator(".settings-modal .field input").first().inputValue();
  const loadedBody = await page.locator(".settings-modal .field textarea").inputValue();
  await page.screenshot({ path: path.join(outDir, "ui-16-knowledge-file-import.png") });
  await page.getByRole("button", { name: "导入知识库" }).click();
  await page.waitForTimeout(250);
  const afterTitle = await page.locator(".settings-modal .field input").first().inputValue();
  const afterBody = await page.locator(".settings-modal .field textarea").inputValue();
  console.log(
    "knowledge-file-import: title",
    JSON.stringify(loadedTitle),
    "bodyLoaded",
    loadedBody.includes("本地文件读取"),
    "cleared",
    afterTitle === "" && afterBody === "",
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

// 15) A changed embedding model marks the old index as stale.
{
  const mocks = makeMocks();
  mocks.embedding_status = {
    ...mocks.embedding_status,
    indexStale: true,
    memoryEmbedded: 0,
    chunkEmbedded: 0,
    staleMemoryEmbeddings: 1,
    staleChunkEmbeddings: 1,
  };
  const { browser, page, errors } = await open(mocks);
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(250);
  const panelText = (await page.locator(".settings-content").innerText()).replace(/\s+/g, " ");
  const rebuildButton = page.getByRole("button", { name: "重建向量索引" });
  console.log(
    "embedding-stale:",
    panelText.includes("旧 embedding 模型向量"),
    "rebuildEnabled:",
    await rebuildButton.isEnabled(),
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

// 17) Cancel a running terminal command from the Settings terminal page.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.locator(".sidebar-settings-button").click();
  await page.locator(".settings-tab").filter({ hasText: "终端" }).click();
  await page.waitForTimeout(200);
  await page.locator(".terminal-panel textarea").fill("long task");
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
  await page.locator(".terminal-panel textarea").fill("background finish");
  await page.getByRole("button", { name: "后台运行" }).click();
  await page.waitForTimeout(220);
  const startedCard = page.locator(".background-task").filter({ hasText: "background finish" });
  const startedText = (await startedCard.innerText()).replace(/\s+/g, " ");
  await page.waitForTimeout(1100);
  const finishedText = (await startedCard.innerText()).replace(/\s+/g, " ");
  await page.locator(".terminal-panel textarea").fill("background long");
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
  let modalWidth = 0;
  let modalWithinViewport = true;
  let modalBottomWithinViewport = true;
  for (const tab of ["服务商", "数据与审计", "记忆", "知识库", "终端", "能力", "外观"]) {
    await page.locator(".settings-tab").filter({ hasText: tab }).click();
    await page.waitForTimeout(160);
    const metrics = await page.evaluate(() => {
      const modal = document.querySelector(".settings-modal");
      const rect = modal?.getBoundingClientRect();
      return {
        viewport: window.innerWidth,
        docScroll: document.documentElement.scrollWidth,
        modalWidth: rect ? Math.round(rect.width) : 0,
        modalWithinViewport: rect ? rect.right <= window.innerWidth + 1 : false,
        modalBottomWithinViewport: rect ? rect.bottom <= window.innerHeight + 1 : false,
      };
    });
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
  console.log("reflow-640:", JSON.stringify(chatMetrics), JSON.stringify(settingsMetrics), "errors:", errors);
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

// 26) Desktop pet settings panel and the standalone pet window page.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(300);
  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(200);
  await page.locator(".settings-tab").filter({ hasText: "外观" }).click();
  await page.waitForTimeout(200);
  const petPanel = page.locator(".pet-settings-panel");
  await petPanel.waitFor();
  await petPanel.getByRole("button", { name: "显示桌宠" }).click();
  await page.waitForTimeout(250);
  const petStateAfterShow = await page.evaluate(() => ({ visible: window.__petVisible, size: window.__petSize ?? 176 }));
  const hideButtonShown = (await petPanel.getByRole("button", { name: "隐藏桌宠" }).count()) === 1;
  await petPanel.locator('input[type="range"]').evaluate((element) => {
    const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")?.set;
    setter?.call(element, "240");
    element.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await page.waitForTimeout(350);
  const petSizeAfter = await page.evaluate(() => window.__petSize);
  const frequencySelect = petPanel.locator(".pet-frequency-control select").first();
  const frequencyBefore = await frequencySelect.inputValue();
  await frequencySelect.selectOption("high");
  await page.waitForTimeout(120);
  const frequencyAfter = await page.evaluate(() => window.__petMoveFrequency);
  const skinSelect = petPanel.locator(".pet-skin-control select");
  const skinBefore = await skinSelect.inputValue();
  await skinSelect.selectOption("dafeiyu");
  await page.waitForTimeout(150);
  const skinAfter = await page.evaluate(() => window.__petSkin);
  const clickThroughToggle = petPanel.locator(".pet-click-through-toggle input");
  await clickThroughToggle.check();
  await page.waitForTimeout(120);
  const clickThroughOn = await page.evaluate(() => Boolean(window.__petClickThrough));
  const clickThroughChecked = await clickThroughToggle.isChecked();
  const autoSpeakToggle = page.locator(".voice-settings-panel input");
  await autoSpeakToggle.check();
  await page.waitForTimeout(80);
  const autoSpeakSaved = await page.evaluate(() => window.localStorage.getItem("desktop-agent-platform.auto-speak"));
  console.log(
    "pet-settings:",
    "shown:",
    petStateAfterShow.visible,
    "hideButton:",
    hideButtonShown,
    "size:",
    petSizeAfter,
    "frequency:",
    frequencyBefore === "medium" && frequencyAfter === "high",
    "skin:",
    skinBefore === "star" && skinAfter === "dafeiyu",
    "clickThrough:",
    clickThroughOn && clickThroughChecked,
    "autoSpeakSaved:",
    autoSpeakSaved === "1",
    "errors:",
    errors,
  );
  await page.screenshot({ path: path.join(outDir, "ui-30-pet-settings.png") });
  // The pet window can hide itself from its own X button. Even if the settings page
  // still shows the stale "隐藏桌宠" label, one click must read the fresh state and show it again.
  await page.evaluate(() => { window.__petVisible = false; });
  await petPanel.getByRole("button", { name: "隐藏桌宠" }).click();
  await page.waitForTimeout(200);
  console.log("pet-hide-sync:", "visibleAfterOneClick:", await page.evaluate(() => Boolean(window.__petVisible)), "buttonShowsHide:", (await petPanel.getByRole("button", { name: "隐藏桌宠" }).count()) === 1, "errors:", errors);
  await browser.close();
}

{
  const { browser, page, errors } = await open(makeMocks(), { width: 176, height: 176 }, "/pet.html");
  await page.waitForTimeout(250);
  const petShell = page.locator(".pet-shell");
  await petShell.waitFor();
  const art = await page.locator(".pet-art").count();
  await page.locator(".pet-sprite").click();
  await page.waitForTimeout(120);
  const bubble = (await page.locator(".pet-bubble").innerText()).trim();
  const bubbleShown = await page.locator(".pet-bubble.pet-bubble-show").count() === 1;
  const walks = await page.evaluate(() => window.__petWalks ?? 0);
  console.log("pet-window:", "art:", art, "bubbleShown:", bubbleShown, "bubble:", bubble, "walks:", walks, "errors:", errors);
  await page.screenshot({ path: path.join(outDir, "ui-31-pet-window.png") });
  await page.locator(".pet-hide").click({ force: true });
  await page.waitForTimeout(100);
  console.log("pet-hide:", "visibleAfter:", await page.evaluate(() => window.__petVisible), "errors:", errors);
  await browser.close();
}

{
  // Landing pain tiers: higher fall → stronger reaction and richer self-made FX.
  const { browser, page, errors } = await open(makeMocks({ petSkin: "dafeiyu" }), { width: 280, height: 280 }, "/pet.html");
  await page.waitForTimeout(350);
  const tiers = [
    { level: "soft", settleMs: 500, ratio: 0.15, rig: "bump", text: "唔…" },
    { level: "medium", settleMs: 1600, ratio: 0.55, rig: "hurt", text: "好疼…" },
    { level: "hard", settleMs: 2800, ratio: 1.1, rig: "cry", text: "呜哇——好疼！" },
    { level: "extreme", settleMs: 3400, ratio: 1.75, rig: "dizzy", text: "晕…晕乎乎的…" },
  ];
  const results = [];
  for (const tier of tiers) {
    await page.evaluate((tier) => window.__tauriMockEmit("pet-landed", { height: Math.round(tier.ratio * 272), ratio: tier.ratio, speed: Math.round(tier.ratio * 900), level: tier.level, settleMs: tier.settleMs }), tier);
    await page.waitForTimeout(180);
    const state = await page.evaluate(() => {
      const shell = document.querySelector(".pet-shell");
      const rig = document.querySelector(".pet-rig");
      return {
        impact: shell?.dataset.impact, mood: shell?.dataset.mood, rig: rig?.dataset.rig,
        bubble: document.querySelector(".pet-bubble")?.textContent?.trim(),
        ring: document.querySelectorAll(".pet-fall-ring").length,
        dust: document.querySelectorAll(".pet-fall-dust").length,
        sweat: document.querySelectorAll(".pet-fall-sweat").length,
        stars: document.querySelectorAll(".pet-fall-star").length,
        tears: document.querySelectorAll(".pet-fall-tear").length,
        orbit: document.querySelectorAll(".pet-fall-orbit-star").length,
        emote: document.querySelectorAll(".pet-fall-emote").length,
      };
    });
    // Kept deliberately sparse: one ring; medium adds 3 dust + 1 sweat; hard adds 3 stars + 2 tears + 1 ache; extreme adds a 3-star orbit.
    const expectedFx = tier.level === "soft" ? { ring: 1, dust: 0, sweat: 0, stars: 0, tears: 0, orbit: 0, emote: 0 }
      : tier.level === "medium" ? { ring: 1, dust: 3, sweat: 1, stars: 0, tears: 0, orbit: 0, emote: 1 }
        : tier.level === "hard" ? { ring: 1, dust: 3, sweat: 1, stars: 3, tears: 2, orbit: 0, emote: 1 }
          : { ring: 1, dust: 3, sweat: 1, stars: 3, tears: 2, orbit: 3, emote: 1 };
    const fxOk = Object.entries(expectedFx).every(([key, value]) => state[key] === value);
    results.push({ level: tier.level, impactOk: state.impact === tier.level, rigOk: state.rig === tier.rig, bubbleOk: state.bubble === tier.text, fxOk });
    await page.screenshot({ path: path.join(outDir, `ui-33-pet-fall-${tier.level}.png`), omitBackground: true });
    await page.waitForTimeout(60);
  }
  console.log("pet-fall-tiers:", JSON.stringify(results), "allOk:", results.every((r) => r.impactOk && r.rigOk && r.bubbleOk && r.fxOk), "errors:", errors);
  await browser.close();
}

{
  // Swinging the held pet in circles: live spin speech/FX, passed to pet_start_fall,
  // stronger dizzy landing, plus beautification layer and speech on ordinary states.
  const { browser, page, errors } = await open(makeMocks({ petSkin: "dafeiyu" }), { width: 280, height: 280 }, "/pet.html");
  await page.waitForTimeout(350);
  const beauty = await page.evaluate(() => ({
    aura: document.querySelectorAll(".pet-beauty-aura").length,
    sparks: document.querySelectorAll(".pet-beauty-spark").length,
    filter: getComputedStyle(document.querySelector(".pet-whale-svg")).filter,
  }));
  await page.screenshot({ path: path.join(outDir, "ui-34-pet-beauty.png"), omitBackground: true });
  const readSpeech = async (state) => {
    await page.evaluate((value) => window.__tauriMockEmit("pet-dialogue-changed", value), state);
    await page.waitForTimeout(160);
    return page.evaluate(() => ({
      rig: document.querySelector(".pet-rig")?.dataset.rig,
      bubble: document.querySelector(".pet-bubble")?.textContent?.trim(),
    }));
  };
  const speech = {
    thinking: await readSpeech("thinking"),
    talking: await readSpeech("talking"),
    done: await readSpeech("done"),
    error: await readSpeech("error"),
  };
  await page.evaluate(() => window.__tauriMockEmit("pet-dialogue-changed", "idle"));
  await page.waitForTimeout(120);
  await page.evaluate(() => { window.__petDragStartedAt = undefined; window.__lastFallArgs = null; });
  await page.mouse.move(140, 150);
  await page.mouse.down();
  await page.mouse.move(150, 150, { steps: 2 });
  await page.waitForFunction(() => document.querySelector(".pet-shell")?.dataset.spinTier === "2", null, { timeout: 4000 }).catch(() => {});
  const midSpin = await page.evaluate(() => {
    const shell = document.querySelector(".pet-shell");
    return {
      spinTier: shell?.dataset.spinTier, rig: document.querySelector(".pet-rig")?.dataset.rig,
      bubble: document.querySelector(".pet-bubble")?.textContent?.trim(),
      fx: document.querySelectorAll(".pet-spin-fx").length,
      stars: document.querySelectorAll(".pet-spin-star").length,
      emote: document.querySelector(".pet-spin-emote")?.textContent ?? null,
    };
  });
  await page.screenshot({ path: path.join(outDir, "ui-35-pet-drag-spin.png"), omitBackground: true });
  await page.waitForFunction(() => window.__lastFallArgs && Number.isFinite(window.__lastFallArgs.spinRevolutions), null, { timeout: 5000 }).catch(() => {});
  const fallArgs = await page.evaluate(() => window.__lastFallArgs);
  await page.mouse.up();
  await page.evaluate(() => window.__tauriMockEmit("pet-landed", { height: 34, ratio: 0.125, speed: 600, level: "extreme", settleMs: 3730, spinRevolutions: 1.5 }));
  await page.waitForTimeout(200);
  const landed = await page.evaluate(() => ({
    impact: document.querySelector(".pet-shell")?.dataset.impact,
    rig: document.querySelector(".pet-rig")?.dataset.rig,
    bubble: document.querySelector(".pet-bubble")?.textContent?.trim(),
    orbit: document.querySelectorAll(".pet-fall-orbit-star").length,
    emote: document.querySelector(".pet-fall-emote")?.textContent ?? null,
    dust: document.querySelectorAll(".pet-fall-dust").length,
    stars: document.querySelectorAll(".pet-fall-star").length,
    tears: document.querySelectorAll(".pet-fall-tear").length,
  }));
  await page.screenshot({ path: path.join(outDir, "ui-36-pet-spin-landed.png"), omitBackground: true });
  const speechOk = speech.thinking.rig === "look" && speech.thinking.bubble === "让我想想…"
    && speech.talking.rig === "talk" && speech.talking.bubble === "嗯嗯…"
    && speech.done.rig === "cheer" && speech.done.bubble === "好耶！搞定啦～"
    && speech.error.rig === "error" && speech.error.bubble === "呜…出错了…";
  const spinOk = midSpin.spinTier === "2" && midSpin.fx === 1 && midSpin.stars === 3 && Boolean(midSpin.bubble)
    && Number(fallArgs?.spinRevolutions) > 1.4
    && landed.impact === "extreme" && landed.rig === "dizzy" && landed.bubble === "天旋地转…救命～"
    && landed.orbit === 5 && landed.emote === "＠﹏＠" && landed.dust === 3 && landed.stars === 3 && landed.tears === 2;
  console.log("pet-spin-beautify:", JSON.stringify({ beauty: { aura: beauty.aura, sparks: beauty.sparks }, speech, midSpin, fallArgs, landed }), "speechOk:", speechOk, "spinOk:", spinOk, "beautyOk:", beauty.aura === 1 && beauty.sparks === 3 && beauty.filter !== "none", "errors:", errors);
  await browser.close();
}

// 27) Voice input fills the composer; reading the latest assistant reply uses speechSynthesis.
{
  const nowIso = new Date().toISOString();
  const taskId = "33333333-3333-4333-8333-333333333333";
  const voiceView = {
    taskId,
    status: "completed",
    messages: [
      { id: 501, role: "user", content: "你好", reasoningContent: "", toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
      { id: 502, role: "assistant", content: "你好，这是朗读测试。", reasoningContent: "", toolCalls: [], toolCallId: null, name: null, createdAt: nowIso },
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
  console.log("voice-input:", "draft:", voiceDraft, "started:", speechStarted, "filled:", voiceDraft === "这是语音测试", "errors:", errors);
  await page.getByRole("button", { name: "朗读回复" }).click();
  await page.waitForTimeout(100);
  const spoken = await page.evaluate(() => window.__spoken ?? []);
  console.log("voice-speak:", "spoken:", JSON.stringify(spoken), "ok:", spoken.includes("你好，这是朗读测试。"), "errors:", errors);
  await page.evaluate(() => window.localStorage.setItem("desktop-agent-platform.auto-speak", "1"));
  await page.locator(".composer textarea").fill("测试自动朗读");
  await page.getByRole("button", { name: "发送" }).click();
  await page.waitForTimeout(1500);
  const autoSpoken = await page.evaluate(() => window.__spoken.slice(-1)[0] ?? "");
  console.log("voice-autospeak:", "ok:", autoSpoken.length > 0 && autoSpoken !== "你好，这是朗读测试。", "errors:", errors);
  await page.screenshot({ path: path.join(outDir, "ui-32-voice-input.png") });
  await browser.close();
}

// 28) PARTNER.md can be viewed, edited, saved, imported, and exported unchanged.
{
  const initialPartner = "# 初始人设\n称呼：小极星\n";
  const importedPartner = "# 伙伴人设\n- 称呼：远航者\n- 风格：简洁、保留空行。\n\n";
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
  await editor.fill("# 新人设\n称呼：远航者\n");
  await partnerPanel.getByRole("button", { name: "保存人设" }).click();
  await page.waitForTimeout(150);
  const savedPartner = await page.evaluate(() => window.__partnerProfile ?? "");
  const saved = savedPartner === "# 新人设\n称呼：远航者\n";
  const noticeText = await partnerPanel.innerText();
  await partnerPanel.locator('input[type="file"]').setInputFiles({
    name: "PARTNER.md",
    mimeType: "text/markdown",
    buffer: Buffer.from(importedPartner, "utf8"),
  });
  await page.waitForTimeout(120);
  const importedDraft = await editor.inputValue();
  await partnerPanel.getByRole("button", { name: "保存人设" }).click();
  await page.waitForTimeout(120);
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    partnerPanel.getByRole("button", { name: "导出 PARTNER.md" }).click(),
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

// 30) The companion chat is a separate dialog and its task stays out of the main session list.
{
  const { browser, page, errors } = await open(makeMocks());
  await page.waitForTimeout(250);
  await page.getByRole("button", { name: "伙伴对话" }).click();
  const companionDialog = page.locator(".companion-dialog");
  await companionDialog.waitFor();
  await companionDialog.locator(".companion-composer textarea").fill("你好，伙伴");
  await companionDialog.getByRole("button", { name: "发送" }).click();
  await page.waitForTimeout(1600);
  const companionAnswered = (await companionDialog.locator(".companion-message-assistant").count()) > 0;
  const companionTaskId = await page.evaluate(() => window.localStorage.getItem("desktop-agent-platform.companion-task"));
  const backendTasks = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("list_tasks", { limit: 30 }));
  const companionTaskExists = backendTasks.some((task) => task.id === companionTaskId);
  await page.screenshot({ path: path.join(outDir, "ui-35-companion-dialog.png") });
  await companionDialog.locator(".companion-to-main").first().click();
  await page.waitForTimeout(1700);
  const dialogClosedAfterForward = (await page.locator(".companion-dialog").count()) === 0;
  const mainTextAfterForward = await page.locator(".app-main").innerText();
  const forwardedToMain = mainTextAfterForward.includes("你好，伙伴") && mainTextAfterForward.includes("流式输出");
  await page.getByRole("button", { name: "伙伴对话" }).click();
  const reopenedDialog = page.locator(".companion-dialog");
  await reopenedDialog.waitFor();
  await page.waitForTimeout(200);
  const reportShown = (await reopenedDialog.locator(".companion-message-report").count()) > 0;
  await page.screenshot({ path: path.join(outDir, "ui-36-companion-linked.png") });
  await reopenedDialog.getByRole("button", { name: "关闭" }).click();
  await page.waitForTimeout(100);
  const companionDialogClosed = (await page.locator(".companion-dialog").count()) === 0;
  await page.locator(".sidebar-settings-button").click();
  await page.waitForTimeout(150);
  await page.locator(".settings-close-button").click();
  await page.waitForTimeout(250);
  const visibleSessions = await page.locator(".session-item").count();
  const visibleTitles = await page.locator(".session-item strong").allInnerTexts();
  console.log(
    "companion-dialog:",
    "answered:", companionAnswered,
    "taskSeparate:", companionTaskExists,
    "forwardedToMain:", forwardedToMain && dialogClosedAfterForward,
    "reportShown:", reportShown,
    "dialogClosed:", companionDialogClosed,
    "visibleSessions:", visibleSessions,
    "visibleTitles:", JSON.stringify(visibleTitles),
    "onlyMainTaskVisible:", visibleSessions === 1 && visibleTitles[0] === "你好，伙伴",
    "errors:", errors,
  );
  await browser.close();
}

console.log("done");
