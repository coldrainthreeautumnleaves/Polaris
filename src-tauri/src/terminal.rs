use chrono::Utc;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::Emitter;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalRequest {
    pub command: String,
    /// "powershell" (Windows PowerShell), "pwsh" (PowerShell 7), "cmd" or "wsl".
    pub shell: Option<String>,
    /// WSL distribution name. Only used when `shell` is "wsl"; when omitted
    /// the system default distribution is used.
    pub distro: Option<String>,
    pub cwd: Option<String>,
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalResult {
    /// Combined PTY output. The PTY merges stdout and stderr into one stream.
    pub output: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub duration_ms: u64,
}

pub type TerminalOutputCallback = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSessionOutcome {
    pub session_id: Option<i32>,
    pub command: String,
    pub shell: String,
    pub cwd: String,
    pub output: String,
    pub output_truncated: bool,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundTerminalTask {
    pub id: String,
    pub command: String,
    pub shell: String,
    pub cwd: String,
    pub status: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub output: String,
    pub output_truncated: bool,
    pub error: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub duration_ms: Option<u64>,
}

#[derive(Debug)]
pub struct BackgroundTerminalHandle {
    pub snapshot: Mutex<BackgroundTerminalTask>,
    pub cancel: Arc<AtomicBool>,
}

const MAX_BACKGROUND_OUTPUT_CHARS: usize = 20_000;

fn cap_background_output(text: &str) -> (String, bool) {
    let total = text.chars().count();
    if total <= MAX_BACKGROUND_OUTPUT_CHARS {
        return (text.to_string(), false);
    }
    let omitted = total - MAX_BACKGROUND_OUTPUT_CHARS;
    let tail: String = text.chars().skip(omitted).collect();
    (
        format!(
            "{}\n{tail}",
            crate::messages::terminal::omitted_prefix(omitted)
        ),
        true,
    )
}

fn default_cwd() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn find_on_path(executable: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(executable))
        .find(|candidate| candidate.is_file())
}

fn system_file(relative: &str) -> Option<PathBuf> {
    let root = std::env::var_os("SystemRoot")?;
    let candidate = Path::new(&root).join(relative);
    candidate.is_file().then_some(candidate)
}

/// Resolve the executable for a shell id. pwsh is optional; if PowerShell 7
/// is not installed, the UI disables that tab instead of pretending it works.
pub fn resolve_shell_program(shell: &str) -> Option<PathBuf> {
    match shell {
        "powershell" => find_on_path("powershell.exe")
            .or_else(|| system_file(r"System32\WindowsPowerShell\v1.0\powershell.exe")),
        "pwsh" => find_on_path("pwsh.exe"),
        "cmd" => find_on_path("cmd.exe").or_else(|| system_file(r"System32\cmd.exe")),
        // The MSI installs the launcher under Program Files; the System32
        // wsl.exe forwards to it as well. PATH alone is not reliable because
        // the WindowsApps alias can shadow a real installation.
        "wsl" => wsl_program(),
        _ => None,
    }
}

fn wsl_program() -> Option<PathBuf> {
    let installed = PathBuf::from(r"C:\Program Files\WSL\wsl.exe");
    installed
        .is_file()
        .then_some(installed)
        .or_else(|| system_file(r"System32\wsl.exe"))
        .or_else(|| find_on_path("wsl.exe"))
}

#[cfg(windows)]
fn kill_process_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new("taskkill");
    command.args(["/PID", &pid.to_string(), "/T", "/F"]);
    command.creation_flags(CREATE_NO_WINDOW);
    let _ = command.output();
}

#[cfg(not(windows))]
fn kill_process_tree(_pid: u32) {}

/// Run one command through a real ConPTY pseudo terminal.
///
/// This is the system-level execution core: it does not use a browser shell,
/// fake terminal or a shell-less API. PowerShell / cmd is a real child process
/// attached to a Windows pseudo console.
pub fn run_command_cancellable(
    request: TerminalRequest,
    cancel: Option<&AtomicBool>,
) -> Result<TerminalResult, String> {
    run_command_cancellable_with_output(request, cancel, None)
}

