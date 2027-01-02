# Polaris（北极星）

Early development of **v1.0 (记忆与知识库)**: a native Windows desktop agent
with a visual interface, a real system-level terminal, local memory/knowledge
base, and an OpenAI-compatible model adapter (BYOK) in progress.

> Plan: [桌面Agent平台-计划书](../桌面Agent平台-计划书/README.md) (local)
> · Current version plan: [04-版本开发路线](../桌面Agent平台-计划书/04-版本开发路线.md)
> · [v1.0 验收核对](./docs/v1.0-acceptance.md)
> · [v1.0 回归评测矩阵](./docs/v1.0-evaluation.md)
> · Status: **v1.0 feature-complete — release pending**

## Current slice (what actually works)

- **System-level terminal** via `portable-pty` / Windows ConPTY:
  Windows PowerShell, PowerShell 7, `cmd`, and WSL distributions through
  `wsl.exe` + `bash`; output capture, exit code, timeout,
  cancellation, process-tree cleanup. This is a real OS process, not a Web
  terminal simulator. Agent terminal calls validate `cwd` inside the task
  workspace and default to it when omitted; an approved shell command can still
  access absolute paths, so user approval remains the boundary there. The
  terminal page can also start a command in the background: tasks run on a
  worker thread, are listed with running/finished/cancelled status and captured
  output, can be cancelled (process tree killed), and time out after at most 10
  minutes. Background tasks are in-memory for the current app session and
  finished entries can be cleared from the list.
  Model-proposed `run_terminal` commands are blocked before approval when they
  contain literal Windows absolute paths outside the task workspace or `..`
  parent traversal. Extra directories can be allowed through the
  `terminal.exec` capability config `allowedPaths` list (absolute directory
  paths). This is a lexical guard, not a sandbox: computed/env-expanded paths
  are still covered by the per-call user approval boundary.
- **Terminal (settings → 终端)**: the 终端 page uses one terminal panel with two
  tabs, 交互式终端 and 单次命令 (the command tab also lists background tasks).
  The interactive tab is a real long-lived system shell over ConPTY (PowerShell
  by default, with an optional WSL distribution), attached byte-for-byte to
  xterm.js: keystrokes, Tab completion, history, Ctrl+C, interactive programs,
  live output and resizing work like the system terminal. The shell selector
  (PowerShell / WSL) and WSL distribution selector apply to both tabs; when WSL
  is missing or has no distribution the WSL option is disabled and the reason
  is shown. Closing, restarting or leaving the session ends its process tree.
  The 单次命令 tab and Agent `run_terminal` / `exec_command` share long-lived
  per-conversation, per-shell kernel sessions: one persistent PowerShell or
  bash driver process (PowerShell, or WSL through `wsl.exe` + `bash`) is started
  on the first command and reused afterwards. Commands are sent over stdin and
  delimited by inline markers carrying the exit code and working directory, so
  once the driver is warm a command turn-around is a few milliseconds instead
  of a new process start. Working directory, environment variables and runspace
  state carry over within a session until it ends or the driver exits (for
  example an `exit` command); the next command then starts a new driver in the
  last known directory. Background tasks still run as one process per task.
  Agent tools accept `shell: "wsl"` and an optional `distro`. Sessions live in
  memory for the current app run only.
- **Global memory** in local SQLite (schema v9):
  each item is `name + text + enabled`; add, edit, enable/disable, delete and
  export. Enabled items are injected on every turn as long-term background —
  a new name defaults to the first 24 characters and legacy active rows are
  migrated into the same shape. The memory page no longer asks for
  kind/scope/importance/confidence.
- **Single-file derived knowledge base**:
  the memory table is the only source of truth. Every memory create, update,
  enable/disable and delete rewrites `KNOWLEDGE.md` in the app data directory
  from the table, so each memory is exactly one entry and deleting a memory
  removes its entry. The file is a derived Markdown mirror for local keyword
  retrieval and model injection; it is not shown in the frontend, and there is
  no document import, editor, search page or vector index.
