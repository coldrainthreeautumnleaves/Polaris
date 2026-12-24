# Polaris（北极星）

Early development of **v1.0 (记忆与知识库)**: a native Windows desktop agent
with a visual interface, a real system-level terminal, local memory/knowledge
base, and an OpenAI-compatible model adapter (BYOK) in progress.

> Plan: [桌面Agent平台-计划书](../桌面Agent平台-计划书/README.md) (local)
> · Current version plan: [04-版本开发路线](../桌面Agent平台-计划书/04-版本开发路线.md)
> · [v1.0 验收核对](./docs/v1.0-acceptance.md)
> · [v1.0 回归评测矩阵](./docs/v1.0-evaluation.md)
> · Status: **v1.0 in progress — not released**

## Current slice (what actually works)

- **System-level terminal** via `portable-pty` / Windows ConPTY:
  Windows PowerShell, PowerShell 7, `cmd`; output capture, exit code, timeout,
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
- **Persistent interactive terminal**: the 终端 page also has a dark xterm.js
  terminal over a long-lived Rust ConPTY session (PowerShell / pwsh / cmd).
  Output streams as raw bytes to the WebView; keystrokes, paste, Ctrl+C,
  history, Tab completion and ANSI/TUI programs go through the real shell.
  The PTY is resized with the terminal view and the process tree is closed when
  the terminal is stopped or the page unmounts. The session lives in memory for
  the current app run only.
- **Long-term memory** in local SQLite:
  add / edit / delete / search; FTS5 `trigram` index for Chinese substring
  queries; LIKE fallback for queries shorter than 3 characters. The tokenizer
  benchmark and selection rationale are in `docs/fts-tokenizer-benchmark.md`.
- **Knowledge base** in local SQLite:
  paste text → chunk → FTS5 `trigram` search → show source document; delete
  cascades to chunks and index. The import form can also read a local
  `.txt` / `.md` / `.json` / `.csv` / `.log` file up to 512 KB into the title and
  body fields, using its filename (without extension) as the default title.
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
- **Desktop pet (0.2.0, first self-developed shell)**: Settings → 外观 → 桌面伙伴
  can show/hide a separate always-on-top transparent pet window. The original
  SVG star character can be dragged, clicked to poke (with a speech bubble),
  hidden from its hover close button, resized with a slider, and (0.2.1) walks
  slowly left/right after a drag ends, reversing at the monitor edges.
  A “鼠标穿透” checkbox (0.2.2) lets clicks pass through the pet and is saved;
  restart restores the pet on whichever monitor contains its saved position.
  0.2.7 adds a 移动频率 select (低 / 中 / 高): 低 moves only rarely; 中/高 move
  in bursts with pauses, picking a random left/right direction for each burst
  and still reversing at monitor edges.
  Visibility,
  size and position are stored in the `settings` table under
  `pet_window_state` and restored on the next launch. This is Polaris-owned
  code and art; no Coopanion source or assets are used.
- **Voice input and read-aloud (0.2.3, first voice drop)**: the composer has a
  语音输入 button using WebView2's Web Speech recognition (mic permission
  allowed only by the local Tauri shell), writing interim/final transcript to
  the draft. 朗读回复 / 停止朗读 reads the latest assistant answer through
  speechSynthesis. 0.2.4 adds a 外观 → 语音朗读 setting to auto-read each new
  assistant reply once. 0.2.5 adds a global hold-to-talk shortcut (Ctrl+Alt+V):
  the key-down starts speech recognition and key-up stops it even when the
  window is in the background. Coopanion's local sherpa-onnx ASR is not
  bundled yet.
- **Partner persona (PARTNER.md, 0.2.6)**: the 记忆 settings page views, edits
  and saves a 16,000-character persona, imports markdown files, exports
  PARTNER.md and copies it to the clipboard. Saved text is injected into the
  system prompt on the next model request (up to 6,000 chars). The page states
  what is sent to the model: persona, top 5 matched memories, top 3 knowledge
  chunks, the latest task checkpoint and current chat history.
- **Reminders and companion dialog (0.2.8)**: Settings → 提醒 creates one-time
  or daily reminders, persists them in settings, and checks every 5 seconds;
  due reminders raise a system Notification and an in-app banner, daily ones
  advance 24 hours, and overdue ones are caught up on startup. A separate
  伙伴对话 dialog in the sidebar has its own input and history (its task is
  filtered out of the main session list); a user message can be forwarded to
  the main chat and completed main-chat replies are reported back in the dialog.