/// Same as `run_command_cancellable`, with an optional callback receiving
/// decoded output chunks while the process is still running.
pub fn run_command_cancellable_with_output(
    request: TerminalRequest,
    cancel: Option<&AtomicBool>,
    on_output: Option<TerminalOutputCallback>,
) -> Result<TerminalResult, String> {
    let command = request.command.trim();
    if command.is_empty() {
        return Err(crate::messages::terminal::COMMAND_EMPTY.into());
    }

    let shell = request
        .shell
        .unwrap_or_else(|| "powershell".into())
        .trim()
        .to_lowercase();
    if !matches!(shell.as_str(), "powershell" | "pwsh" | "cmd" | "wsl") {
        return Err(crate::messages::terminal::unsupported_shell(&shell));
    }
    let distro = request
        .distro
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty());
    if shell == "wsl" {
        crate::wsl::ensure_usable(distro.as_deref())?;
    }
    let program = resolve_shell_program(&shell)
        .ok_or_else(|| crate::messages::terminal::shell_program_not_found(&shell))?;

    let cwd = request
        .cwd
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_cwd);
    let cwd_text = cwd.to_string_lossy().into_owned();
    // Inside WSL the working directory can be a Linux path such as /root that
    // does not exist on Windows; wsl.exe validates it with --cd.
    let linux_cwd = shell == "wsl" && cwd_text.starts_with('/');
    if !linux_cwd && !cwd.is_dir() {
        return Err(crate::messages::terminal::cwd_missing(cwd.display()));
    }

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 40,
            cols: 160,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(crate::messages::terminal::open_conpty_failed)?;

    let mut builder = match shell.as_str() {
        "cmd" => {
            let mut b = CommandBuilder::new(&program);
            b.args(["/D", "/S", "/C"]);
            b.arg(command);
            b
        }
        "pwsh" => {
            let mut b = CommandBuilder::new(&program);
            b.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]);
            b.arg(command);
            b
        }
        "wsl" => {
            let mut b = CommandBuilder::new(&program);
            b.env("WSL_UTF8", "1");
            if let Some(path) = crate::wsl::sanitized_path_env() {
                b.env("PATH", path);
            }
            if let Some(name) = distro.as_deref() {
                b.args(["-d", name]);
            }
            // Same plain-ASCII base64 launcher as the kernel terminal so
            // quoting never reaches the script and multi-line commands work.
            let launcher = crate::wsl::launcher_for(command);
            b.args(["--cd", &cwd_text, "--", "bash", "-lc", launcher.as_str()]);
            b
        }
        _ => {
            let mut b = CommandBuilder::new(&program);
            b.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]);
            b.arg(command);
            b
        }
    };
    if shell == "wsl" {
        // wsl.exe itself must start in an existing Windows directory; the
        // Linux directory is selected separately with --cd.
        let process_dir = if cwd.is_dir() {
            cwd.clone()
        } else {
            default_cwd()
        };
        builder.cwd(&process_dir);
    } else {
        builder.cwd(&cwd);
    }
    builder.env("TERM", "xterm-256color");

    if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
        return Ok(TerminalResult {
            output: String::new(),
            exit_code: None,
            timed_out: false,
            cancelled: true,
            duration_ms: 0,
        });
    }

    let mut child = pair
        .slave
        .spawn_command(builder)
        .map_err(crate::messages::terminal::start_process_failed)?;
    drop(pair.slave);

    let mut killer = child.clone_killer();
    let pid = child.process_id();
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(crate::messages::terminal::connect_output_failed)?;
    let writer = pair
        .master
        .take_writer()
        .map_err(crate::messages::terminal::connect_input_failed)?;

    let buffer = Arc::new(Mutex::new(Vec::<u8>::new()));
    let reader_buffer = Arc::clone(&buffer);
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let reader_thread = std::thread::spawn(move || {
        let mut writer = writer;
        let mut chunk = [0u8; 4096];
        let mut handled_cursor_queries = 0usize;
        let mut emitted_bytes = 0usize;
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let mut data = reader_buffer.lock().unwrap_or_else(|e| e.into_inner());
                    data.extend_from_slice(&chunk[..n]);
                    // PowerShell/PSReadLine asks the terminal for the cursor
                    // position (CSI 6n). A real terminal answers it; without a
                    // response the PowerShell startup can stall inside ConPTY.
                    let query_count = data.windows(4).filter(|w| *w == b"\x1b[6n").count();
                    if query_count > handled_cursor_queries {
                        for _ in handled_cursor_queries..query_count {
                            let _ = writer.write_all(b"\x1b[1;1R");
                            let _ = writer.flush();
                        }
                        handled_cursor_queries = query_count;
                    }
                    if let Some(callback) = on_output.as_ref() {
                        let pending = &data[emitted_bytes..];
                        let valid_len = match std::str::from_utf8(pending) {
                            Ok(text) => text.len(),
                            Err(error) => error.valid_up_to(),
                        };
                        if valid_len > 0 {
                            let text = String::from_utf8_lossy(&pending[..valid_len]).into_owned();
                            emitted_bytes += valid_len;
                            drop(data);
                            callback(&text);
                        }
                    }
                }
                Err(_) => break,
            }
        }
        if let Some(callback) = on_output.as_ref() {
            let data = reader_buffer.lock().unwrap_or_else(|e| e.into_inner());
            if emitted_bytes < data.len() {
                let text = String::from_utf8_lossy(&data[emitted_bytes..]).into_owned();
                drop(data);
                callback(&text);
            }
        }
        let _ = done_tx.send(());
    });

    let started = Instant::now();
    let timeout =
        Duration::from_millis(request.timeout_ms.unwrap_or(120_000).clamp(1_000, 600_000));
    let mut timed_out = false;
    let mut cancelled = false;
    let exit_code;

    loop {
        if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            cancelled = true;
            if let Some(pid) = pid {
                kill_process_tree(pid);
            }
            let _ = killer.kill();
            let _ = child.wait();
            exit_code = None;
            break;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_code = Some(status.exit_code() as i32);
                break;
            }
            Ok(None) => {}
            Err(e) => {
                let _ = killer.kill();
                return Err(crate::messages::terminal::wait_process_failed(e));
            }
        }
        if started.elapsed() >= timeout {
            timed_out = true;
            if let Some(pid) = pid {
                kill_process_tree(pid);
            }
            let _ = killer.kill();
            let _ = child.wait();
            exit_code = None;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    // Close our handles so the reader loop sees EOF. It normally ends as soon
    // as the child/ConPTY exits; the timeout keeps the UI from hanging if a
    // detached descendant still owns the pipe.
    drop(pair.master);
    let _ = done_rx.recv_timeout(Duration::from_millis(800));
    drop(reader_thread);

    let bytes = buffer.lock().map(|b| b.clone()).unwrap_or_default();
    let output = String::from_utf8_lossy(&bytes).to_string();
    Ok(TerminalResult {
        output,
        exit_code,
        timed_out,
        cancelled,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

#[tauri::command]
pub fn cancel_terminal_command(
    state: tauri::State<'_, crate::AppState>,
    run_id: String,
) -> Result<bool, String> {
    let flag = state
        .terminal_cancellations
        .lock()
        .map_err(|_| crate::messages::terminal::CANCEL_STATE_CORRUPTED.to_string())?
        .get(&run_id)
        .cloned();
    let Some(flag) = flag else {
        return Ok(false);
    };
    flag.store(true, Ordering::SeqCst);
    if let Ok(conn) = state.db.lock() {
        let _ = crate::audit::append_audit(
            &conn,
            None,
            "user",
            "terminal.cancel",
            Some("L2"),
            Some("requested"),
            Some(&serde_json::json!({"runId": run_id})),
        );
    }
    Ok(true)
}

fn spawn_background_command(request: TerminalRequest, id: String) -> Arc<BackgroundTerminalHandle> {
    let command = request.command.trim().to_string();
    let shell = request.shell.clone().unwrap_or_else(|| "powershell".into());
    let cwd = request
        .cwd
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default_cwd().to_string_lossy().into_owned());
    let cancel = Arc::new(AtomicBool::new(false));
    let snapshot = BackgroundTerminalTask {
        id,
        command,
        shell,
        cwd,
        status: "running".into(),
        exit_code: None,
        timed_out: false,
        cancelled: false,
        output: String::new(),
        output_truncated: false,
        error: None,
        started_at: Utc::now().to_rfc3339(),
        finished_at: None,
        duration_ms: None,
    };
    let handle = Arc::new(BackgroundTerminalHandle {
        snapshot: Mutex::new(snapshot),
        cancel: Arc::clone(&cancel),
    });
    let thread_handle = Arc::clone(&handle);
    std::thread::spawn(move || {
        let outcome = run_command_cancellable(request, Some(cancel.as_ref()));
        let mut snapshot = match thread_handle.snapshot.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        snapshot.finished_at = Some(Utc::now().to_rfc3339());
        match outcome {
            Ok(result) => {
                snapshot.exit_code = result.exit_code;
                snapshot.timed_out = result.timed_out;
                snapshot.cancelled = result.cancelled;
                snapshot.duration_ms = Some(result.duration_ms);
                snapshot.status = if result.cancelled {
                    "cancelled"
                } else if result.timed_out {
                    "timed_out"
                } else {
                    "completed"
                }
                .into();
                let (output, truncated) = cap_background_output(&result.output);
                snapshot.output = output;
                snapshot.output_truncated = truncated;
            }
            Err(error) => {
                snapshot.status = "failed".into();
                snapshot.error = Some(error);
            }
        }
    });
    handle
}

#[tauri::command]
pub fn run_terminal_command_background(
    state: tauri::State<'_, crate::AppState>,
    request: TerminalRequest,
) -> Result<BackgroundTerminalTask, String> {
    let enabled = {
        let conn = state
            .db
            .lock()
            .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
        crate::capabilities::capability_enabled(&conn, "terminal.exec")?
    };
    if !enabled {
        return Err(crate::messages::terminal::CAPABILITY_DISABLED.into());
    }
    if request.command.trim().is_empty() {
        return Err(crate::messages::terminal::COMMAND_EMPTY.into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let handle = spawn_background_command(request, id.clone());
    {
        let mut tasks = state
            .background_terminals
            .lock()
            .map_err(|_| crate::messages::terminal::BACKGROUND_STATE_CORRUPTED.to_string())?;
        tasks.insert(id.clone(), Arc::clone(&handle));
    }
    let snapshot = handle
        .snapshot
        .lock()
        .map_err(|_| crate::messages::terminal::BACKGROUND_STATE_CORRUPTED.to_string())?
        .clone();
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
        crate::audit::append_audit(
            &conn,
            None,
            "user",
            "terminal.background.start",
            Some("L2"),
            Some("allowed"),
            Some(&serde_json::json!({
                "id": id,
                "command": snapshot.command,
                "shell": snapshot.shell,
                "cwd": snapshot.cwd
            })),
        )?;
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn list_background_terminal_tasks(
    state: tauri::State<'_, crate::AppState>,
) -> Result<Vec<BackgroundTerminalTask>, String> {
    let handles: Vec<Arc<BackgroundTerminalHandle>> = {
        let tasks = state
            .background_terminals
            .lock()
            .map_err(|_| crate::messages::terminal::BACKGROUND_STATE_CORRUPTED.to_string())?;
        tasks.values().cloned().collect()
    };
    let mut snapshots = Vec::with_capacity(handles.len());
    for handle in handles {
        let snapshot = handle
            .snapshot
            .lock()
            .map_err(|_| crate::messages::terminal::BACKGROUND_STATE_CORRUPTED.to_string())?
            .clone();
        snapshots.push(snapshot);
    }
    snapshots.sort_by(|left, right| right.started_at.cmp(&left.started_at));
    Ok(snapshots)
}

#[tauri::command]
pub fn cancel_background_terminal_task(
    state: tauri::State<'_, crate::AppState>,
    id: String,
) -> Result<bool, String> {
    let handle = state
        .background_terminals
        .lock()
        .map_err(|_| crate::messages::terminal::BACKGROUND_STATE_CORRUPTED.to_string())?
        .get(&id)
        .cloned();
    let Some(handle) = handle else {
        return Ok(false);
    };
    {
        let snapshot = handle
            .snapshot
            .lock()
            .map_err(|_| crate::messages::terminal::BACKGROUND_STATE_CORRUPTED.to_string())?;
        if snapshot.status != "running" {
            return Ok(false);
        }
    }
    handle.cancel.store(true, Ordering::SeqCst);
    if let Ok(conn) = state.db.lock() {
        let _ = crate::audit::append_audit(
            &conn,
            None,
            "user",
            "terminal.background.cancel",
            Some("L2"),
            Some("requested"),
            Some(&serde_json::json!({"id": id})),
        );
    }
    Ok(true)
}

#[tauri::command]
pub fn clear_finished_background_terminal_tasks(
    state: tauri::State<'_, crate::AppState>,
) -> Result<usize, String> {
    let mut tasks = state
        .background_terminals
        .lock()
        .map_err(|_| crate::messages::terminal::BACKGROUND_STATE_CORRUPTED.to_string())?;
    let before = tasks.len();
    tasks.retain(|_, handle| {
        handle
            .snapshot
            .lock()
            .map(|snapshot| snapshot.status == "running")
            .unwrap_or(true)
    });
    Ok(before.saturating_sub(tasks.len()))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractiveTerminalInfo {
    pub session_id: String,
    pub shell: String,
    pub distro: Option<String>,
    pub cwd: String,
    pub pid: Option<u32>,
}

/// A long-lived shell attached to a real ConPTY. The interactive terminal tab
/// streams raw bytes between this process and xterm.js, so keystrokes, Tab
/// completion, history, Ctrl+C, full-screen programs and resizing all go
/// through the real OS shell rather than one command per line.
pub struct InteractiveTerminalSession {
    session_id: String,
    pid: Option<u32>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    master: Box<dyn MasterPty>,
}

impl InteractiveTerminalSession {
    fn terminate(mut self) {
        if let Some(pid) = self.pid {
            kill_process_tree(pid);
        }
        let _ = self.killer.kill();
        drop(self.master);
    }
}

fn append_terminal_audit(
    state: &tauri::State<'_, crate::AppState>,
    action: &str,
    detail: serde_json::Value,
) {
    if let Ok(conn) = state.db.lock() {
        let _ = crate::audit::append_audit(
            &conn,
            None,
            "user",
            action,
            Some("L2"),
            Some("allowed"),
            Some(&detail),
        );
    }
}

/// Start a real, long-lived shell for the interactive terminal tab. Any
/// previous interactive session is terminated first.
#[tauri::command]
pub fn start_interactive_terminal(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::AppState>,
    session_id: String,
    shell: Option<String>,
    distro: Option<String>,
    cwd: Option<String>,
) -> Result<InteractiveTerminalInfo, String> {
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
        if !crate::capabilities::capability_enabled(&conn, "terminal.exec")? {
            return Err(crate::messages::terminal::CAPABILITY_DISABLED.into());
        }
    }
    let shell = shell
        .unwrap_or_else(|| "powershell".into())
        .trim()
        .to_lowercase();
    if !matches!(shell.as_str(), "powershell" | "pwsh" | "cmd" | "wsl") {
        return Err(crate::messages::terminal::unsupported_shell(&shell));
    }
    let distro = distro
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty());
    if shell == "wsl" {
        crate::wsl::ensure_usable(distro.as_deref())?;
    }
    let program = resolve_shell_program(&shell).ok_or_else(|| {
        if shell == "wsl" {
            crate::messages::wsl::NOT_INSTALLED.to_string()
        } else {
            crate::messages::terminal::shell_program_not_found(&shell)
        }
    })?;
    let cwd = cwd
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_cwd);
    let linux_cwd = shell == "wsl" && cwd.to_string_lossy().starts_with('/');
    if !linux_cwd && !cwd.is_dir() {
        return Err(crate::messages::terminal::cwd_missing(cwd.display()));
    }
    if session_id.trim().is_empty() || session_id.chars().count() > 120 {
        return Err(crate::messages::terminal::INTERACTIVE_SESSION_ID_INVALID.into());
    }

    let previous = {
        let mut guard = state
            .interactive_terminal
            .lock()
            .map_err(|_| crate::messages::terminal::INTERACTIVE_STATE_CORRUPTED.to_string())?;
        guard.take()
    };
    if let Some(previous) = previous {
        previous.terminate();
    }

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 30,
            cols: 100,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(crate::messages::terminal::open_conpty_failed)?;
    let mut builder = CommandBuilder::new(&program);
    match shell.as_str() {
        "wsl" => {
            builder.env("WSL_UTF8", "1");
            if let Some(path) = crate::wsl::sanitized_path_env() {
                builder.env("PATH", path);
            }
            if let Some(name) = distro.as_deref() {
                builder.args(["-d", name]);
            }
            let cwd_text = cwd.to_string_lossy().into_owned();
            builder.args(["--cd", cwd_text.as_str(), "--", "bash", "-l"]);
            let process_dir = if cwd.is_dir() {
                cwd.clone()
            } else {
                default_cwd()
            };
            builder.cwd(&process_dir);
        }
        "cmd" => {
            builder.cwd(&cwd);
        }
        _ => {
            // A real PowerShell console: load the user's profile like the
            // system terminal does, only skip the logo banner.
            builder.args(["-NoLogo"]);
            builder.cwd(&cwd);
        }
    }
    builder.env("TERM", "xterm-256color");
    builder.env("COLORTERM", "truecolor");
    let mut child = pair
        .slave
        .spawn_command(builder)
        .map_err(crate::messages::terminal::start_process_failed)?;
    drop(pair.slave);
    let pid = child.process_id();
    let killer = child.clone_killer();
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(crate::messages::terminal::connect_output_failed)?;
    let writer = Arc::new(Mutex::new(
        pair.master
            .take_writer()
            .map_err(crate::messages::terminal::connect_input_failed)?,
    ));
    let session = InteractiveTerminalSession {
        session_id: session_id.clone(),
        pid,
        writer,
        killer,
        master: pair.master,
    };
    {
        let mut guard = state
            .interactive_terminal
            .lock()
            .map_err(|_| crate::messages::terminal::INTERACTIVE_STATE_CORRUPTED.to_string())?;
        *guard = Some(session);
    }

    let reader_app = app.clone();
    let reader_session_id = session_id.clone();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let _ = reader_app.emit(
                        "interactive-terminal-event",
                        serde_json::json!({
                            "sessionId": reader_session_id,
                            "kind": "output",
                            "data": &buffer[..count]
                        }),
                    );
                }
            }
        }
    });
    let wait_app = app;
    let wait_session_id = session_id.clone();
    std::thread::spawn(move || {
        let status = child.wait();
        let exit_code = status.ok().map(|status| status.exit_code() as i32);
        let _ = wait_app.emit(
            "interactive-terminal-event",
            serde_json::json!({
                "sessionId": wait_session_id,
                "kind": "exit",
                "exitCode": exit_code
            }),
        );
    });

    append_terminal_audit(
        &state,
        "terminal.interactive.start",
        serde_json::json!({
            "sessionId": session_id,
            "shell": shell,
            "distro": distro,
            "cwd": cwd.to_string_lossy(),
            "pid": pid
        }),
    );
    Ok(InteractiveTerminalInfo {
        session_id,
        shell,
        distro,
        cwd: cwd.to_string_lossy().into_owned(),
        pid,
    })
}