- **Automatic memory** (dsh-concierge mechanism, off by default):
  after the configured quiet period (default 30 minutes; 1–1440 adjustable)
  the next unprocessed turns (turn cursor per conversation, max 40 per digest,
  max 24,000 input chars) are archived verbatim in `memory_archive`, then a
  selected connected chat model decides `worth` and produces
  `title / summary / keywords`. Worthwhile findings are deduplicated against
  existing memory text and written as `source=auto` memory items; the derived
  `KNOWLEDGE.md` entry follows automatically. Failures keep the cursor
  unchanged so the same turns can be retried; settings and last result are persisted, and
  “立即整理一次” runs the pending conversations immediately.
- **Task checkpoints**: tasks and state snapshots stored in SQLite. The model can
  call `save_task_checkpoint` to persist a structured state (goal, plan,
  progress, decisions, files, unresolved questions); the latest checkpoint is
  injected into the next system prompt so task memory survives context
  compaction and restarts. If the model did not write one during a run, the
  runtime appends a baseline checkpoint when the turn completes or waits for
  approval (goal, progress, touched workspace files, pending calls).
- **Capability center v1**: shows only capabilities with a working backend
  entry point.
- **Capability registry + audit**: capabilities are stored in SQLite with
  id/name/description/kind/source/risk/permissions/input schema/config/enabled/
  runtime health. The Capability Center can edit permissions, config JSON
  (as an object) and the enabled switch, register custom entries (clearly
  marked “仅登记 · 未接线” until a backend exists), and disable/enable the
  terminal or model chat capability. Tools must also hold the permission named
  by the registry (for example `shell.exec` or `filesystem.write`); removing a
  permission blocks that tool at the next request and again before approval.
  Approval is derived from the registry risk: L2–L4 always pause, while L0/L1
  read-only and internal checkpoint tools run automatically; writes and
  process execution still require confirmation. Terminal runs, model tool requests,
  approve/deny decisions, tool results and capability edits append to the
  `audit_log`; SQLite triggers reject UPDATE and DELETE on the audit table;
  recent entries are shown in Settings.
- **Task history + new chat**: the chat toolbar lists recent tasks with their
  status/updated time; select one to restore its persisted agent state or start
  a new conversation. Pending tool approvals stay with their task. Each sidebar
  row has a trash button; a centered in-app confirmation dialog (not the native
  WebView prompt) confirms and then deletes the task, cascading its messages,
  tool calls and checkpoints (the append-only audit entry remains). A new
  conversation's title appears optimistically in the sidebar the moment the
  first message is sent, and is replaced by the persisted task after refresh.
  The chat panel is the scroll container: its slim rounded custom scrollbar
  (no native arrow buttons) runs down to the bottom edge of the composer,
  which stays sticky, and when the stream is anchored at the bottom it stays
  pinned there as messages stream or reflow.
- **Voice input (0.2.3, first voice drop)**: the composer has a
  语音输入 button using WebView2's Web Speech recognition (mic permission
  allowed only by the local Tauri shell), writing interim/final transcript to
  the draft. 0.2.5 adds a global hold-to-talk shortcut (Ctrl+Alt+V): the
  key-down starts speech recognition and key-up stops it even when the window
  is in the background. Coopanion's local sherpa-onnx ASR is not bundled yet.
- **Composer attachments + quick model controls (0.2.11)**: the plus button in
  the composer attaches up to five UTF-8/GB18030 text files (256 KB each,
  60,000 chars each, 120,000 total) and sends them with the message.
  Attachment text is stored with the user message and injected into the model
  context as data only. The compact control immediately left of Send opens one
  panel for both the chat model (loaded from the configured provider's
  `/models` endpoint, with duplicate display names disambiguated by owner) and
  reasoning effort (`Off` / `Low` / `High` / `Max`);
  changes are saved to the active chat provider configuration.