- **Switchable pet skin (0.2.9, WIP — not released yet)**: 外观 → 桌面伙伴 adds a 伙伴形象 selector.
  小极星 (0.2.0 self-drawn SVG) stays the default. 大肥鱼 now directly uses
  **Pal-AI-Lab/Coopanion's open-source whale-girl desktop-pet rig** (the actual
  layered rig with live face, springs, gait and the body kit): AGPL-3.0-or-later
  code in `public/coopanion/web/` — `kit/rig.js`, `kit/body.js`,
  `whale/figure.js`, `whale/model.json`, `whale/figure.json`, plus the default
  DeepSeek-scheme textures. Upstream `LICENSE` and `THIRD_PARTY_NOTICES.md` are
  kept in `public/coopanion/`; project-wide provenance is in
  `THIRD_PARTY_NOTICES.md`. `src/DafeiyuWhaleRig.tsx` is Polaris's own adapter:
  it maps pet modes to the kit's listening / thinking / talk / expressions /
  motions and follows walking across a wide virtual stage with a camera-follow
  viewBox. UI mapping: idle/walk; listening → listening + wave; thinking and
  waiting → thinking; talking → periodic talk() mouth motion; done → flap +
  happy; error → sad; click wave/cheer use the kit's wave/flap; drag → dragged
  expression, and swinging in circles → dizzy alongside Polaris's own spin
  orbit, speed arcs, emote sticker and tiered speech lines. Landing pain is
  graded by fall height and by how many turns the pet was swung through while
  held. Polaris also stacks its own CSS-only beauty layer (soft halo, twinkling
  stardust, colour-grade/rim-light filter) and hand-written reaction overlays
  over the unmodified rig; those additions are identified in
  `THIRD_PARTY_NOTICES.md`. Conversation linkage still uses `pet_set_dialogue` →
  `pet-dialogue-changed` (done/error return to idle after 2.6 s); random idle
  actions and in-place step/pacing were removed earlier. The window moves at
  0.30× pet height/s with 20 ms steps and a 250 ms ramp; its speed matches the
  kit's walking target (128 stage px/s).
  **License:** because this portion bundles AGPL code, distribution of the
  combined app must satisfy AGPL-3.0-or-later for that portion (source
  available, same license, notices kept). The whale textures are generated
  ChatGPT fan artwork, not covered by AGPL; open-source fan creation with
  original creator credits 上善无形 / ZipZipPipe and upstream license
  preserved — see `THIRD_PARTY_NOTICES.md`.
  The previous GPT sheets, vlln state sheets and self-made meshes are removed.
- **File overwrite backups + undo**: every `write_file` stores the previous file
  content, path, task, previous-existence flag and the SHA-256 of the written
  content in the `file_backups` table before touching the file. Settings → 数据与审计
  → 文件覆盖备份 can undo a write once: it restores the previous content (or
  removes a newly created file) only when the current file still matches the
  written hash; a file changed afterwards is refused instead of being clobbered.
  Restores append a `file.backup.restore` audit entry. Overwrites above 5 MB of
  prior content are refused so an undo record always exists.
- **Run diagnostics**: every model run records a trace id (`tr-…`), model,
  start/finish time, status, message count, estimated tokens and the tool names
  used in the new `agent_runs` table (schema 6). Settings → 数据与审计 →
  运行诊断 lists recent runs and “导出诊断包” writes
  `exports/diagnostics-*.json` (`polaris/diagnostics-v1`) with a redacted error
  summary. Exports intentionally omit message bodies, tool arguments, API keys
  and audit details.
- **Audit export**: Settings → 数据与审计 → 最近审计 → “导出审计” writes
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
  (`memories-*.json`, marked `desktop-agent-platform/memories-v1`) under the app
  data `exports/` directory and shows the path.
- **Tauri command allowlist**: `build.rs` declares `AppManifest::commands` for
  every application command, and the main-window capability lists only the
  generated `allow-*` permissions it needs (verified in sync with the handler).
  The WebView also runs under a minimal Content Security Policy (`default-src
  'self'`, `script-src 'self'`, `connect-src 'self' ipc: http://ipc.localhost`)
  instead of the previous `csp: null`.
- **Backup & restore**: Settings → 数据与审计 → 备份与恢复. “立即备份” uses
  SQLite's online backup API to write an independent `agent-*.db` under the app
  data `backups/` folder; “恢复此备份” validates integrity and core tables,
  rejects path traversal, takes a `agent-before-restore-*.db` safety backup
  first, restores in place, then re-applies the schema and built-in capability
  registry. Both operations append audit records. On startup, an existing
  database with an older `schema_version` is backed up first as
  `agent-before-migration-*.db` (recorded in `schema_meta.last_migration_backup`);
  if that backup fails, migration is aborted instead of touching the data.
