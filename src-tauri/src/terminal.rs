use chrono::Utc;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use tauri::Emitter;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalRequest {
    pub command: String,
    /// "powershell" (Windows PowerShell), "pwsh" (PowerShell 7) or "cmd".
    pub shell: Option<String>,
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

#[derive(Debug, Clone, Copy, Default)]
struct SessionStatus {
    running: bool,
    exit_code: Option<i32>,
    timed_out: bool,
    cancelled: bool,
}

struct TerminalSession {
    command: String,
    shell: String,
    cwd: String,
    input_tx: Mutex<Option<mpsc::Sender<Vec<u8>>>>,
    output: Arc<Mutex<Vec<u8>>>,
    status: Arc<Mutex<SessionStatus>>,
    cancel: Arc<AtomicBool>,
    started: Instant,
}

impl TerminalSession {
    fn write_input(&self, data: &[u8]) -> Result<(), String> {
        let sender = self
            .input_tx
            .lock()
            .map_err(|_| "终端会话输入状态已损坏".to_string())?
            .clone()
            .ok_or_else(|| "终端会话已结束".to_string())?;
        sender
            .send(data.to_vec())
            .map_err(|_| "终端会话已结束".to_string())
    }
}

pub struct TerminalSessionManager {
    next_id: AtomicI32,
    sessions: Mutex<HashMap<i32, Arc<TerminalSession>>>,
}

impl Default for TerminalSessionManager {
    fn default() -> Self {
        Self {
            next_id: AtomicI32::new(1),
            sessions: Mutex::new(HashMap::new()),
        }
    }
}

impl Drop for TerminalSessionManager {
    fn drop(&mut self) {
        self.kill_all();
    }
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
    (format!("……前 {omitted} 个字符已省略\n{tail}"), true)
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
        _ => None,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellInfo {
    pub id: String,
    pub label: String,
    pub available: bool,
}

#[tauri::command]
pub fn list_shells() -> Vec<ShellInfo> {
    [
        ("powershell", "Windows PowerShell"),
        ("pwsh", "PowerShell 7"),
        ("cmd", "cmd"),
    ]
    .into_iter()
    .map(|(id, label)| ShellInfo {
        id: id.into(),
        label: label.into(),
        available: resolve_shell_program(id).is_some(),
    })
    .collect()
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
        return Err("命令不能为空".into());
    }

    let shell = request
        .shell
        .unwrap_or_else(|| "powershell".into())
        .to_lowercase();
    if shell == "wsl" || shell == "bash" {
        return Err("WSL 终端在 v1.x 小版本中加入，当前版本未启用".into());
    }
    if !matches!(shell.as_str(), "powershell" | "pwsh" | "cmd") {
        return Err(format!("不支持的终端类型：{shell}"));
    }
    let program = resolve_shell_program(&shell)
        .ok_or_else(|| format!("找不到终端程序：{shell}（当前系统未安装或不在 PATH）"))?;

    let cwd = request
        .cwd
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_cwd);
    if !cwd.is_dir() {
        return Err(format!("工作目录不存在：{}", cwd.display()));
    }

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 40,
            cols: 160,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("打开 ConPTY 失败：{e}"))?;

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
        _ => {
            let mut b = CommandBuilder::new(&program);
            b.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]);
            b.arg(command);
            b
        }
    };
    builder.cwd(&cwd);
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
        .map_err(|e| format!("启动终端进程失败：{e}"))?;
    drop(pair.slave);

    let mut killer = child.clone_killer();
    let pid = child.process_id();
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("连接终端输出失败：{e}"))?;
    let writer = pair
        .master
        .take_writer()
        .map_err(|e| format!("连接终端输入失败：{e}"))?;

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
                return Err(format!("等待终端进程失败：{e}"));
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

fn cap_session_output(output: String, max_chars: usize) -> (String, bool) {
    let total = output.chars().count();
    if total <= max_chars {
        return (output, false);
    }
    let mut capped: String = output.chars().take(max_chars).collect();
    capped.push('…');
    (capped, true)
}