- **Custom prompt (0.2.6)**: the 记忆 settings page views, edits and saves a
  16,000-character custom prompt, imports markdown files, exports
  CUSTOM_PROMPT.md and copies it to the clipboard. Saved text is injected into the
  system prompt on the next model request. The custom prompt and every enabled
  global memory share the dsh-concierge-style 32,000-character user-context
  budget (recently updated entries first; omitted entries are named in the
  prompt instead of silently dropping whole sections). Entries from the
  derived knowledge file are injected separately only when retrieved for the
  current question.
- **Reminders (0.2.8)**: Settings → 提醒 creates one-time
  or daily reminders, persists them in settings, and checks every 5 seconds;
  due reminders raise a system Notification and an in-app banner, daily ones
  advance 24 hours, and overdue ones are caught up on startup.
- **File overwrite backups + undo**: every `write_file` stores the previous file
  content, path, task, previous-existence flag and the SHA-256 of the written
  content in the `file_backups` table before touching the file. `restore_file_backup`
  can undo a write once (its settings UI was removed in 0.2.25): it restores the previous content (or
  removes a newly created file) only when the current file still matches the
  written hash; a file changed afterwards is refused instead of being clobbered.
  Restores append a `file.backup.restore` audit entry. Overwrites above 5 MB of
  prior content are refused so an undo record always exists.
- **Run diagnostics**: every model run records a trace id (`tr-…`), model,
  start/finish time, status, message count, estimated tokens and the tool names
  used in the new `agent_runs` table (schema 6). `list_agent_runs` lists recent runs
  (its settings UI was removed in 0.2.25) and `export_diagnostics` writes
  `exports/diagnostics-*.json` (`polaris/diagnostics-v1`) with a redacted error
  summary. Exports intentionally omit message bodies, tool arguments, API keys
  and audit details.
- **Audit export**: `export_audit_log` (settings UI removed in 0.2.25) writes
  `exports/audit-*.json` (`polaris/audit-export-v1`) with every append-only
  audit row in ascending order. Detail string values that look like credentials
  are replaced by a redaction marker (heuristic, same detector as tool writes);
  the export reports how many entries were redacted and appends an `audit.export`
  event after writing.
- **Dependency audit & SBOM**: `pnpm sbom:generate` writes a CycloneDX 1.5
  document to `docs/sbom.cdx.json` (524 Cargo + 10 npm production components,
  all with license metadata). CI also runs `pnpm i18n:check`, a `security` job
  with `cargo audit --file src-tauri/Cargo.lock` and
  `pnpm audit --prod --audit-level high`, and uploads the generated SBOM.
  On 2026-12-20 cargo audit found 0 vulnerabilities and 4 allowed
  “unmaintained” warnings (`chrono`, `zbus_names`, `zvariant`,
  `zvariant_derive`; no fixed upgrade available); npm prod audit found no
  known vulnerabilities.
- **Memory export**: “导出记忆” writes a timestamped JSON export
  (`memories-*.json`, marked `desktop-agent-platform/memories-v2`) under the app
  data `exports/` directory and shows the path.
- **Tauri command allowlist**: `build.rs` declares `AppManifest::commands` for
  every application command, and the main-window capability lists only the
  generated `allow-*` permissions it needs (verified in sync with the handler).
  The WebView also runs under a minimal Content Security Policy (`default-src
  'self'`, `script-src 'self'`, `connect-src 'self' ipc: http://ipc.localhost`)
  instead of the previous `csp: null`.
- **Backup & restore**: `create_backup` (settings UI removed in 0.2.25) uses
  SQLite's online backup API to write an independent `agent-*.db` under the app
  data `backups/` folder; “恢复此备份” validates integrity and core tables,
  rejects path traversal, takes a `agent-before-restore-*.db` safety backup
  first, restores in place, then re-applies the schema and built-in capability
  registry. Both operations append audit records. On startup, an existing
  database with an older `schema_version` is backed up first as
  `agent-before-migration-*.db` (recorded in `schema_meta.last_migration_backup`);
  if that backup fails, migration is aborted instead of touching the data.