#[tauri::command]
pub fn write_interactive_terminal(
    state: tauri::State<'_, crate::AppState>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    let writer = {
        let guard = state
            .interactive_terminal
            .lock()
            .map_err(|_| crate::messages::terminal::INTERACTIVE_STATE_CORRUPTED.to_string())?;
        let session = guard
            .as_ref()
            .filter(|session| session.session_id == session_id)
            .ok_or_else(|| crate::messages::terminal::INTERACTIVE_NOT_RUNNING.to_string())?;
        Arc::clone(&session.writer)
    };
    let mut writer = writer
        .lock()
        .map_err(|_| crate::messages::terminal::INTERACTIVE_INPUT_CORRUPTED.to_string())?;
    writer
        .write_all(data.as_bytes())
        .map_err(crate::messages::terminal::interactive_write_failed)?;
    writer
        .flush()
        .map_err(crate::messages::terminal::interactive_flush_failed)
}

#[tauri::command]
pub fn resize_interactive_terminal(
    state: tauri::State<'_, crate::AppState>,
    session_id: String,
    rows: u16,
    cols: u16,
) -> Result<(), String> {
    let guard = state
        .interactive_terminal
        .lock()
        .map_err(|_| crate::messages::terminal::INTERACTIVE_STATE_CORRUPTED.to_string())?;
    let session = guard
        .as_ref()
        .filter(|session| session.session_id == session_id)
        .ok_or_else(|| crate::messages::terminal::INTERACTIVE_NOT_RUNNING.to_string())?;
    session
        .master
        .resize(PtySize {
            rows: rows.clamp(4, 300),
            cols: cols.clamp(10, 1000),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(crate::messages::terminal::interactive_resize_failed)
}

#[tauri::command]
pub fn close_interactive_terminal(
    state: tauri::State<'_, crate::AppState>,
    session_id: Option<String>,
) -> Result<bool, String> {
    let mut guard = state
        .interactive_terminal
        .lock()
        .map_err(|_| crate::messages::terminal::INTERACTIVE_STATE_CORRUPTED.to_string())?;
    let should_close = guard.as_ref().is_some_and(|session| {
        session_id
            .as_deref()
            .is_none_or(|wanted| session.session_id == wanted)
    });
    if !should_close {
        return Ok(false);
    }
    let Some(session) = guard.take() else {
        return Ok(false);
    };
    let closed_session_id = session.session_id.clone();
    drop(guard);
    session.terminate();
    append_terminal_audit(
        &state,
        "terminal.interactive.close",
        serde_json::json!({"sessionId": closed_session_id}),
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_powershell_through_conpty() {
        let result = run_command_cancellable(
            TerminalRequest {
                command: "Write-Output 'hello-from-pty'".into(),
                shell: Some("powershell".into()),
                distro: None,
                cwd: None,
                timeout_ms: Some(20_000),
            },
            None,
        )
        .unwrap();
        assert!(
            !result.timed_out,
            "timed out after {} ms; output: {:?}",
            result.duration_ms, result.output
        );
        assert_eq!(result.exit_code, Some(0), "output: {:?}", result.output);
        assert!(
            result.output.contains("hello-from-pty"),
            "output: {:?}",
            result.output
        );
    }

    #[test]
    fn run_command_streams_output_chunks_while_running() {
        let chunks = Arc::new(Mutex::new(Vec::<String>::new()));
        let chunks_for_callback = Arc::clone(&chunks);
        let callback: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |chunk: &str| {
            chunks_for_callback
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(chunk.to_string());
        });
        let result = run_command_cancellable_with_output(
            TerminalRequest {
                command: "Write-Output 'stream-hello'; Start-Sleep -Milliseconds 150; Write-Output 'stream-world'".into(),
                shell: Some("powershell".into()),
                distro: None,
                cwd: None,
                timeout_ms: Some(20_000),
            },
            None,
            Some(callback),
        )
        .unwrap();
        assert_eq!(result.exit_code, Some(0), "output: {:?}", result.output);
        let collected = chunks.lock().unwrap_or_else(|e| e.into_inner()).join("");
        assert!(
            collected.contains("stream-hello"),
            "streamed: {collected:?}"
        );
        assert!(
            collected.contains("stream-world"),
            "streamed: {collected:?}"
        );
    }

    #[test]
    fn refuses_unknown_shell() {
        let error = run_command_cancellable(
            TerminalRequest {
                command: "echo hi".into(),
                shell: Some("definitely-not-a-shell".into()),
                distro: None,
                cwd: None,
                timeout_ms: Some(1_000),
            },
            None,
        )
        .unwrap_err();
        assert!(error.contains("不支持的终端类型"));
    }

    #[test]
    fn runs_cmd_through_conpty() {
        let result = run_command_cancellable(
            TerminalRequest {
                command: "echo hello-from-cmd".into(),
                shell: Some("cmd".into()),
                distro: None,
                cwd: None,
                timeout_ms: Some(20_000),
            },
            None,
        )
        .unwrap();
        assert!(!result.timed_out, "output: {:?}", result.output);
        assert_eq!(result.exit_code, Some(0), "output: {:?}", result.output);
        assert!(
            result.output.contains("hello-from-cmd"),
            "output: {:?}",
            result.output
        );
    }

    #[test]
    fn runs_wsl_distro_command_through_conpty() {
        let status = crate::wsl::status();
        if !status.available || status.distros.is_empty() {
            eprintln!("skipping: no WSL distribution installed");
            return;
        }
        let result = run_command_cancellable(
            TerminalRequest {
                command: "echo hello-from-wsl\necho second-line; exit 4".into(),
                shell: Some("wsl".into()),
                distro: None,
                cwd: None,
                timeout_ms: Some(60_000),
            },
            None,
        )
        .unwrap();
        assert_eq!(result.exit_code, Some(4), "output: {:?}", result.output);
        assert!(
            result.output.contains("hello-from-wsl"),
            "output: {:?}",
            result.output
        );
        assert!(
            result.output.contains("second-line"),
            "output: {:?}",
            result.output
        );
        assert!(
            !result.output.contains("Failed to translate"),
            "output: {:?}",
            result.output
        );
    }

    #[test]
    fn cancels_running_powershell_and_returns_quickly() {
        let flag = Arc::new(AtomicBool::new(false));
        let setter = {
            let flag = Arc::clone(&flag);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                flag.store(true, Ordering::SeqCst);
            })
        };
        let started = Instant::now();
        let result = run_command_cancellable(
            TerminalRequest {
                command: "Start-Sleep -Seconds 20".into(),
                shell: Some("powershell".into()),
                distro: None,
                cwd: None,
                timeout_ms: Some(30_000),
            },
            Some(flag.as_ref()),
        )
        .unwrap();
        setter.join().unwrap();
        assert!(result.cancelled, "output: {:?}", result.output);
        assert!(!result.timed_out);
        assert!(result.exit_code.is_none());
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "cancel took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn already_cancelled_flag_does_not_start_a_process() {
        let flag = AtomicBool::new(true);
        let result = run_command_cancellable(
            TerminalRequest {
                command: "Write-Output 'must-not-run'".into(),
                shell: Some("powershell".into()),
                distro: None,
                cwd: None,
                timeout_ms: Some(20_000),
            },
            Some(&flag),
        )
        .unwrap();
        assert!(result.cancelled);
        assert!(!result.timed_out);
        assert!(result.output.is_empty());
        assert_eq!(result.duration_ms, 0);
    }

    fn wait_for_background(
        handle: &Arc<BackgroundTerminalHandle>,
        timeout: Duration,
    ) -> BackgroundTerminalTask {
        let started = Instant::now();
        loop {
            let snapshot = handle
                .snapshot
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            if snapshot.status != "running" {
                return snapshot;
            }
            assert!(
                started.elapsed() < timeout,
                "background task stayed running for {:?}",
                started.elapsed()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn background_command_completes_and_exposes_output() {
        let handle = spawn_background_command(
            TerminalRequest {
                command: "Write-Output 'background-complete'".into(),
                shell: Some("powershell".into()),
                distro: None,
                cwd: None,
                timeout_ms: Some(20_000),
            },
            "background-complete-test".into(),
        );
        let snapshot = wait_for_background(&handle, Duration::from_secs(20));
        assert_eq!(
            snapshot.status, "completed",
            "output: {:?}",
            snapshot.output
        );
        assert_eq!(snapshot.exit_code, Some(0));
        assert!(!snapshot.cancelled);
        assert!(snapshot.output.contains("background-complete"));
        assert!(snapshot.finished_at.is_some());
        assert!(snapshot.duration_ms.is_some());
    }

    #[test]
    fn background_command_can_be_cancelled_with_its_process_tree() {
        let handle = spawn_background_command(
            TerminalRequest {
                command: "Start-Sleep -Seconds 20".into(),
                shell: Some("powershell".into()),
                distro: None,
                cwd: None,
                timeout_ms: Some(30_000),
            },
            "background-cancel-test".into(),
        );
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(
            handle
                .snapshot
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .status,
            "running"
        );
        handle.cancel.store(true, Ordering::SeqCst);
        let snapshot = wait_for_background(&handle, Duration::from_secs(5));
        assert_eq!(
            snapshot.status, "cancelled",
            "output: {:?}",
            snapshot.output
        );
        assert!(snapshot.cancelled);
        assert!(snapshot.exit_code.is_none());
        assert!(
            snapshot
                .duration_ms
                .is_some_and(|duration| duration < 5_000)
        );
    }
}
