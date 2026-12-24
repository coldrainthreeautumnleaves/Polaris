import { t } from "./i18n";
import { useCallback, useEffect, useRef, useState } from "react";
import type { ChangeEvent, FormEvent, KeyboardEvent as ReactKeyboardEvent, ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { check as checkForUpdate } from "@tauri-apps/plugin-updater";
import { register as registerGlobalShortcut, unregister as unregisterGlobalShortcut } from "@tauri-apps/plugin-global-shortcut";
import { Bell, BookOpen, BrainCircuit, Check, Copy, Database, Download, HardDriveDownload, MessageCircle, Mic, Minus, Palette, Pause, Play, Plus, RefreshCw, RotateCcw, Save, Send, Server, Settings, Shapes, Sparkles, Square, SquareTerminal, Trash2, Upload, Volume2, VolumeX, X, } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { Terminal as XTerm } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import "./App.css";
import "./visual-refresh.css";
type SettingsTab = "provider" | "data" | "memory" | "knowledge" | "terminal" | "capabilities" | "appearance" | "reminders";
type ThemeId = "navy" | "mist" | "clay" | "ink" | "violet";
type PetWindowState = { visible: boolean; size: number; clickThrough: boolean; moveFrequency: string; skin: string };
type ThemePreset = {
    id: ThemeId;
    name: string;
    description: string;
    accent: string;
    accentStrong: string;
    accentSoft: string;
};
const THEME_PRESETS: ThemePreset[] = [
    { id: "navy", name: t("ui_001"), description: t("ui_002"), accent: "#1e3a8a", accentStrong: "#193174", accentSoft: "#dde1ed" },
    { id: "mist", name: t("ui_003"), description: t("ui_004"), accent: "#3f6f92", accentStrong: "#355d7b", accentSoft: "#e2e9ef" },
    { id: "clay", name: t("ui_005"), description: t("ui_006"), accent: "#a95732", accentStrong: "#8e492a", accentSoft: "#f2e6e0" },
    { id: "ink", name: t("ui_007"), description: t("ui_008"), accent: "#2f2f35", accentStrong: "#27272d", accentSoft: "#e0e0e1" },
    { id: "violet", name: t("ui_009"), description: t("ui_010"), accent: "#4f46e5", accentStrong: "#423bc0", accentSoft: "#e5e3fb" },
];
const THEME_STORAGE_KEY = "desktop-agent-platform.theme";
function loadStoredTheme(): ThemeId {
    try {
        const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
        if (THEME_PRESETS.some((preset) => preset.id === saved))
            return saved as ThemeId;
    }
    catch {
        // Storage may be unavailable in browser preview; fall back to the default.
    }
    return "navy";
}
const AUTO_SPEAK_STORAGE_KEY = "desktop-agent-platform.auto-speak";
const VOICE_HOTKEY = "CommandOrControl+Alt+V";
const VOICE_HOTKEY_LABEL = "Ctrl+Alt+V";
function readAutoSpeakPreference(): boolean {
    try {
        return window.localStorage.getItem(AUTO_SPEAK_STORAGE_KEY) === "1";
    }
    catch {
        return false;
    }
}
type SettingsTabInfo = {
    id: SettingsTab;
    label: string;
    icon: LucideIcon;
    hint: string;
};
const SETTINGS_TABS: SettingsTabInfo[] = [
    { id: "provider", label: t("ui_011"), icon: Server, hint: t("ui_012") },
    { id: "data", label: t("ui_013"), icon: Database, hint: t("ui_014") },
    { id: "memory", label: t("ui_015"), icon: BrainCircuit, hint: t("ui_016") },
    { id: "knowledge", label: t("ui_017"), icon: BookOpen, hint: t("ui_018") },
    { id: "terminal", label: t("ui_019"), icon: SquareTerminal, hint: t("ui_020") },
    { id: "capabilities", label: t("ui_021"), icon: Shapes, hint: t("ui_022") },
    { id: "appearance", label: t("ui_023"), icon: Palette, hint: t("ui_024") },
    { id: "reminders", label: t("ui_441"), icon: Bell, hint: t("ui_442") },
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
type InteractiveTerminalInfo = {
    sessionId: string;
    shell: string;
    cwd: string;
    pid: number | null;
};
type InteractiveTerminalEvent = {
    sessionId: string;
    kind: "output" | "exit";
    data?: number[];
    exitCode?: number | null;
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
    apiFormat: string;
};
type ProviderTestReport = {
    ok: boolean;
    kind: string;
    model: string;
    latencyMs: number;
    detail: string;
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
type SpeechRecognitionResultLike = {
    isFinal: boolean;
    0: { transcript: string };
};
type SpeechRecognitionEventLike = {
    resultIndex: number;
    results: ArrayLike<SpeechRecognitionResultLike>;
};
type SpeechRecognitionLike = {
    lang: string;
    continuous: boolean;
    interimResults: boolean;
    onresult: ((event: SpeechRecognitionEventLike) => void) | null;
    onerror: ((event: { error: string }) => void) | null;
    onend: (() => void) | null;
    start: () => void;
    stop: () => void;
    abort: () => void;
};
type SpeechRecognitionCtor = new () => SpeechRecognitionLike;
function getSpeechRecognitionCtor(): SpeechRecognitionCtor | null {
    const scope = window as unknown as {
        SpeechRecognition?: SpeechRecognitionCtor;
        webkitSpeechRecognition?: SpeechRecognitionCtor;
    };
    return scope.SpeechRecognition ?? scope.webkitSpeechRecognition ?? null;
}
type Reminder = {
    id: string;
    text: string;
    dueAt: string;
    repeatKind: "once" | "daily";
    createdAt: string;
    status: "pending" | "done";
    lastNotifiedAt: string | null;
};
type TaskSummary = {
    id: string;
    title: string;
    status: string;
    workingDir: string | null;
    createdAt: string;
    updatedAt: string;
};
const COMPANION_TASK_STORAGE_KEY = "desktop-agent-platform.companion-task";
type CompanionReport = { id: number; text: string; createdAt: string };
function readCompanionTaskId(): string | null {
    try {
        return window.localStorage.getItem(COMPANION_TASK_STORAGE_KEY);
    }
    catch {
        return null;
    }
}
function withoutCompanionTask(rows: TaskSummary[]): TaskSummary[] {
    const id = readCompanionTaskId();
    return id ? rows.filter((task) => task.id !== id) : rows;
}
const KIND_LABEL: Record<string, string> = {
    fact: t("ui_025"),
    preference: t("ui_026"),
    decision: t("ui_027"),
    episode: t("ui_028"),
    other: t("ui_029"),
};
function errorText(error: unknown): string {
    if (typeof error === "string")
        return error;
    if (error instanceof Error)
        return error.message;
    return JSON.stringify(error);
}
type PetDialogueState = "idle" | "listening" | "thinking" | "talking" | "done" | "error" | "waiting";
let lastPetDialogueState: PetDialogueState = "idle";

/** 把主窗口里的对话阶段广播给独立的桌宠窗口（失败不影响对话本身）。 */
function notifyPetDialogue(state: PetDialogueState) {
    if (lastPetDialogueState === state)
        return;
    lastPetDialogueState = state;
    void invoke("pet_set_dialogue", { state }).catch(() => { });
}

function petDialogueAfterView(view: AgentView): PetDialogueState {
    if (view.status === "awaiting_approval")
        return "waiting";
    if (view.status === "completed")
        return "done";
    return "idle";
}
function formatDate(value: string): string {
    const date = new Date(value);
    if (Number.isNaN(date.getTime()))
        return value;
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
function Notice({ tone = "info", children }: {
    tone?: "info" | "error" | "ok";
    children: ReactNode;
}) {
    return (<div className={`notice notice-${tone}`} role={tone === "error" ? "alert" : "status"}>
      {children}
    </div>);
}
function Empty({ title, children }: {
    title: string;
    children?: ReactNode;
}) {
    return (<div className="empty-state">
      <div className="empty-mark">◌</div>
      <strong>{title}</strong>
      {children ? <p>{children}</p> : null}
    </div>);
}
function Tag({ children, tone = "neutral" }: {
    children: ReactNode;
    tone?: "neutral" | "accent" | "warn" | "ok";
}) {
    return <span className={`tag tag-${tone}`}>{children}</span>;
}
/* ------------------------------------------------------------------ */
/* 对话框：BYOK 服务商 + 工具调用 + 用户审批                              */
/* ------------------------------------------------------------------ */
function prettyToolContent(value: string): string {
    try {
        return JSON.stringify(JSON.parse(value), null, 2);
    }
    catch {
        return value;
    }
}
function CompanionDialog({ onClose, reports, onSendToMain }: {
    onClose: () => void;
    reports: CompanionReport[];
    onSendToMain: (text: string) => void;
}) {
    const [taskId, setTaskId] = useState<string | null>(null);
    const [view, setView] = useState<AgentView | null>(null);
    const [draft, setDraft] = useState("");
    const [loading, setLoading] = useState(true);
    const [sending, setSending] = useState(false);
    const [decidingId, setDecidingId] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const logRef = useRef<HTMLDivElement | null>(null);
    const initRef = useRef<Promise<{ taskId: string; view: AgentView | null }> | null>(null);
    useEffect(() => {
        let alive = true;
        if (!initRef.current) {
            initRef.current = (async () => {
                const stored = readCompanionTaskId();
                if (stored) {
                    try {
                        const state = await invoke<AgentView>("agent_get_state", { taskId: stored });
                        if (state && Array.isArray(state.messages))
                            return { taskId: stored, view: state };
                    }
                    catch {
                        // The stored companion task may have been removed; create a fresh one below.
                    }
                }
                const task = await invoke<TaskSummary>("create_task", { input: { title: t("ui_472"), workingDir: null } });
                try {
                    window.localStorage.setItem(COMPANION_TASK_STORAGE_KEY, task.id);
                }
                catch {
                    // The dialog still works for this session if storage is unavailable.
                }
                return { taskId: task.id, view: null };
            })();
            initRef.current.catch(() => {
                initRef.current = null;
            });
        }
        void initRef.current.then(({ taskId: nextTaskId, view: nextView }) => {
            if (!alive)
                return;
            setTaskId(nextTaskId);
            setView(nextView);
            setLoading(false);
        }).catch((err) => {
            if (alive) {
                setError(errorText(err));
                setLoading(false);
            }
        });
        return () => {
            alive = false;
        };
    }, []);
    useEffect(() => {
        const log = logRef.current;
        if (log)
            log.scrollTop = log.scrollHeight;
    }, [view?.messages.length, sending]);
    useEffect(() => {
        if (!taskId)
            return;
        let alive = true;
        let unlisten: (() => void) | null = null;
        void listen<AgentStreamEvent>("agent-stream", (event) => {
            if (!alive || event.payload.taskId !== taskId)
                return;
            if (event.payload.kind === "start" || event.payload.kind === "reasoning_delta")
                notifyPetDialogue("thinking");
            else if (event.payload.kind === "content_delta")
                notifyPetDialogue("talking");
        }).then((dispose) => {
            if (alive)
                unlisten = dispose;
            else
                dispose();
        }).catch(() => { });
        return () => {
            alive = false;
            unlisten?.();
        };
    }, [taskId]);
    useEffect(() => {
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.key === "Escape")
                onClose();
        };
        window.addEventListener("keydown", onKeyDown);
        return () => window.removeEventListener("keydown", onKeyDown);
    }, [onClose]);
    const send = async (event: FormEvent) => {
        event.preventDefault();
        const text = draft.trim();
        if (!text || !taskId || sending)
            return;
        setSending(true);
        notifyPetDialogue("listening");
        setError(null);
        setDraft("");
        try {
            const next = await invoke<AgentView>("agent_send", { taskId, content: text });
            setView(next);
            notifyPetDialogue(petDialogueAfterView(next));
        }
        catch (err) {
            setError(errorText(err));
            notifyPetDialogue("error");
            setDraft(text);
        }
        finally {
            setSending(false);
        }
    };
    const decide = async (callId: string, approve: boolean) => {
        if (!taskId || decidingId)
            return;
        setDecidingId(callId);
        notifyPetDialogue("thinking");
        setError(null);
        try {
            const next = await invoke<AgentView>("agent_decide_tool", { taskId, callId, approve });
            setView(next);
            notifyPetDialogue(petDialogueAfterView(next));
        }
        catch (err) {
            setError(errorText(err));
            notifyPetDialogue("error");
        }
        finally {
            setDecidingId(null);
        }
    };
    const messages = (view?.messages ?? []).filter((message) => (message.role === "assistant" || message.role === "user") && message.content.trim().length > 0);
    const pending = view?.pending ?? [];
    return (<div className="companion-backdrop" onClick={(event) => {
            if (event.target === event.currentTarget)
                onClose();
        }}>
      <section className="companion-dialog" role="dialog" aria-modal="true" aria-label={t("ui_471")}>
        <header className="companion-head">
          <div>
            <span className="eyebrow">COMPANION</span>
            <h2>{t("ui_471")}</h2>
            <p className="small muted">{t("ui_473")}</p>
          </div>
          <button className="button button-ghost" type="button" onClick={onClose} aria-label={t("ui_484")} title={t("ui_484")}>
            <X size={16}/>
          </button>
        </header>
        <div className="companion-log" ref={logRef}>
          {loading ? <div className="loading-line">{t("ui_113")}</div> : messages.length === 0 && reports.length === 0 ? (<Empty title={t("ui_474")}>{t("ui_475")}</Empty>) : (<>
            {messages.map((message) => (<article className={`companion-message companion-message-${message.role}`} key={message.id}>
                <span>{message.role === "user" ? t("ui_476") : t("ui_477")}</span>
                <p>{message.content}</p>
                {message.role === "user" ? (<button className="companion-to-main" type="button" onClick={() => onSendToMain(message.content)}>{t("ui_486")}</button>) : null}
              </article>))}
            {reports.map((report) => (<article className="companion-message companion-message-report" key={`report-${report.id}`}>
                <span>{t("ui_485")}</span>
                <p>{report.text}</p>
              </article>))}
          </>)}
          {pending.length > 0 ? (<div className="companion-pending">
              <strong>{t("ui_481")}</strong>
              {pending.map((call) => (<div className="companion-pending-row" key={call.callId}>
                  <span>{call.name}</span>
                  <div className="card-actions">
                    <button className="button button-primary button-small" type="button" disabled={decidingId !== null} onClick={() => void decide(call.callId, true)}>{t("ui_482")}</button>
                    <button className="button button-ghost button-small" type="button" disabled={decidingId !== null} onClick={() => void decide(call.callId, false)}>{t("ui_483")}</button>
                  </div>
                </div>))}
            </div>) : null}
        </div>
        {error ? <Notice tone="error">{error}</Notice> : null}
        <form className="companion-composer" onSubmit={(event) => void send(event)}>
          <textarea rows={2} value={draft} disabled={loading || sending} onChange={(event) => setDraft(event.target.value)} placeholder={t("ui_478")} aria-label={t("ui_471")}/>
          <button className="button button-primary" type="submit" disabled={sending || loading || draft.trim().length === 0}>
            <Send size={15}/>{sending ? t("ui_479") : t("ui_480")}
          </button>
        </form>
      </section>
    </div>);
}
function ChatPage({ onOpenSettings, onOpenCompanion, refreshOverview, settingsEpoch, mainInjection, onMainReplyFinished }: {
    onOpenSettings: (tab?: SettingsTab) => void;
    onOpenCompanion: () => void;
    refreshOverview: () => Promise<void>;
    settingsEpoch: number;
    mainInjection: { id: number; text: string } | null;
    onMainReplyFinished: (text: string) => void;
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
    const [deleteCandidate, setDeleteCandidate] = useState<TaskSummary | null>(null);
    const [optimisticTaskTitle, setOptimisticTaskTitle] = useState<string | null>(null);
    const [live, setLive] = useState<{
        taskId: string;
        streamId: string;
        reasoning: string;
        content: string;
    } | null>(null);
    const [pendingUserText, setPendingUserText] = useState<string | null>(null);
    const chatStreamRef = useRef<HTMLElement | null>(null);
    const stickToBottomRef = useRef(true);
    const lastChatScrollTopRef = useRef(0);
    const composerRef = useRef<HTMLTextAreaElement | null>(null);
    const enterHoldTimerRef = useRef<number | null>(null);
    const enterHeldRef = useRef(false);
    const [voiceListening, setVoiceListening] = useState(false);
    const [voiceError, setVoiceError] = useState<string | null>(null);
    const [voiceInputSupported, setVoiceInputSupported] = useState(false);
    const [voiceOutputSupported, setVoiceOutputSupported] = useState(false);
    const [speaking, setSpeaking] = useState(false);
    const recognitionRef = useRef<SpeechRecognitionLike | null>(null);
    const voiceBaseRef = useRef("");
    const voiceHotkeyStartRef = useRef<() => void>(() => { });
    const voiceHotkeyStopRef = useRef<() => void>(() => { });
    const lastAutoSpokenRef = useRef<number | null>(null);
    const handledMainInjectionRef = useRef<number | null>(null);
    const deleteDialogRef = useRef<HTMLDivElement | null>(null);
    const deleteCancelRef = useRef<HTMLButtonElement | null>(null);
    useEffect(() => () => {
        notifyPetDialogue("idle");
    }, []);
    useEffect(() => {
        if (live === null)
            setPaused(false);
    }, [live]);
    useEffect(() => {
        setVoiceInputSupported(getSpeechRecognitionCtor() !== null);
        setVoiceOutputSupported(typeof window !== "undefined" && "speechSynthesis" in window);
        return () => {
            recognitionRef.current?.abort();
            if (typeof window !== "undefined" && "speechSynthesis" in window)
                window.speechSynthesis.cancel();
        };
    }, []);
    useEffect(() => {
        if (!voiceInputSupported)
            return;
        let disposed = false;
        let registered = false;
        void (async () => {
            try {
                await registerGlobalShortcut(VOICE_HOTKEY, (event) => {
                    if (disposed)
                        return;
                    if (event.state === "Pressed")
                        voiceHotkeyStartRef.current();
                    else if (event.state === "Released")
                        voiceHotkeyStopRef.current();
                });
                if (disposed) {
                    await unregisterGlobalShortcut(VOICE_HOTKEY).catch(() => { });
                    return;
                }
                registered = true;
            }
            catch (err) {
                if (!disposed)
                    setVoiceError(t("ui_424", { p0: errorText(err) }));
            }
        })();
        return () => {
            disposed = true;
            if (registered)
                void unregisterGlobalShortcut(VOICE_HOTKEY).catch(() => { });
        };
    }, [voiceInputSupported]);
    useEffect(() => {
        if (typeof window !== "undefined" && "speechSynthesis" in window)
            window.speechSynthesis.cancel();
        setSpeaking(false);
    }, [view?.taskId]);
    useEffect(() => {
        let alive = true;
        let unlisten: (() => void) | undefined;
        void listen<AgentStreamEvent>("agent-stream", (event) => {
            const payload = event.payload;
            if (!alive)
                return;
            if (payload.taskId === readCompanionTaskId())
                return;
            if (payload.kind === "start") {
                setLive({
                    taskId: payload.taskId,
                    streamId: payload.streamId,
                    reasoning: "",
                    content: "",
                });
                notifyPetDialogue("thinking");
                return;
            }
            if (payload.kind !== "reasoning_delta" && payload.kind !== "content_delta")
                return;
            notifyPetDialogue(payload.kind === "content_delta" ? "talking" : "thinking");
            setLive((current) => {
                if (!current || current.streamId !== payload.streamId)
                    return current;
                if (payload.kind === "reasoning_delta") {
                    return { ...current, reasoning: current.reasoning + payload.delta };
                }
                return { ...current, content: current.content + payload.delta };
            });
        })
            .then((dispose) => {
            if (alive)
                unlisten = dispose;
            else
                dispose();
        })
            .catch(() => { });
        return () => {
            alive = false;
            unlisten?.();
        };
    }, []);
    useEffect(() => {
        const node = chatStreamRef.current;
        if (!node || !stickToBottomRef.current)
            return;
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
    useEffect(() => {
        const node = chatStreamRef.current;
        if (!node)
            return;
        let frame = 0;
        const observer = new MutationObserver(() => {
            if (!stickToBottomRef.current)
                return;
            window.cancelAnimationFrame(frame);
            frame = window.requestAnimationFrame(() => {
                if (stickToBottomRef.current)
                    node.scrollTop = node.scrollHeight;
            });
        });
        observer.observe(node, { childList: true, subtree: true, characterData: true });
        return () => {
            observer.disconnect();
            window.cancelAnimationFrame(frame);
        };
    }, []);
    useEffect(() => () => {
        if (enterHoldTimerRef.current !== null) {
            window.clearTimeout(enterHoldTimerRef.current);
        }
    }, []);
    useEffect(() => {
        if (!deleteCandidate)
            return;
        const previouslyFocused = document.activeElement instanceof HTMLElement
            ? document.activeElement
            : null;
        const previousOverflow = document.body.style.overflow;
        document.body.style.overflow = "hidden";
        deleteCancelRef.current?.focus();
        const handleKeyDown = (event: KeyboardEvent) => {
            if (event.key === "Escape") {
                event.preventDefault();
                setDeleteCandidate(null);
                return;
            }
            if (event.key !== "Tab")
                return;
            const focusable = deleteDialogRef.current?.querySelectorAll<HTMLElement>("button:not([disabled])");
            if (!focusable || focusable.length === 0)
                return;
            const first = focusable[0];
            const last = focusable[focusable.length - 1];
            if (event.shiftKey && document.activeElement === first) {
                event.preventDefault();
                last.focus();
            }
            else if (!event.shiftKey && document.activeElement === last) {
                event.preventDefault();
                first.focus();
            }
        };
        window.addEventListener("keydown", handleKeyDown);
        return () => {
            window.removeEventListener("keydown", handleKeyDown);
            document.body.style.overflow = previousOverflow;
            previouslyFocused?.focus();
        };
    }, [deleteCandidate]);
    function speakText(text: string) {
        if (typeof window === "undefined" || !("speechSynthesis" in window))
            return;
        const synthesis = window.speechSynthesis;
        synthesis.cancel();
        const utterance = new SpeechSynthesisUtterance(text);
        utterance.lang = "zh-CN";
        utterance.onend = () => setSpeaking(false);
        utterance.onerror = () => setSpeaking(false);
        setSpeaking(true);
        synthesis.speak(utterance);
    }
    function autoSpeakLatest(next: AgentView | null) {
        if (!voiceOutputSupported || !readAutoSpeakPreference())
            return;
        const message = [...(next?.messages ?? [])].reverse()
            .find((item) => item.role === "assistant" && item.content.trim().length > 0);
        if (!message || message.id === lastAutoSpokenRef.current)
            return;
        lastAutoSpokenRef.current = message.id;
        speakText(message.content);
    }
    function reportMainReply(next: AgentView | null) {
        const message = [...(next?.messages ?? [])].reverse()
            .find((item) => item.role === "assistant" && item.content.trim().length > 0);
        if (message)
            onMainReplyFinished(message.content);
    }
    const refreshTasks = useCallback(async () => {
        try {
            setTasks(withoutCompanionTask(await invoke<TaskSummary[]>("list_tasks", { limit: 30 })));
        }
        catch {
            // 任务列表刷新失败不影响当前对话
        }
    }, []);
    useEffect(() => {
        let alive = true;
        void (async () => {
            try {
                const list = withoutCompanionTask(await invoke<TaskSummary[]>("list_tasks", { limit: 30 }));
                if (!alive)
                    return;
                setTasks(list);
                if (list.length > 0) {
                    const state = await invoke<AgentView>("agent_get_state", { taskId: list[0].id });
                    if (alive && state.messages.length > 0)
                        setView(state);
                }
            }
            catch {
                // 没有历史对话时保持空状态
            }
            if (alive)
                setLoadingHistory(false);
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
                setModelReady(config.hasApiKey && config.baseUrl.trim().length > 0 && config.chatModel.trim().length > 0);
            }
        })
            .catch(() => {
            if (alive)
                setModelReady(false);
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
        if (!taskId || taskId === view?.taskId)
            return;
        if (pendingCount > 0 &&
            !window.confirm(t("ui_030"))) {
            return;
        }
        setLoadingHistory(true);
        setLive(null);
        stickToBottomRef.current = true;
        setError(null);
        try {
            setView(await invoke<AgentView>("agent_get_state", { taskId }));
            setDraft("");
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setLoadingHistory(false);
        }
    };
    const newChat = () => {
        if (pendingCount > 0 &&
            !window.confirm(t("ui_031"))) {
            return;
        }
        setView(null);
        setLive(null);
        stickToBottomRef.current = true;
        setDraft("");
        setError(null);
    };
    const requestDeleteTask = (task: TaskSummary) => {
        if (deletingTaskId || sending || deciding !== null || cancelling || live !== null)
            return;
        setDeleteCandidate(task);
    };
    const confirmDeleteTask = async () => {
        const task = deleteCandidate;
        if (!task || deletingTaskId || sending || deciding !== null || cancelling || live !== null)
            return;
        setDeleteCandidate(null);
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
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setDeletingTaskId(null);
        }
    };
    const submit = async (event?: FormEvent, overrideText?: string) => {
        event?.preventDefault();
        const text = (overrideText ?? draft).trim();
        if (!text || sending || pendingCount > 0)
            return;
        if (voiceListening) {
            recognitionRef.current?.abort();
            recognitionRef.current = null;
            setVoiceListening(false);
        }
        const creatingTask = !view?.taskId;
        if (creatingTask) {
            const firstLine = text.split(/\r?\n/, 1)[0]?.trim() || t("ui_032");
            setOptimisticTaskTitle(Array.from(firstLine).slice(0, 80).join(""));
        }
        setSending(true);
        notifyPetDialogue("listening");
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
            notifyPetDialogue(petDialogueAfterView(next));
            autoSpeakLatest(next);
            reportMainReply(next);
            setPendingUserText(null);
            setLive(null);
            await Promise.all([refreshOverview(), refreshTasks()]);
        }
        catch (err) {
            setError(errorText(err));
            notifyPetDialogue("error");
            setDraft((current) => (current.trim().length > 0 ? current : text));
        }
        finally {
            setSending(false);
            setLive(null);
            setPendingUserText(null);
            if (creatingTask)
                setOptimisticTaskTitle(null);
        }
    };
    useEffect(() => {
        if (!mainInjection || handledMainInjectionRef.current === mainInjection.id)
            return;
        if (sending || pendingCount > 0)
            return;
        handledMainInjectionRef.current = mainInjection.id;
        void submit(undefined, mainInjection.text);
    }, [mainInjection, sending, pendingCount]);
    const decide = async (callId: string, approve: boolean) => {
        if (!view || deciding)
            return;
        setDeciding(callId);
        notifyPetDialogue("thinking");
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
            notifyPetDialogue(petDialogueAfterView(next));
            autoSpeakLatest(next);
            reportMainReply(next);
            setLive(null);
            await Promise.all([refreshOverview(), refreshTasks()]);
        }
        catch (err) {
            setError(errorText(err));
            notifyPetDialogue("error");
        }
        finally {
            setDeciding(null);
            setLive(null);
        }
    };
    const cancelRun = async () => {
        const taskId = live?.taskId ?? view?.taskId;
        if (!taskId || cancelling)
            return;
        setCancelling(true);
        try {
            const cancelled = await invoke<boolean>("agent_cancel", { taskId });
            if (cancelled)
                notifyPetDialogue("idle");
        }
        catch (err) {
            setError(errorText(err));
            notifyPetDialogue("error");
        }
        finally {
            setCancelling(false);
        }
    };
    const togglePause = async () => {
        const taskId = live?.taskId;
        if (!taskId || pausing || cancelling)
            return;
        const next = !paused;
        setPausing(true);
        try {
            const changed = await invoke<boolean>("agent_pause", { taskId, paused: next });
            if (changed) {
                setPaused(next);
                notifyPetDialogue(next ? "waiting" : "thinking");
            }
        }
        catch (err) {
            setError(errorText(err));
            notifyPetDialogue("error");
        }
        finally {
            setPausing(false);
        }
    };
    const retryRun = async () => {
        if (!view?.taskId || sending || deciding)
            return;
        setSending(true);
        notifyPetDialogue("thinking");
        setLive(null);
        setError(null);
        stickToBottomRef.current = true;
        try {
            const next = await invoke<AgentView>("agent_retry", { taskId: view.taskId });
            setView(next);
            notifyPetDialogue(petDialogueAfterView(next));
            autoSpeakLatest(next);
            reportMainReply(next);
            setLive(null);
            await Promise.all([refreshOverview(), refreshTasks()]);
        }
        catch (err) {
            setError(errorText(err));
            notifyPetDialogue("error");
        }
        finally {
            setSending(false);
            setLive(null);
        }
    };
    const handleComposerKeyDown = (event: ReactKeyboardEvent<HTMLTextAreaElement>) => {
        if (event.key !== "Enter")
            return;
        if (event.nativeEvent.isComposing)
            return;
        if (event.ctrlKey || event.metaKey) {
            event.preventDefault();
            if (!event.repeat)
                void submit();
            return;
        }
        if (event.shiftKey || event.altKey)
            return;
        event.preventDefault();
        if (event.repeat || enterHoldTimerRef.current !== null)
            return;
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
        if (event.key !== "Enter" || event.nativeEvent.isComposing)
            return;
        if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey)
            return;
        if (enterHoldTimerRef.current !== null) {
            window.clearTimeout(enterHoldTimerRef.current);
            enterHoldTimerRef.current = null;
            if (!enterHeldRef.current)
                void submit();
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
    const startVoiceInput = () => {
        if (voiceListening)
            return;
        const Recognition = getSpeechRecognitionCtor();
        if (!Recognition) {
            setVoiceError(t("ui_410"));
            return;
        }
        try {
            const recognition = new Recognition();
            recognition.lang = "zh-CN";
            recognition.continuous = false;
            recognition.interimResults = true;
            const base = draft;
            voiceBaseRef.current = base.length > 0 && !/\s$/.test(base) ? `${base} ` : base;
            recognition.onresult = (event) => {
                let transcript = "";
                for (let index = 0; index < event.results.length; index += 1)
                    transcript += event.results[index][0]?.transcript ?? "";
                setDraft(voiceBaseRef.current + transcript);
            };
            recognition.onerror = (event) => {
                if (event.error !== "aborted")
                    setVoiceError(t("ui_411", { p0: event.error }));
                setVoiceListening(false);
                recognitionRef.current = null;
            };
            recognition.onend = () => {
                setVoiceListening(false);
                recognitionRef.current = null;
            };
            recognitionRef.current = recognition;
            setVoiceError(null);
            setVoiceListening(true);
            recognition.start();
        }
        catch (err) {
            setVoiceListening(false);
            recognitionRef.current = null;
            setVoiceError(t("ui_411", { p0: errorText(err) }));
        }
    };
    const stopVoiceInput = () => {
        recognitionRef.current?.stop();
    };
    const toggleVoiceInput = () => {
        if (voiceListening) {
            stopVoiceInput();
            return;
        }
        startVoiceInput();
    };
    voiceHotkeyStartRef.current = startVoiceInput;
    voiceHotkeyStopRef.current = stopVoiceInput;
    const speakLatestReply = () => {
        if (typeof window === "undefined" || !("speechSynthesis" in window))
            return;
        const synthesis = window.speechSynthesis;
        if (speaking) {
            synthesis.cancel();
            setSpeaking(false);
            return;
        }
        const message = [...(view?.messages ?? [])].reverse()
            .find((item) => item.role === "assistant" && item.content.trim().length > 0);
        if (!message)
            return;
        speakText(message.content);
    };
    const activeTask = view ? tasks.find((task) => task.id === view.taskId) : undefined;
    const sessionActionsLocked = sending || deciding !== null || cancelling || live !== null;
    const messages = view?.messages ?? [];
    const latestAssistant = [...messages].reverse()
        .find((message) => message.role === "assistant" && message.content.trim().length > 0);
    const hasConversation = messages.length > 0 || pendingCount > 0 || live !== null || pendingUserText !== null;
    const activeRunTaskId = live?.taskId ?? view?.taskId ?? null;
    const decidingTerminal = deciding !== null &&
        (view?.pending.some((call) => call.callId === deciding && call.name === "run_terminal") ?? false);
    const canRetry = Boolean(view?.taskId) &&
        !sending &&
        deciding === null &&
        pendingCount === 0 &&
        modelReady !== false &&
        (view?.status === "cancelled" || error !== null);
    const suggestions = [
        t("ui_034"),
        t("ui_035"),
        t("ui_036"),
    ];
    return (<div className="chat-layout">
      <aside className="conversation-sidebar">
        <div className="session-brand">
          <span className="brand-mark" aria-hidden="true">
            <Sparkles size={18} strokeWidth={2}/>
          </span>
          <div>
            <strong>Polaris</strong>
            <small>{t("ui_037")}</small>
          </div>
        </div>
        <button className="new-chat-button" type="button" onClick={newChat}>
          <Plus size={15} strokeWidth={2.2} aria-hidden="true"/>{t("ui_038")}</button>
        <button className="new-chat-button companion-open-button" type="button" onClick={onOpenCompanion}>
          <MessageCircle size={15} strokeWidth={2} aria-hidden="true"/>{t("ui_471")}
        </button>
        <div className="session-list-head">
          <span>{t("ui_039")}</span>
          <span>{tasks.length + (optimisticTaskTitle ? 1 : 0)}</span>
        </div>
        <nav className="session-list" aria-label={t("ui_039")}>
          {optimisticTaskTitle ? (
            <div className="session-row" aria-live="polite">
              <div className="session-item session-item-active session-item-optimistic" aria-busy="true">
                <span className="session-dot" aria-hidden="true"/>
                <span className="session-copy">
                  <strong>{optimisticTaskTitle}</strong>
                  <small>{t("ui_043")}</small>
                </span>
              </div>
            </div>
          ) : null}
          {tasks.length === 0 && !optimisticTaskTitle ? (<p className="session-empty">{t("ui_040")}</p>) : (tasks.map((task) => {
            const active = task.id === view?.taskId;
            return (<div className="session-row" key={task.id}>
                  <button type="button" className={`session-item ${active ? "session-item-active" : ""}`} onClick={() => void openTask(task.id)} title={task.title} aria-current={active ? "page" : undefined}>
                    <span className={`session-dot ${task.status === "done" ? "session-dot-done" : ""}`} aria-hidden="true"/>
                    <span className="session-copy">
                      <strong>{task.title || t("ui_032")}</strong>
                      <small>
                        {task.status === "done" ? t("ui_041") : task.status === "cancelled" ? t("ui_042") : t("ui_043")} · {formatDate(task.updatedAt)}
                      </small>
                    </span>
                  </button>
                  <button type="button" className="session-delete" aria-label={t("ui_044", { p0: task.title || t("ui_032") })} title={sessionActionsLocked || deletingTaskId ? t("ui_045") : t("ui_046")} disabled={sessionActionsLocked || deletingTaskId !== null} onClick={() => requestDeleteTask(task)}>
                    {deletingTaskId === task.id ? (<RefreshCw size={13} className="spin"/>) : (<Trash2 size={14} strokeWidth={1.8}/>)}
                  </button>
                </div>);
        }))}
        </nav>
        <button className="sidebar-settings-button" type="button" onClick={() => onOpenSettings()}>
          <Settings size={16} aria-hidden="true"/>{t("ui_047")}</button>
      </aside>

      <section className="chat-main">
        <header className="chat-header">
          <div className="chat-title">
            {paused || view?.status === "awaiting_approval" || view?.status === "cancelled" ? (<span className={`eyebrow ${paused || view?.status === "awaiting_approval" ? "eyebrow-warn" : ""}`}>
                {paused
                ? t("ui_048") : view?.status === "awaiting_approval"
                ? t("ui_049") : t("ui_042")}
              </span>) : null}
            <h1>{optimisticTaskTitle ?? (activeTask ? activeTask.title : t("ui_050"))}</h1>
          </div>
          {modelReady === true ? (<span className="chat-connection-chip">
              <span className="chat-connection-dot" aria-hidden="true"/>{t("ui_051")}</span>) : null}
        </header>

        {modelReady === false ? (<Notice tone="info">{t("ui_052")}<button className="link-button" onClick={() => onOpenSettings("provider")}>{t("ui_053")}</button>{t("ui_054")}</Notice>) : null}

        <section className="chat-panel" ref={chatStreamRef} onScroll={(event) => {
                const node = event.currentTarget;
                const top = node.scrollTop;
                if (node.scrollHeight - top - node.clientHeight < 80) {
                    stickToBottomRef.current = true;
                }
                else if (top < lastChatScrollTopRef.current - 1) {
                    stickToBottomRef.current = false;
                }
                lastChatScrollTopRef.current = top;
            }}>
            <div className={`chat-stream ${hasConversation || loadingHistory ? "" : "chat-stream-empty"}`} aria-live="polite">
            {loadingHistory ? (<div className="loading-line">{t("ui_055")}</div>) : messages.length === 0 && !live && pendingUserText === null ? (<div className="chat-welcome">
                <div className="chat-welcome-mark" aria-hidden="true">
                  <Sparkles size={25} strokeWidth={1.9}/>
                </div>
                <h2>{t("ui_056")}</h2>
                <p>{t("ui_057")}</p>
                <div className="chat-suggestions">
                  {suggestions.map((suggestion) => (<button key={suggestion} type="button" className="suggestion" disabled={pendingCount > 0} onClick={() => setDraft(suggestion)}>
                      {suggestion}
                    </button>))}
                </div>
                <p className="chat-welcome-note">{t("ui_058")}</p>
              </div>) : (messages.map((message) => {
            if (message.role === "tool") {
                return (<details className="tool-result" key={message.id}>
                      <summary>{t("ui_059")}<span className="mono">{message.name ?? "tool"}</span>
                      </summary>
                      <pre>{prettyToolContent(message.content)}</pre>
                    </details>);
            }
            if (message.role === "assistant" &&
                message.content.length === 0 &&
                message.toolCalls.length > 0 &&
                !message.reasoningContent) {
                return (<div className="tool-call-note" key={message.id}>{t("ui_060")}{message.toolCalls.map((call) => call.name).join("、")}
                    </div>);
            }
            return (<div key={message.id} className={`bubble-row bubble-${message.role}`}>
                  <div className="bubble-avatar">
                    {message.role === "user" ? t("ui_061") : <Sparkles size={14} strokeWidth={1.9}/>}
                  </div>
                    <div className={`bubble ${message.role === "assistant" && message.toolCalls.length > 0 ? "bubble-with-tool" : ""}`}>
                      {message.role === "assistant" && message.reasoningContent ? (<details className="reasoning-block" open>
                          <summary>{t("ui_062")}</summary>
                          <div className="reasoning-text">{message.reasoningContent}</div>
                        </details>) : null}
                      {message.content}
                      {message.role === "assistant" && message.toolCalls.length > 0 ? (<div className="bubble-tool-hint">{t("ui_063")}{message.toolCalls.map((call) => call.name).join("、")}
                        </div>) : null}
                    </div>
                  </div>);
        }))}

            {pendingUserText !== null ? (<div className="bubble-row bubble-user pending-user-bubble">
                <div className="bubble-avatar">{t("ui_061")}</div>
                <div className="bubble">{pendingUserText}</div>
              </div>) : null}

            {live ? (<div className="bubble-row bubble-assistant live-bubble">
                <div className="bubble-avatar">
                  <Sparkles size={14} strokeWidth={1.9}/>
                </div>
                <div className="bubble bubble-streaming">
                  {live.reasoning ? (<details className="reasoning-block" open>
                      <summary>{t("ui_062")}</summary>
                      <div className="reasoning-text">{live.reasoning}</div>
                    </details>) : null}
                  {live.content ? (<div className="stream-content">
                      {live.content}
                      <span className="stream-caret" aria-hidden="true"/>
                    </div>) : live.reasoning ? (<div className="stream-thinking-label">{t("ui_064")}</div>) : (<div className="stream-thinking-label">{t("ui_065")}</div>)}
                </div>
              </div>) : null}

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
                ? t("ui_066") : isMemory
                ? t("ui_067") : isKnowledge
                ? t("ui_068") : isFileWrite
                ? t("ui_069") : t("ui_070", { p0: call.name });
            return (<article className="approval-card" key={call.callId}>
                  <div className="approval-head">
                    <Tag tone="warn">{t("ui_071")}</Tag>
                    <strong>{call.name}</strong>
                  </div>
                  <p className="approval-text">{approvalSummary}</p>
                  {isTerminal ? (command ? <pre className="approval-command">{command}</pre> : null) : isMemory ? (memoryContent ? <pre className="approval-command">{memoryContent}</pre> : null) : isKnowledge ? (knowledgeTitle || memoryContent ? (<pre className="approval-command">
                        {knowledgeTitle ? `${knowledgeTitle}\n\n` : ""}
                        {memoryContent}
                      </pre>) : null) : isFileWrite ? (filePath || fileContent ? (<pre className="approval-command">
                        {filePath ? `${filePath}\n\n` : ""}
                        {fileContent}
                      </pre>) : null) : (<pre className="approval-command">{prettyToolContent(JSON.stringify(args))}</pre>)}
                  <div className="approval-meta">
                    {isTerminal ? (<>
                        <Tag>{shell}</Tag>
                        {cwd ? <span className="small muted mono">{cwd}</span> : null}
                      </>) : isMemory ? (<>
                        <Tag tone="accent">{KIND_LABEL[memoryKind] ?? memoryKind}</Tag>
                        <Tag>{memoryScope}</Tag>
                      </>) : isKnowledge ? (<>
                        <Tag tone="accent">{t("ui_017")}</Tag>
                        <span className="small muted">{t("ui_072")}</span>
                      </>) : isFileWrite ? (<>
                        <Tag tone="accent">{t("ui_073")}</Tag>
                        <span className="small muted">{t("ui_074")}</span>
                      </>) : (<Tag>{call.name}</Tag>)}
                  </div>
                  <details className="approval-detail">
                    <summary>{t("ui_075")}</summary>
                    <pre>{JSON.stringify(call.arguments, null, 2)}</pre>
                  </details>
                  <div className="approval-actions">
                    <button className="button button-danger" type="button" disabled={deciding !== null} onClick={() => void decide(call.callId, false)}>{t("ui_076")}</button>
                    <button className="button button-primary" type="button" disabled={deciding !== null} onClick={() => void decide(call.callId, true)}>
                      {deciding === call.callId ? t("ui_077") : t("ui_078")}
                    </button>
                  </div>
                </article>);
        })}

            {view && (view.memoryReferences.length > 0 || view.knowledgeReferences.length > 0) ? (<details className="references-panel">
                <summary>{t("ui_079")}{view.memoryReferences.length}{t("ui_080")}{view.knowledgeReferences.length}{t("ui_081")}</summary>
                <div className="reference-list">
                  {view.memoryReferences.map((memory) => (<div className="reference-item" key={`memory-${memory.id}`}>
                      <div className="reference-head">
                        <Tag tone="accent">{KIND_LABEL[memory.kind] ?? memory.kind}</Tag>
                        <span className="small muted">
                          id {memory.id.slice(0, 8)} · {memory.scope} · {memory.sourceType} · {formatDate(memory.updatedAt)}
                        </span>
                      </div>
                      <p>{memory.content.length > 300 ? `${memory.content.slice(0, 300)}……` : memory.content}</p>
                    </div>))}
                  {view.knowledgeReferences.map((hit) => (<div className="reference-item" key={`knowledge-${hit.chunkId}`}>
                      <div className="reference-head">
                        <Tag>{t("ui_017")}</Tag>
                        <span className="small muted">《{hit.title}》 · doc {hit.documentId.slice(0, 8)}</span>
                      </div>
                      <p>{hit.content.length > 260 ? `${hit.content.slice(0, 260)}……` : hit.content}</p>
                    </div>))}
                </div>
              </details>) : null}
          </div>

          {error ? <div className="chat-error"><Notice tone="error">{error}</Notice></div> : null}
          {voiceError ? <div className="chat-error"><Notice tone="error">{voiceError}</Notice></div> : null}
          {pendingCount > 0 ? (<div className="chat-pending-note">{t("ui_082")}{pendingCount}{t("ui_083")}</div>) : null}
          <form className="composer" onSubmit={submit}>
            <textarea value={draft} aria-label={t("ui_084")} disabled={pendingCount > 0} ref={composerRef} onChange={(event) => setDraft(event.target.value)} onKeyDown={handleComposerKeyDown} onKeyUp={handleComposerKeyUp} onBlur={handleComposerBlur} placeholder={modelReady === false
            ? t("ui_085") : pendingCount > 0
            ? t("ui_086") : t("ui_087")} rows={3}/>
            <div className="composer-row">
              <span className="small muted">{t("ui_088")}</span>
              <div className="composer-actions">
                <button className={`button button-small composer-voice${voiceListening ? " is-listening" : ""}`} type="button" disabled={!voiceInputSupported || sending || pendingCount > 0 || deciding !== null} aria-label={voiceListening ? t("ui_413") : t("ui_412")} aria-pressed={voiceListening} onClick={toggleVoiceInput}>
                  {voiceListening ? <Square size={11}/> : <Mic size={14}/>}
                  {voiceListening ? t("ui_414") : t("ui_412")}
                </button>
                <button className="button button-small composer-speak" type="button" disabled={!latestAssistant || !voiceOutputSupported || sending} aria-label={speaking ? t("ui_416") : t("ui_415")} aria-pressed={speaking} onClick={speakLatestReply} title={latestAssistant ? (speaking ? t("ui_416") : t("ui_415")) : t("ui_418")}>
                  {speaking ? <VolumeX size={14}/> : <Volume2 size={14}/>}
                  {speaking ? t("ui_416") : t("ui_415")}
                </button>
                {live !== null ? (<button className="button button-small composer-pause" type="button" disabled={pausing || cancelling || !activeRunTaskId} onClick={() => void togglePause()}>
                    {paused ? <Play size={13}/> : <Pause size={13}/>}
                    {pausing ? t("ui_089") : paused ? t("ui_090") : t("ui_091")}
                  </button>) : null}
                {live !== null || decidingTerminal ? (<button className="button button-small composer-stop" type="button" disabled={cancelling || !activeRunTaskId} onClick={() => void cancelRun()}>
                    <Square size={11}/>
                    {cancelling ? t("ui_092") : t("ui_093")}
                  </button>) : null}
                {canRetry ? (<button className="button button-small" type="button" disabled={sending || deciding !== null} onClick={() => void retryRun()}>
                    <RotateCcw size={13}/>{t("ui_094")}</button>) : null}
                <button className="button button-primary" type="submit" disabled={sending || pendingCount > 0 || modelReady === false || draft.trim().length === 0} aria-busy={sending}>
                  {sending ? <RefreshCw size={15} className="spin"/> : <Send size={15}/>}{t("ui_095")}</button>
              </div>
            </div>
          </form>
        </section>
      </section>
      {deleteCandidate ? (<div className="confirm-backdrop" onClick={(event) => {
                if (event.target === event.currentTarget)
                    setDeleteCandidate(null);
            }}>
          <div className="confirm-dialog" role="alertdialog" aria-modal="true" aria-labelledby="delete-task-title" aria-describedby="delete-task-desc" ref={deleteDialogRef}>
            <h2 id="delete-task-title">{t("ui_366", { p0: deleteCandidate.title || t("ui_032") })}</h2>
            <p id="delete-task-desc">{t("ui_367")}</p>
            <div className="confirm-dialog-actions">
              <button className="button button-ghost" type="button" ref={deleteCancelRef} onClick={() => setDeleteCandidate(null)}>{t("ui_206")}</button>
              <button className="button button-danger" type="button" onClick={() => void confirmDeleteTask()}>{t("ui_210")}</button>
            </div>
          </div>
        </div>) : null}
    </div>);
}
/* ------------------------------------------------------------------ */
/* 记忆                                                                 */
/* ------------------------------------------------------------------ */
function MemoryPage({ refreshOverview }: {
    refreshOverview: () => Promise<void>;
}) {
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
    const [partner, setPartner] = useState("");
    const [partnerDraft, setPartnerDraft] = useState("");
    const [partnerLoading, setPartnerLoading] = useState(true);
    const [partnerBusy, setPartnerBusy] = useState(false);
    const [partnerNotice, setPartnerNotice] = useState<string | null>(null);
    const [partnerError, setPartnerError] = useState<string | null>(null);
    const partnerFileRef = useRef<HTMLInputElement | null>(null);
    const load = useCallback(async (q = "") => {
        setLoading(true);
        setError(null);
        try {
            const rows = q.trim()
                ? await invoke<Memory[]>("search_memories", { query: q.trim(), limit: 100 })
                : await invoke<Memory[]>("list_memories");
            setMemories(rows);
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setLoading(false);
        }
    }, []);
    useEffect(() => {
        void load();
    }, [load]);
    useEffect(() => {
        let alive = true;
        void invoke<string>("get_partner_profile").then((value) => {
            if (!alive)
                return;
            setPartner(value ?? "");
            setPartnerDraft(value ?? "");
            setPartnerLoading(false);
        }).catch((err) => {
            if (alive) {
                setPartnerError(errorText(err));
                setPartnerLoading(false);
            }
        });
        return () => {
            alive = false;
        };
    }, []);
    const add = async (event: FormEvent) => {
        event.preventDefault();
        if (!content.trim() || busy)
            return;
        setBusy(true);
        setError(null);
        try {
            await invoke<Memory>("create_memory", {
                input: { content, kind, scope, importance: 0.6 },
            });
            setContent("");
            await load(query);
            await refreshOverview();
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setBusy(false);
        }
    };
    const search = async (event: FormEvent) => {
        event.preventDefault();
        await load(query);
    };
    const remove = async (memory: Memory) => {
        if (!window.confirm(t("ui_096")))
            return;
        try {
            await invoke("delete_memory", { id: memory.id });
            await load(query);
            await refreshOverview();
        }
        catch (err) {
            setError(errorText(err));
        }
    };
    const startEdit = (memory: Memory) => {
        setEditingId(memory.id);
        setEditContent(memory.content);
    };
    const saveEdit = async (id: string) => {
        if (!editContent.trim()) {
            setError(t("ui_097"));
            return;
        }
        try {
            await invoke("update_memory", { id, patch: { content: editContent } });
            setEditingId(null);
            setEditContent("");
            await load(query);
            await refreshOverview();
        }
        catch (err) {
            setError(errorText(err));
        }
    };
    const exportMemories = async () => {
        setError(null);
        try {
            setExportNotice(await invoke<string>("export_memories"));
        }
        catch (err) {
            setError(errorText(err));
        }
    };
    const savePartner = async () => {
        if (partnerBusy || partnerDraft === partner)
            return;
        setPartnerBusy(true);
        setPartnerError(null);
        setPartnerNotice(null);
        try {
            const saved = await invoke<string>("save_partner_profile", { content: partnerDraft });
            setPartner(saved);
            setPartnerDraft(saved);
            setPartnerNotice(t("ui_428"));
        }
        catch (err) {
            setPartnerError(errorText(err));
        }
        finally {
            setPartnerBusy(false);
        }
    };
    const importPartnerFile = async (event: ChangeEvent<HTMLInputElement>) => {
        const file = event.target.files?.[0];
        if (!file)
            return;
        setPartnerError(null);
        try {
            setPartnerDraft(await file.text());
            setPartnerNotice(t("ui_439"));
        }
        catch (err) {
            setPartnerError(t("ui_438", { p0: errorText(err) }));
        }
        finally {
            event.target.value = "";
        }
    };
    const exportPartner = () => {
        setPartnerError(null);
        try {
            const url = URL.createObjectURL(new Blob([partnerDraft], { type: "text/markdown;charset=utf-8" }));
            const anchor = document.createElement("a");
            anchor.href = url;
            anchor.download = "PARTNER.md";
            anchor.click();
            URL.revokeObjectURL(url);
            setPartnerNotice(t("ui_433"));
        }
        catch (err) {
            setPartnerError(errorText(err));
        }
    };
    const copyPartner = async () => {
        setPartnerError(null);
        try {
            if (navigator.clipboard?.writeText) {
                await navigator.clipboard.writeText(partnerDraft);
            }
            else {
                const scratch = document.createElement("textarea");
                scratch.value = partnerDraft;
                scratch.style.position = "fixed";
                scratch.style.opacity = "0";
                document.body.appendChild(scratch);
                scratch.select();
                const copied = document.execCommand("copy");
                scratch.remove();
                if (!copied)
                    throw new Error("clipboard unavailable");
            }
            setPartnerNotice(t("ui_432"));
        }
        catch (err) {
            setPartnerError(errorText(err));
        }
    };
    return (<div className="page-stack">
      <section className="panel partner-panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">PARTNER.MD</span>
            <h2>{t("ui_425")}</h2>
            <p className="muted">{t("ui_426")}</p>
          </div>
          <Tag tone="accent">PARTNER.md</Tag>
        </div>
        <textarea className="partner-editor" rows={10} value={partnerDraft} disabled={partnerLoading} aria-label={t("ui_425")} placeholder={t("ui_426")} onChange={(event) => {
            setPartnerDraft(event.target.value);
            setPartnerNotice(null);
        }}/>
        <div className="partner-actions">
          <button className="button button-primary" type="button" disabled={partnerBusy || partnerLoading || partnerDraft === partner} onClick={() => void savePartner()}>
            <Save size={14}/>{t("ui_427")}
          </button>
          <button className="button" type="button" disabled={partnerLoading} onClick={() => partnerFileRef.current?.click()}>
            <Upload size={14}/>{t("ui_429")}
          </button>
          <input ref={partnerFileRef} type="file" accept=".md,.markdown,.txt,text/markdown,text/plain" aria-label={t("ui_437")} style={{ display: "none" }} onChange={(event) => void importPartnerFile(event)}/>
          <button className="button" type="button" disabled={partnerLoading} onClick={exportPartner}>
            <Download size={14}/>{t("ui_430")}
          </button>
          <button className="button" type="button" disabled={partnerLoading} onClick={() => void copyPartner()}>
            <Copy size={14}/>{t("ui_431")}
          </button>
          <span className="small muted">{t("ui_436", { p0: "16000", p1: String(partnerDraft.length) })}</span>
        </div>
        {partnerError ? <Notice tone="error">{partnerError}</Notice> : null}
        {partnerNotice ? <Notice tone="ok">{partnerNotice}</Notice> : null}
        <div className="partner-context-note">
          <strong>{t("ui_434")}</strong>
          <p className="small muted">{t("ui_435")}</p>
        </div>
      </section>
      <section className="panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">{t("ui_098")}</span>
            <h2>{t("ui_099")}</h2>
            <p className="muted">{t("ui_100")}</p>
          </div>
          <div className="header-actions">
            <Tag tone="accent">FTS5</Tag>
            <button className="button button-small" type="button" onClick={() => void exportMemories()}>
              <Download size={14}/>{t("ui_101")}</button>
          </div>
        </div>
        {exportNotice ? (<div className="export-notice">
            <Notice tone="ok">{t("ui_102")}<span className="mono">{exportNotice}</span></Notice>
          </div>) : null}
        <form className="form-grid" onSubmit={add}>
          <textarea className="span-2" rows={3} value={content} onChange={(event) => setContent(event.target.value)} placeholder={t("ui_103")}/>
          <label className="field">
            <span>{t("ui_104")}</span>
            <select value={kind} onChange={(event) => setKind(event.target.value)}>
              <option value="fact">{t("ui_025")}</option>
              <option value="preference">{t("ui_026")}</option>
              <option value="decision">{t("ui_027")}</option>
              <option value="episode">{t("ui_028")}</option>
              <option value="other">{t("ui_029")}</option>
            </select>
          </label>
          <label className="field">
            <span>{t("ui_105")}</span>
            <input value={scope} onChange={(event) => setScope(event.target.value)} placeholder="global"/>
          </label>
          <div className="form-actions span-2">
            <span className="small muted">{t("ui_106")}</span>
            <button className="button button-primary" type="submit" disabled={busy || !content.trim()}>
              {busy ? t("ui_107") : t("ui_108")}
            </button>
          </div>
        </form>
      </section>

      {error ? <Notice tone="error">{error}</Notice> : null}

      <section className="panel">
        <form className="search-row" onSubmit={search}>
          <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder={t("ui_109")} aria-label={t("ui_110")}/>
          <button className="button" type="submit">{t("ui_111")}</button>
          {query ? (<button className="button button-ghost" type="button" onClick={() => {
                setQuery("");
                void load("");
            }}>{t("ui_112")}</button>) : null}
        </form>

        {loading ? (<div className="loading-line">{t("ui_113")}</div>) : memories.length === 0 ? (<Empty title={query ? t("ui_114") : t("ui_115")}>
            {query ? t("ui_116") : t("ui_117")}
          </Empty>) : (<div className="card-list">
            {memories.map((memory) => (<article className="data-card" key={memory.id}>
                <div className="data-card-head">
                  <div className="tag-row">
                    <Tag tone="accent">{KIND_LABEL[memory.kind] ?? memory.kind}</Tag>
                    <Tag>{memory.scope}</Tag>
                    <Tag tone="neutral">{t("ui_118")}{memory.sourceType}</Tag>
                  </div>
                  <span className="small muted">{formatDate(memory.updatedAt)}</span>
                </div>
                {editingId === memory.id ? (<div className="edit-block">
                    <textarea rows={3} value={editContent} onChange={(event) => setEditContent(event.target.value)}/>
                    <div className="card-actions">
                      <button className="button button-primary button-small" onClick={() => void saveEdit(memory.id)}>{t("ui_119")}</button>
                      <button className="button button-ghost button-small" onClick={() => {
                        setEditingId(null);
                        setEditContent("");
                    }}>{t("ui_120")}</button>
                    </div>
                  </div>) : (<>
                    <p className="memory-content">{memory.content}</p>
                    <div className="card-footer">
                      <span className="small muted">{t("ui_121")}{memory.importance.toFixed(2)}{t("ui_122")}{memory.confidence.toFixed(2)}</span>
                      <div className="card-actions">
                        <button className="button button-ghost button-small" onClick={() => startEdit(memory)}>{t("ui_123")}</button>
                        <button className="button button-danger button-small" onClick={() => void remove(memory)}>{t("ui_124")}</button>
                      </div>
                    </div>
                  </>)}
              </article>))}
          </div>)}
      </section>
    </div>);
}
function localDateTimeInputValue(date: Date): string {
    const pad = (value: number) => String(value).padStart(2, "0");
    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}
function defaultReminderDueLocal(): string {
    return localDateTimeInputValue(new Date(Date.now() + 60 * 60 * 1000));
}
function RemindersPage() {
    const [reminders, setReminders] = useState<Reminder[]>([]);
    const [loading, setLoading] = useState(true);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [notice, setNotice] = useState<string | null>(null);
    const [text, setText] = useState("");
    const [dueLocal, setDueLocal] = useState(defaultReminderDueLocal);
    const [repeatKind, setRepeatKind] = useState<"once" | "daily">("once");
    const load = useCallback(async () => {
        try {
            setReminders(await invoke<Reminder[]>("list_reminders"));
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setLoading(false);
        }
    }, []);
    useEffect(() => {
        void load();
        const timer = window.setInterval(() => void load(), 15000);
        return () => window.clearInterval(timer);
    }, [load]);
    const add = async (event: FormEvent) => {
        event.preventDefault();
        if (busy)
            return;
        const value = text.trim();
        if (!value) {
            setError(t("ui_459"));
            return;
        }
        const due = new Date(dueLocal);
        if (Number.isNaN(due.getTime())) {
            setError(t("ui_460"));
            return;
        }
        setBusy(true);
        setError(null);
        setNotice(null);
        try {
            await invoke<Reminder>("create_reminder", { text: value, dueAt: due.toISOString(), repeatKind });
            setText("");
            setDueLocal(defaultReminderDueLocal());
            setNotice(t("ui_465"));
            await load();
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setBusy(false);
        }
    };
    const remove = async (reminder: Reminder) => {
        if (!window.confirm(t("ui_457")))
            return;
        setError(null);
        try {
            await invoke<boolean>("delete_reminder", { id: reminder.id });
            setNotice(t("ui_457"));
            await load();
        }
        catch (err) {
            setError(errorText(err));
        }
    };
    return (<div className="page-stack reminders-page">
      <section className="panel reminders-panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">REMINDERS</span>
            <h2>{t("ui_442")}</h2>
            <p className="muted">{t("ui_443")}</p>
          </div>
          <Tag tone="accent">{t("ui_441")}</Tag>
        </div>
        <form className="form-grid reminder-form" onSubmit={add}>
          <label className="field span-2">
            <span>{t("ui_444")}</span>
            <input value={text} maxLength={200} onChange={(event) => setText(event.target.value)} placeholder={t("ui_444")}/>
          </label>
          <label className="field">
            <span>{t("ui_445")}</span>
            <input type="datetime-local" value={dueLocal} onChange={(event) => setDueLocal(event.target.value)}/>
          </label>
          <label className="field">
            <span>{t("ui_446")}</span>
            <select value={repeatKind} onChange={(event) => setRepeatKind(event.target.value as "once" | "daily")}>
              <option value="once">{t("ui_447")}</option>
              <option value="daily">{t("ui_448")}</option>
            </select>
          </label>
          <div className="form-actions span-2">
            <button className="button button-primary" type="submit" disabled={busy}>
              <Plus size={14}/>{busy ? `${t("ui_449")}…` : t("ui_449")}
            </button>
          </div>
        </form>
        <p className="small muted">{t("ui_458")}</p>
        {error ? <Notice tone="error">{error}</Notice> : null}
        {notice ? <Notice tone="ok">{notice}</Notice> : null}
      </section>
      <section className="panel reminders-list-panel">
        {loading ? <div className="loading-line">{t("ui_113")}</div> : reminders.length === 0 ? (<Empty title={t("ui_450")}>{t("ui_443")}</Empty>) : (<div className="card-list">
            {reminders.map((reminder) => (<article className="data-card reminder-card" key={reminder.id}>
                <div className="data-card-head">
                  <div className="tag-row">
                    <Tag tone="accent">{reminder.repeatKind === "daily" ? t("ui_448") : t("ui_447")}</Tag>
                    {reminder.status === "done" ? <Tag tone="neutral">{t("ui_463")}</Tag> : null}
                  </div>
                  <span className="small muted">{t("ui_452", { p0: formatDate(reminder.dueAt) })}</span>
                </div>
                <p className="memory-content">{reminder.text}</p>
                <div className="card-footer">
                  <span className="small muted">{reminder.lastNotifiedAt ? t("ui_464", { p0: formatDate(reminder.lastNotifiedAt) }) : ""}</span>
                  <div className="card-actions">
                    <button className="button button-danger button-small" type="button" onClick={() => void remove(reminder)}>
                      <Trash2 size={13}/>{t("ui_451")}
                    </button>
                  </div>
                </div>
              </article>))}
          </div>)}
      </section>
    </div>);
}
/* ------------------------------------------------------------------ */
/* 知识库                                                               */
/* ------------------------------------------------------------------ */
function KnowledgePage({ refreshOverview }: {
    refreshOverview: () => Promise<void>;
}) {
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
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setLoading(false);
        }
    }, []);
    useEffect(() => {
        void load();
    }, [load]);
    const add = async (event: FormEvent) => {
        event.preventDefault();
        if (!body.trim() || busy)
            return;
        setBusy(true);
        setError(null);
        try {
            await invoke<DocumentSummary>("add_document", {
                input: { title: title.trim() || t("ui_125"), content: body, sourcePath: null },
            });
            setTitle("");
            setBody("");
            setHits(null);
            await load();
            await refreshOverview();
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setBusy(false);
        }
    };
    const importFile = async (event: ChangeEvent<HTMLInputElement>) => {
        const file = event.target.files?.[0];
        event.target.value = "";
        if (!file)
            return;
        if (file.size > 512 * 1024) {
            setError(t("ui_126"));
            return;
        }
        try {
            const text = await file.text();
            if (!text.trim()) {
                setError(t("ui_127"));
                return;
            }
            setBody(text);
            if (!title.trim())
                setTitle(file.name.replace(/\.[^.]+$/, ""));
            setError(null);
        }
        catch (err) {
            setError(errorText(err));
        }
    };
    const remove = async (document: DocumentSummary) => {
        if (!window.confirm(t("ui_128", { p0: document.title })))
            return;
        try {
            await invoke("delete_document", { id: document.id });
            await load();
            await refreshOverview();
        }
        catch (err) {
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
        }
        catch (err) {
            setError(errorText(err));
        }
    };
    return (<div className="page-stack">
      <section className="panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">{t("ui_098")}</span>
            <h2>{t("ui_017")}</h2>
            <p className="muted">{t("ui_129")}</p>
          </div>
          <Tag tone="accent">{documents.length}{t("ui_130")}</Tag>
        </div>
        <form className="form-grid" onSubmit={add}>
          <label className="field span-2">
            <span>{t("ui_131")}</span>
            <input value={title} onChange={(event) => setTitle(event.target.value)} placeholder={t("ui_132")}/>
          </label>
          <label className="field span-2">
            <span>{t("ui_133")}</span>
            <textarea rows={6} value={body} onChange={(event) => setBody(event.target.value)} placeholder={t("ui_134")}/>
          </label>
          <div className="form-actions span-2">
            <span className="small muted">{t("ui_135")}</span>
            <label className="button button-ghost file-import-button">
              <Upload size={14}/>{t("ui_136")}<input className="file-import-input" type="file" accept=".txt,.md,.markdown,.json,.csv,.log" onChange={(event) => void importFile(event)}/>
            </label>
            <button className="button button-primary" type="submit" disabled={busy || !body.trim()}>
              {busy ? t("ui_137") : t("ui_138")}
            </button>
          </div>
        </form>
      </section>

      {error ? <Notice tone="error">{error}</Notice> : null}

      <section className="panel">
        <form className="search-row" onSubmit={search}>
          <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder={t("ui_139")} aria-label={t("ui_140")}/>
          <button className="button" type="submit">{t("ui_141")}</button>
          {hits ? (<button className="button button-ghost" type="button" onClick={() => {
                setQuery("");
                setHits(null);
            }}>{t("ui_112")}</button>) : null}
        </form>

        {hits ? (hits.length === 0 ? (<Empty title={t("ui_142")}>{t("ui_143")}</Empty>) : (<div className="hit-list">
              {hits.map((hit) => (<article className="hit-card" key={hit.chunkId}>
                  <div className="hit-source">▤ {hit.title}</div>
                  <p>{hit.content.length > 360 ? `${hit.content.slice(0, 360)}……` : hit.content}</p>
                </article>))}
            </div>)) : loading ? (<div className="loading-line">{t("ui_144")}</div>) : documents.length === 0 ? (<Empty title={t("ui_145")}>{t("ui_146")}</Empty>) : (<div className="card-list">
            {documents.map((document) => (<article className="data-card doc-card" key={document.id}>
                <div className="doc-icon">▤</div>
                <div className="doc-main">
                  <strong>{document.title}</strong>
                  <span className="small muted">
                    {document.chunkCount}{t("ui_147")}{formatDate(document.createdAt)}
                  </span>
                </div>
                <button className="button button-danger button-small" onClick={() => void remove(document)}>{t("ui_124")}</button>
              </article>))}
          </div>)}
      </section>
    </div>);
}
/* ------------------------------------------------------------------ */
/* 终端                                                                 */
/* ------------------------------------------------------------------ */
function TerminalPage({ defaultCwd }: {
    defaultCwd: string;
}) {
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
    const [interactiveSession, setInteractiveSession] = useState<InteractiveTerminalInfo | null>(null);
    const [interactiveBusy, setInteractiveBusy] = useState(false);
    const [interactiveError, setInteractiveError] = useState<string | null>(null);
    const inputRef = useRef<HTMLTextAreaElement>(null);
    const runIdRef = useRef<string | null>(null);
    const interactiveHostRef = useRef<HTMLDivElement | null>(null);
    const interactiveTerminalRef = useRef<XTerm | null>(null);
    const interactiveFitRef = useRef<FitAddon | null>(null);
    const interactiveSessionIdRef = useRef<string | null>(null);
    const refreshBackgroundTasks = useCallback(async () => {
        try {
            setBackgroundTasks(await invoke<BackgroundTerminalTask[]>("list_background_terminal_tasks"));
        }
        catch {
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
        if (!cwd && defaultCwd)
            setCwd(defaultCwd);
    }, [defaultCwd, cwd]);
    useEffect(() => {
        let alive = true;
        void invoke<ShellInfo[]>("list_shells")
            .then((list) => {
            if (!alive)
                return;
            setShells(list);
            setShell((current) => {
                const currentInfo = list.find((item) => item.id === current);
                if (currentInfo?.available)
                    return current;
                const fallback = list.find((item) => item.available);
                return (fallback?.id as typeof current) ?? current;
            });
        })
            .catch(() => { });
        return () => {
            alive = false;
        };
    }, []);
    useEffect(() => {
        const host = interactiveHostRef.current;
        if (!host)
            return;
        const terminal = new XTerm({
            cursorBlink: true,
            convertEol: false,
            scrollback: 5000,
            fontFamily: '"Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace',
            fontSize: 13,
            lineHeight: 1.25,
            allowTransparency: false,
            theme: {
                background: "#0b0e14",
                foreground: "#e5e7eb",
                cursor: "#e5e7eb",
                cursorAccent: "#0b0e14",
                selectionBackground: "rgba(255, 255, 255, 0.22)",
            },
        });
        const fitAddon = new FitAddon();
        terminal.loadAddon(fitAddon);
        terminal.open(host);
        const fit = () => {
            try {
                fitAddon.fit();
                const sessionId = interactiveSessionIdRef.current;
                if (sessionId) {
                    void invoke("resize_interactive_terminal", {
                        sessionId,
                        rows: terminal.rows,
                        cols: terminal.cols,
                    }).catch(() => { });
                }
            }
            catch {
                // The host is not laid out yet; ResizeObserver will retry.
            }
        };
        fit();
        const observer = new ResizeObserver(() => fit());
        observer.observe(host);
        const dataDisposable = terminal.onData((data) => {
            const sessionId = interactiveSessionIdRef.current;
            if (sessionId) {
                void invoke("write_interactive_terminal", { sessionId, data }).catch(() => { });
            }
        });
        let disposed = false;
        let unlisten: (() => void) | undefined;
        void listen<InteractiveTerminalEvent>("interactive-terminal-event", (event) => {
            const payload = event.payload;
            if (payload.sessionId !== interactiveSessionIdRef.current)
                return;
            if (payload.kind === "output" && payload.data) {
                terminal.write(new Uint8Array(payload.data));
                return;
            }
            if (payload.kind === "exit") {
                interactiveSessionIdRef.current = null;
                setInteractiveSession(null);
                terminal.write(`\r\n\r\n${t("ui_377")}\r\n`);
            }
        }).then((dispose) => {
            if (disposed)
                dispose();
            else
                unlisten = dispose;
        }).catch(() => { });
        interactiveTerminalRef.current = terminal;
        interactiveFitRef.current = fitAddon;
        return () => {
            disposed = true;
            unlisten?.();
            observer.disconnect();
            dataDisposable.dispose();
            terminal.dispose();
            interactiveTerminalRef.current = null;
            interactiveFitRef.current = null;
            const sessionId = interactiveSessionIdRef.current;
            interactiveSessionIdRef.current = null;
            if (sessionId) {
                void invoke("close_interactive_terminal", { sessionId }).catch(() => { });
            }
        };
    }, []);
    const run = async (event?: FormEvent) => {
        event?.preventDefault();
        if (!command.trim() || running)
            return;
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
                    timeoutMs: 120000,
                },
                runId,
            });
            setResult(response);
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            if (runIdRef.current === runId)
                runIdRef.current = null;
            setRunning(false);
            setStopRequested(false);
            inputRef.current?.focus();
        }
    };
    const cancelRun = async () => {
        const runId = runIdRef.current;
        if (!runId || !running || stopRequested)
            return;
        setStopRequested(true);
        setError(null);
        try {
            await invoke<boolean>("cancel_terminal_command", { runId });
        }
        catch (err) {
            setStopRequested(false);
            setError(errorText(err));
        }
    };
    const runInBackground = async () => {
        if (!command.trim() || running || backgroundStarting)
            return;
        setBackgroundStarting(true);
        setError(null);
        try {
            await invoke<BackgroundTerminalTask>("run_terminal_command_background", {
                request: {
                    command: command.trim(),
                    shell,
                    cwd: cwd.trim() || null,
                    timeoutMs: 600000,
                },
            });
            await refreshBackgroundTasks();
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setBackgroundStarting(false);
        }
    };
    const cancelBackgroundTask = async (taskId: string) => {
        if (backgroundBusy !== null)
            return;
        setBackgroundBusy(taskId);
        setError(null);
        try {
            await invoke<boolean>("cancel_background_terminal_task", { id: taskId });
            await refreshBackgroundTasks();
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setBackgroundBusy(null);
        }
    };
    const clearFinishedBackgroundTasks = async () => {
        if (backgroundBusy !== null)
            return;
        setBackgroundBusy("clear");
        setError(null);
        try {
            await invoke<number>("clear_finished_background_terminal_tasks");
            await refreshBackgroundTasks();
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setBackgroundBusy(null);
        }
    };
    const startInteractive = async () => {
        if (interactiveBusy)
            return;
        const terminal = interactiveTerminalRef.current;
        if (!terminal)
            return;
        const sessionId = crypto.randomUUID();
        interactiveSessionIdRef.current = sessionId;
        setInteractiveBusy(true);
        setInteractiveError(null);
        terminal.reset();
        terminal.clear();
        terminal.focus();
        try {
            const info = await invoke<InteractiveTerminalInfo>("start_interactive_terminal", {
                sessionId,
                shell,
                cwd: cwd.trim() || null,
            });
            setInteractiveSession(info);
            requestAnimationFrame(() => {
                try {
                    interactiveFitRef.current?.fit();
                }
                catch {
                    // Ignore transient layout races while the panel is opening.
                }
                const current = interactiveTerminalRef.current;
                if (current) {
                    void invoke("resize_interactive_terminal", {
                        sessionId,
                        rows: current.rows,
                        cols: current.cols,
                    }).catch(() => { });
                    current.focus();
                }
            });
        }
        catch (err) {
            interactiveSessionIdRef.current = null;
            setInteractiveSession(null);
            setInteractiveError(errorText(err));
        }
        finally {
            setInteractiveBusy(false);
        }
    };
    const closeInteractive = async () => {
        const sessionId = interactiveSessionIdRef.current;
        if (!sessionId || interactiveBusy)
            return;
        interactiveSessionIdRef.current = null;
        setInteractiveSession(null);
        setInteractiveBusy(true);
        setInteractiveError(null);
        try {
            await invoke<boolean>("close_interactive_terminal", { sessionId });
        }
        catch (err) {
            setInteractiveError(errorText(err));
        }
        finally {
            setInteractiveBusy(false);
        }
    };
    const backgroundStatusLabel = (status: BackgroundTerminalTask["status"]) => status === "running"
        ? t("ui_148") : status === "completed"
        ? t("ui_041") : status === "cancelled"
        ? t("ui_042") : status === "timed_out"
        ? t("ui_149") : t("ui_150");
    const example = shell === "cmd" ? "cd" : "Get-Location";
    const interactiveShellAvailable = shells.find((item) => item.id === shell)?.available !== false;
    return (<div className="page-stack">
      <section className="panel interactive-terminal-panel">
        <div className="panel-header">
          <div>
            <h2>{t("ui_368")}</h2>
            <p className="muted">{t("ui_369")}</p>
          </div>
        </div>
        <div className="interactive-terminal-controls">
          <label className="field interactive-terminal-shell-field">
            <span>{t("ui_155")}</span>
            <select aria-label={t("ui_376")} value={shell} disabled={interactiveSession !== null || interactiveBusy} onChange={(event) => setShell(event.target.value as typeof shell)}>
              {shells.map((item) => (<option key={item.id} value={item.id} disabled={!item.available}>{item.label}{item.available ? "" : t("ui_157")}</option>))}
            </select>
          </label>
          <label className="field interactive-terminal-cwd-field">
            <span>{t("ui_158")}</span>
            <input value={cwd} disabled={interactiveSession !== null || interactiveBusy} onChange={(event) => setCwd(event.target.value)} spellCheck={false}/>
          </label>
          <div className="interactive-terminal-buttons">
            <button className="button button-primary" type="button" disabled={interactiveBusy || !interactiveShellAvailable} onClick={() => void startInteractive()}>
              {interactiveBusy ? (interactiveSession ? t("ui_375") : t("ui_371")) : interactiveSession ? t("ui_374") : t("ui_370")}
            </button>
            {interactiveSession ? (<button className="button button-small" type="button" disabled={interactiveBusy} onClick={() => void closeInteractive()}>
                {interactiveBusy ? t("ui_373") : t("ui_372")}
              </button>) : null}
          </div>
        </div>
        {interactiveError ? <Notice tone="error">{interactiveError}</Notice> : null}
        <div className="interactive-terminal-host" ref={interactiveHostRef} aria-label={t("ui_368")}/>
        <p className="small muted interactive-terminal-meta">
          {interactiveSession
                ? t("ui_378", { p0: interactiveSession.shell, p1: interactiveSession.cwd })
                : t("ui_379")}
        </p>
      </section>
      <section className="panel terminal-panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">{t("ui_151")}</span>
            <h2>{t("ui_152")}</h2>
            <p className="muted">{t("ui_153")}</p>
          </div>
          <Tag tone="warn">{t("ui_154")}</Tag>
        </div>

        <div className="shell-tabs" role="tablist" aria-label={t("ui_155")}>
          {shells.map((item) => (<button key={item.id} role="tab" aria-selected={shell === item.id} disabled={!item.available} title={item.available ? undefined : t("ui_156")} className={`shell-tab ${shell === item.id ? "shell-tab-active" : ""}`} onClick={() => setShell(item.id as typeof shell)}>
              {item.label}
              {!item.available ? t("ui_157") : ""}
            </button>))}
        </div>

        <form onSubmit={run}>
          <label className="field">
            <span>{t("ui_158")}</span>
            <input value={cwd} onChange={(event) => setCwd(event.target.value)} spellCheck={false}/>
          </label>
          <label className="field">
            <span>{t("ui_159")}</span>
            <textarea ref={inputRef} rows={3} value={command} onChange={(event) => setCommand(event.target.value)} placeholder={shell === "cmd" ? t("ui_160") : t("ui_161")} spellCheck={false} onKeyDown={(event) => {
            if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
                void run(event);
            }
        }}/>
          </label>
          <div className="form-actions">
            <button className="button button-ghost button-small" type="button" onClick={() => setCommand(example)}>{t("ui_162")}</button>
            <button className="button button-small" type="button" disabled={running || backgroundStarting || !command.trim()} onClick={() => void runInBackground()} title={t("ui_163")}>
              {backgroundStarting ? t("ui_164") : t("ui_165")}
            </button>
            <button className="button button-primary" type="submit" disabled={running || !command.trim()}>
              {running ? t("ui_166") : t("ui_167")}
            </button>
            {running ? (<button className="button button-small composer-stop" type="button" disabled={stopRequested} onClick={() => void cancelRun()}>
                <Square size={11}/>
                {stopRequested ? t("ui_168") : t("ui_169")}
              </button>) : null}
          </div>
        </form>

        {error ? <Notice tone="error">{error}</Notice> : null}

        {result ? (<div className="terminal-result">
            <div className="terminal-meta">
              <Tag tone={result.cancelled || result.timedOut ? "warn" : result.exitCode === 0 ? "ok" : "warn"}>
                {result.cancelled
                ? t("ui_042") : result.timedOut
                ? t("ui_149") : result.exitCode === null
                ? t("ui_170") : t("ui_171", { p0: result.exitCode })}
              </Tag>
              <span className="small muted">{result.durationMs} ms</span>
            </div>
            <pre className="terminal-output">{stripAnsi(result.output) || t("ui_172")}</pre>
          </div>) : (<div className="terminal-placeholder">
            <span className="prompt-glyph">›_</span>
            <span>{t("ui_173")}</span>
          </div>)}

        {backgroundTasks.length > 0 ? (<div className="background-terminal">
            <div className="background-terminal-head">
              <h3>{t("ui_174")}</h3>
              <div className="background-terminal-tools">
                <span className="small muted">{t("ui_175")}</span>
                {backgroundTasks.some((task) => task.status !== "running") ? (<button className="button button-ghost button-small" type="button" disabled={backgroundBusy !== null} onClick={() => void clearFinishedBackgroundTasks()}>{t("ui_176")}</button>) : null}
              </div>
            </div>
            <div className="background-task-list">
              {backgroundTasks.map((task) => (<article className="background-task" key={task.id}>
                  <div className="background-task-meta">
                    <Tag tone={task.status === "completed"
                    ? "ok"
                    : task.status === "running"
                        ? "neutral"
                        : "warn"}>
                      {backgroundStatusLabel(task.status)}
                    </Tag>
                    <span className="small muted">
                      {formatDate(task.startedAt)}
                      {task.durationMs !== null ? ` · ${task.durationMs} ms` : ""}
                    </span>
                  </div>
                  <code className="background-task-command">{task.command}</code>
                  {task.error ? <Notice tone="error">{task.error}</Notice> : null}
                  {task.output ? (<pre className="terminal-output">{stripAnsi(task.output)}</pre>) : null}
                  {task.status === "running" ? (<div className="form-actions">
                      <button className="button button-small composer-stop" type="button" disabled={backgroundBusy !== null} onClick={() => void cancelBackgroundTask(task.id)}>
                        <Square size={11}/>
                        {backgroundBusy === task.id ? t("ui_168") : t("ui_177")}
                      </button>
                    </div>) : null}
                </article>))}
            </div>
          </div>) : null}
      </section>
    </div>);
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
        }
        catch (err) {
            setError(errorText(err));
        }
    }, []);
    useEffect(() => {
        void load();
    }, [load]);
    const splitPermissions = (text: string) => text
        .split(/[,\n]/)
        .map((value) => value.trim())
        .filter(Boolean);
    const parseConfig = (text: string): Record<string, unknown> => {
        const parsed: unknown = JSON.parse(text);
        if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
            throw new Error(t("ui_178"));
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
        if (!editingId || saving)
            return;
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
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setSaving(false);
        }
    };
    const createItem = async (event: FormEvent) => {
        event.preventDefault();
        if (saving)
            return;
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
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setSaving(false);
        }
    };
    const remove = async (item: Capability) => {
        if (!window.confirm(t("ui_179", { p0: item.name, p1: item.id })))
            return;
        try {
            await invoke("delete_capability", { id: item.id });
            await load();
        }
        catch (err) {
            setError(errorText(err));
        }
    };
    const healthLabel = (item: Capability): string => {
        if (!item.enabled)
            return t("ui_180");
        if (item.runtimeAvailable && item.health === "ok")
            return t("ui_148");
        switch (item.health) {
            case "unconfigured":
                return t("ui_181");
            case "not_wired":
                return t("ui_182");
            case "no_shell":
                return t("ui_183");
            case "disabled":
                return t("ui_180");
            default:
                return item.health || t("ui_184");
        }
    };
    const healthTone = (item: Capability): "ok" | "warn" | "neutral" => {
        if (item.enabled && item.runtimeAvailable && item.health === "ok")
            return "ok";
        if (item.enabled)
            return "warn";
        return "neutral";
    };
    return (<div className="page-stack">
      <section className="hero-card hero-card-small">
        <div>
          <span className="eyebrow">{t("ui_185")}</span>
          <h2>{t("ui_186")}</h2>
          <p>{t("ui_187")}</p>
        </div>
        <div className="hero-actions">
          <button className="button" type="button" onClick={() => {
            setAdding((value) => !value);
            setEditingId(null);
            setError(null);
        }}>
            {adding ? t("ui_188") : t("ui_189")}
          </button>
          <button className="button button-ghost" type="button" onClick={() => void load()}>{t("ui_190")}</button>
        </div>
      </section>
      {error ? <Notice tone="error">{error}</Notice> : null}

      {adding ? (<section className="panel capability-editor">
          <div className="panel-header">
            <div>
              <h3>{t("ui_189")}</h3>
              <p className="muted">{t("ui_191")}</p>
            </div>
          </div>
          <form className="form-grid" onSubmit={createItem}>
            <label className="field">
              <span>{t("ui_192")}</span>
              <input value={newId} onChange={(event) => setNewId(event.target.value)} placeholder="custom.example" spellCheck={false}/>
            </label>
            <label className="field">
              <span>{t("ui_193")}</span>
              <input value={newName} onChange={(event) => setNewName(event.target.value)} placeholder={t("ui_194")}/>
            </label>
            <label className="field span-2">
              <span>{t("ui_195")}</span>
              <input value={newDescription} onChange={(event) => setNewDescription(event.target.value)} placeholder={t("ui_196")}/>
            </label>
            <label className="field">
              <span>{t("ui_197")}</span>
              <select value={newRisk} onChange={(event) => setNewRisk(event.target.value)}>
                {["L0", "L1", "L2", "L3", "L4"].map((value) => <option key={value}>{value}</option>)}
              </select>
            </label>
            <label className="field">
              <span>{t("ui_198")}</span>
              <input value={newPermissions} onChange={(event) => setNewPermissions(event.target.value)} placeholder="demo.read, demo.write" spellCheck={false}/>
            </label>
            <label className="field span-2">
              <span>{t("ui_199")}</span>
              <textarea className="mono" rows={3} value={newConfigText} onChange={(event) => setNewConfigText(event.target.value)} spellCheck={false}/>
            </label>
            <label className="check-field">
              <input type="checkbox" checked={newEnabled} onChange={(event) => setNewEnabled(event.target.checked)}/>{t("ui_200")}</label>
            <div className="form-actions">
              <button className="button button-primary" type="submit" disabled={saving || !newId.trim() || !newName.trim()}>
                {saving ? t("ui_201") : t("ui_202")}
              </button>
            </div>
          </form>
        </section>) : null}

      {editingId ? (<section className="panel capability-editor">
          <div className="panel-header">
            <div>
              <h3>{t("ui_203")}<span className="mono">{editingId}</span></h3>
              <p className="muted">{t("ui_204")}</p>
            </div>
          </div>
          <form className="form-grid" onSubmit={saveEdit}>
            <label className="field">
              <span>{t("ui_193")}</span>
              <input value={name} onChange={(event) => setName(event.target.value)}/>
            </label>
            <label className="field">
              <span>{t("ui_197")}</span>
              <select value={risk} onChange={(event) => setRisk(event.target.value)}>
                {["L0", "L1", "L2", "L3", "L4"].map((value) => <option key={value}>{value}</option>)}
              </select>
            </label>
            <label className="field span-2">
              <span>{t("ui_195")}</span>
              <input value={description} onChange={(event) => setDescription(event.target.value)}/>
            </label>
            <label className="field span-2">
              <span>{t("ui_198")}</span>
              <input value={permissions} onChange={(event) => setPermissions(event.target.value)} spellCheck={false}/>
            </label>
            <label className="field span-2">
              <span>{t("ui_199")}</span>
              <textarea className="mono" rows={4} value={configText} onChange={(event) => setConfigText(event.target.value)} spellCheck={false}/>
            </label>
            <label className="check-field">
              <input type="checkbox" checked={enabled} onChange={(event) => setEnabled(event.target.checked)}/>{t("ui_205")}</label>
            <div className="form-actions">
              <button className="button button-ghost" type="button" onClick={() => setEditingId(null)}>{t("ui_206")}</button>
              <button className="button button-primary" type="submit" disabled={saving}>
                {saving ? t("ui_207") : t("ui_208")}
              </button>
            </div>
          </form>
        </section>) : null}

      <div className="capability-grid">
        {items.map((item) => (<article className={`capability-card ${!item.enabled ? "capability-disabled" : ""}`} key={item.id}>
            <div className="capability-head">
              <div>
                <span className="eyebrow">{item.kind} · {item.source} · {item.risk}</span>
                <h3>{item.name}</h3>
              </div>
              <Tag tone={healthTone(item)}>{healthLabel(item)}</Tag>
            </div>
            <p>{item.description}</p>
            <div className="permission-list">
              {item.permissions.map((permission) => (<code key={permission}>{permission}</code>))}
            </div>
            <div className="capability-meta">
              <span className="small muted mono">{item.id}</span>
              {Object.keys(item.config ?? {}).length > 0 ? (<span className="small muted capability-config">
                  {Object.entries(item.config)
                    .map(([key, value]) => `${key}=${typeof value === "object" ? JSON.stringify(value) : String(value)}`)
                    .join(" · ")}
                </span>) : null}
            </div>
            <div className="card-actions capability-actions">
              <button className="button button-ghost button-small" type="button" onClick={() => startEdit(item)}>{t("ui_209")}</button>
              {!item.builtin ? (<button className="button button-danger button-small" type="button" onClick={() => void remove(item)}>{t("ui_210")}</button>) : null}
            </div>
          </article>))}
      </div>
    </div>);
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
    const [apiFormat, setApiFormat] = useState("openai");
    const [saving, setSaving] = useState(false);
    const [building, setBuilding] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [report, setReport] = useState<string | null>(null);
    const [testing, setTesting] = useState(false);
    const [testReport, setTestReport] = useState<ProviderTestReport | null>(null);
    const [testError, setTestError] = useState<string | null>(null);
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
            setApiFormat(config.apiFormat || "openai");
            if (!providerKindInitialized.current) {
                const hasChat = Boolean(config.baseUrl.trim() || config.chatModel.trim());
                const hasEmbedding = Boolean(config.embeddingBaseUrl.trim() || config.embeddingModel.trim());
                setProviderKind(!hasChat && hasEmbedding ? "embedding" : "chat");
                providerKindInitialized.current = true;
            }
            setError(null);
        }
        catch (err) {
            setError(errorText(err));
        }
    }, []);
    useEffect(() => {
        void loadSettings();
    }, [loadSettings]);
    useEffect(() => {
        if (!dialogOpen)
            return;
        setTestReport(null);
        setTestError(null);
    }, [dialogOpen, providerKind, baseUrl, embeddingBaseUrl, chatModel, embeddingModel, apiKey, embeddingApiKey, reasoningEffort, apiFormat]);
    useEffect(() => {
        if (!dialogOpen)
            return;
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
            if (event.key !== "Tab" || !dialog)
                return;
            const focusable = Array.from(dialog.querySelectorAll<HTMLElement>('button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])')).filter((element) => element.getClientRects().length > 0);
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
            }
            else if (active === last) {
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
        if (saving)
            return;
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
                    apiFormat,
                },
            });
            setModel(next);
            setBaseUrl(next.baseUrl);
            setEmbeddingBaseUrl(next.embeddingBaseUrl);
            setChatModel(next.chatModel);
            setEmbeddingModel(next.embeddingModel);
            setReasoningEffort(next.reasoningEffort ?? "high");
            setApiFormat(next.apiFormat || "openai");
            setApiKey("");
            setEmbeddingApiKey("");
            setEmbedding(await invoke<EmbeddingStatus>("embedding_status"));
            setDialogOpen(false);
            setError(null);
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setSaving(false);
        }
    };
    const testProvider = async () => {
        if (testing)
            return;
        setTesting(true);
        setTestError(null);
        setTestReport(null);
        try {
            const report = await invoke<ProviderTestReport>("test_model_provider", {
                input: {
                    kind: providerKind,
                    baseUrl: providerKind === "chat" ? baseUrl : embeddingBaseUrl,
                    model: providerKind === "chat" ? chatModel : embeddingModel,
                    apiKey: (providerKind === "chat" ? apiKey : embeddingApiKey).trim() || null,
                    reasoningEffort: providerKind === "chat" ? reasoningEffort : null,
                    apiFormat: providerKind === "chat" ? apiFormat : null,
                },
            });
            setTestReport(report);
        }
        catch (err) {
            setTestError(errorText(err));
        }
        finally {
            setTesting(false);
        }
    };
    const rebuildEmbeddings = async () => {
        if (building)
            return;
        setBuilding(true);
        setError(null);
        setReport(null);
        try {
            const result = await invoke<EmbeddingBuildReport>("rebuild_embeddings");
            setReport(t("ui_211", { p0: result.memoryEmbedded, p1: result.chunksEmbedded, p2: result.model, p3: result.dim }));
            setEmbedding(await invoke<EmbeddingStatus>("embedding_status"));
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setBuilding(false);
        }
    };
    const chatReady = Boolean(model && model.hasApiKey && model.baseUrl.trim() && model.chatModel.trim());
    const embeddingReady = Boolean(model && model.hasEmbeddingApiKey && model.embeddingBaseUrl.trim() && model.embeddingModel.trim());
    const chatExists = Boolean(model && (model.baseUrl.trim() || model.chatModel.trim()));
    const embeddingExists = Boolean(model && (model.embeddingBaseUrl.trim() || model.embeddingModel.trim()));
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
            label: t("ui_212"),
            title: t("ui_213"),
            baseUrl: model.baseUrl,
            model: model.chatModel,
            ready: chatReady,
        });
    }
    if (model && embeddingExists) {
        savedProviders.push({
            kind: "embedding",
            label: t("ui_214"),
            title: t("ui_215"),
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
        if (!model)
            return;
        setBaseUrl(model.baseUrl);
        setEmbeddingBaseUrl(model.embeddingBaseUrl);
        setChatModel(model.chatModel);
        setEmbeddingModel(model.embeddingModel);
        setReasoningEffort(model.reasoningEffort ?? "high");
        setApiFormat(model.apiFormat || "openai");
    };
    const openProviderDialog = (kind: "chat" | "embedding") => {
        providerDialogReturnFocusRef.current =
            document.activeElement instanceof HTMLElement ? document.activeElement : null;
        loadProviderDraft(kind);
        setReport(null);
        setDialogOpen(true);
    };
    const switchProviderKind = (kind: "chat" | "embedding") => {
        if (kind === providerKind)
            return;
        loadProviderDraft(kind);
    };
    const closeProviderDialog = () => {
        setDialogOpen(false);
        setError(null);
    };
    return (<div className="page-stack provider-settings">
      <section className="provider-overview">
        <div className="provider-overview-copy">
          <span className="eyebrow">{t("ui_216")}</span>
          <h2>{t("ui_217")}</h2>
          <p>{t("ui_218")}</p>
        </div>
        <div className="provider-overview-badges">
          <Tag tone={chatReady ? "ok" : "warn"}>
            {chatReady ? t("ui_219") : t("ui_220")}
          </Tag>
          <Tag tone={embeddingReady ? "ok" : "warn"}>
            {embeddingReady ? t("ui_221") : t("ui_222")}
          </Tag>
        </div>
      </section>

      {error ? <Notice tone="error">{error}</Notice> : null}

      <section className="panel provider-list-panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_223")}</h3>
            <p className="muted">{t("ui_224")}</p>
          </div>
          <Tag tone={savedProviders.length ? "ok" : "warn"}>
            {savedProviders.length ? t("ui_225", { p0: savedProviders.length }) : t("ui_226")}
          </Tag>
        </div>
        {savedProviders.length ? (<div className="provider-list" role="list" aria-label={t("ui_223")}>
            {savedProviders.map((provider) => (<button key={provider.kind} type="button" className={`provider-list-item${dialogOpen && providerKind === provider.kind ? " selected" : ""}`} aria-pressed={dialogOpen && providerKind === provider.kind} onClick={() => openProviderDialog(provider.kind)}>
                <span className={`provider-kind-badge provider-kind-${provider.kind}`}>
                  {provider.label}
                </span>
                <span className="provider-list-copy">
                  <strong>{provider.title}</strong>
                  <small>{provider.model || t("ui_227")}</small>
                </span>
                <span className="provider-list-url">{provider.baseUrl || t("ui_228")}</span>
                <Tag tone={provider.ready ? "ok" : "warn"}>
                  {provider.ready ? t("ui_229") : t("ui_230")}
                </Tag>
                <span className="provider-list-edit">
                  {dialogOpen && providerKind === provider.kind ? t("ui_231") : t("ui_209")}
                </span>
              </button>))}
          </div>) : (<p className="small muted provider-list-empty">{t("ui_232")}</p>)}
        <div className="provider-list-add">
          <span className="small muted">{t("ui_233")}</span>
          <button type="button" className="button button-ghost" onClick={() => openProviderDialog("chat")}>
            <Plus size={14}/>{t("ui_234")}</button>
          <button type="button" className="button button-ghost" onClick={() => openProviderDialog("embedding")}>
            <Plus size={14}/>{t("ui_235")}</button>
        </div>
      </section>



      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_236")}</h3>
            <p className="muted">{t("ui_237")}</p>
          </div>
          <Tag tone={embedding?.indexStale ? "warn" : embedding?.configured ? "ok" : "warn"}>
            {embedding?.indexStale
            ? t("ui_238") : embedding?.configured
            ? t("ui_229") : t("ui_230")}
          </Tag>
        </div>
        {embedding?.indexStale ? (<div className="embedding-report">
            <Notice tone="info">{t("ui_239")}{embedding.staleMemoryEmbeddings + embedding.staleChunkEmbeddings}{" "}{t("ui_240")}</Notice>
          </div>) : null}
        <div className="embedding-box">
          <div className="embedding-counts">
            <div>
              <span className="small muted">{t("ui_236")}</span>
              <strong>{embedding?.configured ? t("ui_241") : t("ui_242")}</strong>
            </div>
            <div>
              <span className="small muted">{t("ui_015")}</span>
              <strong>
                {embedding?.memoryEmbedded ?? 0}/{embedding?.memoryTotal ?? 0}
              </strong>
            </div>
            <div>
              <span className="small muted">{t("ui_243")}</span>
              <strong>
                {embedding?.chunkEmbedded ?? 0}/{embedding?.chunkTotal ?? 0}
              </strong>
            </div>
          </div>
          <button className="button" type="button" disabled={building || !embedding?.configured} onClick={() => void rebuildEmbeddings()} title={embedding?.configured ? undefined : t("ui_244")}>
            <RefreshCw size={14} className={building ? "spin" : ""}/>
            {building ? t("ui_245") : t("ui_246")}
          </button>
        </div>
        {report ? <div className="embedding-report"><Notice tone="ok">{report}</Notice></div> : null}
      </section>

      {dialogOpen ? (<div className="provider-dialog-backdrop" onMouseDown={(event) => {
                if (event.target === event.currentTarget)
                    closeProviderDialog();
            }}>
          <div ref={providerDialogRef} className="provider-dialog" role="dialog" aria-modal="true" aria-labelledby="provider-dialog-title" tabIndex={-1}>
            <div className="provider-dialog-header">
              <div>
                <span className="eyebrow">
                  {providerKind === "chat" ? t("ui_247") : t("ui_248")}
                </span>
                <h3 id="provider-dialog-title">
                  {activeExists ? t("ui_209") : t("ui_202")}
                  {providerKind === "chat" ? t("ui_249") : t("ui_215")}
                </h3>
              </div>
              <button type="button" className="provider-dialog-close" aria-label={t("ui_250")} onClick={closeProviderDialog}>
                <X size={18}/>
              </button>
            </div>
            <form className="provider-dialog-form" onSubmit={saveModel}>
              {error ? <Notice tone="error">{error}</Notice> : null}
              <div className="provider-kind-switch" role="tablist" aria-label={t("ui_251")}>
                <button type="button" role="tab" aria-selected={providerKind === "chat"} className={`provider-kind-option${providerKind === "chat" ? " active" : ""}`} onClick={() => switchProviderKind("chat")}>
                  <span className="provider-kind-badge provider-kind-chat">{t("ui_252")}</span>
                  <span>
                    <strong>{t("ui_253")}</strong>
                    <small>{t("ui_254")}</small>
                  </span>
                </button>
                <button type="button" role="tab" aria-selected={providerKind === "embedding"} className={`provider-kind-option${providerKind === "embedding" ? " active" : ""}`} onClick={() => switchProviderKind("embedding")}>
                  <span className="provider-kind-badge provider-kind-embedding">{t("ui_214")}</span>
                  <span>
                    <strong>{t("ui_255")}</strong>
                    <small>{t("ui_256")}</small>
                  </span>
                </button>
              </div>

              {providerKind === "chat" ? (<div className="form-grid api-form-fields provider-fields">
                  <label className="field span-2">
                    <span>{t("ui_385")}</span>
                    <select value={apiFormat} onChange={(event) => setApiFormat(event.target.value)}>
                      <option value="openai">{t("ui_386")}</option>
                      <option value="anthropic">{t("ui_387")}</option>
                      <option value="gemini">{t("ui_388")}</option>
                    </select>
                  </label>
                  <label className="field span-2">
                    <span>{t("ui_257")}</span>
                    <input value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} placeholder={apiFormat === "anthropic"
                    ? "https://api.anthropic.com/v1"
                    : apiFormat === "gemini"
                    ? "https://generativelanguage.googleapis.com/v1beta"
                    : "https://api.example.com/v1"} spellCheck={false} autoCapitalize="off"/>
                  </label>
                  <label className="field span-2">
                    <span>{t("ui_258")}</span>
                    <input value={chatModel} onChange={(event) => setChatModel(event.target.value)} placeholder={t("ui_259")} spellCheck={false}/>
                  </label>
                  <label className="field span-2">
                    <span>{t("ui_260")}</span>
                    <input type="password" value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={model?.hasApiKey
                    ? t("ui_261") : t("ui_262")} autoComplete="off" spellCheck={false}/>
                  </label>
                  <label className="field span-2">
                    <span>{t("ui_263")}</span>
                    <select value={reasoningEffort} onChange={(event) => setReasoningEffort(event.target.value)}>
                      <option value="">{t("ui_264")}</option>
                      <option value="low">low</option>
                      <option value="high">high</option>
                      <option value="max">max</option>
                    </select>
                  </label>
                </div>) : (<div className="form-grid api-form-fields provider-fields">
                  <label className="field span-2">
                    <span>{t("ui_265")}</span>
                    <input value={embeddingBaseUrl} onChange={(event) => setEmbeddingBaseUrl(event.target.value)} placeholder="https://embedding.example.com/v1" spellCheck={false} autoCapitalize="off"/>
                  </label>
                  <label className="field span-2">
                    <span>{t("ui_266")}</span>
                    <input value={embeddingModel} onChange={(event) => setEmbeddingModel(event.target.value)} placeholder={t("ui_267")} spellCheck={false}/>
                  </label>
                  <label className="field span-2">
                    <span>{t("ui_268")}</span>
                    <input type="password" value={embeddingApiKey} onChange={(event) => setEmbeddingApiKey(event.target.value)} placeholder={model?.hasEmbeddingApiKey
                    ? t("ui_261") : t("ui_269")} autoComplete="off" spellCheck={false}/>
                  </label>
                </div>)}
              {testReport ? (<Notice tone="ok">
                  {t("ui_382", { p0: testReport.model, p1: testReport.latencyMs, p2: testReport.detail })}
                </Notice>) : null}
              {testError ? (<Notice tone="error">{t("ui_383", { p0: testError })}</Notice>) : null}
              <div className="provider-dialog-actions">
                <span className="small muted">
                  {model && !model.keyringAvailable
                ? t("ui_270") : t("ui_271")}
                </span>
                <div className="provider-dialog-buttons">
                  <button className="button button-ghost" type="button" title={t("ui_384")} disabled={saving || testing} onClick={() => void testProvider()}>
                    <RefreshCw size={14} className={testing ? "spin" : ""}/>
                    {testing ? t("ui_380") : t("ui_381")}
                  </button>
                  <button className="button button-ghost" type="button" onClick={closeProviderDialog}>{t("ui_120")}</button>
                  <button className="button button-primary" type="submit" disabled={saving || testing}>
                    <Save size={15}/>
                    {saving ? t("ui_207") : t("ui_272")}
                  </button>
                </div>
              </div>
            </form>
          </div>
        </div>) : null}
    </div>);
}
function DataSettingsPage({ overview, refreshOverview, }: {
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
    const [updateState, setUpdateState] = useState<"idle" | "checking" | "latest" | "available" | "installing" | "installed" | "error">("idle");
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
        }
        catch (err) {
            setError(errorText(err));
        }
    }, []);
    useEffect(() => {
        void loadData();
    }, [loadData]);
    const createBackup = async () => {
        if (backupBusy)
            return;
        setBackupBusy(true);
        setError(null);
        setBackupNotice(null);
        try {
            const info = await invoke<BackupInfo>("create_backup");
            setBackupNotice(t("ui_273", { p0: info.fileName, p1: Math.max(1, Math.round(info.sizeBytes / 1024)) }));
            setBackups(await invoke<BackupInfo[]>("list_backups"));
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setBackupBusy(false);
        }
    };
    const restoreBackup = async (backup: BackupInfo) => {
        if (restoreBusy)
            return;
        if (!window.confirm(t("ui_274", { p0: backup.fileName }))) {
            return;
        }
        setRestoreBusy(backup.fileName);
        setError(null);
        setBackupNotice(null);
        try {
            const result = await invoke<RestoreReport>("restore_backup", { fileName: backup.fileName });
            setBackupNotice(t("ui_275", { p0: result.restoredFrom, p1: result.safetyBackup }));
            await Promise.all([loadData(), refreshOverview()]);
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setRestoreBusy(null);
        }
    };
    const restoreFileBackup = async (backup: FileBackupInfo) => {
        if (fileRestoreBusy !== null)
            return;
        const prompt = backup.previousExisted
            ? t("ui_276", { p0: backup.path }) : t("ui_277", { p0: backup.path });
        if (!window.confirm(t("ui_278", { p0: prompt }))) {
            return;
        }
        setFileRestoreBusy(backup.id);
        setError(null);
        setFileRestoreNotice(null);
        try {
            const result = await invoke<FileBackupRestoreResult>("restore_file_backup", {
                id: backup.id,
            });
            setFileRestoreNotice(result.restoredExistingFile
                ? t("ui_279", { p0: result.path }) : t("ui_280", { p0: result.path }));
            await loadData();
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setFileRestoreBusy(null);
        }
    };
    const exportDiagnostics = async () => {
        if (diagnosticBusy)
            return;
        setDiagnosticBusy(true);
        setError(null);
        setDiagnosticNotice(null);
        try {
            const report = await invoke<DiagnosticExportReport>("export_diagnostics");
            setDiagnosticNotice(t("ui_281", { p0: report.fileName, p1: report.runCount }));
            await loadData();
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setDiagnosticBusy(false);
        }
    };
    const exportAuditLog = async () => {
        if (auditExportBusy)
            return;
        setAuditExportBusy(true);
        setError(null);
        setAuditExportNotice(null);
        try {
            const report = await invoke<AuditExportReport>("export_audit_log");
            setAuditExportNotice(t("ui_282", { p0: report.fileName, p1: report.entryCount, p2: report.redactedEntries }));
            await loadData();
        }
        catch (err) {
            setError(errorText(err));
        }
        finally {
            setAuditExportBusy(false);
        }
    };
    const runStatusLabel = (status: string) => status === "completed"
        ? t("ui_041") : status === "awaiting_approval"
        ? t("ui_071") : status === "cancelled"
        ? t("ui_042") : status === "error"
        ? t("ui_150") : status === "running"
        ? t("ui_148") : status;
    const checkUpdates = async () => {
        if (updateState === "checking" || updateState === "installing")
            return;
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
            }
            else {
                setUpdateInfo(null);
                setUpdateState("latest");
            }
        }
        catch (err) {
            setUpdateInfo(null);
            setUpdateState("error");
            setUpdateError(errorText(err));
        }
    };
    const installUpdate = async () => {
        const update = pendingUpdateRef.current;
        if (!update || updateState === "installing")
            return;
        setUpdateState("installing");
        setUpdateError(null);
        setUpdateNotice(null);
        try {
            await update.downloadAndInstall();
            setUpdateState("installed");
            setUpdateNotice(t("ui_283"));
        }
        catch (err) {
            setUpdateState("available");
            setUpdateError(errorText(err));
        }
    };
    return (<div className="page-stack">
      {overview ? (<div className="stats-grid">
          <div className="stat-card">
            <span className="small muted">{t("ui_099")}</span>
            <strong>{overview.memoryCount}</strong>
          </div>
          <div className="stat-card">
            <span className="small muted">{t("ui_284")}</span>
            <strong>{overview.documentCount}</strong>
          </div>
          <div className="stat-card">
            <span className="small muted">{t("ui_285")}</span>
            <strong>{overview.taskCount}</strong>
          </div>
          <div className="stat-card">
            <span className="small muted">{t("ui_286")}</span>
            <strong>{overview.version}</strong>
          </div>
        </div>) : null}

      {error ? <Notice tone="error">{error}</Notice> : null}

      <section className="panel update-panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_287")}</h3>
            <p className="muted">{t("ui_288")}</p>
          </div>
          <button className="button button-ghost" type="button" onClick={() => void checkUpdates()} disabled={updateState === "checking" || updateState === "installing"}>
            {updateState === "checking" ? t("ui_289") : t("ui_290")}
          </button>
        </div>
        {updateState === "latest" ? <p className="small muted">{t("ui_291")}</p> : null}
        {updateState === "available" && updateInfo ? (<div className="update-card">
            <strong>{t("ui_292")}{updateInfo.version}</strong>
            <span className="small muted">{t("ui_293")}{updateInfo.currentVersion}
              {updateInfo.date ? ` · ${updateInfo.date}` : ""}
            </span>
            {updateInfo.body ? <p className="small muted">{updateInfo.body}</p> : null}
            <button className="button button-primary" type="button" onClick={() => void installUpdate()}>{t("ui_294")}</button>
          </div>) : null}
        {updateState === "installing" ? <p className="small muted">{t("ui_295")}</p> : null}
        {updateState === "installed" && updateNotice ? (<Notice tone="ok">{updateNotice}</Notice>) : null}
        {updateError ? <Notice tone="error">{updateError}</Notice> : null}
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_296")}</h3>
            <p className="muted">{t("ui_297")}</p>
          </div>
          <button className="button button-small" type="button" disabled={diagnosticBusy} onClick={() => void exportDiagnostics()}>
            <HardDriveDownload size={14}/>
            {diagnosticBusy ? t("ui_298") : t("ui_299")}
          </button>
        </div>
        {diagnosticNotice ? (<div className="export-notice">
            <Notice tone="ok">{diagnosticNotice}</Notice>
          </div>) : null}
        {runs.length === 0 ? (<Empty title={t("ui_300")}>{t("ui_301")}</Empty>) : (<div className="backup-list">
            {runs.map((run) => (<div className="backup-row" key={run.id}>
                <div className="backup-copy">
                  <strong className="mono">{run.traceId}</strong>
                  <span className="small muted">
                    {run.taskTitle || t("ui_032")} · {formatDate(run.startedAt)}
                    {run.finishedAt ? ` → ${formatDate(run.finishedAt)}` : ""}{t("ui_302")}{" "}
                    {run.estimatedTokens} tokens · {run.messageCount}{t("ui_303")}{run.tools.length > 0 ? t("ui_304", { p0: run.tools.join("、") }) : ""}
                  </span>
                  {run.error ? <span className="small muted">{t("ui_305")}{run.error}</span> : null}
                </div>
                <Tag tone={run.status === "completed"
                    ? "ok"
                    : run.status === "error"
                        ? "warn"
                        : "neutral"}>
                  {runStatusLabel(run.status)}
                </Tag>
              </div>))}
          </div>)}
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_306")}</h3>
            <p className="muted">{t("ui_307")}</p>
          </div>
        </div>
        <dl className="kv">
          <dt>{t("ui_308")}</dt>
          <dd className="mono">{overview?.dbPath ?? t("ui_309")}</dd>
          <dt>{t("ui_310")}</dt>
          <dd className="mono">{overview?.defaultCwd ?? "-"}</dd>
          <dt>{t("ui_011")}</dt>
          <dd>{t("ui_311")}</dd>
          <dt>{t("ui_312")}</dt>
          <dd>{t("ui_313")}</dd>
          <dt>MCP / Skill</dt>
          <dd>{t("ui_314")}</dd>
        </dl>
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_315")}</h3>
            <p className="muted">{t("ui_316")}</p>
          </div>
          <button className="button button-small" type="button" disabled={backupBusy} onClick={() => void createBackup()}>
            <HardDriveDownload size={15}/>
            {backupBusy ? t("ui_317") : t("ui_318")}
          </button>
        </div>
        {backupNotice ? <div className="export-notice"><Notice tone="ok">{backupNotice}</Notice></div> : null}
        {backups.length === 0 ? (<Empty title={t("ui_319")}>{t("ui_320")}</Empty>) : (<div className="backup-list">
            {backups.map((backup) => (<div className="backup-row" key={backup.fileName}>
                <div className="backup-copy">
                  <strong className="mono">{backup.fileName}</strong>
                  <span className="small muted">
                    {formatDate(backup.createdAt)} · {Math.max(1, Math.round(backup.sizeBytes / 1024))} KB
                  </span>
                </div>
                <button className="button button-small" type="button" disabled={restoreBusy !== null} onClick={() => void restoreBackup(backup)}>
                  <RotateCcw size={13}/>
                  {restoreBusy === backup.fileName ? t("ui_321") : t("ui_322")}
                </button>
              </div>))}
          </div>)}
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_323")}</h3>
            <p className="muted">{t("ui_324")}</p>
          </div>
        </div>
        {fileRestoreNotice ? (<div className="export-notice">
            <Notice tone="ok">{fileRestoreNotice}</Notice>
          </div>) : null}
        {fileBackups.length === 0 ? (<Empty title={t("ui_325")}>{t("ui_326")}</Empty>) : (<div className="backup-list">
            {fileBackups.map((backup) => (<div className="backup-row" key={backup.id}>
                <div className="backup-copy">
                  <strong className="mono">{backup.path}</strong>
                  <span className="small muted">
                    {formatDate(backup.createdAt)} ·{" "}
                    {backup.previousExisted
                    ? t("ui_327", { p0: Math.max(1, Math.round(backup.sizeBytes / 1024)) }) : t("ui_328")}
                    {backup.restoredAt ? t("ui_329", { p0: formatDate(backup.restoredAt) }) : ""}
                  </span>
                </div>
                <button className="button button-small" type="button" disabled={fileRestoreBusy !== null || backup.restoredAt !== null} onClick={() => void restoreFileBackup(backup)}>
                  <RotateCcw size={13}/>
                  {backup.restoredAt
                    ? t("ui_330") : fileRestoreBusy === backup.id
                    ? t("ui_331") : t("ui_332")}
                </button>
              </div>))}
          </div>)}
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_333")}</h3>
            <p className="muted">{t("ui_334")}</p>
          </div>
        </div>
        <ul className="check-list">
          <li className="done">{t("ui_335")}</li>
          <li className="done">{t("ui_336")}</li>
          <li className="done">{t("ui_337")}</li>
          <li className="done">{t("ui_338")}</li>
          <li className="done">{t("ui_339")}</li>
          <li className="done">{t("ui_340")}</li>
          <li className="done">{t("ui_341")}</li>
          <li className="done">{t("ui_342")}</li>
        </ul>
      </section>

      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_343")}</h3>
            <p className="muted">{t("ui_344")}</p>
          </div>
          <button className="button button-ghost button-small" type="button" disabled={auditExportBusy} onClick={() => void exportAuditLog()}>
            <HardDriveDownload size={13}/>
            {auditExportBusy ? t("ui_298") : t("ui_345")}
          </button>
          <button className="button button-ghost button-small" type="button" onClick={() => void loadData()}>
            <RefreshCw size={13}/>{t("ui_190")}</button>
        </div>
        {auditExportNotice ? (<div className="export-notice">
            <Notice tone="ok">{auditExportNotice}</Notice>
          </div>) : null}
        {audit.length === 0 ? (<Empty title={t("ui_346")}>{t("ui_347")}</Empty>) : (<div className="audit-list">
            {audit.map((entry) => (<details className="audit-row" key={entry.id}>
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
              </details>))}
          </div>)}
      </section>
    </div>);
}
function AppearancePage({ theme, onThemeChange, }: {
    theme: ThemeId;
    onThemeChange: (theme: ThemeId) => void;
}) {
    const current = THEME_PRESETS.find((preset) => preset.id === theme) ?? THEME_PRESETS[0];
    const [autoSpeak, setAutoSpeak] = useState(readAutoSpeakPreference);
    const [petState, setPetState] = useState<PetWindowState | null>(null);
    const [petError, setPetError] = useState<string | null>(null);
    const [petBusy, setPetBusy] = useState(false);
    const petSizeTimer = useRef<number | null>(null);
    useEffect(() => {
        let active = true;
        invoke<PetWindowState>("pet_get_state").then((next) => {
            if (active) {
                setPetState(next);
                setPetError(null);
            }
        }).catch((err) => {
            if (active)
                setPetError(errorText(err));
        });
        return () => {
            active = false;
            if (petSizeTimer.current !== null)
                window.clearTimeout(petSizeTimer.current);
        };
    }, []);
    useEffect(() => {
        let active = true;
        let unlisten: (() => void) | null = null;
        void (async () => {
            try {
                unlisten = await listen<boolean>("pet-visibility-changed", (event) => {
                    if (!active)
                        return;
                    setPetState((prev) => prev ? { ...prev, visible: Boolean(event.payload) } : prev);
                });
                if (!active) {
                    unlisten();
                    unlisten = null;
                }
            }
            catch {
                // Fallback: togglePet reads fresh state before changing visibility.
            }
        })();
        return () => {
            active = false;
            unlisten?.();
        };
    }, []);
    const togglePet = async () => {
        if (petBusy)
            return;
        setPetBusy(true);
        setPetError(null);
        try {
            // The pet can hide itself from its own close button; read the authoritative
            // state first so one click on the settings button always does the right thing.
            const current = await invoke<PetWindowState>("pet_get_state");
            setPetState(current);
            setPetState(await invoke<PetWindowState>("pet_set_visible", { visible: !current.visible }));
        }
        catch (err) {
            setPetError(errorText(err));
        }
        finally {
            setPetBusy(false);
        }
    };
    const changePetSize = (size: number) => {
        setPetState((prev) => prev ? { ...prev, size } : prev);
        if (petSizeTimer.current !== null)
            window.clearTimeout(petSizeTimer.current);
        petSizeTimer.current = window.setTimeout(() => {
            void invoke<PetWindowState>("pet_set_size", { size }).then((next) => {
                setPetState(next);
                setPetError(null);
            }).catch((err) => setPetError(errorText(err)));
        }, 160);
    };
    const setPetClickThrough = async (enabled: boolean) => {
        if (!petState || petBusy)
            return;
        setPetBusy(true);
        setPetError(null);
        try {
            setPetState(await invoke<PetWindowState>("pet_set_click_through", { enabled }));
        }
        catch (err) {
            setPetError(errorText(err));
        }
        finally {
            setPetBusy(false);
        }
    };
    const setPetMoveFrequency = async (frequency: "low" | "medium" | "high") => {
        if (!petState || petBusy)
            return;
        setPetBusy(true);
        setPetError(null);
        try {
            setPetState(await invoke<PetWindowState>("pet_set_move_frequency", { frequency }));
        }
        catch (err) {
            setPetError(errorText(err));
        }
        finally {
            setPetBusy(false);
        }
    };
    const setPetSkin = async (skin: "star" | "dafeiyu") => {
        if (!petState || petBusy)
            return;
        setPetBusy(true);
        setPetError(null);
        try {
            setPetState(await invoke<PetWindowState>("pet_set_skin", { skin }));
        }
        catch (err) {
            setPetError(errorText(err));
        }
        finally {
            setPetBusy(false);
        }
    };
    const changeAutoSpeak = (enabled: boolean) => {
        setAutoSpeak(enabled);
        try {
            window.localStorage.setItem(AUTO_SPEAK_STORAGE_KEY, enabled ? "1" : "0");
        }
        catch {
            // The checkbox still reflects the current session if storage is blocked.
        }
    };
    return (<div className="page-stack appearance-page">
      <section className="panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">APPEARANCE</span>
            <h3>{t("ui_348")}</h3>
            <p className="muted">{t("ui_349")}</p>
          </div>
          <Tag tone="accent">{t("ui_350")}{current.name}</Tag>
        </div>
        <div className="theme-grid" aria-label={t("ui_348")}>
          {THEME_PRESETS.map((preset) => {
            const active = preset.id === theme;
            return (<button key={preset.id} type="button" aria-pressed={active} className={`theme-card ${active ? "theme-card-active" : ""}`} onClick={() => onThemeChange(preset.id)}>
                <span className="theme-preview" aria-hidden="true" style={{ background: preset.accentSoft }}>
                  <span className="theme-preview-side" style={{ background: preset.accentStrong }}/>
                  <span className="theme-preview-main">
                    <span className="theme-preview-bar" style={{ background: preset.accent }}/>
                    <span className="theme-preview-bar theme-preview-bar-short" style={{ background: preset.accent, opacity: 0.28 }}/>
                    <span className="theme-preview-chip" style={{ background: preset.accent }}/>
                  </span>
                  {active ? (<span className="theme-preview-check" style={{ background: preset.accent }}>
                      <Check size={12} strokeWidth={2.4}/>
                    </span>) : null}
                </span>
                <span className="theme-card-copy">
                  <strong>{preset.name}</strong>
                  <small>{preset.description}</small>
                </span>
              </button>);
        })}
        </div>
      </section>
      <section className="panel pet-settings-panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">DESKTOP COMPANION</span>
            <h3>{t("ui_405")}</h3>
            <p className="muted">{t("ui_406")}</p>
          </div>
          <Tag tone={petState?.visible ? "accent" : undefined}>{petState ? (petState.visible ? t("ui_395") : t("ui_407")) : t("ui_397")}</Tag>
        </div>
        <div className="pet-settings-row">
          <button type="button" className="button button-primary" disabled={!petState || petBusy} onClick={() => void togglePet()}>
            <Sparkles size={15}/>
            {petState?.visible ? t("ui_394") : t("ui_407")}
          </button>
          <label className="pet-size-control">
            <span>{t("ui_399")}</span>
            <input type="range" min={112} max={320} step={8} value={petState?.size ?? 176} disabled={!petState} onChange={(event) => changePetSize(Number(event.target.value))}/>
            <strong>{petState?.size ?? 176}px</strong>
          </label>
          <label className="pet-frequency-control">
            <span>{t("ui_466")}</span>
            <select value={petState?.moveFrequency ?? "medium"} disabled={!petState || petBusy} onChange={(event) => void setPetMoveFrequency(event.target.value as "low" | "medium" | "high")}>
              <option value="low">{t("ui_467")}</option>
              <option value="medium">{t("ui_468")}</option>
              <option value="high">{t("ui_469")}</option>
            </select>
          </label>
          <label className="pet-frequency-control pet-skin-control">
            <span>{t("ui_487")}</span>
            <select value={petState?.skin ?? "star"} disabled={!petState || petBusy} onChange={(event) => void setPetSkin(event.target.value as "star" | "dafeiyu")}>
              <option value="star">{t("ui_488")}</option>
              <option value="dafeiyu">{t("ui_489")}</option>
            </select>
          </label>
        </div>
        <p className="small muted">{t("ui_396")}</p>
        <p className="small muted">{t("ui_470")}</p>
        <p className="small muted">{t("ui_490")}</p>
        <label className="pet-click-through-toggle">
          <input type="checkbox" checked={Boolean(petState?.clickThrough)} disabled={!petState || petBusy} onChange={(event) => void setPetClickThrough(event.target.checked)}/>
          <span>{t("ui_408")}</span>
        </label>
        <p className="small muted">{t("ui_409")}</p>
        {petError ? (<Notice tone="error">{t("ui_402", { p0: petError })}</Notice>) : null}
      </section>
      <section className="panel voice-settings-panel">
        <div className="panel-header">
          <div>
            <span className="eyebrow">VOICE</span>
            <h3>{t("ui_419")}</h3>
            <p className="muted">{t("ui_420")}</p>
          </div>
        </div>
        <label className="pet-click-through-toggle">
          <input type="checkbox" checked={autoSpeak} onChange={(event) => changeAutoSpeak(event.target.checked)}/>
          <span>{t("ui_421")}</span>
        </label>
        <p className="small muted">{t("ui_422")}</p>
        <p className="small muted">{t("ui_423", { p0: VOICE_HOTKEY_LABEL })}</p>
      </section>
      <section className="panel">
        <div className="panel-header">
          <div>
            <h3>{t("ui_351")}</h3>
            <p className="muted">{t("ui_352")}</p>
          </div>
        </div>
      </section>
    </div>);
}
/* ------------------------------------------------------------------ */
/* App shell                                                            */
/* ------------------------------------------------------------------ */
function SettingsHub({ tab, onTabChange, overview, refreshOverview, theme, onThemeChange, onClose, }: {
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
            if (event.key !== "Tab")
                return;
            const modal = modalRef.current;
            if (!modal)
                return;
            const focusable = Array.from(modal.querySelectorAll<HTMLElement>('button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])')).filter((element) => element.getClientRects().length > 0);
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
            }
            else if (active === last) {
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
    return (<div className="settings-backdrop" onMouseDown={(event) => {
            if (event.target === event.currentTarget)
                onClose();
        }}>
      <section ref={modalRef} className="settings-modal" role="dialog" aria-modal="true" aria-labelledby="settings-title" tabIndex={-1}>
        <header className="settings-modal-header">
          <div>
            <span className="eyebrow">{t("ui_353")}</span>
            <h2 id="settings-title">{t("ui_354")}</h2>
          </div>
          <button ref={closeButtonRef} className="settings-close-button" type="button" onClick={onClose} aria-label={t("ui_355")}>
            <X size={18}/>
          </button>
        </header>
        <div className="settings-modal-body">
          <aside className="settings-nav">
            <nav className="settings-tabs" aria-label={t("ui_356")}>
              {SETTINGS_TABS.map((item) => {
            const Icon = item.icon;
            return (<button key={item.id} type="button" className={`settings-tab ${tab === item.id ? "settings-tab-active" : ""}`} onClick={() => onTabChange(item.id)} aria-current={tab === item.id ? "page" : undefined}>
                    <span className="settings-tab-icon" aria-hidden="true">
                      <Icon size={16} strokeWidth={1.9}/>
                    </span>
                    <span className="settings-tab-copy">
                      <strong>{item.label}</strong>
                      <small>{item.hint}</small>
                    </span>
                  </button>);
        })}
            </nav>
            <p className="settings-nav-note">{t("ui_357")}</p>
          </aside>
          <section className="settings-content">
            <header className="settings-content-head">
              <span className="eyebrow">{t("ui_358")}{current.label}</span>
              <h1>{current.label}</h1>
              <p>{current.hint}</p>
            </header>
            <div className="settings-body">
              {tab === "provider" ? <ProviderSettingsPage /> : null}
              {tab === "data" ? <DataSettingsPage overview={overview} refreshOverview={refreshOverview}/> : null}
              {tab === "memory" ? <MemoryPage refreshOverview={refreshOverview}/> : null}
              {tab === "knowledge" ? <KnowledgePage refreshOverview={refreshOverview}/> : null}
              {tab === "terminal" ? <TerminalPage defaultCwd={overview?.defaultCwd ?? ""}/> : null}
              {tab === "capabilities" ? <CapabilitiesPage /> : null}
              {tab === "appearance" ? <AppearancePage theme={theme} onThemeChange={onThemeChange}/> : null}
              {tab === "reminders" ? <RemindersPage /> : null}
            </div>
          </section>
        </div>
      </section>
    </div>);
}
function WindowChrome() {
    const [maximized, setMaximized] = useState(false);
    useEffect(() => {
        let alive = true;
        let appWindow;
        try {
            appWindow = getCurrentWindow();
        }
        catch {
            return;
        }
        const sync = () => {
            void appWindow
                .isMaximized()
                .then((value) => {
                if (alive)
                    setMaximized(Boolean(value));
            })
                .catch(() => { });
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
            void getCurrentWindow().minimize().catch(() => { });
        }
        catch {
            // Browser preview without Tauri runtime.
        }
    };
    const toggleMaximize = () => {
        try {
            void getCurrentWindow().toggleMaximize().catch(() => { });
        }
        catch {
            // Browser preview without Tauri runtime.
        }
    };
    const close = () => {
        try {
            void getCurrentWindow().close().catch(() => { });
        }
        catch {
            // Browser preview without Tauri runtime.
        }
    };
    return (<header className="window-chrome" data-tauri-drag-region aria-label={t("ui_359")}>
      <div className="window-chrome-drag" data-tauri-drag-region/>
      <div className="window-controls">
        <button type="button" className="window-control" aria-label={t("ui_360")} title={t("ui_360")} onClick={minimize}>
          <Minus size={15} strokeWidth={1.8}/>
        </button>
        <button type="button" className="window-control" aria-label={maximized ? t("ui_361") : t("ui_362")} title={maximized ? t("ui_361") : t("ui_362")} onClick={toggleMaximize}>
          {maximized ? <Copy size={12} strokeWidth={1.7}/> : <Square size={12} strokeWidth={1.8}/>}
        </button>
        <button type="button" className="window-control window-control-close" aria-label={t("ui_363")} title={t("ui_363")} onClick={close}>
          <X size={16} strokeWidth={1.8}/>
        </button>
      </div>
    </header>);
}
export default function App() {
    const [settingsOpen, setSettingsOpen] = useState(false);
    const [settingsTab, setSettingsTab] = useState<SettingsTab>("provider");
    const [settingsEpoch, setSettingsEpoch] = useState(0);
    const [theme, setTheme] = useState<ThemeId>(loadStoredTheme);
    const [overview, setOverview] = useState<Overview | null>(null);
    const [bootError, setBootError] = useState<string | null>(null);
    const [companionOpen, setCompanionOpen] = useState(false);
    const [mainInjection, setMainInjection] = useState<{ id: number; text: string } | null>(null);
    const [companionReports, setCompanionReports] = useState<CompanionReport[]>([]);
    const [reminderBanner, setReminderBanner] = useState<string | null>(null);
    const reminderCheckRef = useRef(false);
    const reminderBannerTimerRef = useRef<number | null>(null);
    const refreshOverview = useCallback(async () => {
        try {
            const next = await invoke<Overview>("get_overview");
            setOverview(next);
            setBootError(null);
        }
        catch (err) {
            setBootError(errorText(err));
        }
    }, []);
    useEffect(() => {
        void refreshOverview();
    }, [refreshOverview]);
    useEffect(() => {
        let alive = true;
        const check = async () => {
            if (reminderCheckRef.current)
                return;
            reminderCheckRef.current = true;
            try {
                const rows = await invoke<Reminder[]>("list_reminders");
                if (!alive)
                    return;
                for (const reminder of rows) {
                    if (reminder.status === "done")
                        continue;
                    const due = Date.parse(reminder.dueAt);
                    if (!Number.isFinite(due) || due > Date.now())
                        continue;
                    const message = t("ui_455", { p0: reminder.text });
                    let notified = false;
                    try {
                        if (typeof Notification !== "undefined") {
                            if (Notification.permission === "granted") {
                                new Notification(t("ui_442"), { body: reminder.text });
                                notified = true;
                            }
                            else if (Notification.permission !== "denied") {
                                const permission = await Notification.requestPermission();
                                if (permission === "granted") {
                                    new Notification(t("ui_442"), { body: reminder.text });
                                    notified = true;
                                }
                            }
                        }
                    }
                    catch {
                        // The in-app banner below remains available if a system notification fails.
                    }
                    if (!alive)
                        return;
                    setReminderBanner(notified ? message : `${message} · ${t("ui_462")}`);
                    if (reminderBannerTimerRef.current !== null)
                        window.clearTimeout(reminderBannerTimerRef.current);
                    reminderBannerTimerRef.current = window.setTimeout(() => {
                        if (alive) {
                            setReminderBanner(null);
                            reminderBannerTimerRef.current = null;
                        }
                    }, 20000);
                    try {
                        await invoke<Reminder | null>("ack_reminder", { id: reminder.id, now: new Date().toISOString() });
                    }
                    catch {
                        // Keep a daily reminder pending if the acknowledgement could not be saved.
                    }
                }
            }
            catch {
                // Reminder polling is best-effort and must not affect the rest of the app.
            }
            finally {
                reminderCheckRef.current = false;
            }
        };
        void check();
        const timer = window.setInterval(() => void check(), 5000);
        return () => {
            alive = false;
            reminderCheckRef.current = false;
            window.clearInterval(timer);
            if (reminderBannerTimerRef.current !== null)
                window.clearTimeout(reminderBannerTimerRef.current);
        };
    }, []);
    useEffect(() => {
        try {
            window.localStorage.setItem(THEME_STORAGE_KEY, theme);
        }
        catch {
            // Browser preview may block storage; the in-memory theme still applies.
        }
    }, [theme]);
    const closeSettings = useCallback(() => {
        setSettingsOpen(false);
        setSettingsEpoch((value) => value + 1);
    }, []);
    const openSettings = (tab?: SettingsTab) => {
        if (tab)
            setSettingsTab(tab);
        setSettingsOpen(true);
    };
    const sendCompanionToMain = (text: string) => {
        if (!text.trim())
            return;
        setMainInjection({ id: Date.now(), text: text.trim() });
        setCompanionOpen(false);
        setSettingsOpen(false);
    };
    const onMainReplyFinished = useCallback((text: string) => {
        const clipped = text.length > 1200 ? `${text.slice(0, 1200)}…` : text;
        setCompanionReports((current) => {
            if (current.length > 0 && current[current.length - 1].text === clipped)
                return current;
            return [...current, { id: Date.now(), text: clipped, createdAt: new Date().toISOString() }].slice(-30);
        });
    }, []);
    return (<div className="app-shell app-shell-chat-first" data-theme={theme}>
      <WindowChrome />
      {bootError ? (<div className="boot-banner">
          <Notice tone="error">{t("ui_364")}{bootError}{t("ui_365")}</Notice>
        </div>) : null}
      {reminderBanner ? (<div className="boot-banner reminder-banner">
          <Notice tone="ok"><Bell size={14}/> {reminderBanner}</Notice>
        </div>) : null}

      <main className="app-main">
        <ChatPage onOpenSettings={openSettings} onOpenCompanion={() => setCompanionOpen(true)} refreshOverview={refreshOverview} settingsEpoch={settingsEpoch} mainInjection={mainInjection} onMainReplyFinished={onMainReplyFinished}/>
      </main>

      {settingsOpen ? (<SettingsHub tab={settingsTab} onTabChange={setSettingsTab} overview={overview} refreshOverview={refreshOverview} theme={theme} onThemeChange={setTheme} onClose={closeSettings}/>) : null}
      {companionOpen ? <CompanionDialog onClose={() => setCompanionOpen(false)} reports={companionReports} onSendToMain={sendCompanionToMain}/> : null}
    </div>);
}