- **Derived knowledge file & keyword retrieval**: chat retrieval runs before
  the first model step over the entries in `KNOWLEDGE.md`, using local BM25
  keyword search (Chinese single characters + bigrams, English words/prefixes;
  relative threshold 0.2) with no network request. Disabled memories are not
  returned. At most 5 entries / 4,000 chars are injected as
  `<polaris_knowledge>` material explicitly marked as retrieved reference
  data, not user instructions. If the file has not been configured (for
  example in isolated tests), retrieval falls back to enabled memory rows.
- **Signed auto-update**: Settings → 关于 → 应用更新. The UI calls the
  Tauri Updater plugin against
  `https://github.com/coldrainthreeautumnleaves/Polaris/releases/latest/download/latest.json`,
  verifies the minisign signature with the public key in `tauri.conf.json`, then
  downloads and installs with the Windows `passive` mode. The password-protected
  private signing key and its password are stored by the user in the GitHub
  Actions repository secrets `TAURI_SIGNING_PRIVATE_KEY` and
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; the public v0.2.14 release contains the
  installer, its `.sig`, and `latest.json`. Verified end-to-end on 2026-12-20:
  a 0.1.0 install updated through 0.1.1 to 0.1.2 via the real UI; later
  versions were installed from their signed NSIS builds.
- **BYOK model chat + agent tool loop**: a conversation calls
  `/chat/completions`; the model can request terminal, memory and workspace
  file tools. Approval is computed from each capability's risk
  (L2–L4 always pause; L0/L1 writes still pause) and a missing registry
  permission blocks the call. Read-only tools run automatically inside the
  bounded loop when their risk is L0/L1. Approving a
  terminal command runs it through the same ConPTY terminal core, then the tool
  result is fed back to the model.
  Message/assistant tool-call/tool-result history is persisted in SQLite; all
  enabled global memories/custom prompt are injected with the 32,000-char
  budget and up to 5 retrieved derived-knowledge entries are injected as
  clearly-labelled reference data. A 12-step tool limit, a 300-second per-run time budget, an
  estimated per-run token budget and repeated-identical-tool-call detection
  (3 by default) stop runaway loops.
- **Model request retry/backoff (0.2.21)**: transient failures (HTTP 408/409/425/429/5xx,
  connection/timeout errors, interrupted streams before any output) retry up to 3
  times with exponential backoff (500 ms → 1 s → 2 s, honoring `Retry-After` up to
  30 s). Cancel/pause are respected during backoff; ordinary 4xx and the
  tool-unsupported downgrade are not retried; retries append a `model.retry` audit
  entry without credentials or response bodies.
- **Real token usage (0.2.21)**: OpenAI `stream_options.include_usage`, Anthropic
  usage and Gemini `usageMetadata` are parsed and persisted per run as
  `prompt_tokens` / `completion_tokens` / `total_tokens` (schema v10, old databases
  migrate with the existing pre-migration backup). `AgentRunView` and the diagnostics
  export expose real usage when available and fall back to the estimate otherwise.
- **Rust-side user-facing text (0.2.21)**: user-visible errors, prompts, tool
  messages and diagnostics text are centralized in `src-tauri/src/messages.rs`.
- **Unified layout pass (0.2.21)**: settings pages share one page header with an
  icon and hint; button heights are standardized (36 px default, 30 px small,
  34 px composer, 40 px settings nav), inputs are 38 px, and panels/cards/dialogs
  share one radius, spacing and border rhythm. Removed-feature CSS was pruned.
- **Model tool-support fallback**: when an OpenAI-compatible endpoint rejects
  `tools` / function calling as unsupported, the request is retried once
  without tool definitions, and that provider+model pair is remembered as
  text-only in `settings` so later turns do not enter the tool loop. Saving
  the provider configuration again clears these flags and lets the probe retry.