- **Vector retrieval (v1.0 main feature)**: the embedding API is configured
  separately from the chat API: its own Base URL, embedding service identifier
  (`model`) and API key. Both API keys are stored separately in Windows
  Credential Manager (never returned to the frontend). “重建向量索引” embeds
   memories and knowledge chunks; memory/knowledge search merges keyword hits
   with cosine-ranked vector hits. Without embedding config, keyword search
   remains the fallback. Vector hits are filtered to the current embedding
   `model` and dimension; if the configured model changes, old vectors are
   excluded and the index panel shows “索引需要重建” until “重建向量索引” is run.
- **Signed auto-update**: Settings → 数据与审计 → 应用更新. The UI calls the
  Tauri Updater plugin against
  `https://github.com/coldrainthreeautumnleaves/Polaris/releases/latest/download/latest.json`,
  verifies the minisign signature with the public key in `tauri.conf.json`, then
  downloads and installs with the Windows `passive` mode. The password-protected
  private signing key and its password are stored by the user in the GitHub
  Actions repository secrets `TAURI_SIGNING_PRIVATE_KEY` and
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; the public v0.2.8 release contains the
  installer, its `.sig`, and `latest.json`. Verified end-to-end on 2026-12-20:
  a 0.1.0 install updated through 0.1.1 to 0.1.2 via the real UI; later
  versions were installed from their signed NSIS builds.
- **BYOK model chat + agent tool loop**: a conversation calls
  `/chat/completions`; the model can request terminal, memory, knowledge and
  workspace file tools. Approval is computed from each capability's risk
  (L2–L4 always pause; L0/L1 writes still pause) and a missing registry
  permission blocks the call. Read-only tools run automatically inside the
  bounded loop when their risk is L0/L1. Approving a
  terminal command runs it through the same ConPTY terminal core, then the tool
  result is fed back to the model.
  Message/assistant tool-call/tool-result history is persisted in SQLite; recent
  long-term memories and knowledge hits are injected as clearly-labelled
  reference data. A 12-step tool limit, a 300-second per-run time budget, an
  estimated per-run token budget and repeated-identical-tool-call detection
  (3 by default) stop runaway loops.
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
  The 服务商 tab exposes `reasoning_effort` (low / high / max, or off); the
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
- **Memory & knowledge tools for the agent**: `remember_memory` writes a
  long-term memory only after explicit user approval (web UI shows the content,
  kind and scope); `remember_knowledge` writes a knowledge-base document
  (title + text, chunked and indexed) only after approval. Read-only
  `search_memory` and `search_knowledge` run automatically inside the bounded
  tool loop and feed results back to the model. Explicit suggestions must be
  said in chat (“记住…” / “把这段记到知识库…”), or added from the respective
  settings page; automatic memory extraction is still a v1.x item. Before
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
  injected memory references carry `id / kind / scope / source / updated_at /
  importance / confidence`; the chat shows “本轮参考资料” with the memory ids
  and source titles. A coarse token estimator and `model.chat.contextTokenBudget`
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
  opens a modal dialog with a dedicated **服务商** tab: one combined "已添加的服务商"
  list shows saved chat and embedding providers together with explicit 聊天 / 向量
  badges. “添加对话” / “添加向量” open one shared add/edit dialog whose internal
  模型 / 向量 switch selects the independent chat or embedding fields; clicking
  an existing list row opens the same dialog for editing. The dialog's
  “测试连接” button tests the current draft (base URL, model, draft API key or
  saved key, reasoning effort) against the real chat streaming or embedding
  endpoint without saving it. A chat “接口类型” selector switches between
  OpenAI-compatible Chat Completions, native Anthropic Messages and native
  Google Gemini streaming, all with text and tool calls. See
  `docs/provider-compatibility.md` for request/SSE details
  and unsupported APIs. The tab also holds
  the vector index panel, plus tabs for 数据与审计, 记忆,
  知识库, 终端 and 能力. Closing supports the close button, backdrop click, and
  Escape.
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
  `src/i18n.ts` (365 messages; `t(key, params)` with `{p0}` placeholders).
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

- Automatic memory extraction (later v1.x small version)
- Auto-update and code signing (the NSIS installer can already be built; see
  “Build installer” below)
- MCP, Skill packs, image/video generation, small games (v2.0 / v3.0)
- WSL terminal (later v1.x small version)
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

Produces `src-tauri/target/release/bundle/nsis/Polaris_0.1.0_x64-setup.exe`
(Tauri's NSIS 3.13 toolset and `nsis_tauri_utils` 0.6.1 are downloaded on the
first build). The current installer is unsigned; code signing and the
auto-update source are not configured yet. Locally verified: silent install to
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
  src/memory.rs      long-term memory CRUD + search
  src/knowledge.rs   documents, chunks, search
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

Third-party contents (including the 大肥鱼 whale-girl rig from
Pal-AI-Lab/Coopanion and its separately credited artwork) retain their own
licenses and credits — see [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md).
