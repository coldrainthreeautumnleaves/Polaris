import { useCallback, useEffect, useRef, useState } from "react";
import type { ChangeEvent, FormEvent, KeyboardEvent as ReactKeyboardEvent, ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { check as checkForUpdate } from "@tauri-apps/plugin-updater";
import {
  BookOpen,
  BrainCircuit,
  Check,
  Copy,
  Database,
  Download,
  HardDriveDownload,
  Minus,
  Palette,
  Pause,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  Send,
  Server,
  Settings,
  Shapes,
  Sparkles,
  Square,
  SquareTerminal,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import "./App.css";
import "./visual-refresh.css";

type SettingsTab =
  | "provider"
  | "data"
  | "memory"
  | "knowledge"
  | "terminal"
  | "capabilities"
  | "appearance";

type ThemeId = "navy" | "mist" | "clay" | "ink" | "violet";

type ThemePreset = {
  id: ThemeId;
  name: string;
  description: string;
  accent: string;
  accentStrong: string;
  accentSoft: string;
};

const THEME_PRESETS: ThemePreset[] = [
  { id: "navy", name: "藏蓝", description: "深海军蓝，稳重克制", accent: "#1e3a8a", accentStrong: "#193174", accentSoft: "#dde1ed" },
  { id: "mist", name: "雾蓝", description: "灰调钢蓝，清冷柔和", accent: "#3f6f92", accentStrong: "#355d7b", accentSoft: "#e2e9ef" },
  { id: "clay", name: "陶土", description: "暖棕陶土，温润自然", accent: "#a95732", accentStrong: "#8e492a", accentSoft: "#f2e6e0" },
  { id: "ink", name: "墨黑", description: "石墨黑白，极简克制", accent: "#2f2f35", accentStrong: "#27272d", accentSoft: "#e0e0e1" },
  { id: "violet", name: "紫靛", description: "原来的紫靛配色", accent: "#4f46e5", accentStrong: "#423bc0", accentSoft: "#e5e3fb" },
];

const THEME_STORAGE_KEY = "desktop-agent-platform.theme";

function loadStoredTheme(): ThemeId {
  try {
    const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (THEME_PRESETS.some((preset) => preset.id === saved)) return saved as ThemeId;
  } catch {
    // Storage may be unavailable in browser preview; fall back to the default.
  }
  return "navy";
}

type SettingsTabInfo = {
  id: SettingsTab;
  label: string;
  icon: LucideIcon;
  hint: string;
};

const SETTINGS_TABS: SettingsTabInfo[] = [
  { id: "provider", label: "服务商", icon: Server, hint: "Base URL、服务标识与 API Key" },
  { id: "data", label: "数据与审计", icon: Database, hint: "本地数据、备份恢复、审计与版本状态" },
  { id: "memory", label: "记忆", icon: BrainCircuit, hint: "长期记忆的查看、编辑、检索与导出" },
  { id: "knowledge", label: "知识库", icon: BookOpen, hint: "资料导入、切块、检索与引用" },
  { id: "terminal", label: "终端", icon: SquareTerminal, hint: "系统级 ConPTY 终端与命令执行" },
  { id: "capabilities", label: "能力", icon: Shapes, hint: "能力注册表、权限、参数与开关" },
  { id: "appearance", label: "外观", icon: Palette, hint: "界面配色与主题预设" },
];

type Overview = {
  version: string;
  dbPath: string;
  memoryCount: number;
  documentCount: number;
  taskCount: number;
  defaultCwd: string;
};

type Memory = {
  id: string;
  kind: string;
  scope: string;
  content: string;
  sourceType: string;
  sourceId: string | null;
  importance: number;
  confidence: number;
  createdAt: string;
  updatedAt: string;
  expiresAt: string | null;
  status: string;
  supersedesId: string | null;
};

type DocumentSummary = {
  id: string;
  title: string;
  chunkCount: number;
  createdAt: string;
  updatedAt: string;
};

type KnowledgeHit = {
  chunkId: string;
  documentId: string;
  title: string;
  content: string;
};

type Capability = {
  id: string;
  name: string;
  description: string;
  kind: string;
  source: string;
  risk: string;
  permissions: string[];
  inputSchema: unknown;
  config: Record<string, unknown>;
  enabled: boolean;
  builtin: boolean;
  runtimeAvailable: boolean;
  health: string;
  createdAt: string;
  updatedAt: string;
};

type AuditEntry = {
  id: number;
  ts: string;
  taskId: string | null;
  actor: string;
  action: string;
  risk: string | null;
  decision: string | null;
  detail: unknown;
};

type AuditExportReport = {
  fileName: string;
  path: string;
  entryCount: number;
  redactedEntries: number;
  exportedAt: string;
};

type TerminalResult = {
  output: string;
  exitCode: number | null;
  timedOut: boolean;
  cancelled: boolean;
  durationMs: number;
};

type BackgroundTerminalTask = {
  id: string;
  command: string;
  shell: string;
  cwd: string;
  status: "running" | "completed" | "cancelled" | "timed_out" | "failed";
  exitCode: number | null;
  timedOut: boolean;
  cancelled: boolean;
  output: string;
  outputTruncated: boolean;
  error: string | null;
  startedAt: string;
  finishedAt: string | null;
  durationMs: number | null;
};

type ShellInfo = {
  id: string;
  label: string;
  available: boolean;
};

type ModelConfigView = {
  baseUrl: string;
  embeddingBaseUrl: string;
  chatModel: string;
  embeddingModel: string;
  hasApiKey: boolean;
  hasEmbeddingApiKey: boolean;
  keyringAvailable: boolean;
  reasoningEffort: string;
};

type EmbeddingStatus = {
  configured: boolean;
  embeddingModel: string;
  hasApiKey: boolean;
  memoryTotal: number;
  memoryEmbedded: number;
  chunkTotal: number;
  chunkEmbedded: number;
  indexStale: boolean;
  staleMemoryEmbeddings: number;
  staleChunkEmbeddings: number;
};

type EmbeddingBuildReport = {
  memoryEmbedded: number;
  chunksEmbedded: number;
  model: string;
  dim: number;
};

type BackupInfo = {
  fileName: string;
  createdAt: string;
  sizeBytes: number;
};

type RestoreReport = {
  restoredFrom: string;
  safetyBackup: string;
};

type FileBackupInfo = {
  id: number;
  taskId: string | null;
  path: string;
  previousExisted: boolean;
  sizeBytes: number;
  createdAt: string;
  restoredAt: string | null;
};

type FileBackupRestoreResult = {
  backupId: number;
  path: string;
  restoredExistingFile: boolean;
};

type AgentRunView = {
  id: number;
  taskId: string;
  taskTitle: string | null;
  traceId: string;
  model: string;
  startedAt: string;
  finishedAt: string | null;
  status: string;
  estimatedTokens: number;
  messageCount: number;
  tools: string[];
  error: string | null;
};

type DiagnosticExportReport = {
  fileName: string;
  path: string;
  runCount: number;
  exportedAt: string;
};

type AgentToolCall = {
  id: string;
  name: string;
  arguments: unknown;
};

type AgentMessage = {
  id: number;
  role: "user" | "assistant" | "tool";
  content: string;
  reasoningContent: string;
  toolCalls: AgentToolCall[];
  toolCallId: string | null;
  name: string | null;
  createdAt: string;
};

type AgentStreamEvent = {
  taskId: string;
  streamId: string;
  kind: "start" | "reasoning_delta" | "content_delta";
  delta: string;
};

type PendingCall = {
  callId: string;
  name: string;
  arguments: Record<string, unknown>;
  createdAt: string;
};

type AgentView = {
  taskId: string;
  status: "idle" | "completed" | "awaiting_approval" | "cancelled";
  messages: AgentMessage[];
  pending: PendingCall[];
  memoryReferences: Memory[];
  knowledgeReferences: KnowledgeHit[];
};

type TaskSummary = {
  id: string;
  title: string;
  status: string;
  workingDir: string | null;
  createdAt: string;
  updatedAt: string;
};

const KIND_LABEL: Record<string, string> = {
  fact: "事实",
  preference: "偏好",
  decision: "决定",
  episode: "事件",
  other: "其他",
};

function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return JSON.stringify(error);
}

function formatDate(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function stripAnsi(value: string): string {
  // eslint-disable-next-line no-control-regex
  return value.replace(/\u001b\[[0-?]*[ -/]*[@-~]/g, "").replace(/\r\n/g, "\n");
}

function Notice({ tone = "info", children }: { tone?: "info" | "error" | "ok"; children: ReactNode }) {
  return (
    <div className={`notice notice-${tone}`} role={tone === "error" ? "alert" : "status"}>
      {children}
    </div>
  );
}

function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="empty-state">
      <div className="empty-mark">◌</div>
      <strong>{title}</strong>
      {children ? <p>{children}</p> : null}
    </div>
  );
}

function Tag({ children, tone = "neutral" }: { children: ReactNode; tone?: "neutral" | "accent" | "warn" | "ok" }) {
  return <span className={`tag tag-${tone}`}>{children}</span>;
}

/* ------------------------------------------------------------------ */
/* 对话框：BYOK 服务商 + 工具调用 + 用户审批                              */
/* ------------------------------------------------------------------ */

function prettyToolContent(value: string): string {
  try {
    return JSON.stringify(JSON.parse(value), null, 2);
  } catch {
    return value;
  }
}

function ChatPage({
  onOpenSettings,
  refreshOverview,
  settingsEpoch,
}: {
  onOpenSettings: (tab?: SettingsTab) => void;
  refreshOverview: () => Promise<void>;
  settingsEpoch: number;
}) {
  const [view, setView] = useState<AgentView | null>(null);
  const [draft, setDraft] = useState("");
  const [sending, setSending] = useState(false);
  const [deciding, setDeciding] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [paused, setPaused] = useState(false);
  const [pausing, setPausing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loadingHistory, setLoadingHistory] = useState(true);
  const [modelReady, setModelReady] = useState<boolean | null>(null);
  const [tasks, setTasks] = useState<TaskSummary[]>([]);
  const [deletingTaskId, setDeletingTaskId] = useState<string | null>(null);
  const [live, setLive] = useState<{
    taskId: string;
    streamId: string;
    reasoning: string;
    content: string;
  } | null>(null);
  const [pendingUserText, setPendingUserText] = useState<string | null>(null);
  const chatStreamRef = useRef<HTMLDivElement | null>(null);
  const stickToBottomRef = useRef(true);
  const composerRef = useRef<HTMLTextAreaElement | null>(null);
  const enterHoldTimerRef = useRef<number | null>(null);
  const enterHeldRef = useRef(false);

  useEffect(() => {
    if (live === null) setPaused(false);
  }, [live]);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    void listen<AgentStreamEvent>("agent-stream", (event) => {
      const payload = event.payload;
      if (!alive) return;
      if (payload.kind === "start") {
        setLive({
          taskId: payload.taskId,
          streamId: payload.streamId,
          reasoning: "",
          content: "",
        });
        return;
      }
      if (payload.kind !== "reasoning_delta" && payload.kind !== "content_delta") return;
      setLive((current) => {
        if (!current || current.streamId !== payload.streamId) return current;
        if (payload.kind === "reasoning_delta") {
          return { ...current, reasoning: current.reasoning + payload.delta };
        }
        return { ...current, content: current.content + payload.delta };
      });
    })
      .then((dispose) => {
        if (alive) unlisten = dispose;
        else dispose();
      })
      .catch(() => {});
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const node = chatStreamRef.current;
    if (!node || !stickToBottomRef.current) return;
    node.scrollTop = node.scrollHeight;
  }, [
    view?.taskId,
    view?.messages.length,
    view?.pending.length,
    live?.reasoning.length,
    live?.content.length,
    pendingUserText,
    loadingHistory,
  ]);

  useEffect(
    () => () => {
      if (enterHoldTimerRef.current !== null) {
        window.clearTimeout(enterHoldTimerRef.current);
      }
    },
    [],
  );

  const refreshTasks = useCallback(async () => {
    try {
      setTasks(await invoke<TaskSummary[]>("list_tasks", { limit: 30 }));
    } catch {
      // 任务列表刷新失败不影响当前对话
    }
  }, []);

  useEffect(() => {
    let alive = true;
    void (async () => {
      try {
        const list = await invoke<TaskSummary[]>("list_tasks", { limit: 30 });
        if (!alive) return;
        setTasks(list);
        if (list.length > 0) {
          const state = await invoke<AgentView>("agent_get_state", { taskId: list[0].id });
          if (alive && state.messages.length > 0) setView(state);
        }
      } catch {
        // 没有历史对话时保持空状态
      }
      if (alive) setLoadingHistory(false);
    })();
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    let alive = true;
    void invoke<ModelConfigView>("get_model_config")
      .then((config) => {
        if (alive) {
          setModelReady(
            config.hasApiKey && config.baseUrl.trim().length > 0 && config.chatModel.trim().length > 0,
          );
        }
      })
      .catch(() => {
        if (alive) setModelReady(false);
      });
    if (settingsEpoch > 0) {
      void refreshTasks();
    }
    return () => {
      alive = false;
    };
  }, [settingsEpoch, refreshTasks]);

  const pendingCount = view?.pending.length ?? 0;

  const openTask = async (taskId: string) => {
    if (!taskId || taskId === view?.taskId) return;
    if (
      pendingCount > 0 &&
      !window.confirm("当前任务还有待批准的工具调用；切换后它们会保留，可稍后回来处理。继续切换？")
    ) {
      return;
    }
    setLoadingHistory(true);
    setLive(null);
    stickToBottomRef.current = true;
    setError(null);
    try {
      setView(await invoke<AgentView>("agent_get_state", { taskId }));
      setDraft("");
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoadingHistory(false);
    }
  };

  const newChat = () => {
    if (
      pendingCount > 0 &&
      !window.confirm("当前任务还有待批准的工具调用；新开对话后它们会保留在旧任务里。继续？")
    ) {
      return;
    }
    setView(null);
    setLive(null);
    stickToBottomRef.current = true;
    setDraft("");
    setError(null);
  };

  const deleteTask = async (task: TaskSummary) => {
    if (deletingTaskId || sending || deciding !== null || cancelling || live !== null) return;
    const title = task.title || "未命名对话";
    if (
      !window.confirm(
        `删除对话「${title}」？\n消息、待批准工具调用和任务检查点会一并删除，无法恢复。`,
      )
    ) {
      return;
    }
    setDeletingTaskId(task.id);
    setError(null);
    try {
      await invoke<boolean>("delete_task", { id: task.id });
      if (view?.taskId === task.id) {
        setView(null);
        setLive(null);
        setPendingUserText(null);
        setDraft("");
        stickToBottomRef.current = true;
      }
      await Promise.all([refreshTasks(), refreshOverview()]);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setDeletingTaskId(null);
    }
  };

  const submit = async (event?: FormEvent) => {
    event?.preventDefault();
    const text = draft.trim();
    if (!text || sending || pendingCount > 0) return;
    setSending(true);
    setLive(null);
    stickToBottomRef.current = true;
    setPendingUserText(text);
    setDraft("");
    setError(null);
    try {
      const next = await invoke<AgentView>("agent_send", {
        taskId: view?.taskId ?? null,
        content: text,
      });
      setView(next);
      setPendingUserText(null);
      setLive(null);
      await Promise.all([refreshOverview(), refreshTasks()]);
    } catch (err) {
      setError(errorText(err));
      setDraft((current) => (current.trim().length > 0 ? current : text));
    } finally {
      setSending(false);
      setLive(null);
      setPendingUserText(null);
    }
  };

  const decide = async (callId: string, approve: boolean) => {
    if (!view || deciding) return;
    setDeciding(callId);
    setLive(null);
    stickToBottomRef.current = true;
    setError(null);
    try {
      const next = await invoke<AgentView>("agent_decide_tool", {
        taskId: view.taskId,
        callId,
        approve,
      });
      setView(next);
      setLive(null);
      await Promise.all([refreshOverview(), refreshTasks()]);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setDeciding(null);
      setLive(null);
    }
  };

  const cancelRun = async () => {
    const taskId = live?.taskId ?? view?.taskId;
    if (!taskId || cancelling) return;
    setCancelling(true);
    try {
      await invoke<boolean>("agent_cancel", { taskId });
    } catch (err) {
      setError(errorText(err));
    } finally {
      setCancelling(false);
    }
  };

  const togglePause = async () => {
    const taskId = live?.taskId;
    if (!taskId || pausing || cancelling) return;
    const next = !paused;
    setPausing(true);
    try {
      const changed = await invoke<boolean>("agent_pause", { taskId, paused: next });
      if (changed) setPaused(next);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setPausing(false);
    }
  };

  const retryRun = async () => {
    if (!view?.taskId || sending || deciding) return;
    setSending(true);
    setLive(null);
    setError(null);
    stickToBottomRef.current = true;
    try {
      const next = await invoke<AgentView>("agent_retry", { taskId: view.taskId });
      setView(next);
      setLive(null);
      await Promise.all([refreshOverview(), refreshTasks()]);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSending(false);
      setLive(null);
    }
  };

  const handleComposerKeyDown = (event: ReactKeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter") return;
    if (event.nativeEvent.isComposing) return;
    if (event.ctrlKey || event.metaKey) {
      event.preventDefault();
      if (!event.repeat) void submit();
      return;
    }
    if (event.shiftKey || event.altKey) return;
    event.preventDefault();
    if (event.repeat || enterHoldTimerRef.current !== null) return;
    enterHeldRef.current = false;
    enterHoldTimerRef.current = window.setTimeout(() => {
      enterHoldTimerRef.current = null;
      enterHeldRef.current = true;
      const textarea = composerRef.current;
      const value = textarea?.value ?? draft;
      const start = textarea?.selectionStart ?? value.length;
      const end = textarea?.selectionEnd ?? value.length;
      setDraft(value.slice(0, start) + "\n" + value.slice(end));
      window.requestAnimationFrame(() => {
        const next = composerRef.current;
        if (next) {
          next.selectionStart = start + 1;
          next.selectionEnd = start + 1;
        }
      });
    }, 500);
  };

  const handleComposerKeyUp = (event: ReactKeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    if (enterHoldTimerRef.current !== null) {
      window.clearTimeout(enterHoldTimerRef.current);
      enterHoldTimerRef.current = null;
      if (!enterHeldRef.current) void submit();
    }
    enterHeldRef.current = false;
  };

  const handleComposerBlur = () => {
    if (enterHoldTimerRef.current !== null) {
      window.clearTimeout(enterHoldTimerRef.current);
      enterHoldTimerRef.current = null;
    }
    enterHeldRef.current = false;
  };

  const activeTask = view ? tasks.find((task) => task.id === view.taskId) : undefined;
  const sessionActionsLocked = sending || deciding !== null || cancelling || live !== null;
  const messages = view?.messages ?? [];
  const hasConversation =
    messages.length > 0 || pendingCount > 0 || live !== null || pendingUserText !== null;
  const activeRunTaskId = live?.taskId ?? view?.taskId ?? null;
  const decidingTerminal =
    deciding !== null &&
    (view?.pending.some((call) => call.callId === deciding && call.name === "run_terminal") ?? false);
  const canRetry =
    Boolean(view?.taskId) &&
    !sending &&
    deciding === null &&
    pendingCount === 0 &&
    modelReady !== false &&
    (view?.status === "cancelled" || error !== null);
  const suggestions = [
    "帮我记住：周报每周五下午提交。",
    "帮我看看当前目录里有什么。",
    "在知识库里查找相关记录。",
  ];

  return (
    <div className="chat-layout">
      <aside className="conversation-sidebar">
        <div className="session-brand">
          <span className="brand-mark" aria-hidden="true">
            <Sparkles size={18} strokeWidth={2} />
          </span>
          <div>
            <strong>Polaris</strong>
            <small>北极星 · v1.0 本地优先</small>
          </div>
        </div>
        <button className="new-chat-button" type="button" onClick={newChat}>
          <Plus size={15} strokeWidth={2.2} aria-hidden="true" />
          新对话
        </button>
        <div className="session-list-head">
          <span>聊天会话</span>
          <span>{tasks.length}</span>
        </div>
        <nav className="session-list" aria-label="聊天会话">
          {tasks.length === 0 ? (
            <p className="session-empty">还没有聊天会话。发送第一条消息后会自动保存到这里。</p>
          ) : (
            tasks.map((task) => {
              const active = task.id === view?.taskId;
              return (
                <div className="session-row" key={task.id}>
                  <button
                    type="button"
                    className={`session-item ${active ? "session-item-active" : ""}`}
                    onClick={() => void openTask(task.id)}
                    title={task.title}
                    aria-current={active ? "page" : undefined}
                  >
                    <span className={`session-dot ${task.status === "done" ? "session-dot-done" : ""}`} aria-hidden="true" />
                    <span className="session-copy">
                      <strong>{task.title || "未命名对话"}</strong>
                      <small>
                        {task.status === "done" ? "已完成" : task.status === "cancelled" ? "已取消" : "进行中"} · {formatDate(task.updatedAt)}
                      </small>
                    </span>
                  </button>
                  <button
                    type="button"
                    className="session-delete"
                    aria-label={`删除对话：${task.title || "未命名对话"}`}
                    title={sessionActionsLocked || deletingTaskId ? "对话运行中，先停止后再删除" : "删除对话"}
                    disabled={sessionActionsLocked || deletingTaskId !== null}
                    onClick={() => void deleteTask(task)}
                  >
                    {deletingTaskId === task.id ? (
                      <RefreshCw size={13} className="spin" />
                    ) : (
                      <Trash2 size={14} strokeWidth={1.8} />
                    )}
                  </button>
                </div>
              );
            })
          )}
        </nav>
        <button className="sidebar-settings-button" type="button" onClick={() => onOpenSettings()}>
          <Settings size={16} aria-hidden="true" />
          设置
        </button>
      </aside>

      <section className="chat-main">
        <header className="chat-header">
          <div className="chat-title">
            {paused || view?.status === "awaiting_approval" || view?.status === "cancelled" ? (
              <span className={`eyebrow ${paused || view?.status === "awaiting_approval" ? "eyebrow-warn" : ""}`}>
                {paused
                  ? "已暂停"
                  : view?.status === "awaiting_approval"
                    ? "等待你的批准"
                    : "已取消"}
              </span>
            ) : null}
            <h1>{activeTask ? activeTask.title : "新对话"}</h1>
          </div>
          {modelReady === true ? (
            <span className="chat-connection-chip">
              <span className="chat-connection-dot" aria-hidden="true" />
              服务商已连接
            </span>
          ) : null}
        </header>

        {modelReady === false ? (
          <Notice tone="info">
            服务商尚未配置。请到
            <button className="link-button" onClick={() => onOpenSettings("provider")}>
              左下角的「设置」→ 服务商
            </button>
            填写 Base URL、对话服务和 API Key（存 Windows 凭据管理器）。
          </Notice>
        ) : null}

        <section className="chat-panel">
          <div
            className={`chat-stream ${hasConversation || loadingHistory ? "" : "chat-stream-empty"}`}
            aria-live="polite"
            ref={chatStreamRef}
            onScroll={(event) => {
              const node = event.currentTarget;
              stickToBottomRef.current =
                node.scrollHeight - node.scrollTop - node.clientHeight < 80;
            }}
          >
            {loadingHistory ? (
              <div className="loading-line">正在读取上次对话……</div>
            ) : messages.length === 0 && !live && pendingUserText === null ? (
              <div className="chat-welcome">
                <div className="chat-welcome-mark" aria-hidden="true">
                  <Sparkles size={25} strokeWidth={1.9} />
                </div>
                <h2>把任务交给我。</h2>
                <p>
                  直接聊天、查知识库、记住重要的事，或让我在本机执行命令。
                  每一次本机执行都会先征得你的批准。
                </p>
                <div className="chat-suggestions">
                  {suggestions.map((suggestion) => (
                    <button
                      key={suggestion}
                      type="button"
                      className="suggestion"
                      disabled={pendingCount > 0}
                      onClick={() => setDraft(suggestion)}
                    >
                      {suggestion}
                    </button>
                  ))}
                </div>
                <p className="chat-welcome-note">
                  说“记住…”写入记忆，说“把这段记到知识库…”保存资料；都可在左下角「设置」管理。
                </p>
              </div>
            ) : (
              messages.map((message) => {
                if (message.role === "tool") {
                  return (
                    <details className="tool-result" key={message.id}>
                      <summary>
                        工具结果 · <span className="mono">{message.name ?? "tool"}</span>
                      </summary>
                      <pre>{prettyToolContent(message.content)}</pre>
                    </details>
                  );
                }
                if (
                  message.role === "assistant" &&
                  message.content.length === 0 &&
                  message.toolCalls.length > 0 &&
                  !message.reasoningContent
                ) {
                  return (
                    <div className="tool-call-note" key={message.id}>
                       Agent 请求调用工具：{message.toolCalls.map((call) => call.name).join("、")}
                    </div>
                  );
                }
                return (
                  <div key={message.id} className={`bubble-row bubble-${message.role}`}>
                  <div className="bubble-avatar">
                    {message.role === "user" ? "你" : <Sparkles size={14} strokeWidth={1.9} />}
                  </div>
                    <div className={`bubble ${message.role === "assistant" && message.toolCalls.length > 0 ? "bubble-with-tool" : ""}`}>
                      {message.role === "assistant" && message.reasoningContent ? (
                        <details className="reasoning-block" open>
                          <summary>思考过程</summary>
                          <div className="reasoning-text">{message.reasoningContent}</div>
                        </details>
                      ) : null}
                      {message.content}
                      {message.role === "assistant" && message.toolCalls.length > 0 ? (
                        <div className="bubble-tool-hint">
                          接下来请求工具：{message.toolCalls.map((call) => call.name).join("、")}
                        </div>
                      ) : null}
                    </div>
                  </div>
                );
              })
            )}

            {pendingUserText !== null ? (
              <div className="bubble-row bubble-user pending-user-bubble">
                <div className="bubble-avatar">你</div>
                <div className="bubble">{pendingUserText}</div>
              </div>
            ) : null}

            {live ? (
              <div className="bubble-row bubble-assistant live-bubble">
                <div className="bubble-avatar">
                  <Sparkles size={14} strokeWidth={1.9} />
                </div>
                <div className="bubble bubble-streaming">
                  {live.reasoning ? (
                    <details className="reasoning-block" open>
                      <summary>思考过程</summary>
                      <div className="reasoning-text">{live.reasoning}</div>
                    </details>
                  ) : null}
                  {live.content ? (
                    <div className="stream-content">
                      {live.content}
                      <span className="stream-caret" aria-hidden="true" />
                    </div>
                  ) : live.reasoning ? (
                    <div className="stream-thinking-label">正在思考…</div>
                  ) : (
                    <div className="stream-thinking-label">正在连接服务商…</div>
                  )}
                </div>
              </div>
            ) : null}

            {view?.pending.map((call) => {
              const args = (call.arguments ?? {}) as Record<string, unknown>;
              const isTerminal = call.name === "run_terminal";
              const isMemory = call.name === "remember_memory";
              const isKnowledge = call.name === "remember_knowledge";
              const isFileWrite = call.name === "write_file";
              const command = typeof args.command === "string" ? args.command : "";
              const shell = typeof args.shell === "string" ? args.shell : "powershell";
              const cwd = typeof args.cwd === "string" ? args.cwd : "";
              const memoryContent = typeof args.content === "string" ? args.content : "";
              const memoryKind = typeof args.kind === "string" ? args.kind : "fact";
              const memoryScope = typeof args.scope === "string" ? args.scope : "global";
              const knowledgeTitle = typeof args.title === "string" ? args.title : "";
              const filePath = typeof args.path === "string" ? args.path : "";
              const fileContent = memoryContent;
              const approvalSummary = isTerminal
                ? "Agent 请求通过系统级终端执行以下命令。它不会自动运行，需要你确认。"
                : isMemory
                  ? "Agent 请求把下面这条内容写入长期记忆。请确认内容准确，且不含密码、密钥等敏感信息。"
                  : isKnowledge
                    ? "Agent 请求把下面这段资料存入本地知识库（自动切块，之后可被检索和引用）。请确认内容准确，且不含密码、密钥等敏感信息。"
                  : isFileWrite
                    ? "Agent 请求在任务工作区内新建或覆盖文件。请确认路径和内容；同名文件会被覆盖。"
                    : `Agent 请求调用工具 ${call.name}。请确认参数后决定是否允许。`;
              return (
                <article className="approval-card" key={call.callId}>
                  <div className="approval-head">
                    <Tag tone="warn">等待批准</Tag>
                    <strong>{call.name}</strong>
                  </div>
                  <p className="approval-text">{approvalSummary}</p>
                  {isTerminal ? (
                    command ? <pre className="approval-command">{command}</pre> : null
                  ) : isMemory ? (
                    memoryContent ? <pre className="approval-command">{memoryContent}</pre> : null
                  ) : isKnowledge ? (
                    knowledgeTitle || memoryContent ? (
                      <pre className="approval-command">
                        {knowledgeTitle ? `${knowledgeTitle}\n\n` : ""}
                        {memoryContent}
                      </pre>
                    ) : null
                  ) : isFileWrite ? (
                    filePath || fileContent ? (
                      <pre className="approval-command">
                        {filePath ? `${filePath}\n\n` : ""}
                        {fileContent}
                      </pre>
                    ) : null
                  ) : (
                    <pre className="approval-command">{prettyToolContent(JSON.stringify(args))}</pre>
                  )}
                  <div className="approval-meta">
                    {isTerminal ? (
                      <>
                        <Tag>{shell}</Tag>
                        {cwd ? <span className="small muted mono">{cwd}</span> : null}
                      </>
                    ) : isMemory ? (
                      <>
                        <Tag tone="accent">{KIND_LABEL[memoryKind] ?? memoryKind}</Tag>
                        <Tag>{memoryScope}</Tag>
                      </>
                    ) : isKnowledge ? (
                      <>
                        <Tag tone="accent">知识库</Tag>
                        <span className="small muted">保存后自动切块，可被检索与引用</span>
                      </>
                    ) : isFileWrite ? (
                      <>
                        <Tag tone="accent">工作区文件</Tag>
                        <span className="small muted">仅限任务工作区内，同名文件会被覆盖</span>
                      </>
                    ) : (
                      <Tag>{call.name}</Tag>
                    )}
                  </div>
                  <details className="approval-detail">
                    <summary>完整参数</summary>
                    <pre>{JSON.stringify(call.arguments, null, 2)}</pre>
                  </details>
                  <div className="approval-actions">
                    <button
                      className="button button-danger"
                      type="button"
                      disabled={deciding !== null}
                      onClick={() => void decide(call.callId, false)}
                    >
                      拒绝
                    </button>
                    <button
                      className="button button-primary"
                      type="button"
                      disabled={deciding !== null}
                      onClick={() => void decide(call.callId, true)}
                    >
                      {deciding === call.callId ? "处理中……" : "允许执行"}
                    </button>
                  </div>
                </article>
              );
            })}

            {view && (view.memoryReferences.length > 0 || view.knowledgeReferences.length > 0) ? (
              <details className="references-panel">
                <summary>
                  本轮参考资料：长期记忆 {view.memoryReferences.length} 条 · 知识库 {view.knowledgeReferences.length} 处
                </summary>
                <div className="reference-list">
                  {view.memoryReferences.map((memory) => (
                    <div className="reference-item" key={`memory-${memory.id}`}>
                      <div className="reference-head">
                        <Tag tone="accent">{KIND_LABEL[memory.kind] ?? memory.kind}</Tag>
                        <span className="small muted">
                          id {memory.id.slice(0, 8)} · {memory.scope} · {memory.sourceType} · {formatDate(memory.updatedAt)}
                        </span>
                      </div>
                      <p>{memory.content.length > 300 ? `${memory.content.slice(0, 300)}……` : memory.content}</p>
                    </div>
                  ))}
                  {view.knowledgeReferences.map((hit) => (
                    <div className="reference-item" key={`knowledge-${hit.chunkId}`}>
                      <div className="reference-head">
                        <Tag>知识库</Tag>
                        <span className="small muted">《{hit.title}》 · doc {hit.documentId.slice(0, 8)}</span>
                      </div>
                      <p>{hit.content.length > 260 ? `${hit.content.slice(0, 260)}……` : hit.content}</p>
                    </div>
                  ))}
                </div>
              </details>
            ) : null}
          </div>

          {error ? <div className="chat-error"><Notice tone="error">{error}</Notice></div> : null}
          {pendingCount > 0 ? (
            <div className="chat-pending-note">
              还有 {pendingCount} 个工具调用等待你批准；处理完之前不会继续向服务商发送消息。
            </div>
          ) : null}
          <form className="composer" onSubmit={submit}>
            <textarea
              value={draft}
              aria-label="消息输入"
              disabled={pendingCount > 0}
              ref={composerRef}
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={handleComposerKeyDown}
              onKeyUp={handleComposerKeyUp}
              onBlur={handleComposerBlur}
              placeholder={
                modelReady === false
                  ? "请先在设置中配置服务商（Base URL、对话服务、API Key）"
                  : pendingCount > 0
                    ? "请先处理上方等待批准的工具调用"
                    : "输入消息，例如：帮我看看当前目录里有什么……"
              }
              rows={3}
            />
            <div className="composer-row">
              <span className="small muted">回车发送 · 长按回车换行 · 本机执行须你批准</span>
              <div className="composer-actions">
                {live !== null ? (
                  <button
                    className="button button-small composer-pause"
                    type="button"
                    disabled={pausing || cancelling || !activeRunTaskId}
                    onClick={() => void togglePause()}
                  >
                    {paused ? <Play size={13} /> : <Pause size={13} />}
                    {pausing ? "请稍候……" : paused ? "继续" : "暂停"}
                  </button>
                ) : null}
                {live !== null || decidingTerminal ? (
                  <button
                    className="button button-small composer-stop"
                    type="button"
                    disabled={cancelling || !activeRunTaskId}
                    onClick={() => void cancelRun()}
                  >
                    <Square size={11} />
                    {cancelling ? "正在停止……" : "停止"}
                  </button>
                ) : null}
                {canRetry ? (
                  <button
                    className="button button-small"
                    type="button"
                    disabled={sending || deciding !== null}
                    onClick={() => void retryRun()}
                  >
                    <RotateCcw size={13} />
                    重试
                  </button>
                ) : null}
                <button
                  className="button button-primary"
                  type="submit"
                  disabled={sending || pendingCount > 0 || modelReady === false || draft.trim().length === 0}
                  aria-busy={sending}
                >
                  {sending ? <RefreshCw size={15} className="spin" /> : <Send size={15} />}
                  发送
                </button>
              </div>
            </div>
          </form>
        </section>
      </section>
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* 记忆                                                                 */
/* ------------------------------------------------------------------ */

function MemoryPage({ refreshOverview }: { refreshOverview: () => Promise<void> }) {
  const [memories, setMemories] = useState<Memory[]>([]);
  const [content, setContent] = useState("");
  const [kind, setKind] = useState("fact");
  const [scope, setScope] = useState("global");
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editContent, setEditContent] = useState("");
  const [exportNotice, setExportNotice] = useState<string | null>(null);

  const load = useCallback(async (q = "") => {
    setLoading(true);
    setError(null);
    try {
      const rows = q.trim()
        ? await invoke<Memory[]>("search_memories", { query: q.trim(), limit: 100 })
        : await invoke<Memory[]>("list_memories");
      setMemories(rows);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (!content.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      await invoke<Memory>("create_memory", {
        input: { content, kind, scope, importance: 0.6 },
      });
      setContent("");
      await load(query);
      await refreshOverview();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const search = async (event: FormEvent) => {
    event.preventDefault();
    await load(query);
  };

  const remove = async (memory: Memory) => {
    if (!window.confirm("删除这条记忆？该操作会立刻从检索中移除。")) return;
    try {
      await invoke("delete_memory", { id: memory.id });
      await load(query);
      await refreshOverview();
    } catch (err) {
      setError(errorText(err));
    }
  };

  const startEdit = (memory: Memory) => {
    setEditingId(memory.id);
    setEditContent(memory.content);
  };

  const saveEdit = async (id: string) => {
    if (!editContent.trim()) {
      setError("记忆内容不能为空");
      return;
    }
    try {
      await invoke("update_memory", { id, patch: { content: editContent } });
      setEditingId(null);
      setEditContent("");
      await load(query);
      await refreshOverview();
    } catch (err) {
      setError(errorText(err));
    }
  };

  const exportMemories = async () => {
    setError(null);
    try {
      setExportNotice(await invoke<string>("export_memories"));
    } catch (err) {
      setError(errorText(err));
    }
  };

  return (
    <div className="page-stack">
      <section className="panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">v1.0 主功能</span>
            <h2>长期记忆</h2>
            <p className="muted">写入本地 SQLite；在聊天里说“记住…”并批准，也会写到这里。</p>
          </div>
          <div className="header-actions">
            <Tag tone="accent">FTS5</Tag>
            <button className="button button-small" type="button" onClick={() => void exportMemories()}>
              <Download size={14} />
              导出记忆
            </button>
          </div>
        </div>
        {exportNotice ? (
          <div className="export-notice">
            <Notice tone="ok">已导出到：<span className="mono">{exportNotice}</span></Notice>
          </div>
        ) : null}
        <form className="form-grid" onSubmit={add}>
          <textarea
            className="span-2"
            rows={3}
            value={content}
            onChange={(event) => setContent(event.target.value)}
            placeholder="写一条值得长期记住的事。例如：用户偏好——回答时优先给出结论。"
          />
          <label className="field">
            <span>类型</span>
            <select value={kind} onChange={(event) => setKind(event.target.value)}>
              <option value="fact">事实</option>
              <option value="preference">偏好</option>
              <option value="decision">决定</option>
              <option value="episode">事件</option>
              <option value="other">其他</option>
            </select>
          </label>
          <label className="field">
            <span>作用域</span>
            <input value={scope} onChange={(event) => setScope(event.target.value)} placeholder="global" />
          </label>
          <div className="form-actions span-2">
            <span className="small muted">显式写入 · 可编辑 / 可删除</span>
            <button className="button button-primary" type="submit" disabled={busy || !content.trim()}>
              {busy ? "写入中……" : "添加记忆"}
            </button>
          </div>
        </form>
      </section>

      {error ? <Notice tone="error">{error}</Notice> : null}

      <section className="panel">
        <form className="search-row" onSubmit={search}>
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="搜索记忆：关键词或中文子串"
            aria-label="搜索记忆"
          />
          <button className="button" type="submit">搜索</button>
          {query ? (
            <button
              className="button button-ghost"
              type="button"
              onClick={() => {
                setQuery("");
                void load("");
              }}
            >
              清空
            </button>
          ) : null}
        </form>

        {loading ? (
          <div className="loading-line">正在读取本地记忆……</div>
        ) : memories.length === 0 ? (
          <Empty title={query ? "没有匹配的记忆" : "还没有记忆"}>
            {query ? "换个关键词，或清空搜索查看全部。" : "在上方写第一条。记忆保存在本机，不依赖外部服务商。"}
          </Empty>
        ) : (
          <div className="card-list">
            {memories.map((memory) => (
              <article className="data-card" key={memory.id}>
                <div className="data-card-head">
                  <div className="tag-row">
                    <Tag tone="accent">{KIND_LABEL[memory.kind] ?? memory.kind}</Tag>
                    <Tag>{memory.scope}</Tag>
                    <Tag tone="neutral">来源 {memory.sourceType}</Tag>
                  </div>
                  <span className="small muted">{formatDate(memory.updatedAt)}</span>
                </div>
                {editingId === memory.id ? (
                  <div className="edit-block">
                    <textarea rows={3} value={editContent} onChange={(event) => setEditContent(event.target.value)} />
                    <div className="card-actions">
                      <button className="button button-primary button-small" onClick={() => void saveEdit(memory.id)}>
                        保存
                      </button>
                      <button
                        className="button button-ghost button-small"
                        onClick={() => {
                          setEditingId(null);
                          setEditContent("");
                        }}
                      >
                        取消
                      </button>
                    </div>
                  </div>
                ) : (
                  <>
                    <p className="memory-content">{memory.content}</p>
                    <div className="card-footer">
                      <span className="small muted">重要度 {memory.importance.toFixed(2)} · 置信度 {memory.confidence.toFixed(2)}</span>
                      <div className="card-actions">
                        <button className="button button-ghost button-small" onClick={() => startEdit(memory)}>
                          编辑
                        </button>
                        <button className="button button-danger button-small" onClick={() => void remove(memory)}>
                          删除
                        </button>
                      </div>
                    </div>
                  </>
                )}
              </article>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* 知识库                                                               */
/* ------------------------------------------------------------------ */

function KnowledgePage({ refreshOverview }: { refreshOverview: () => Promise<void> }) {
  const [documents, setDocuments] = useState<DocumentSummary[]>([]);
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<KnowledgeHit[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setDocuments(await invoke<DocumentSummary[]>("list_documents"));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (!body.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      await invoke<DocumentSummary>("add_document", {
        input: { title: title.trim() || "未命名资料", content: body, sourcePath: null },
      });
      setTitle("");
      setBody("");
      setHits(null);
      await load();
      await refreshOverview();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const importFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    if (file.size > 512 * 1024) {
      setError("文本文件过大（最多 512 KB），请拆分后再导入。");
      return;
    }
    try {
      const text = await file.text();
      if (!text.trim()) {
        setError("文件没有可导入的文本内容。");
        return;
      }
      setBody(text);
      if (!title.trim()) setTitle(file.name.replace(/\.[^.]+$/, ""));
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  };

  const remove = async (document: DocumentSummary) => {
    if (!window.confirm(`删除知识库文档「${document.title}」？切块与索引会一并移除。`)) return;
    try {
      await invoke("delete_document", { id: document.id });
      await load();
      await refreshOverview();
    } catch (err) {
      setError(errorText(err));
    }
  };

  const search = async (event: FormEvent) => {
    event.preventDefault();
    if (!query.trim()) {
      setHits(null);
      return;
    }
    setError(null);
    try {
      setHits(await invoke<KnowledgeHit[]>("search_knowledge", { query: query.trim(), limit: 20 }));
    } catch (err) {
      setError(errorText(err));
    }
  };

  return (
    <div className="page-stack">
      <section className="panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">v1.0 主功能</span>
            <h2>知识库</h2>
            <p className="muted">粘贴资料 → 切块 → 检索 → 引用。也可在聊天里说“把这段记到知识库…”并批准。</p>
          </div>
          <Tag tone="accent">{documents.length} 份资料</Tag>
        </div>
        <form className="form-grid" onSubmit={add}>
          <label className="field span-2">
            <span>标题</span>
            <input value={title} onChange={(event) => setTitle(event.target.value)} placeholder="例如：团队周报模板" />
          </label>
          <label className="field span-2">
            <span>正文</span>
            <textarea
              rows={6}
              value={body}
              onChange={(event) => setBody(event.target.value)}
              placeholder="粘贴文本资料。将按段落切块（每块约 1200 字）。"
            />
          </label>
          <div className="form-actions span-2">
            <span className="small muted">纯文本 · 本地保存 · 可删除</span>
            <label className="button button-ghost file-import-button">
              <Upload size={14} />
              读取文本文件
              <input
                className="file-import-input"
                type="file"
                accept=".txt,.md,.markdown,.json,.csv,.log"
                onChange={(event) => void importFile(event)}
              />
            </label>
            <button className="button button-primary" type="submit" disabled={busy || !body.trim()}>
              {busy ? "导入中……" : "导入知识库"}
            </button>
          </div>
        </form>
      </section>

      {error ? <Notice tone="error">{error}</Notice> : null}

      <section className="panel">
        <form className="search-row" onSubmit={search}>
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="在知识库里查找一个词或一句短语"
            aria-label="搜索知识库"
          />
          <button className="button" type="submit">检索</button>
          {hits ? (
            <button
              className="button button-ghost"
              type="button"
              onClick={() => {
                setQuery("");
                setHits(null);
              }}
            >
              清空
            </button>
          ) : null}
        </form>

        {hits ? (
          hits.length === 0 ? (
            <Empty title="没有命中">试试更短的中文子串。</Empty>
          ) : (
            <div className="hit-list">
              {hits.map((hit) => (
                <article className="hit-card" key={hit.chunkId}>
                  <div className="hit-source">▤ {hit.title}</div>
                  <p>{hit.content.length > 360 ? `${hit.content.slice(0, 360)}……` : hit.content}</p>
                </article>
              ))}
            </div>
          )
        ) : loading ? (
          <div className="loading-line">正在读取知识库……</div>
        ) : documents.length === 0 ? (
          <Empty title="知识库还是空的">先从一段文字资料开始；文件导入与 PDF 解析在后续迭代中处理。</Empty>
        ) : (
          <div className="card-list">
            {documents.map((document) => (
              <article className="data-card doc-card" key={document.id}>
                <div className="doc-icon">▤</div>
                <div className="doc-main">
                  <strong>{document.title}</strong>
                  <span className="small muted">
                    {document.chunkCount} 个切块 · {formatDate(document.createdAt)}
                  </span>
                </div>
                <button className="button button-danger button-small" onClick={() => void remove(document)}>
                  删除
                </button>
              </article>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* 终端                                                                 */
/* ------------------------------------------------------------------ */

function TerminalPage({ defaultCwd }: { defaultCwd: string }) {
  const [shell, setShell] = useState<"powershell" | "pwsh" | "cmd">("powershell");
  const [shells, setShells] = useState<ShellInfo[]>([
    { id: "powershell", label: "Windows PowerShell", available: true },
    { id: "pwsh", label: "PowerShell 7", available: true },
    { id: "cmd", label: "cmd", available: true },
  ]);
  const [cwd, setCwd] = useState(defaultCwd);
  const [command, setCommand] = useState("");
  const [result, setResult] = useState<TerminalResult | null>(null);
  const [running, setRunning] = useState(false);
  const [stopRequested, setStopRequested] = useState(false);
  const [backgroundTasks, setBackgroundTasks] = useState<BackgroundTerminalTask[]>([]);
  const [backgroundStarting, setBackgroundStarting] = useState(false);
  const [backgroundBusy, setBackgroundBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const runIdRef = useRef<string | null>(null);

  const refreshBackgroundTasks = useCallback(async () => {
    try {
      setBackgroundTasks(await invoke<BackgroundTerminalTask[]>("list_background_terminal_tasks"));
    } catch {
      // A pending foreground command must stay usable even if the background
      // task list refresh fails.
    }
  }, []);

  useEffect(() => {
    void refreshBackgroundTasks();
    const timer = window.setInterval(() => void refreshBackgroundTasks(), 900);
    return () => window.clearInterval(timer);
  }, [refreshBackgroundTasks]);

  useEffect(() => {
    if (!cwd && defaultCwd) setCwd(defaultCwd);
  }, [defaultCwd, cwd]);

  useEffect(() => {
    let alive = true;
    void invoke<ShellInfo[]>("list_shells")
      .then((list) => {
        if (!alive) return;
        setShells(list);
        setShell((current) => {
          const currentInfo = list.find((item) => item.id === current);
          if (currentInfo?.available) return current;
          const fallback = list.find((item) => item.available);
          return (fallback?.id as typeof current) ?? current;
        });
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  const run = async (event?: FormEvent) => {
    event?.preventDefault();
    if (!command.trim() || running) return;
    setRunning(true);
    setStopRequested(false);
    setError(null);
    setResult(null);
    const runId = crypto.randomUUID();
    runIdRef.current = runId;
    try {
      const response = await invoke<TerminalResult>("run_terminal_command", {
        request: {
          command: command.trim(),
          shell,
          cwd: cwd.trim() || null,
          timeoutMs: 120_000,
        },
        runId,
      });
      setResult(response);
    } catch (err) {
      setError(errorText(err));
    } finally {
      if (runIdRef.current === runId) runIdRef.current = null;
      setRunning(false);
      setStopRequested(false);
      inputRef.current?.focus();
    }
  };

  const cancelRun = async () => {
    const runId = runIdRef.current;
    if (!runId || !running || stopRequested) return;
    setStopRequested(true);
    setError(null);
    try {
      await invoke<boolean>("cancel_terminal_command", { runId });
    } catch (err) {
      setStopRequested(false);
      setError(errorText(err));
    }
  };

  const runInBackground = async () => {
    if (!command.trim() || running || backgroundStarting) return;
    setBackgroundStarting(true);
    setError(null);
    try {
      await invoke<BackgroundTerminalTask>("run_terminal_command_background", {
        request: {
          command: command.trim(),
          shell,
          cwd: cwd.trim() || null,
          timeoutMs: 600_000,
        },
      });
      await refreshBackgroundTasks();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBackgroundStarting(false);
    }
  };

  const cancelBackgroundTask = async (taskId: string) => {
    if (backgroundBusy !== null) return;
    setBackgroundBusy(taskId);
    setError(null);
    try {
      await invoke<boolean>("cancel_background_terminal_task", { id: taskId });
      await refreshBackgroundTasks();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBackgroundBusy(null);
    }
  };

  const clearFinishedBackgroundTasks = async () => {
    if (backgroundBusy !== null) return;
    setBackgroundBusy("clear");
    setError(null);
    try {
      await invoke<number>("clear_finished_background_terminal_tasks");
      await refreshBackgroundTasks();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBackgroundBusy(null);
    }
  };

  const backgroundStatusLabel = (status: BackgroundTerminalTask["status"]) =>
    status === "running"
      ? "运行中"
      : status === "completed"
        ? "已完成"
        : status === "cancelled"
          ? "已取消"
          : status === "timed_out"
            ? "已超时"
            : "失败";

  const example = shell === "cmd" ? "cd" : "Get-Location";

  return (
    <div className="page-stack">
      <section className="panel terminal-panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">系统级终端 · 真实进程</span>
            <h2>ConPTY 终端</h2>
            <p className="muted">这不是 Web 终端模拟：命令由 Rust 侧通过 Windows ConPTY 启动真实的 PowerShell / cmd 进程执行。</p>
          </div>
          <Tag tone="warn">L2 权限</Tag>
        </div>

        <div className="shell-tabs" role="tablist" aria-label="选择终端">
          {shells.map((item) => (
            <button
              key={item.id}
              role="tab"
              aria-selected={shell === item.id}
              disabled={!item.available}
              title={item.available ? undefined : "当前系统未安装或不在 PATH"}
              className={`shell-tab ${shell === item.id ? "shell-tab-active" : ""}`}
              onClick={() => setShell(item.id as typeof shell)}
            >
              {item.label}
              {!item.available ? " · 未安装" : ""}
            </button>
          ))}
        </div>

        <form onSubmit={run}>
          <label className="field">
            <span>工作目录</span>
            <input value={cwd} onChange={(event) => setCwd(event.target.value)} spellCheck={false} />
          </label>
          <label className="field">
            <span>命令</span>
            <textarea
              ref={inputRef}
              rows={3}
              value={command}
              onChange={(event) => setCommand(event.target.value)}
              placeholder={shell === "cmd" ? "例如：dir" : "例如：Get-ChildItem"}
              spellCheck={false}
              onKeyDown={(event) => {
                if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
                  void run(event);
                }
              }}
            />
          </label>
          <div className="form-actions">
            <button className="button button-ghost button-small" type="button" onClick={() => setCommand(example)}>
              填入示例
            </button>
            <button
              className="button button-small"
              type="button"
              disabled={running || backgroundStarting || !command.trim()}
              onClick={() => void runInBackground()}
              title="后台运行不会阻塞当前界面，最长 10 分钟；可在下方后台任务列表取消"
            >
              {backgroundStarting ? "启动中……" : "后台运行"}
            </button>
            <button className="button button-primary" type="submit" disabled={running || !command.trim()}>
              {running ? "执行中……" : "运行"}
            </button>
            {running ? (
              <button
                className="button button-small composer-stop"
                type="button"
                disabled={stopRequested}
                onClick={() => void cancelRun()}
              >
                <Square size={11} />
                {stopRequested ? "正在取消……" : "取消运行"}
              </button>
            ) : null}
          </div>
        </form>

        {error ? <Notice tone="error">{error}</Notice> : null}

        {result ? (
          <div className="terminal-result">
            <div className="terminal-meta">
              <Tag tone={result.cancelled || result.timedOut ? "warn" : result.exitCode === 0 ? "ok" : "warn"}>
                {result.cancelled
                  ? "已取消"
                  : result.timedOut
                    ? "已超时"
                    : result.exitCode === null
                      ? "无退出码"
                      : `退出码 ${result.exitCode}`}
              </Tag>
              <span className="small muted">{result.durationMs} ms</span>
            </div>
            <pre className="terminal-output">{stripAnsi(result.output) || "（无输出）"}</pre>
          </div>
        ) : (
          <div className="terminal-placeholder">
            <span className="prompt-glyph">›_</span>
            <span>运行一条命令后，原始输出、退出码和耗时显示在这里。</span>
          </div>
        )}

        {backgroundTasks.length > 0 ? (
          <div className="background-terminal">
            <div className="background-terminal-head">
              <h3>后台任务</h3>
              <div className="background-terminal-tools">
                <span className="small muted">自动刷新 · 最长运行 10 分钟</span>
                {backgroundTasks.some((task) => task.status !== "running") ? (
                  <button
                    className="button button-ghost button-small"
                    type="button"
                    disabled={backgroundBusy !== null}
                    onClick={() => void clearFinishedBackgroundTasks()}
                  >
                    清理已结束
                  </button>
                ) : null}
              </div>
            </div>
            <div className="background-task-list">
              {backgroundTasks.map((task) => (
                <article className="background-task" key={task.id}>
                  <div className="background-task-meta">
                    <Tag
                      tone={
                        task.status === "completed"
                          ? "ok"
                          : task.status === "running"
                            ? "neutral"
                            : "warn"
                      }
                    >
                      {backgroundStatusLabel(task.status)}
                    </Tag>
                    <span className="small muted">
                      {formatDate(task.startedAt)}
                      {task.durationMs !== null ? ` · ${task.durationMs} ms` : ""}
                    </span>
                  </div>
                  <code className="background-task-command">{task.command}</code>
                  {task.error ? <Notice tone="error">{task.error}</Notice> : null}
                  {task.output ? (
                    <pre className="terminal-output">{stripAnsi(task.output)}</pre>
                  ) : null}
                  {task.status === "running" ? (
                    <div className="form-actions">
                      <button
                        className="button button-small composer-stop"
                        type="button"
                        disabled={backgroundBusy !== null}
                        onClick={() => void cancelBackgroundTask(task.id)}
                      >
                        <Square size={11} />
                        {backgroundBusy === task.id ? "正在取消……" : "取消后台任务"}
                      </button>
                    </div>
                  ) : null}
                </article>
              ))}
            </div>
          </div>
        ) : null}
      </section>
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* 能力中心                                                             */
/* ------------------------------------------------------------------ */

function CapabilitiesPage() {
  const [items, setItems] = useState<Capability[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [risk, setRisk] = useState("L1");
  const [permissions, setPermissions] = useState("");
  const [configText, setConfigText] = useState("{}");
  const [enabled, setEnabled] = useState(true);
  const [saving, setSaving] = useState(false);
  const [adding, setAdding] = useState(false);
  const [newId, setNewId] = useState("");
  const [newName, setNewName] = useState("");
  const [newDescription, setNewDescription] = useState("");
  const [newRisk, setNewRisk] = useState("L1");
  const [newPermissions, setNewPermissions] = useState("");
  const [newConfigText, setNewConfigText] = useState("{}");
  const [newEnabled, setNewEnabled] = useState(true);

  const load = useCallback(async () => {
    try {
      setItems(await invoke<Capability[]>("list_capabilities"));
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const splitPermissions = (text: string) =>
    text
      .split(/[,\n]/)
      .map((value) => value.trim())
      .filter(Boolean);

  const parseConfig = (text: string): Record<string, unknown> => {
    const parsed: unknown = JSON.parse(text);
    if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
      throw new Error("参数必须是一个 JSON 对象，例如 {\"timeoutMs\": 120000}");
    }
    return parsed as Record<string, unknown>;
  };

  const startEdit = (item: Capability) => {
    setEditingId(item.id);
    setName(item.name);
    setDescription(item.description);
    setRisk(item.risk);
    setPermissions(item.permissions.join(", "));
    setConfigText(JSON.stringify(item.config ?? {}, null, 2));
    setEnabled(item.enabled);
    setAdding(false);
    setError(null);
  };

  const saveEdit = async (event: FormEvent) => {
    event.preventDefault();
    if (!editingId || saving) return;
    setSaving(true);
    setError(null);
    try {
      const config = parseConfig(configText);
      await invoke<Capability>("update_capability", {
        id: editingId,
        patch: {
          name,
          description,
          risk,
          permissions: splitPermissions(permissions),
          config,
          enabled,
        },
      });
      setEditingId(null);
      await load();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };

  const createItem = async (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    setSaving(true);
    setError(null);
    try {
      const config = parseConfig(newConfigText);
      await invoke<Capability>("create_capability", {
        input: {
          id: newId,
          name: newName,
          description: newDescription,
          risk: newRisk,
          permissions: splitPermissions(newPermissions),
          config,
          enabled: newEnabled,
        },
      });
      setAdding(false);
      setNewId("");
      setNewName("");
      setNewDescription("");
      setNewPermissions("");
      setNewConfigText("{}");
      await load();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };

  const remove = async (item: Capability) => {
    if (!window.confirm(`删除能力条目「${item.name}」（${item.id}）？内置能力不能删除，只能停用。`)) return;
    try {
      await invoke("delete_capability", { id: item.id });
      await load();
    } catch (err) {
      setError(errorText(err));
    }
  };

  const healthLabel = (item: Capability): string => {
    if (!item.enabled) return "已停用";
    if (item.runtimeAvailable && item.health === "ok") return "运行中";
    switch (item.health) {
      case "unconfigured":
        return "未配置服务商";
      case "not_wired":
        return "仅登记 · 未接线";
      case "no_shell":
        return "找不到终端";
      case "disabled":
        return "已停用";
      default:
        return item.health || "未知";
    }
  };

  const healthTone = (item: Capability): "ok" | "warn" | "neutral" => {
    if (item.enabled && item.runtimeAvailable && item.health === "ok") return "ok";
    if (item.enabled) return "warn";
    return "neutral";
  };

  return (
    <div className="page-stack">
      <section className="hero-card hero-card-small">
        <div>
          <span className="eyebrow">能力注册表 v1</span>
          <h2>能力中心</h2>
          <p>
            同一份注册表驱动能力清单、工具和权限。L2 及以上每次调用都需批准；L0/L1 只读与内部工具自动，写入和执行仍需批准。可修改名称、风险、权限、参数与开关；新增条目只登记元数据，未接线的不会显示为运行中。
          </p>
        </div>
        <div className="hero-actions">
          <button
            className="button"
            type="button"
            onClick={() => {
              setAdding((value) => !value);
              setEditingId(null);
              setError(null);
            }}
          >
            {adding ? "收起添加表单" : "添加能力条目"}
          </button>
          <button className="button button-ghost" type="button" onClick={() => void load()}>
            刷新
          </button>
        </div>
      </section>
      {error ? <Notice tone="error">{error}</Notice> : null}

      {adding ? (
        <section className="panel capability-editor">
          <div className="panel-header">
            <div>
              <h3>添加能力条目</h3>
              <p className="muted">只登记到能力注册表；没有对应后端实现的新条目会标明“仅登记 · 未接线”。</p>
            </div>
          </div>
          <form className="form-grid" onSubmit={createItem}>
            <label className="field">
              <span>能力 id</span>
              <input value={newId} onChange={(event) => setNewId(event.target.value)} placeholder="custom.example" spellCheck={false} />
            </label>
            <label className="field">
              <span>名称</span>
              <input value={newName} onChange={(event) => setNewName(event.target.value)} placeholder="能力名称" />
            </label>
            <label className="field span-2">
              <span>说明</span>
              <input value={newDescription} onChange={(event) => setNewDescription(event.target.value)} placeholder="这个能力做什么（仅登记时不会真正执行）" />
            </label>
            <label className="field">
              <span>风险等级</span>
              <select value={newRisk} onChange={(event) => setNewRisk(event.target.value)}>
                {["L0", "L1", "L2", "L3", "L4"].map((value) => <option key={value}>{value}</option>)}
              </select>
            </label>
            <label className="field">
              <span>权限（逗号分隔）</span>
              <input value={newPermissions} onChange={(event) => setNewPermissions(event.target.value)} placeholder="demo.read, demo.write" spellCheck={false} />
            </label>
            <label className="field span-2">
              <span>参数（JSON 对象）</span>
              <textarea className="mono" rows={3} value={newConfigText} onChange={(event) => setNewConfigText(event.target.value)} spellCheck={false} />
            </label>
            <label className="check-field">
              <input type="checkbox" checked={newEnabled} onChange={(event) => setNewEnabled(event.target.checked)} />
              启用这个条目
            </label>
            <div className="form-actions">
              <button className="button button-primary" type="submit" disabled={saving || !newId.trim() || !newName.trim()}>
                {saving ? "添加中……" : "添加"}
              </button>
            </div>
          </form>
        </section>
      ) : null}

      {editingId ? (
        <section className="panel capability-editor">
          <div className="panel-header">
            <div>
              <h3>编辑能力 · <span className="mono">{editingId}</span></h3>
              <p className="muted">修改会立即写入注册表并记入审计。保存后权限与风险即时参与工具门禁：缺少对应权限会阻止调用，提高风险等级会让该能力下的工具逐次确认。</p>
            </div>
          </div>
          <form className="form-grid" onSubmit={saveEdit}>
            <label className="field">
              <span>名称</span>
              <input value={name} onChange={(event) => setName(event.target.value)} />
            </label>
            <label className="field">
              <span>风险等级</span>
              <select value={risk} onChange={(event) => setRisk(event.target.value)}>
                {["L0", "L1", "L2", "L3", "L4"].map((value) => <option key={value}>{value}</option>)}
              </select>
            </label>
            <label className="field span-2">
              <span>说明</span>
              <input value={description} onChange={(event) => setDescription(event.target.value)} />
            </label>
            <label className="field span-2">
              <span>权限（逗号分隔）</span>
              <input value={permissions} onChange={(event) => setPermissions(event.target.value)} spellCheck={false} />
            </label>
            <label className="field span-2">
              <span>参数（JSON 对象）</span>
              <textarea className="mono" rows={4} value={configText} onChange={(event) => setConfigText(event.target.value)} spellCheck={false} />
            </label>
            <label className="check-field">
              <input type="checkbox" checked={enabled} onChange={(event) => setEnabled(event.target.checked)} />
              启用这个能力
            </label>
            <div className="form-actions">
              <button className="button button-ghost" type="button" onClick={() => setEditingId(null)}>取消</button>
              <button className="button button-primary" type="submit" disabled={saving}>
                {saving ? "保存中……" : "保存能力"}
              </button>
            </div>
          </form>
        </section>
      ) : null}

      <div className="capability-grid">
        {items.map((item) => (
          <article className={`capability-card ${!item.enabled ? "capability-disabled" : ""}`} key={item.id}>
            <div className="capability-head">
              <div>
                <span className="eyebrow">{item.kind} · {item.source} · {item.risk}</span>
                <h3>{item.name}</h3>
              </div>
              <Tag tone={healthTone(item)}>{healthLabel(item)}</Tag>
            </div>
            <p>{item.description}</p>
            <div className="permission-list">
              {item.permissions.map((permission) => (
                <code key={permission}>{permission}</code>
              ))}
            </div>
            <div className="capability-meta">
              <span className="small muted mono">{item.id}</span>
              {Object.keys(item.config ?? {}).length > 0 ? (
                <span className="small muted capability-config">
                  {Object.entries(item.config)
                    .map(([key, value]) => `${key}=${typeof value === "object" ? JSON.stringify(value) : String(value)}`)
                    .join(" · ")}
                </span>
              ) : null}
            </div>
            <div className="card-actions capability-actions">
              <button className="button button-ghost button-small" type="button" onClick={() => startEdit(item)}>编辑</button>
              {!item.builtin ? (
                <button className="button button-danger button-small" type="button" onClick={() => void remove(item)}>删除</button>
              ) : null}
            </div>
          </article>
        ))}
      </div>
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* 设置与状态                                                           */
/* ------------------------------------------------------------------ */

function ProviderSettingsPage() {
  const [model, setModel] = useState<ModelConfigView | null>(null);
  const [embedding, setEmbedding] = useState<EmbeddingStatus | null>(null);
  const [baseUrl, setBaseUrl] = useState("");
  const [embeddingBaseUrl, setEmbeddingBaseUrl] = useState("");
  const [chatModel, setChatModel] = useState("");
  const [embeddingModel, setEmbeddingModel] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [embeddingApiKey, setEmbeddingApiKey] = useState("");
  const [reasoningEffort, setReasoningEffort] = useState("high");
  const [saving, setSaving] = useState(false);
  const [building, setBuilding] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<string | null>(null);
  const [providerKind, setProviderKind] = useState<"chat" | "embedding">("chat");
  const providerKindInitialized = useRef(false);
  const [dialogOpen, setDialogOpen] = useState(false);
  const providerDialogRef = useRef<HTMLDivElement>(null);
  const providerDialogReturnFocusRef = useRef<HTMLElement | null>(null);

  const loadSettings = useCallback(async () => {
    try {
      const [config, status] = await Promise.all([
        invoke<ModelConfigView>("get_model_config"),
        invoke<EmbeddingStatus>("embedding_status"),
      ]);
      setModel(config);
      setEmbedding(status);
      setBaseUrl(config.baseUrl);
      setEmbeddingBaseUrl(config.embeddingBaseUrl);
      setChatModel(config.chatModel);
      setEmbeddingModel(config.embeddingModel);
      setReasoningEffort(config.reasoningEffort ?? "high");
      if (!providerKindInitialized.current) {
        const hasChat = Boolean(config.baseUrl.trim() || config.chatModel.trim());
        const hasEmbedding = Boolean(
          config.embeddingBaseUrl.trim() || config.embeddingModel.trim(),
        );
        setProviderKind(!hasChat && hasEmbedding ? "embedding" : "chat");
        providerKindInitialized.current = true;
      }
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  useEffect(() => {
    if (!dialogOpen) return;
    const dialog = providerDialogRef.current;
    const focusTimer = window.setTimeout(() => {
      dialog
        ?.querySelector<HTMLElement>("input, select, textarea, button")
        ?.focus();
    }, 0);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopImmediatePropagation();
        setDialogOpen(false);
        setError(null);
        return;
      }
      if (event.key !== "Tab" || !dialog) return;
      const focusable = Array.from(
        dialog.querySelectorAll<HTMLElement>(
          'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
      ).filter((element) => element.getClientRects().length > 0);
      if (focusable.length === 0) {
        event.preventDefault();
        dialog.focus();
        return;
      }
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      const active = document.activeElement;
      if (event.shiftKey) {
        if (active === first || !dialog.contains(active)) {
          event.preventDefault();
          last.focus();
        }
      } else if (active === last) {
        event.preventDefault();
        first.focus();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.clearTimeout(focusTimer);
      window.removeEventListener("keydown", onKeyDown, true);
      providerDialogReturnFocusRef.current?.focus();
    };
  }, [dialogOpen]);

  const saveModel = async (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    setSaving(true);
    setError(null);
    setReport(null);
    try {
      const next = await invoke<ModelConfigView>("save_model_config", {
        input: {
          baseUrl,
          embeddingBaseUrl,
          chatModel,
          embeddingModel,
          apiKey: apiKey.trim() ? apiKey.trim() : null,
          embeddingApiKey: embeddingApiKey.trim() ? embeddingApiKey.trim() : null,
          reasoningEffort,
        },
      });
      setModel(next);
      setBaseUrl(next.baseUrl);
      setEmbeddingBaseUrl(next.embeddingBaseUrl);
      setChatModel(next.chatModel);
      setEmbeddingModel(next.embeddingModel);
      setReasoningEffort(next.reasoningEffort ?? "high");
      setApiKey("");
      setEmbeddingApiKey("");
      setEmbedding(await invoke<EmbeddingStatus>("embedding_status"));
      setDialogOpen(false);
      setError(null);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };

  const rebuildEmbeddings = async () => {
    if (building) return;
    setBuilding(true);
    setError(null);
    setReport(null);
    try {
      const result = await invoke<EmbeddingBuildReport>("rebuild_embeddings");
      setReport(
        `向量索引已重建：${result.memoryEmbedded} 条记忆 + ${result.chunksEmbedded} 个知识块 · ${result.model} · ${result.dim} 维`,
      );
      setEmbedding(await invoke<EmbeddingStatus>("embedding_status"));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBuilding(false);
    }
  };

  const chatReady = Boolean(
    model && model.hasApiKey && model.baseUrl.trim() && model.chatModel.trim(),
  );
  const embeddingReady = Boolean(
    model && model.hasEmbeddingApiKey && model.embeddingBaseUrl.trim() && model.embeddingModel.trim(),
  );
  const chatExists = Boolean(model && (model.baseUrl.trim() || model.chatModel.trim()));
  const embeddingExists = Boolean(
    model && (model.embeddingBaseUrl.trim() || model.embeddingModel.trim()),
  );
  const activeExists = providerKind === "chat" ? chatExists : embeddingExists;
  const savedProviders: Array<{
    kind: "chat" | "embedding";
    label: string;
    title: string;
    baseUrl: string;
    model: string;
    ready: boolean;
  }> = [];
  if (model && chatExists) {
    savedProviders.push({
      kind: "chat",
      label: "聊天",
      title: "聊天服务商",
      baseUrl: model.baseUrl,
      model: model.chatModel,
      ready: chatReady,
    });
  }
  if (model && embeddingExists) {
    savedProviders.push({
      kind: "embedding",
      label: "向量",
      title: "向量服务商",
      baseUrl: model.embeddingBaseUrl,
      model: model.embeddingModel,
      ready: embeddingReady,
    });
  }

  const loadProviderDraft = (kind: "chat" | "embedding") => {
    setProviderKind(kind);
    setApiKey("");
    setEmbeddingApiKey("");
    setError(null);
    if (!model) return;
    setBaseUrl(model.baseUrl);
    setEmbeddingBaseUrl(model.embeddingBaseUrl);
    setChatModel(model.chatModel);
    setEmbeddingModel(model.embeddingModel);
    setReasoningEffort(model.reasoningEffort ?? "high");
  };
  const openProviderDialog = (kind: "chat" | "embedding") => {
    providerDialogReturnFocusRef.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    loadProviderDraft(kind);
    setReport(null);
    setDialogOpen(true);
  };
  const switchProviderKind = (kind: "chat" | "embedding") => {
    if (kind === providerKind) return;
    loadProviderDraft(kind);
  };
  const closeProviderDialog = () => {
    setDialogOpen(false);
    setError(null);
  };

  return (
    <div className="page-stack provider-settings">
      <section className="provider-overview">
        <div className="provider-overview-copy">
          <span className="eyebrow">BYOK · OpenAI 兼容接口</span>
          <h2>统一连接设置</h2>
          <p>
            对话接口与向量接口各自使用独立的 Base URL、服务标识和 API Key。密钥只存在 Windows
            凭据管理器，不写入 SQLite，也不会回传给前端。
          </p>
        </div>
        <div className="provider-overview-badges">
          <Tag tone={chatReady ? "ok" : "warn"}>
            {chatReady ? "对话接口已就绪" : "对话接口未就绪"}
          </Tag>
          <Tag tone={embeddingReady ? "ok" : "warn"}>
            {embeddingReady ? "向量接口已就绪" : "向量接口未就绪"}
          </Tag>
        </div>
      </section>

      {error ? <Notice tone="error">{error}</Notice> : null}

      <section className="panel provider-list-panel">
        <div className="panel-header">
          <div>
            <h3>已添加的服务商</h3>
            <p className="muted">聊天和向量放在同一个列表里，用“聊天 / 向量”标签区分用途。</p>
          </div>
          <Tag tone={savedProviders.length ? "ok" : "warn"}>
            {savedProviders.length ? `${savedProviders.length} 个已添加` : "暂无"}
          </Tag>
        </div>
        {savedProviders.length ? (
          <div className="provider-list" role="list" aria-label="已添加的服务商">
            {savedProviders.map((provider) => (
              <button
                key={provider.kind}
                type="button"
                className={`provider-list-item${dialogOpen && providerKind === provider.kind ? " selected" : ""}`}
                aria-pressed={dialogOpen && providerKind === provider.kind}
                onClick={() => openProviderDialog(provider.kind)}
              >
                <span className={`provider-kind-badge provider-kind-${provider.kind}`}>
                  {provider.label}
                </span>
                <span className="provider-list-copy">
                  <strong>{provider.title}</strong>
                  <small>{provider.model || "未填写服务标识"}</small>
                </span>
                <span className="provider-list-url">{provider.baseUrl || "未填写 Base URL"}</span>
                <Tag tone={provider.ready ? "ok" : "warn"}>
                  {provider.ready ? "已就绪" : "未就绪"}
                </Tag>
                <span className="provider-list-edit">
                  {dialogOpen && providerKind === provider.kind ? "正在编辑" : "编辑"}
                </span>
              </button>
            ))}
          </div>
        ) : (
          <p className="small muted provider-list-empty">
            还没有添加服务商。请在下方选择“聊天”或“向量”并填写接口信息。
          </p>
        )}
        <div className="provider-list-add">
          <span className="small muted">添加类型：</span>
          <button
            type="button"
            className="button button-ghost"
            onClick={() => openProviderDialog("chat")}
          >
            <Plus size={14} /> 添加对话
          </button>
          <button
            type="button"
            className="button button-ghost"
            onClick={() => openProviderDialog("embedding")}
          >
            <Plus size={14} /> 添加向量
          </button>
        </div>
      </section>



      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>向量索引</h3>
            <p className="muted">记忆和知识块向量化后参与混合检索；向量接口或维度变化后在这里重建。</p>
          </div>
          <Tag tone={embedding?.indexStale ? "warn" : embedding?.configured ? "ok" : "warn"}>
            {embedding?.indexStale
              ? "索引需要重建"
              : embedding?.configured
                ? "已就绪"
                : "未就绪"}
          </Tag>
        </div>
        {embedding?.indexStale ? (
          <div className="embedding-report">
            <Notice tone="info">
              索引中有 {embedding.staleMemoryEmbeddings + embedding.staleChunkEmbeddings}{" "}
              条旧 embedding 模型向量，已被排除在向量检索之外；请重新生成索引。
            </Notice>
          </div>
        ) : null}
        <div className="embedding-box">
          <div className="embedding-counts">
            <div>
              <span className="small muted">向量索引</span>
              <strong>{embedding?.configured ? "已配置" : "未配置"}</strong>
            </div>
            <div>
              <span className="small muted">记忆</span>
              <strong>
                {embedding?.memoryEmbedded ?? 0}/{embedding?.memoryTotal ?? 0}
              </strong>
            </div>
            <div>
              <span className="small muted">知识块</span>
              <strong>
                {embedding?.chunkEmbedded ?? 0}/{embedding?.chunkTotal ?? 0}
              </strong>
            </div>
          </div>
          <button
            className="button"
            type="button"
            disabled={building || !embedding?.configured}
            onClick={() => void rebuildEmbeddings()}
            title={embedding?.configured ? undefined : "先在向量接口中填写 Base URL、向量检索服务标识和 API Key"}
          >
            <RefreshCw size={14} className={building ? "spin" : ""} />
            {building ? "正在重建向量索引……" : "重建向量索引"}
          </button>
        </div>
        {report ? <div className="embedding-report"><Notice tone="ok">{report}</Notice></div> : null}
      </section>

      {dialogOpen ? (
        <div
          className="provider-dialog-backdrop"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget) closeProviderDialog();
          }}
        >
          <div
            ref={providerDialogRef}
            className="provider-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="provider-dialog-title"
            tabIndex={-1}
          >
            <div className="provider-dialog-header">
              <div>
                <span className="eyebrow">
                  {providerKind === "chat" ? "对话 · CHAT" : "向量 · EMBEDDING"}
                </span>
                <h3 id="provider-dialog-title">
                  {activeExists ? "编辑" : "添加"}
                  {providerKind === "chat" ? "对话服务商" : "向量服务商"}
                </h3>
              </div>
              <button
                type="button"
                className="provider-dialog-close"
                aria-label="关闭服务商添加窗口"
                onClick={closeProviderDialog}
              >
                <X size={18} />
              </button>
            </div>
            <form className="provider-dialog-form" onSubmit={saveModel}>
              {error ? <Notice tone="error">{error}</Notice> : null}
              <div className="provider-kind-switch" role="tablist" aria-label="服务商类型切换">
                <button
                  type="button"
                  role="tab"
                  aria-selected={providerKind === "chat"}
                  className={`provider-kind-option${providerKind === "chat" ? " active" : ""}`}
                  onClick={() => switchProviderKind("chat")}
                >
                  <span className="provider-kind-badge provider-kind-chat">模型</span>
                  <span>
                    <strong>对话模型</strong>
                    <small>OpenAI 兼容 /chat/completions</small>
                  </span>
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={providerKind === "embedding"}
                  className={`provider-kind-option${providerKind === "embedding" ? " active" : ""}`}
                  onClick={() => switchProviderKind("embedding")}
                >
                  <span className="provider-kind-badge provider-kind-embedding">向量</span>
                  <span>
                    <strong>向量模型</strong>
                    <small>OpenAI 兼容 /embeddings</small>
                  </span>
                </button>
              </div>

              {providerKind === "chat" ? (
                <div className="form-grid api-form-fields provider-fields">
                  <label className="field span-2">
                    <span>对话接口 Base URL</span>
                    <input
                      value={baseUrl}
                      onChange={(event) => setBaseUrl(event.target.value)}
                      placeholder="https://api.example.com/v1"
                      spellCheck={false}
                      autoCapitalize="off"
                    />
                  </label>
                  <label className="field span-2">
                    <span>对话服务标识（接口的 model）</span>
                    <input
                      value={chatModel}
                      onChange={(event) => setChatModel(event.target.value)}
                      placeholder="例如：deepseek-chat"
                      spellCheck={false}
                    />
                  </label>
                  <label className="field span-2">
                    <span>对话接口 API Key</span>
                    <input
                      type="password"
                      value={apiKey}
                      onChange={(event) => setApiKey(event.target.value)}
                      placeholder={
                        model?.hasApiKey
                          ? "已保存；留空表示不修改"
                          : "输入 API Key（存 Windows 凭据管理器）"
                      }
                      autoComplete="off"
                      spellCheck={false}
                    />
                  </label>
                  <label className="field span-2">
                    <span>思考强度（reasoning_effort）</span>
                    <select
                      value={reasoningEffort}
                      onChange={(event) => setReasoningEffort(event.target.value)}
                    >
                      <option value="">不传（关闭思考过程）</option>
                      <option value="low">low</option>
                      <option value="high">high</option>
                      <option value="max">max</option>
                    </select>
                  </label>
                </div>
              ) : (
                <div className="form-grid api-form-fields provider-fields">
                  <label className="field span-2">
                    <span>向量接口 Base URL</span>
                    <input
                      value={embeddingBaseUrl}
                      onChange={(event) => setEmbeddingBaseUrl(event.target.value)}
                      placeholder="https://embedding.example.com/v1"
                      spellCheck={false}
                      autoCapitalize="off"
                    />
                  </label>
                  <label className="field span-2">
                    <span>向量检索服务标识（接口的 model）</span>
                    <input
                      value={embeddingModel}
                      onChange={(event) => setEmbeddingModel(event.target.value)}
                      placeholder="例如：text-embedding-3-small"
                      spellCheck={false}
                    />
                  </label>
                  <label className="field span-2">
                    <span>向量接口 API Key</span>
                    <input
                      type="password"
                      value={embeddingApiKey}
                      onChange={(event) => setEmbeddingApiKey(event.target.value)}
                      placeholder={
                        model?.hasEmbeddingApiKey
                          ? "已保存；留空表示不修改"
                          : "输入向量接口 API Key（单独保存）"
                      }
                      autoComplete="off"
                      spellCheck={false}
                    />
                  </label>
                </div>
              )}
              <div className="provider-dialog-actions">
                <span className="small muted">
                  {model && !model.keyringAvailable
                    ? "Windows 凭据管理器当前不可用"
                    : "密钥只存 Windows 凭据管理器，不会出现在日志与导出包里。"}
                </span>
                <div className="provider-dialog-buttons">
                  <button className="button button-ghost" type="button" onClick={closeProviderDialog}>
                    取消
                  </button>
                  <button className="button button-primary" type="submit" disabled={saving}>
                    <Save size={15} />
                    {saving ? "保存中……" : "保存服务商配置"}
                  </button>
                </div>
              </div>
            </form>
          </div>
        </div>
      ) : null}
    </div>
  );
}

function DataSettingsPage({
  overview,
  refreshOverview,
}: {
  overview: Overview | null;
  refreshOverview: () => Promise<void>;
}) {
  const [audit, setAudit] = useState<AuditEntry[]>([]);
  const [backups, setBackups] = useState<BackupInfo[]>([]);
  const [backupBusy, setBackupBusy] = useState(false);
  const [restoreBusy, setRestoreBusy] = useState<string | null>(null);
  const [backupNotice, setBackupNotice] = useState<string | null>(null);
  const [fileBackups, setFileBackups] = useState<FileBackupInfo[]>([]);
  const [fileRestoreBusy, setFileRestoreBusy] = useState<number | null>(null);
  const [fileRestoreNotice, setFileRestoreNotice] = useState<string | null>(null);
  const [runs, setRuns] = useState<AgentRunView[]>([]);
  const [diagnosticBusy, setDiagnosticBusy] = useState(false);
  const [diagnosticNotice, setDiagnosticNotice] = useState<string | null>(null);
  const [auditExportBusy, setAuditExportBusy] = useState(false);
  const [auditExportNotice, setAuditExportNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [updateState, setUpdateState] = useState<
    "idle" | "checking" | "latest" | "available" | "installing" | "installed" | "error"
  >("idle");
  const [updateInfo, setUpdateInfo] = useState<{
    version: string;
    currentVersion: string;
    date?: string;
    body?: string;
  } | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [updateNotice, setUpdateNotice] = useState<string | null>(null);
  const pendingUpdateRef = useRef<Awaited<ReturnType<typeof checkForUpdate>>>(null);

  const loadData = useCallback(async () => {
    try {
      const [auditEntries, backupEntries, fileBackupEntries, runEntries] = await Promise.all([
        invoke<AuditEntry[]>("list_audit_log", { limit: 40 }),
        invoke<BackupInfo[]>("list_backups"),
        invoke<FileBackupInfo[]>("list_file_backups", { limit: 20 }),
        invoke<AgentRunView[]>("list_agent_runs", { limit: 20 }),
      ]);
      setAudit(auditEntries);
      setBackups(backupEntries);
      setFileBackups(fileBackupEntries);
      setRuns(runEntries);
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  const createBackup = async () => {
    if (backupBusy) return;
    setBackupBusy(true);
    setError(null);
    setBackupNotice(null);
    try {
      const info = await invoke<BackupInfo>("create_backup");
      setBackupNotice(`已创建备份：${info.fileName}（${Math.max(1, Math.round(info.sizeBytes / 1024))} KB）`);
      setBackups(await invoke<BackupInfo[]>("list_backups"));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBackupBusy(false);
    }
  };

  const restoreBackup = async (backup: BackupInfo) => {
    if (restoreBusy) return;
    if (!window.confirm(`用备份「${backup.fileName}」覆盖当前数据库？\n恢复前会自动备份当前数据库。`)) {
      return;
    }
    setRestoreBusy(backup.fileName);
    setError(null);
    setBackupNotice(null);
    try {
      const result = await invoke<RestoreReport>("restore_backup", { fileName: backup.fileName });
      setBackupNotice(`已从 ${result.restoredFrom} 恢复；恢复前的数据库已备份为 ${result.safetyBackup}`);
      await Promise.all([loadData(), refreshOverview()]);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setRestoreBusy(null);
    }
  };

  const restoreFileBackup = async (backup: FileBackupInfo) => {
    if (fileRestoreBusy !== null) return;
    const prompt = backup.previousExisted
      ? `撤销这次对「${backup.path}」的写入，恢复覆盖前内容？`
      : `撤销这次写入并删除新建的文件「${backup.path}」？`;
    if (!window.confirm(`${prompt}\n只有文件仍保持写入后的内容时才会自动恢复。`)) {
      return;
    }
    setFileRestoreBusy(backup.id);
    setError(null);
    setFileRestoreNotice(null);
    try {
      const result = await invoke<FileBackupRestoreResult>("restore_file_backup", {
        id: backup.id,
      });
      setFileRestoreNotice(
        result.restoredExistingFile
          ? `已恢复「${result.path}」的写入前内容。`
          : `已删除新建文件「${result.path}」。`,
      );
      await loadData();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setFileRestoreBusy(null);
    }
  };

  const exportDiagnostics = async () => {
    if (diagnosticBusy) return;
    setDiagnosticBusy(true);
    setError(null);
    setDiagnosticNotice(null);
    try {
      const report = await invoke<DiagnosticExportReport>("export_diagnostics");
      setDiagnosticNotice(
        `已导出诊断包：${report.fileName}（${report.runCount} 条运行记录，不含消息正文与密钥）。`,
      );
      await loadData();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setDiagnosticBusy(false);
    }
  };

  const exportAuditLog = async () => {
    if (auditExportBusy) return;
    setAuditExportBusy(true);
    setError(null);
    setAuditExportNotice(null);
    try {
      const report = await invoke<AuditExportReport>("export_audit_log");
      setAuditExportNotice(
        `已导出审计日志：${report.fileName}（${report.entryCount} 条，脱敏 ${report.redactedEntries} 条）。`,
      );
      await loadData();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setAuditExportBusy(false);
    }
  };

  const runStatusLabel = (status: string) =>
    status === "completed"
      ? "已完成"
      : status === "awaiting_approval"
        ? "等待批准"
        : status === "cancelled"
          ? "已取消"
          : status === "error"
            ? "失败"
            : status === "running"
              ? "运行中"
              : status;

  const checkUpdates = async () => {
    if (updateState === "checking" || updateState === "installing") return;
    setUpdateState("checking");
    setUpdateError(null);
    setUpdateNotice(null);
    try {
      const found = await checkForUpdate();
      pendingUpdateRef.current = found;
      if (found) {
        setUpdateInfo({
          version: found.version,
          currentVersion: found.currentVersion,
          date: found.date,
          body: found.body,
        });
        setUpdateState("available");
      } else {
        setUpdateInfo(null);
        setUpdateState("latest");
      }
    } catch (err) {
      setUpdateInfo(null);
      setUpdateState("error");
      setUpdateError(errorText(err));
    }
  };

  const installUpdate = async () => {
    const update = pendingUpdateRef.current;
    if (!update || updateState === "installing") return;
    setUpdateState("installing");
    setUpdateError(null);
    setUpdateNotice(null);
    try {
      await update.downloadAndInstall();
      setUpdateState("installed");
      setUpdateNotice("更新已下载并安装。请关闭并重新打开 Polaris 完成更新。");
    } catch (err) {
      setUpdateState("available");
      setUpdateError(errorText(err));
    }
  };

  return (
    <div className="page-stack">
      {overview ? (
        <div className="stats-grid">
          <div className="stat-card">
            <span className="small muted">长期记忆</span>
            <strong>{overview.memoryCount}</strong>
          </div>
          <div className="stat-card">
            <span className="small muted">知识库文档</span>
            <strong>{overview.documentCount}</strong>
          </div>
          <div className="stat-card">
            <span className="small muted">任务</span>
            <strong>{overview.taskCount}</strong>
          </div>
          <div className="stat-card">
            <span className="small muted">版本</span>
            <strong>{overview.version}</strong>
          </div>
        </div>
      ) : null}

      {error ? <Notice tone="error">{error}</Notice> : null}

      <section className="panel update-panel">
        <div className="panel-header">
          <div>
            <h3>应用更新</h3>
            <p className="muted">从 GitHub Releases 检查已签名的 Polaris 更新。</p>
          </div>
          <button
            className="button button-ghost"
            type="button"
            onClick={() => void checkUpdates()}
            disabled={updateState === "checking" || updateState === "installing"}
          >
            {updateState === "checking" ? "检查中……" : "检查更新"}
          </button>
        </div>
        {updateState === "latest" ? <p className="small muted">当前已是最新版本。</p> : null}
        {updateState === "available" && updateInfo ? (
          <div className="update-card">
            <strong>发现新版本 {updateInfo.version}</strong>
            <span className="small muted">
              当前版本 {updateInfo.currentVersion}
              {updateInfo.date ? ` · ${updateInfo.date}` : ""}
            </span>
            {updateInfo.body ? <p className="small muted">{updateInfo.body}</p> : null}
            <button
              className="button button-primary"
              type="button"
              onClick={() => void installUpdate()}
            >
              下载并安装更新
            </button>
          </div>
        ) : null}
        {updateState === "installing" ? <p className="small muted">正在下载并安装更新……</p> : null}
        {updateState === "installed" && updateNotice ? (
          <Notice tone="ok">{updateNotice}</Notice>
        ) : null}
        {updateError ? <Notice tone="error">{updateError}</Notice> : null}
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>运行诊断</h3>
            <p className="muted">
              每次模型运行记录 trace id、时间、状态、估算 token 与所用工具；导出包不含消息正文、工具参数、密钥或审计明细。
            </p>
          </div>
          <button
            className="button button-small"
            type="button"
            disabled={diagnosticBusy}
            onClick={() => void exportDiagnostics()}
          >
            <HardDriveDownload size={14} />
            {diagnosticBusy ? "导出中……" : "导出诊断包"}
          </button>
        </div>
        {diagnosticNotice ? (
          <div className="export-notice">
            <Notice tone="ok">{diagnosticNotice}</Notice>
          </div>
        ) : null}
        {runs.length === 0 ? (
          <Empty title="还没有运行记录">发送消息后，每一次模型运行会生成一条 trace 记录。</Empty>
        ) : (
          <div className="backup-list">
            {runs.map((run) => (
              <div className="backup-row" key={run.id}>
                <div className="backup-copy">
                  <strong className="mono">{run.traceId}</strong>
                  <span className="small muted">
                    {run.taskTitle || "未命名对话"} · {formatDate(run.startedAt)}
                    {run.finishedAt ? ` → ${formatDate(run.finishedAt)}` : ""} · 估算{" "}
                    {run.estimatedTokens} tokens · {run.messageCount} 条消息
                    {run.tools.length > 0 ? ` · 工具 ${run.tools.join("、")}` : ""}
                  </span>
                  {run.error ? <span className="small muted">错误：{run.error}</span> : null}
                </div>
                <Tag
                  tone={
                    run.status === "completed"
                      ? "ok"
                      : run.status === "error"
                        ? "warn"
                        : "neutral"
                  }
                >
                  {runStatusLabel(run.status)}
                </Tag>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>本地数据</h3>
            <p className="muted">SQLite · WAL · 外键 · FTS5</p>
          </div>
        </div>
        <dl className="kv">
          <dt>数据库</dt>
          <dd className="mono">{overview?.dbPath ?? "未连接"}</dd>
          <dt>默认工作目录</dt>
          <dd className="mono">{overview?.defaultCwd ?? "-"}</dd>
          <dt>服务商</dt>
          <dd>在「服务商」标签中配置（BYOK · OpenAI 兼容）</dd>
          <dt>向量检索</dt>
          <dd>在「服务商」标签中配置并重建索引；配置后自动参与记忆 / 知识库检索</dd>
          <dt>MCP / Skill</dt>
          <dd>v2.0 大版本内容，当前未开始</dd>
        </dl>
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>备份与恢复</h3>
            <p className="muted">SQLite 在线备份 · 恢复前自动再备份当前数据库 · 恢复后重新加载设置</p>
          </div>
          <button className="button button-small" type="button" disabled={backupBusy} onClick={() => void createBackup()}>
            <HardDriveDownload size={15} />
            {backupBusy ? "备份中……" : "立即备份"}
          </button>
        </div>
        {backupNotice ? <div className="export-notice"><Notice tone="ok">{backupNotice}</Notice></div> : null}
        {backups.length === 0 ? (
          <Empty title="还没有备份">点击“立即备份”会在应用数据目录的 backups/ 下生成一个独立的 SQLite 备份文件。</Empty>
        ) : (
          <div className="backup-list">
            {backups.map((backup) => (
              <div className="backup-row" key={backup.fileName}>
                <div className="backup-copy">
                  <strong className="mono">{backup.fileName}</strong>
                  <span className="small muted">
                    {formatDate(backup.createdAt)} · {Math.max(1, Math.round(backup.sizeBytes / 1024))} KB
                  </span>
                </div>
                <button
                  className="button button-small"
                  type="button"
                  disabled={restoreBusy !== null}
                  onClick={() => void restoreBackup(backup)}
                >
                  <RotateCcw size={13} />
                  {restoreBusy === backup.fileName ? "恢复中……" : "恢复此备份"}
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>文件覆盖备份</h3>
            <p className="muted">
              每次 write_file 覆盖前自动保存原内容；只有文件仍保持写入后的内容时才能一键撤销。
            </p>
          </div>
        </div>
        {fileRestoreNotice ? (
          <div className="export-notice">
            <Notice tone="ok">{fileRestoreNotice}</Notice>
          </div>
        ) : null}
        {fileBackups.length === 0 ? (
          <Empty title="还没有文件覆盖备份">向任务工作区写入或覆盖文件后，这里会出现可撤销的备份。</Empty>
        ) : (
          <div className="backup-list">
            {fileBackups.map((backup) => (
              <div className="backup-row" key={backup.id}>
                <div className="backup-copy">
                  <strong className="mono">{backup.path}</strong>
                  <span className="small muted">
                    {formatDate(backup.createdAt)} ·{" "}
                    {backup.previousExisted
                      ? `${Math.max(1, Math.round(backup.sizeBytes / 1024))} KB 原内容`
                      : "新建文件"}
                    {backup.restoredAt ? ` · 已撤销 ${formatDate(backup.restoredAt)}` : ""}
                  </span>
                </div>
                <button
                  className="button button-small"
                  type="button"
                  disabled={fileRestoreBusy !== null || backup.restoredAt !== null}
                  onClick={() => void restoreFileBackup(backup)}
                >
                  <RotateCcw size={13} />
                  {backup.restoredAt
                    ? "已撤销"
                    : fileRestoreBusy === backup.id
                      ? "撤销中……"
                      : "撤销覆盖"}
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>v1.0 开发进度</h3>
            <p className="muted">记忆与知识库 · 前置底座</p>
          </div>
        </div>
        <ul className="check-list">
          <li className="done">本地 SQLite 数据库与 schema</li>
          <li className="done">长期记忆：新增 / 编辑 / 删除 / 搜索 / 导出</li>
          <li className="done">知识库：文本导入 / 切块 / 检索</li>
          <li className="done">系统级 ConPTY 终端：PowerShell / PowerShell 7 / cmd</li>
          <li className="done">能力注册表 v1：可编辑权限 / 参数 / 开关 + 审计日志</li>
          <li className="done">向量检索：embedding 索引 + 混合检索（配置后启用）</li>
          <li className="done">服务商对话 + Agent 工具循环（逐次审批）</li>
          <li className="done">上下文预算 / compaction 初版（token 估算 + 摘要 + checkpoint）</li>
        </ul>
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>最近审计</h3>
            <p className="muted">append-only 记录 · 工具请求 / 批准 / 结果 / 能力变更</p>
          </div>
          <button
            className="button button-ghost button-small"
            type="button"
            disabled={auditExportBusy}
            onClick={() => void exportAuditLog()}
          >
            <HardDriveDownload size={13} />
            {auditExportBusy ? "导出中……" : "导出审计"}
          </button>
          <button className="button button-ghost button-small" type="button" onClick={() => void loadData()}>
            <RefreshCw size={13} />
            刷新
          </button>
        </div>
        {auditExportNotice ? (
          <div className="export-notice">
            <Notice tone="ok">{auditExportNotice}</Notice>
          </div>
        ) : null}
        {audit.length === 0 ? (
          <Empty title="还没有审计记录">执行终端命令、批准工具调用或修改能力后，这里会出现记录。</Empty>
        ) : (
          <div className="audit-list">
            {audit.map((entry) => (
              <details className="audit-row" key={entry.id}>
                <summary>
                  <span className="audit-main">
                    <Tag tone={entry.decision === "denied" ? "warn" : "neutral"}>{entry.action}</Tag>
                    <span className="small muted">
                      {entry.actor}
                      {entry.risk ? ` · ${entry.risk}` : ""}
                      {entry.decision ? ` · ${entry.decision}` : ""}
                    </span>
                  </span>
                  <span className="small muted">{formatDate(entry.ts)}</span>
                </summary>
                {entry.detail ? <pre className="audit-detail">{JSON.stringify(entry.detail, null, 2)}</pre> : null}
              </details>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}

function AppearancePage({
  theme,
  onThemeChange,
}: {
  theme: ThemeId;
  onThemeChange: (theme: ThemeId) => void;
}) {
  const current = THEME_PRESETS.find((preset) => preset.id === theme) ?? THEME_PRESETS[0];
  return (
    <div className="page-stack appearance-page">
      <section className="panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">APPEARANCE</span>
            <h3>主题配色</h3>
            <p className="muted">选择一套主色系，立即应用到整个工作台，并自动记住你的选择。</p>
          </div>
          <Tag tone="accent">当前：{current.name}</Tag>
        </div>
        <div className="theme-grid" aria-label="主题配色">
          {THEME_PRESETS.map((preset) => {
            const active = preset.id === theme;
            return (
              <button
                key={preset.id}
                type="button"
                aria-pressed={active}
                className={`theme-card ${active ? "theme-card-active" : ""}`}
                onClick={() => onThemeChange(preset.id)}
              >
                <span
                  className="theme-preview"
                  aria-hidden="true"
                  style={{ background: preset.accentSoft }}
                >
                  <span className="theme-preview-side" style={{ background: preset.accentStrong }} />
                  <span className="theme-preview-main">
                    <span className="theme-preview-bar" style={{ background: preset.accent }} />
                    <span
                      className="theme-preview-bar theme-preview-bar-short"
                      style={{ background: preset.accent, opacity: 0.28 }}
                    />
                    <span className="theme-preview-chip" style={{ background: preset.accent }} />
                  </span>
                  {active ? (
                    <span className="theme-preview-check" style={{ background: preset.accent }}>
                      <Check size={12} strokeWidth={2.4} />
                    </span>
                  ) : null}
                </span>
                <span className="theme-card-copy">
                  <strong>{preset.name}</strong>
                  <small>{preset.description}</small>
                </span>
              </button>
            );
          })}
        </div>
      </section>
      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>关于配色</h3>
            <p className="muted">
              只替换主色系、浅色底、边框与光晕；成功、警告、危险等状态颜色保持不变。选择会自动保存在本地。
            </p>
          </div>
        </div>
      </section>
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* App shell                                                            */
/* ------------------------------------------------------------------ */

function SettingsHub({
  tab,
  onTabChange,
  overview,
  refreshOverview,
  theme,
  onThemeChange,
  onClose,
}: {
  tab: SettingsTab;
  onTabChange: (tab: SettingsTab) => void;
  overview: Overview | null;
  refreshOverview: () => Promise<void>;
  theme: ThemeId;
  onThemeChange: (theme: ThemeId) => void;
  onClose: () => void;
}) {
  const current = SETTINGS_TABS.find((item) => item.id === tab) ?? SETTINGS_TABS[0];
  const closeButtonRef = useRef<HTMLButtonElement>(null);
  const modalRef = useRef<HTMLElement>(null);

  useEffect(() => {
    const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    closeButtonRef.current?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        return;
      }
      if (event.key !== "Tab") return;
      const modal = modalRef.current;
      if (!modal) return;
      const focusable = Array.from(
        modal.querySelectorAll<HTMLElement>(
          'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
      ).filter((element) => element.getClientRects().length > 0);
      if (focusable.length === 0) {
        event.preventDefault();
        modal.focus();
        return;
      }
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      const active = document.activeElement;
      if (event.shiftKey) {
        if (active === first || active === modal) {
          event.preventDefault();
          last.focus();
        }
      } else if (active === last) {
        event.preventDefault();
        first.focus();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      document.body.style.overflow = previousOverflow;
      previousFocus?.focus();
    };
  }, [onClose]);

  return (
    <div
      className="settings-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <section
        ref={modalRef}
        className="settings-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-title"
        tabIndex={-1}
      >
        <header className="settings-modal-header">
          <div>
            <span className="eyebrow">设置</span>
            <h2 id="settings-title">工作台设置</h2>
          </div>
          <button
            ref={closeButtonRef}
            className="settings-close-button"
            type="button"
            onClick={onClose}
            aria-label="关闭设置"
          >
            <X size={18} />
          </button>
        </header>
        <div className="settings-modal-body">
          <aside className="settings-nav">
            <nav className="settings-tabs" aria-label="设置分区">
              {SETTINGS_TABS.map((item) => {
                const Icon = item.icon;
                return (
                  <button
                    key={item.id}
                    type="button"
                    className={`settings-tab ${tab === item.id ? "settings-tab-active" : ""}`}
                    onClick={() => onTabChange(item.id)}
                    aria-current={tab === item.id ? "page" : undefined}
                  >
                    <span className="settings-tab-icon" aria-hidden="true">
                      <Icon size={16} strokeWidth={1.9} />
                    </span>
                    <span className="settings-tab-copy">
                      <strong>{item.label}</strong>
                      <small>{item.hint}</small>
                    </span>
                  </button>
                );
              })}
            </nav>
            <p className="settings-nav-note">聊天主界面之外的功能，都收在这里。</p>
          </aside>
          <section className="settings-content">
            <header className="settings-content-head">
              <span className="eyebrow">设置 · {current.label}</span>
              <h1>{current.label}</h1>
              <p>{current.hint}</p>
            </header>
            <div className="settings-body">
              {tab === "provider" ? <ProviderSettingsPage /> : null}
              {tab === "data" ? <DataSettingsPage overview={overview} refreshOverview={refreshOverview} /> : null}
              {tab === "memory" ? <MemoryPage refreshOverview={refreshOverview} /> : null}
              {tab === "knowledge" ? <KnowledgePage refreshOverview={refreshOverview} /> : null}
              {tab === "terminal" ? <TerminalPage defaultCwd={overview?.defaultCwd ?? ""} /> : null}
              {tab === "capabilities" ? <CapabilitiesPage /> : null}
              {tab === "appearance" ? <AppearancePage theme={theme} onThemeChange={onThemeChange} /> : null}
            </div>
          </section>
        </div>
      </section>
    </div>
  );
}

function WindowChrome() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    let alive = true;
    let appWindow;
    try {
      appWindow = getCurrentWindow();
    } catch {
      return;
    }
    const sync = () => {
      void appWindow
        .isMaximized()
        .then((value) => {
          if (alive) setMaximized(Boolean(value));
        })
        .catch(() => {});
    };
    sync();
    window.addEventListener("resize", sync);
    return () => {
      alive = false;
      window.removeEventListener("resize", sync);
    };
  }, []);

  const minimize = () => {
    try {
      void getCurrentWindow().minimize().catch(() => {});
    } catch {
      // Browser preview without Tauri runtime.
    }
  };

  const toggleMaximize = () => {
    try {
      void getCurrentWindow().toggleMaximize().catch(() => {});
    } catch {
      // Browser preview without Tauri runtime.
    }
  };

  const close = () => {
    try {
      void getCurrentWindow().close().catch(() => {});
    } catch {
      // Browser preview without Tauri runtime.
    }
  };

  return (
    <header className="window-chrome" data-tauri-drag-region aria-label="Polaris 窗口标题栏">
      <div className="window-chrome-drag" data-tauri-drag-region />
      <div className="window-controls">
        <button
          type="button"
          className="window-control"
          aria-label="最小化"
          title="最小化"
          onClick={minimize}
        >
          <Minus size={15} strokeWidth={1.8} />
        </button>
        <button
          type="button"
          className="window-control"
          aria-label={maximized ? "还原" : "最大化"}
          title={maximized ? "还原" : "最大化"}
          onClick={toggleMaximize}
        >
          {maximized ? <Copy size={12} strokeWidth={1.7} /> : <Square size={12} strokeWidth={1.8} />}
        </button>
        <button
          type="button"
          className="window-control window-control-close"
          aria-label="关闭"
          title="关闭"
          onClick={close}
        >
          <X size={16} strokeWidth={1.8} />
        </button>
      </div>
    </header>
  );
}

export default function App() {
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("provider");
  const [settingsEpoch, setSettingsEpoch] = useState(0);
  const [theme, setTheme] = useState<ThemeId>(loadStoredTheme);
  const [overview, setOverview] = useState<Overview | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);

  const refreshOverview = useCallback(async () => {
    try {
      const next = await invoke<Overview>("get_overview");
      setOverview(next);
      setBootError(null);
    } catch (err) {
      setBootError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void refreshOverview();
  }, [refreshOverview]);

  useEffect(() => {
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // Browser preview may block storage; the in-memory theme still applies.
    }
  }, [theme]);

  const closeSettings = useCallback(() => {
    setSettingsOpen(false);
    setSettingsEpoch((value) => value + 1);
  }, []);

  const openSettings = (tab?: SettingsTab) => {
    if (tab) setSettingsTab(tab);
    setSettingsOpen(true);
  };

  return (
    <div className="app-shell app-shell-chat-first" data-theme={theme}>
      <WindowChrome />
      {bootError ? (
        <div className="boot-banner">
          <Notice tone="error">
            无法连接 Tauri 后端：{bootError}。请在 `pnpm tauri dev` 中运行，而不是只开浏览器预览。
          </Notice>
        </div>
      ) : null}

      <main className="app-main">
        <ChatPage
          onOpenSettings={openSettings}
          refreshOverview={refreshOverview}
          settingsEpoch={settingsEpoch}
        />
      </main>

      {settingsOpen ? (
        <SettingsHub
          tab={settingsTab}
          onTabChange={setSettingsTab}
          overview={overview}
          refreshOverview={refreshOverview}
          theme={theme}
          onThemeChange={setTheme}
          onClose={closeSettings}
        />
      ) : null}
    </div>
  );
}