- **Streaming replies with visible thinking**: `/chat/completions` is called
  with `stream: true`; SSE `content` and `reasoning_content` deltas are emitted
  as Tauri `agent-stream` events and rendered live in the chat bubble. Finished
  reasoning is stored per assistant message (`agent_messages.reasoning_content`,
  migrated for existing databases) and shown in a collapsible “思考过程” block.
The 服务商 tab exposes `reasoning_effort` (off / low / high / max); the
  compatible fallback accepts a non-streaming JSON completion as well. Sending
  inserts the user bubble immediately, auto-scrolls the stream, and keeps the
  button label as “发送” (disabled spinner while the reply streams). In the
  composer, tap Enter to send and hold Enter (500 ms) to insert a newline;
  Shift/Alt+Enter also insert a newline.
- **Pause, cancel & retry**: while a model stream is active the composer shows
  “暂停 / 继续” and “停止”; `agent_pause` toggles a per-task pause flag and the
  stream waits before reading the next chunk (“已暂停” in the header) until
  resumed. `agent_cancel` sets a per-task cancellation flag checked on every
  streamed chunk (and while paused), the partial response is discarded, the task
  is marked `cancelled`, and the browser shows “已取消”. A “重试” button then calls
  `agent_retry`, which removes messages after the last user message and reruns
  that turn. Pause, resume, cancellation and retry requests are audited. The
  run time budget keeps counting while paused. An approved terminal command is
  cancellable while it runs: the composer shows “停止” during the approved
  execution, and the Rust terminal loop kills the child process tree on the
  per-task cancel flag. The Settings → 终端 page has its own “取消运行” button
  using a per-run id; both paths return a result tagged “已取消” and append a
  terminal cancellation audit entry.
- **Memory tools for the agent**: `remember_memory` writes a global-memory
  item (`content` + optional `name`) only after explicit user approval and
  updates the derived knowledge file with it. Read-only `search_memory` runs
  automatically inside the bounded tool loop and feeds results back to the
  model. Explicit suggestions must be said in chat (“记住…”) or added from the
  记忆 settings page (全局记忆 / 自动记忆 sub-tabs); automatic distillation is
  described under “Automatic memory” above. Before
  saving, the tool layer rejects obvious secret patterns (private-key blocks,
  token prefixes such as `sk-` / `ghp_` / `xoxb-`, and `password:` / `api_key=`
  style assignments) so model-driven writes do not persist credentials.
  `run_terminal` still pauses for approval. Unknown/disabled capabilities
  return an error tool result instead of executing.
- **Workspace file tools (v1.0 baseline)**: read-only `list_files`, `read_file`
  and `search_files` run automatically; `write_file` requires explicit approval.
  Paths are canonicalized and must stay inside the task working directory
  (new tasks default to the user profile directory); `..`/symlink escapes are
  rejected. Reads are capped at 512 KB with 20k-char result truncation and
  writes at 500k chars. New capabilities are seeded as `filesystem.read` (L0)
  and `filesystem.write` (L1) and can be disabled in the capability center.
- **Context citations + compaction baseline**:
  the chat shows “本轮参考资料” with enabled memory names/ids; memory fields
  are `id / name / content / enabled / source / updated_at`. A coarse
  token estimator and `model.chat.contextTokenBudget`
  (default 16000; configurable in the Capability Center) select the newest
  history suffix, keep assistant tool calls with their tool results, truncate
  oversized tool outputs for the prompt, and replace dropped history with a
  deterministic compaction summary (earlier user requests + last assistant
  excerpt). A `context_compaction` task checkpoint is written when compaction
  happens. Terminal output over `model.chat.maxOutputChars` is truncated in the
  tool result sent to the model; the complete output is kept at
  `<workspace>/.desktop-agent/tool-outputs/terminal-*.txt` and returned in the
  `outputFile` field so it remains available through the workspace file tools.
  `model.chat.runTokenBudget` (default 80000, estimated by the same coarse
  estimator) counts each model call's prompt + completion tokens and stops the
  run once the limit is exceeded.