impl TerminalSessionManager {
    fn cleanup_finished_sessions(&self) {
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.retain(|_, session| {
                session
                    .status
                    .lock()
                    .map(|status| status.running)
                    .unwrap_or(false)
            });
        }
    }

    pub fn kill_all(&self) {
        if let Ok(mut sessions) = self.sessions.lock() {
            for session in sessions.values() {
                session.cancel.store(true, Ordering::SeqCst);
            }
            sessions.clear();
        }
    }

    pub fn session_meta(&self, session_id: i32) -> Option<(String, String, String)> {
        let sessions = self.sessions.lock().ok()?;
        let session = sessions.get(&session_id)?;
        Some((
            session.command.clone(),
            session.shell.clone(),
            session.cwd.clone(),
        ))
    }

    fn wait_session(
        session: &TerminalSession,
        offset: usize,
        yield_time_ms: u64,
        on_output: Option<&TerminalOutputCallback>,
    ) -> (String, SessionStatus) {
        let deadline = Instant::now() + Duration::from_millis(yield_time_ms.clamp(250, 30_000));
        let mut emitted = offset;
        loop {
            let (text, next_offset, status) = {
                let data = session.output.lock().unwrap_or_else(|e| e.into_inner());
                let next_offset = data.len();
                let text = if next_offset > emitted {
                    String::from_utf8_lossy(&data[emitted..next_offset]).into_owned()
                } else {
                    String::new()
                };
                let status = *session.status.lock().unwrap_or_else(|e| e.into_inner());
                (text, next_offset, status)
            };
            if !text.is_empty() {
                if let Some(callback) = on_output {
                    callback(&text);
                }
                emitted = next_offset;
            }
            if !status.running || Instant::now() >= deadline {
                let data = session.output.lock().unwrap_or_else(|e| e.into_inner());
                let text = if data.len() > offset {
                    String::from_utf8_lossy(&data[offset..]).into_owned()
                } else {
                    String::new()
                };
                return (text, status);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    pub fn exec_command(
        &self,
        request: TerminalRequest,
        yield_time_ms: u64,
        max_output_chars: usize,
        on_output: Option<TerminalOutputCallback>,
    ) -> Result<TerminalSessionOutcome, String> {
        let command = request.command.trim().to_string();
        if command.is_empty() {
            return Err("命令不能为空".into());
        }
        let shell = request
            .shell
            .unwrap_or_else(|| "powershell".into())
            .to_lowercase();
        if shell == "wsl" || shell == "bash" {
            return Err("WSL 终端在 v1.x 小版本中加入，当前版本未启用".into());
        }
        if !matches!(shell.as_str(), "powershell" | "pwsh" | "cmd") {
            return Err(format!("不支持的终端类型：{shell}"));
        }
        let program = resolve_shell_program(&shell)
            .ok_or_else(|| format!("找不到终端程序：{shell}（当前系统未安装或不在 PATH）"))?;
        let cwd = request
            .cwd
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_cwd);
        if !cwd.is_dir() {
            return Err(format!("工作目录不存在：{}", cwd.display()));
        }
        self.cleanup_finished_sessions();
        if self
            .sessions
            .lock()
            .map(|sessions| sessions.len() >= 64)
            .unwrap_or(false)
        {
            return Err("终端会话过多（最多 64 个），请先等待或关闭已有会话".into());
        }

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 40,
                cols: 160,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("打开 ConPTY 失败：{e}"))?;
        let mut builder = match shell.as_str() {
            "cmd" => {
                let mut b = CommandBuilder::new(&program);
                b.args(["/D", "/S", "/C"]);
                b.arg(&command);
                b
            }
            "pwsh" => {
                let mut b = CommandBuilder::new(&program);
                b.args(["-NoLogo", "-NoProfile", "-Command"]);
                b.arg(&command);
                b
            }
            _ => {
                let mut b = CommandBuilder::new(&program);
                b.args(["-NoLogo", "-NoProfile", "-Command"]);
                b.arg(&command);
                b
            }
        };
        builder.cwd(&cwd);
        builder.env("TERM", "xterm-256color");
        let mut child = pair
            .slave
            .spawn_command(builder)
            .map_err(|e| format!("启动终端进程失败：{e}"))?;
        drop(pair.slave);
        let mut killer = child.clone_killer();
        let pid = child.process_id();
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("连接终端输出失败：{e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("连接终端输入失败：{e}"))?;
        let master = pair.master;

        let output = Arc::new(Mutex::new(Vec::<u8>::new()));
        let status = Arc::new(Mutex::new(SessionStatus {
            running: true,
            ..Default::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let (input_tx, input_rx) = mpsc::channel::<Vec<u8>>();
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let cwd_display = cwd.to_string_lossy().into_owned();
        let session = Arc::new(TerminalSession {
            command: command.clone(),
            shell: shell.clone(),
            cwd: cwd_display.clone(),
            input_tx: Mutex::new(Some(input_tx.clone())),
            output: Arc::clone(&output),
            status: Arc::clone(&status),
            cancel: Arc::clone(&cancel),
            started: Instant::now(),
        });

        let reader_output = Arc::clone(&output);
        let reader_input = input_tx.clone();
        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            let mut handled_cursor_queries = 0usize;
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut data = reader_output.lock().unwrap_or_else(|e| e.into_inner());
                        data.extend_from_slice(&chunk[..n]);
                        let query_count = data.windows(4).filter(|w| *w == b"\x1b[6n").count();
                        if query_count > handled_cursor_queries {
                            for _ in handled_cursor_queries..query_count {
                                let _ = reader_input.send(b"\x1b[1;1R".to_vec());
                            }
                            handled_cursor_queries = query_count;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        std::thread::spawn(move || {
            let mut writer = writer;
            for data in input_rx {
                if writer.write_all(&data).is_err() {
                    break;
                }
                let _ = writer.flush();
            }
        });
        let session_status = Arc::clone(&status);
        let session_cancel = Arc::clone(&cancel);
        let started = session.started;
        let timeout =
            Duration::from_millis(request.timeout_ms.unwrap_or(300_000).clamp(1_000, 600_000));
        std::thread::spawn(move || {
            let _master = master;
            loop {
                if session_cancel.load(Ordering::SeqCst) {
                    if let Some(pid) = pid {
                        kill_process_tree(pid);
                    }
                    let _ = killer.kill();
                    let _ = child.wait();
                    let mut current = session_status.lock().unwrap_or_else(|e| e.into_inner());
                    current.running = false;
                    current.cancelled = true;
                    break;
                }
                match child.try_wait() {
                    Ok(Some(exit)) => {
                        let mut current = session_status.lock().unwrap_or_else(|e| e.into_inner());
                        current.running = false;
                        current.exit_code = Some(exit.exit_code() as i32);
                        break;
                    }
                    Ok(None) => {}
                    Err(_) => {
                        let mut current = session_status.lock().unwrap_or_else(|e| e.into_inner());
                        current.running = false;
                        current.exit_code = Some(1);
                        break;
                    }
                }
                if started.elapsed() >= timeout {
                    if let Some(pid) = pid {
                        kill_process_tree(pid);
                    }
                    let _ = killer.kill();
                    let _ = child.wait();
                    let mut current = session_status.lock().unwrap_or_else(|e| e.into_inner());
                    current.running = false;
                    current.timed_out = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        });

        let (initial_output, initial_status) =
            Self::wait_session(&session, 0, yield_time_ms, on_output.as_ref());
        let running = initial_status.running;
        if running && let Ok(mut sessions) = self.sessions.lock() {
            sessions.insert(id, Arc::clone(&session));
        }
        let (capped, truncated) = cap_session_output(initial_output, max_output_chars);
        Ok(TerminalSessionOutcome {
            session_id: if running { Some(id) } else { None },
            command,
            shell,
            cwd: cwd_display,
            output: capped,
            output_truncated: truncated,
            running,
            exit_code: initial_status.exit_code,
            timed_out: initial_status.timed_out,
            cancelled: initial_status.cancelled,
            duration_ms: session.started.elapsed().as_millis() as u64,
        })
    }

    pub fn write_stdin(
        &self,
        session_id: i32,
        chars: &str,
        yield_time_ms: u64,
        max_output_chars: usize,
        on_output: Option<TerminalOutputCallback>,
    ) -> Result<TerminalSessionOutcome, String> {
        let session = {
            let sessions = self
                .sessions
                .lock()
                .map_err(|_| "终端会话状态已损坏".to_string())?;
            sessions
                .get(&session_id)
                .cloned()
                .ok_or_else(|| "终端会话不存在或已结束".to_string())?
        };
        let offset = session
            .output
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len();
        if !chars.is_empty() {
            let _ = session.write_input(chars.as_bytes());
        }
        let (output, status) =
            Self::wait_session(&session, offset, yield_time_ms, on_output.as_ref());
        let running = status.running;
        if !running && let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(&session_id);
        }
        let (capped, truncated) = cap_session_output(output, max_output_chars);
        Ok(TerminalSessionOutcome {
            session_id: Some(session_id),
            command: session.command.clone(),
            shell: session.shell.clone(),
            cwd: session.cwd.clone(),
            output: capped,
            output_truncated: truncated,
            running,
            exit_code: status.exit_code,
            timed_out: status.timed_out,
            cancelled: status.cancelled,
            duration_ms: session.started.elapsed().as_millis() as u64,
        })
    }
}

#[tauri::command]
pub async fn run_terminal_command(
    state: tauri::State<'_, crate::AppState>,
    request: TerminalRequest,
    run_id: Option<String>,
) -> Result<TerminalResult, String> {
    let enabled = {
        let conn = state
            .db
            .lock()
            .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())?;
        crate::capabilities::capability_enabled(&conn, "terminal.exec")?
    };
    if !enabled {
        return Err("终端执行能力已在能力中心停用".into());
    }
    let mut detail = serde_json::json!({
        "command": request.command.chars().take(2000).collect::<String>(),
        "shell": request.shell.clone().unwrap_or_else(|| "powershell".into()),
        "cwd": request.cwd.clone()
    });
    let run_id = run_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let cancel = Arc::new(AtomicBool::new(false));
    state
        .terminal_cancellations
        .lock()
        .map_err(|_| "终端取消状态已损坏".to_string())?
        .insert(run_id.clone(), Arc::clone(&cancel));
    let cancel_for_task = Arc::clone(&cancel);
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        run_command_cancellable(request, Some(cancel_for_task.as_ref()))
    })
    .await
    .map_err(|error| format!("终端任务执行失败：{error}"))?;
    if let Ok(mut map) = state.terminal_cancellations.lock()
        && map
            .get(&run_id)
            .is_some_and(|current| Arc::ptr_eq(current, &cancel))
    {
        map.remove(&run_id);
    }
    let result = outcome?;
    detail["exitCode"] = serde_json::json!(result.exit_code);
    detail["timedOut"] = serde_json::json!(result.timed_out);
    detail["cancelled"] = serde_json::json!(result.cancelled);
    detail["durationMs"] = serde_json::json!(result.duration_ms);
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())?;
        crate::audit::append_audit(
            &conn,
            None,
            "user",
            "terminal.exec",
            Some("L2"),
            Some("allowed"),
            Some(&detail),
        )?;
    }
    Ok(result)
}

#[tauri::command]
pub fn cancel_terminal_command(
    state: tauri::State<'_, crate::AppState>,
    run_id: String,
) -> Result<bool, String> {
    let flag = state
        .terminal_cancellations
        .lock()
        .map_err(|_| "终端取消状态已损坏".to_string())?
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
            .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())?;
        crate::capabilities::capability_enabled(&conn, "terminal.exec")?
    };
    if !enabled {
        return Err("终端执行能力已在能力中心停用".into());
    }
    if request.command.trim().is_empty() {
        return Err("命令不能为空".into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let handle = spawn_background_command(request, id.clone());
    {
        let mut tasks = state
            .background_terminals
            .lock()
            .map_err(|_| "后台任务状态已损坏".to_string())?;
        tasks.insert(id.clone(), Arc::clone(&handle));
    }
    let snapshot = handle
        .snapshot
        .lock()
        .map_err(|_| "后台任务状态已损坏".to_string())?
        .clone();
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())?;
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
            .map_err(|_| "后台任务状态已损坏".to_string())?;
        tasks.values().cloned().collect()
    };
    let mut snapshots = Vec::with_capacity(handles.len());
    for handle in handles {
        let snapshot = handle
            .snapshot
            .lock()
            .map_err(|_| "后台任务状态已损坏".to_string())?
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
        .map_err(|_| "后台任务状态已损坏".to_string())?
        .get(&id)
        .cloned();
    let Some(handle) = handle else {
        return Ok(false);
    };
    {
        let snapshot = handle
            .snapshot
            .lock()
            .map_err(|_| "后台任务状态已损坏".to_string())?;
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
        .map_err(|_| "后台任务状态已损坏".to_string())?;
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
    pub cwd: String,
    pub pid: Option<u32>,
}

/// A long-lived ConPTY-backed shell, kept alongside the existing one-shot
/// command runner so both modes reuse the same OS terminal primitive.
pub struct InteractiveTerminalSession {
    session_id: String,
    pub shell: String,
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

#[tauri::command]
pub fn start_interactive_terminal(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::AppState>,
    session_id: String,
    shell: Option<String>,
    cwd: Option<String>,
) -> Result<InteractiveTerminalInfo, String> {
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())?;
        if !crate::capabilities::capability_enabled(&conn, "terminal.exec")? {
            return Err("终端执行能力已在能力中心停用".into());
        }
    }
    let shell = shell
        .unwrap_or_else(|| "powershell".into())
        .trim()
        .to_lowercase();
    if !matches!(shell.as_str(), "powershell" | "pwsh" | "cmd") {
        return Err(format!("不支持的终端类型：{shell}"));
    }
    let program = resolve_shell_program(&shell)
        .ok_or_else(|| format!("找不到终端程序：{shell}（当前系统未安装或不在 PATH）"))?;
    let cwd = cwd
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_cwd);
    if !cwd.is_dir() {
        return Err(format!("工作目录不存在：{}", cwd.display()));
    }
    if session_id.trim().is_empty() || session_id.chars().count() > 120 {
        return Err("终端会话 ID 无效".into());
    }

    let previous = {
        let mut guard = state
            .interactive_terminal
            .lock()
            .map_err(|_| "交互式终端状态已损坏".to_string())?;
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
        .map_err(|e| format!("打开 ConPTY 失败：{e}"))?;
    let mut builder = CommandBuilder::new(&program);
    if shell != "cmd" {
        builder.args(["-NoLogo", "-NoProfile"]);
    }
    builder.cwd(&cwd);
    builder.env("TERM", "xterm-256color");
    builder.env("COLORTERM", "truecolor");
    let mut child = pair
        .slave
        .spawn_command(builder)
        .map_err(|e| format!("启动终端进程失败：{e}"))?;
    drop(pair.slave);
    let pid = child.process_id();
    let killer = child.clone_killer();
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("连接终端输出失败：{e}"))?;
    let writer = Arc::new(Mutex::new(
        pair.master
            .take_writer()
            .map_err(|e| format!("连接终端输入失败：{e}"))?,
    ));
    let session = InteractiveTerminalSession {
        session_id: session_id.clone(),
        shell: shell.clone(),
        pid,
        writer,
        killer,
        master: pair.master,
    };
    {
        let mut guard = state
            .interactive_terminal
            .lock()
            .map_err(|_| "交互式终端状态已损坏".to_string())?;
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
            "cwd": cwd.to_string_lossy(),
            "pid": pid
        }),
    );
    Ok(InteractiveTerminalInfo {
        session_id,
        shell,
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
            .map_err(|_| "交互式终端状态已损坏".to_string())?;
        let session = guard
            .as_ref()
            .filter(|session| session.session_id == session_id)
            .ok_or_else(|| "交互式终端未运行".to_string())?;
        Arc::clone(&session.writer)
    };
    let mut writer = writer
        .lock()
        .map_err(|_| "终端输入状态已损坏".to_string())?;
    writer
        .write_all(data.as_bytes())
        .map_err(|e| format!("写入终端失败：{e}"))?;
    writer.flush().map_err(|e| format!("刷新终端输入失败：{e}"))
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
        .map_err(|_| "交互式终端状态已损坏".to_string())?;
    let session = guard
        .as_ref()
        .filter(|session| session.session_id == session_id)
        .ok_or_else(|| "交互式终端未运行".to_string())?;
    session
        .master
        .resize(PtySize {
            rows: rows.clamp(4, 300),
            cols: cols.clamp(10, 1000),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("调整终端大小失败：{e}"))
}

#[tauri::command]
pub fn close_interactive_terminal(
    state: tauri::State<'_, crate::AppState>,
    session_id: Option<String>,
) -> Result<bool, String> {
    let mut guard = state
        .interactive_terminal
        .lock()
        .map_err(|_| "交互式终端状态已损坏".to_string())?;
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
    fn persistent_session_returns_id_and_write_stdin_collects_final_output() {
        let manager = TerminalSessionManager::default();
        let outcome = manager
            .exec_command(
                TerminalRequest {
                    command: "Start-Sleep -Milliseconds 700; Write-Output 'session-done'".into(),
                    shell: Some("powershell".into()),
                    cwd: None,
                    timeout_ms: Some(20_000),
                },
                250,
                10_000,
                None,
            )
            .unwrap();
        assert!(outcome.running, "session should still be running");
        let session_id = outcome
            .session_id
            .expect("running command should have a session id");
        let final_outcome = manager
            .write_stdin(session_id, "", 10_000, 10_000, None)
            .unwrap();
        assert!(!final_outcome.running);
        assert_eq!(final_outcome.exit_code, Some(0));
        assert!(
            final_outcome.output.contains("session-done"),
            "output: {:?}",
            final_outcome.output
        );
    }

    #[test]
    fn quick_exec_command_finishes_without_a_session_id() {
        let manager = TerminalSessionManager::default();
        let outcome = manager
            .exec_command(
                TerminalRequest {
                    command: "Write-Output 'quick-done'".into(),
                    shell: Some("powershell".into()),
                    cwd: None,
                    timeout_ms: Some(20_000),
                },
                10_000,
                10_000,
                None,
            )
            .unwrap();
        assert!(!outcome.running);
        assert_eq!(outcome.session_id, None);
        assert_eq!(outcome.exit_code, Some(0));
        assert!(
            outcome.output.contains("quick-done"),
            "output: {:?}",
            outcome.output
        );
    }

    #[test]
    fn refuses_unknown_shell() {
        let error = run_command_cancellable(
            TerminalRequest {
                command: "echo hi".into(),
                shell: Some("definitely-not-a-shell".into()),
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