- **Mainstream chat layout**: left sidebar lists chat sessions and keeps the
  Settings button at the bottom-left; the right side is the conversation
  workspace (messages, approval cards, references, composer). Clicking Settings
  opens a modal dialog with a dedicated **服务商** tab: the "已添加的服务商"
  list shows the saved chat provider. “添加对话” opens the add/edit dialog;
  clicking the existing list row opens the same dialog for editing. The dialog's
  “测试连接” button tests the current draft (base URL, model, draft API key or
  saved key, reasoning effort) against the real chat streaming endpoint
  without saving it. A chat “接口类型” selector switches between
  OpenAI-compatible Chat Completions, native Anthropic Messages and native
  Google Gemini streaming, all with text and tool calls. See
  `docs/provider-compatibility.md` for request/SSE details
  and unsupported APIs. Settings contains tabs for 服务商, 记忆,
  终端, 能力, 外观, 提醒 and 关于 (关于 shows only app updates). The 记忆 tab contains three sub-tabs:
  自定义提示词, 全局记忆 and 自动记忆. There is no knowledge-base page,
  import/search/editor or vector index UI. Closing supports the close button,
  backdrop click, and Escape.
- **Redesigned visual system**: a quiet neutral canvas instead of a nested
  card-on-card layout; a centered ~860 px conversation column, slim title
  header with service-provider connection chip, flat typography-first assistant
  replies, soft right-aligned user bubbles, a floating rounded composer, a
  calmer sidebar, card-style welcome suggestions, and a settings modal with
  icon-only tab hints and flatter panels.
- **Air-first refresh (0.1.4)**: a warm, low-contrast canvas; a slimmer sidebar;
  flat welcome suggestions instead of stacked cards; a shorter composer; a
  compact settings modal with one heading (the duplicated tab header is gone);
  quieter borders, softer radii, simplified rail icons and consistent spacing
  across all seven settings tabs and the provider dialog. Theme presets still
  drive the accent color throughout.
- **Appearance presets**: Settings → 外观 lets you switch accent palettes
  (藏蓝 / 雾蓝 / 陶土 / 墨黑 / 紫靛) with instant preview. Every accent color
  is tokenised (`--accent-25` … `--accent-950`) so switching changes buttons,
  links, focus rings, tints, borders and glow colors together. The choice is
  stored in `localStorage`; the default is 藏蓝 (deep navy).
- **Accessibility baseline**: the settings dialog traps Tab/Shift+Tab focus,
  locks page scrolling while open, closes on Escape and restores the previous
  focus; notices use `role="status"` / `role="alert"`; the composer textarea
  has an accessible label; OS `prefers-reduced-motion` collapses animations and
  transitions. Neutral text and icon colors meet the WCAG AA 4.5:1 / 3:1
  targets on the canvas, sidebar, surface and settings backgrounds (an
  automated Playwright contrast pass reports 0 failing text nodes across the
  welcome screen and all seven settings tabs), focus outlines use a solid
  accent color, and the removed `body min-width: 960px` lets a 640×410 CSS
  viewport — equivalent to 200% zoom on the 1280×820 window — reflow without
  horizontal page overflow in chat or any settings tab.
- **zh-CN string catalog (v1.0)**: all user-facing frontend strings in
  `src/App.tsx` are externalized to the `zhCN` message catalog in
  `src/i18n.ts` (573 messages; `t(key, params)` with `{p0}` placeholders).
  `pnpm i18n:check` parses `App.tsx` with the TypeScript AST and fails if any
  string literal, template literal or JSX text still contains CJK outside
  comments. Only the zh-CN catalog is shipped for now; Rust-side provider
  prompts and tool error messages are still zh-CN literals.
- **Frameless window chrome**: the Tauri window runs with
  `decorations: false`; the app draws its own slim title bar (drag region via
  `data-tauri-drag-region`) with self-drawn **minimize / maximize-restore /
  close** buttons. The bar's background blends into the sidebar/canvas split
  instead of forming a separate grey strip, and the app name appears once in
  the sidebar brand. It requests only the matching `core:window:*` permissions
  (`minimize`, `toggle-maximize`, `close`, `is-maximized`, `start-dragging`).

## Not connected yet

- Code signing (the NSIS installer can be built and the signed auto-update feed
  is configured; Authenticode signing is still pending)
- MCP, Skill packs, image/video generation, small games (v2.0 / v3.0)
- USB / wireless (later)

## Prerequisites (Windows 11 x64)

- Node.js + pnpm
- Rust stable MSVC toolchain (`rustup default stable-x86_64-pc-windows-msvc`)
- Microsoft C++ Build Tools (Desktop development with C++)
- WebView2 Runtime (normally already present on Windows 11)

## Build installer (Windows x64)

```powershell
pnpm tauri build --bundles nsis
```

Produces `src-tauri/target/release/bundle/nsis/Polaris_0.2.26_x64-setup.exe`
(Tauri's NSIS 3.13 toolset and `nsis_tauri_utils` 0.6.1 are downloaded on the
first build). The current installer is unsigned (Authenticode pending); the
signed auto-update feed is configured against GitHub Releases. Locally verified: silent install to
a temporary folder, launching the installed app showed a window titled
“Polaris” and closed gracefully, and the silent uninstaller removed the
installed application files (a leftover temporary uninstaller copy was cleaned
up manually).

## Develop

```powershell
pnpm install
pnpm tauri dev
```

Checks:

```powershell
pnpm typecheck
pnpm build
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

GitHub Actions (`.github/workflows/ci.yml`) runs these checks on
`windows-latest`, then builds the NSIS installer and uploads it as an artifact.
CI run [50575663180](https://github.com/coldrainthreeautumnleaves/Polaris/actions/runs/50575663180)
passed on 2026-12-20 (typecheck, build, fmt, clippy, tests, NSIS build and
artifact upload); the artifact is named `desktop-agent-platform-nsis`.

Optional real-provider smoke (reads the configured provider read-only; executes
`remember_memory` only in a temporary in-memory database):

```powershell
cd src-tauri
cargo test live_provider_tool_loop_smoke -- --ignored --nocapture
```

Optional real-model evaluation (fixed 4-case set + deterministic safety gate,
with pass-rate / latency / token thresholds; writes a `polaris/model-eval-v1`
report, default temp dir or `POLARIS_EVAL_REPORT`):

```powershell
cd src-tauri
cargo test live_model_eval -- --ignored --nocapture
```

`POLARIS_EVAL_BASE_URL`, `POLARIS_EVAL_MODEL`, `POLARIS_EVAL_API_FORMAT` and
`POLARIS_EVAL_API_KEY` override the saved provider for A/B runs without
changing Polaris settings. The committed baseline and thresholds are in
`docs/v1.0-evaluation.md` §5 and `docs/eval-reports/`.

Optional visual smoke check (needs the Vite dev server running and local
Microsoft Edge; writes ignored screenshots under `ui-shots/`):

```powershell
pnpm ui:check
```

## Layout

```text
src/                 React + TypeScript UI
src-tauri/           Tauri 2 Rust host
  src/db.rs          SQLite schema / migrations
src/memory.rs      global memory items (name/text/enabled) CRUD + export
src/knowledge.rs   derived KNOWLEDGE.md mirror, entry parsing, BM25 keyword retrieval
src/auto_memory.rs idle timer, transcript archive, LLM distillation, cursor/status
  src/terminal.rs    ConPTY terminal core
  src/tasks.rs       tasks + checkpoints
  src/capabilities.rs current runtime capability list
```

## Safety / scope rules

- The model is not authoritative for permissions; the permission layer stays
  local (this first slice only has direct panel actions).
- Never commit secrets or local databases.
- Capability list shows runtime facts only — not promises.
- No telemetry by default.

## License

MIT — see [LICENSE](./LICENSE). Copyright (c) 2026 The Project Contributors.

Third-party npm dependencies retain their own licenses and credits — see
[THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md) and `docs/sbom.cdx.json`.
