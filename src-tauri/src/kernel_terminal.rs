//! Kernel terminal: the execution core of the application.
//!
//! Every conversation owns one terminal session per shell (PowerShell, or a
//! WSL distribution). Commands the model or the user run are executed inside
//! that session, so the working directory carries over from one command to the
//! next within the same conversation, while different conversations stay
//! isolated from each other.
//!
//! Each session keeps one long-lived PowerShell or bash driver process (started
//! once, then reused) attached to its stdin/stdout pipes. Commands are sent to
//! the driver as base64 lines and executed in its runspace; the driver prints
//! begin/end markers around the output and the end marker carries the exit
//! code and working directory. This keeps a command turn-around in the
//! millisecond range instead of paying a PowerShell process start per command.

use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// How long an idle conversation session is kept before it is forgotten.
const IDLE_RECLAIM: Duration = Duration::from_secs(30 * 60);
/// Poll interval while a command is running.
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Largest amount of raw output kept for one command.
const MAX_RAW_OUTPUT_BYTES: usize = 2 * 1024 * 1024;
/// Hard ceiling for one command even when the caller asks for more.
const MAX_TIMEOUT_MS: u64 = 3_600_000;
/// Prefix of the command lines written to a driver process stdin.
const SHELL_CMD_PREFIX: &str = "__POLARIS_CMD__ ";

/// Callback receiving raw output chunks as a command produces them.
pub type KernelOutputCallback = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Debug, Clone)]
pub struct KernelExecRequest {
    pub conversation_id: String,
    pub command: String,
    /// "powershell" (default) or "wsl".
    pub shell: Option<String>,
    /// WSL distribution name; only used with shell "wsl" (None = default).
    pub distro: Option<String>,
    /// Directory this command starts in. When omitted the conversation's
    /// current directory is used.
    pub cwd: Option<String>,
    /// Limit for one command. Reaching it cancels the command.
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct KernelExecResult {
    /// Output of this command.
    pub output: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub duration_ms: u64,
    /// Directory the session is in after the command ran.
    pub cwd: String,
}

/// A command started through exec_command that may still be running.
#[derive(Debug, Clone)]
pub struct KernelCommandRequest {
    pub conversation_id: String,
    pub command: String,
    /// "powershell" (default) or "wsl".
    pub shell: Option<String>,
    /// WSL distribution name; only used with shell "wsl" (None = default).
    pub distro: Option<String>,
    /// Directory this command starts in. When omitted the conversation's
    /// current directory is used.
    pub cwd: Option<String>,
    pub timeout_ms: Option<u64>,
    pub yield_time_ms: u64,
    pub max_output_chars: usize,
}

#[derive(Debug, Clone, Copy, Default)]
struct CommandStatus {
    running: bool,
    exit_code: Option<i32>,
    timed_out: bool,
    cancelled: bool,
}

fn default_cwd() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The kernel executes PowerShell for the default shell and WSL through
/// wsl.exe. Other shell ids keep behaving like PowerShell.
fn normalized_shell(shell: Option<&str>) -> String {
    match shell
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("wsl") => "wsl".to_string(),
        _ => "powershell".to_string(),
    }
}

fn normalized_distro(distro: Option<&str>) -> Option<String> {
    distro
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// Sessions are kept per conversation, shell and WSL distribution so that
/// PowerShell and WSL terminals each remember their own working directory.
fn session_key(conversation_id: &str, shell: &str, distro: Option<&str>) -> String {
    if shell == "wsl" {
        format!("{conversation_id}::wsl::{}", distro.unwrap_or_default())
    } else {
        conversation_id.to_string()
    }
}

/// Whether a directory may become the session directory for this shell. A WSL
/// session lives in the Linux filesystem, so a Linux absolute path is valid
/// even though it does not exist on Windows.
fn usable_session_dir(shell: &str, dir: &str) -> bool {
    let dir = dir.trim();
    if dir.is_empty() {
        return false;
    }
    if shell == "wsl" && dir.starts_with('/') {
        return true;
    }
    PathBuf::from(dir).is_dir()
}

/// Canonical session directory: a Windows path handed to a WSL session is
/// translated to /mnt/<drive>/... so the terminal shows where Linux really is.
fn session_dir(shell: &str, dir: &str) -> String {
    let dir = dir.trim();
    if shell == "wsl"
        && !dir.starts_with('/')
        && let Some(mapped) = crate::wsl::windows_to_wsl_path(dir)
    {
        return mapped;
    }
    dir.to_string()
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

/// Encode text as Base64 of its UTF-16LE form, what PowerShell -EncodedCommand
/// expects.
fn encode_command(command: &str) -> String {
    let utf16: Vec<u8> = command
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    b64(&utf16)
}

/// Minimal standard Base64 encoder (the crate has no base64 dependency).
fn b64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Strip the ANSI escape sequences a PTY adds (colours, cursor moves, window
/// titles) so the model and the UI see plain text.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            if c != '\r' && c != '\u{7}' {
                out.push(c);
            }
            continue;
        }
        if chars.peek() == Some(&']') {
            chars.next();
            let mut previous = '\0';
            for next in chars.by_ref() {
                if next == '\u{7}' || (previous == '\x1b' && next == '\\') {
                    break;
                }
                previous = next;
            }
            continue;
        }
        if chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if ('\x40'..='\x7e').contains(&next) {
                    break;
                }
            }
            continue;
        }
        chars.next();
    }
    out
}

/// Shared state of the long-lived driver process of one kernel session.
#[derive(Debug, Default)]
struct ProcState {
    /// The begin marker of the current command has been seen.
    begun: bool,
    /// Raw bytes of the current command output (after its begin marker).
    buf: Vec<u8>,
    /// Start index of the end marker in buf once it has been detected.
    end_start: Option<usize>,
    /// The shell reported the end of the command through its end marker.
    finished: bool,
    exit_code: Option<i32>,
    cwd: Option<String>,
    /// The driver process is still running.
    alive: bool,
    /// Both output readers reached EOF.
    eof: bool,
    stdout_done: bool,
    stderr_done: bool,
    /// Exit code of the driver process itself once it exits.
    proc_exit: Option<i32>,
}

/// A long-lived PowerShell or bash driver attached to pipes. The driver reads
/// one base64-wrapped command per line from stdin, executes it in its own
/// runspace and prints begin/end markers around the output.
struct ShellProc {
    token: String,
    pid: u32,
    stdin: Mutex<Option<std::process::ChildStdin>>,
    state: Mutex<ProcState>,
    cv: Condvar,
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

impl ShellProc {
    fn usable(&self) -> bool {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.alive && !state.eof
    }

    fn begin_command(&self, command: &str) -> Result<(), ()> {
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.begun = false;
            state.buf.clear();
            state.end_start = None;
            state.finished = false;
            state.exit_code = None;
            state.cwd = None;
        }
        let line = format!("{SHELL_CMD_PREFIX}{}\n", b64(command.as_bytes()));
        let mut guard = self
            .stdin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(stdin) = guard.as_mut() else {
            return Err(());
        };
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.flush())
            .map_err(|_| ())
    }

    fn write_input(&self, data: &[u8]) -> Result<(), String> {
        let mut guard = self
            .stdin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(stdin) = guard.as_mut() else {
            return Err(crate::messages::kernel_terminal::SESSION_ENDED.into());
        };
        stdin
            .write_all(data)
            .and_then(|_| stdin.flush())
            .map_err(|_| crate::messages::kernel_terminal::SESSION_ENDED.to_string())
    }

    fn mark_reader_done(&self, stdout: bool) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if stdout {
            state.stdout_done = true;
        } else {
            state.stderr_done = true;
        }
        state.eof = state.stdout_done && state.stderr_done;
        self.cv.notify_all();
    }

    /// Feed raw output of the driver: detect the begin marker, collect the
    /// output and parse the end marker (exit code and working directory).
    fn feed(&self, chunk: &[u8]) {
        let begin_marker = format!("__POLARIS_BEGIN_{}__", self.token);
        let end_prefix = format!("__POLARIS_END_{}__:", self.token);
        let sep_needle = format!("\n{end_prefix}");
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !state.begun {
            state.buf.extend_from_slice(chunk);
            if let Some(pos) = find_subslice(&state.buf, begin_marker.as_bytes()) {
                state.buf.drain(..pos + begin_marker.len());
                state.begun = true;
            } else if state.buf.len() > begin_marker.len() * 2 {
                let keep = begin_marker.len() - 1;
                let drain = state.buf.len() - keep;
                state.buf.drain(..drain);
            }
        } else if !state.finished {
            state.buf.extend_from_slice(chunk);
        }
        if state.begun && !state.finished {
            if state.end_start.is_none() {
                if let Some(pos) = find_subslice(&state.buf, sep_needle.as_bytes()) {
                    state.end_start = Some(pos);
                } else if let Some(pos) = find_subslice(&state.buf, end_prefix.as_bytes()) {
                    state.end_start = Some(pos);
                }
            }
            if let Some(start) = state.end_start {
                let marker_from = if state.buf.get(start) == Some(&10) {
                    start + 1
                } else {
                    start
                };
                let prefix_len = end_prefix.len();
                if state.buf.len() >= marker_from + prefix_len
                    && &state.buf[marker_from..marker_from + prefix_len] == end_prefix.as_bytes()
                {
                    let rest_from = marker_from + prefix_len;
                    if let Some(newline) =
                        state.buf[rest_from..].iter().position(|byte| *byte == 10)
                    {
                        let line =
                            String::from_utf8_lossy(&state.buf[rest_from..rest_from + newline])
                                .into_owned();
                        let line = line.trim_end_matches('\r');
                        let mut parts = line.splitn(2, ':');
                        state.exit_code = parts.next().and_then(|value| value.parse::<i32>().ok());
                        state.cwd = parts.next().map(|value| value.trim().to_string());
                        state.finished = true;
                        state.buf.truncate(start);
                        state.end_start = None;
                    }
                } else {
                    state.end_start = None;
                }
            }
        }
        let keep_len = state.end_start.unwrap_or(state.buf.len());
        if keep_len > MAX_RAW_OUTPUT_BYTES {
            let excess = keep_len - MAX_RAW_OUTPUT_BYTES;
            state.buf.drain(..excess);
            if let Some(start) = state.end_start {
                state.end_start = Some(start - excess);
            }
        }
        self.cv.notify_all();
    }
}

/// Output of the current command without ANSI escapes. While the command is
/// running, a trailing partial end marker is held back so it is never shown.
fn live_view(state: &ProcState, end_prefix: &str) -> String {
    if !state.begun {
        return String::new();
    }
    let buf = &state.buf;
    let slice = if let Some(start) = state.end_start {
        &buf[..start.min(buf.len())]
    } else {
        let sep = format!("\n{end_prefix}");
        let sep_bytes = sep.as_bytes();
        let mut hold = 0usize;
        let max_hold = sep_bytes.len().min(buf.len());
        if max_hold >= 2 {
            for len in (2..=max_hold).rev() {
                if buf[buf.len() - len..] == sep_bytes[..len] {
                    hold = len;
                    break;
                }
            }
        }
        if hold == 0 {
            let ep = end_prefix.as_bytes();
            let max_ep = ep.len().min(buf.len());
            for len in (1..=max_ep).rev() {
                if buf[buf.len() - len..] == ep[..len] {
                    hold = len;
                    break;
                }
            }
        }
        &buf[..buf.len() - hold]
    };
    strip_ansi(&String::from_utf8_lossy(slice))
}

#[derive(Debug)]
struct CommandView {
    output: String,
    finished: bool,
    exit_code: Option<i32>,
    cwd: Option<String>,
}

fn poll_view(proc: &ShellProc) -> CommandView {
    let end_prefix = format!("__POLARIS_END_{}__:", proc.token);
    let state = proc
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let output = live_view(&state, &end_prefix);
    let dead = state.eof && !state.alive;
    let finished = state.finished || dead;
    let exit_code = if state.finished {
        state.exit_code
    } else if dead {
        state.proc_exit
    } else {
        None
    };
    let cwd = if state.finished {
        state.cwd.clone()
    } else {
        None
    };
    CommandView {
        output,
        finished,
        exit_code,
        cwd,
    }
}

/// PowerShell driver: reads base64 commands from stdin, runs each in its own
/// runspace and prints the markers around the output.
fn powershell_driver_script(token: &str) -> String {
    r#"$ErrorActionPreference = 'Continue'
$utf8 = New-Object System.Text.UTF8Encoding($false)
try { [Console]::InputEncoding = $utf8; [Console]::OutputEncoding = $utf8 } catch { }
while ($true) {
    $line = [Console]::In.ReadLine()
    if ($null -eq $line) { break }
    if (-not $line.StartsWith('__POLARIS_CMD__ ')) { continue }
    $b64 = $line.Substring(16)
    $cmd = $utf8.GetString([Convert]::FromBase64String($b64))
    $global:LASTEXITCODE = $null
    $ok = $true
    [Console]::Out.Write('__POLARIS_BEGIN_@TOKEN@__')
    [Console]::Out.Flush()
    try { & ([scriptblock]::Create($cmd)) } catch { $ok = $false; [Console]::Out.WriteLine(($_ | Out-String).TrimEnd()) }
    $code = if ($null -ne $global:LASTEXITCODE) { $global:LASTEXITCODE } elseif ($ok -and $?) { 0 } else { 1 }
    [Console]::Out.Write([string][char]10 + '__POLARIS_END_@TOKEN@__:' + $code + ':' + (Get-Location).Path + [string][char]10)
    [Console]::Out.Flush()
}
"#
    .replace("@TOKEN@", token)
}

/// Bash driver for WSL: same protocol as the PowerShell driver.
fn wsl_driver_script(token: &str) -> String {
    r#"while IFS= read -r __polaris_line; do
  case "$__polaris_line" in
    __POLARIS_CMD__\ *) __polaris_b64="$(printf '%s' "$__polaris_line" | cut -d' ' -f2-)" ;;
    *) continue ;;
  esac
  __polaris_cmd="$(printf '%s' "$__polaris_b64" | base64 -d)"
  printf '__POLARIS_BEGIN_@TOKEN@__'
  eval "$__polaris_cmd"
  __polaris_code=$?
  printf '\n__POLARIS_END_@TOKEN@__:%s:%s\n' "$__polaris_code" "$PWD"
done
"#
    .replace("@TOKEN@", token)
}

/// Spawn one long-lived driver process for a kernel session.
fn spawn_shell_proc(
    shell: &str,
    distro: Option<&str>,
    cwd: &str,
) -> Result<Arc<ShellProc>, String> {
    let token = uuid::Uuid::new_v4().simple().to_string();
    let mut command = if shell == "wsl" {
        crate::wsl::ensure_usable(distro)?;
        let program = crate::terminal::resolve_shell_program("wsl")
            .ok_or_else(|| crate::messages::wsl::NOT_INSTALLED.to_string())?;
        let script = wsl_driver_script(&token);
        let launcher = crate::wsl::launcher_for(&script);
        let mut command = std::process::Command::new(program);
        if let Some(name) = distro {
            command.args(["-d", name]);
        }
        command.args(["--cd", cwd, "--", "bash", "--noprofile", "--norc", "-c"]);
        command.arg(launcher);
        command.env("WSL_UTF8", "1");
        if let Some(path) = crate::wsl::sanitized_path_env() {
            command.env("PATH", path);
        }
        let cwd_path = PathBuf::from(cwd);
        let process_dir = if cwd_path.is_dir() {
            cwd_path
        } else {
            default_cwd()
        };
        command.current_dir(process_dir);
        command
    } else {
        let program = crate::terminal::resolve_shell_program("powershell")
            .ok_or_else(|| crate::messages::kernel_terminal::POWERSHELL_NOT_FOUND.to_string())?;
        let script = powershell_driver_script(&token);
        let encoded = encode_command(&script);
        let mut command = std::process::Command::new(program);
        command.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &encoded,
        ]);
        let cwd_path = PathBuf::from(cwd);
        let process_dir = if cwd_path.is_dir() {
            cwd_path
        } else {
            default_cwd()
        };
        command.current_dir(process_dir);
        command
    };
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(crate::messages::terminal::start_process_failed)?;
    let pid = child.id();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let proc = Arc::new(ShellProc {
        token,
        pid,
        stdin: Mutex::new(stdin),
        state: Mutex::new(ProcState {
            alive: true,
            ..Default::default()
        }),
        cv: Condvar::new(),
    });
    match stdout {
        Some(mut reader) => {
            let proc = Arc::clone(&proc);
            std::thread::spawn(move || {
                let mut chunk = [0u8; 8192];
                loop {
                    match reader.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => proc.feed(&chunk[..count]),
                    }
                }
                proc.mark_reader_done(true);
            });
        }
        None => proc.mark_reader_done(true),
    }
    match stderr {
        Some(mut reader) => {
            let proc = Arc::clone(&proc);
            std::thread::spawn(move || {
                let mut chunk = [0u8; 8192];
                loop {
                    match reader.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => proc.feed(&chunk[..count]),
                    }
                }
                proc.mark_reader_done(false);
            });
        }
        None => proc.mark_reader_done(false),
    }
    let proc_wait = Arc::clone(&proc);
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|status| status.code());
        let mut state = proc_wait
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.proc_exit = code;
        state.alive = false;
        proc_wait.cv.notify_all();
    });
    Ok(proc)
}
/// The state one conversation keeps between its commands.
struct KernelSession {
    cwd: Mutex<String>,
    last_used: Mutex<Instant>,
    proc: Mutex<Option<Arc<ShellProc>>>,
    busy: Mutex<bool>,
}

impl KernelSession {
    fn touch(&self) {
        if let Ok(mut used) = self.last_used.lock() {
            *used = Instant::now();
        }
    }

    /// Ask for the right to run one command on this session.
    fn try_begin(&self) -> Result<(), String> {
        let mut busy = self
            .busy
            .lock()
            .map_err(|_| crate::messages::kernel_terminal::SESSION_STATE_CORRUPTED.to_string())?;
        if *busy {
            return Err(crate::messages::kernel_terminal::SESSION_BUSY.to_string());
        }
        *busy = true;
        Ok(())
    }

    fn release(&self) {
        if let Ok(mut busy) = self.busy.lock() {
            *busy = false;
        }
    }

    fn drop_proc(&self, proc: &Arc<ShellProc>) {
        if let Ok(mut slot) = self.proc.lock()
            && slot
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, proc))
        {
            *slot = None;
        }
    }

    fn shutdown(&self) {
        let proc = self.proc.lock().ok().and_then(|mut slot| slot.take());
        if let Some(proc) = proc {
            kill_process_tree(proc.pid);
        }
        self.release();
    }
}

/// Send one command to the session long-lived driver, spawning the driver
/// first when needed. The caller must hold the session busy right.
fn send_command(
    session: &Arc<KernelSession>,
    shell: &str,
    distro: Option<&str>,
    command: &str,
) -> Result<Arc<ShellProc>, String> {
    let mut slot = session
        .proc
        .lock()
        .map_err(|_| crate::messages::kernel_terminal::SESSION_STATE_CORRUPTED.to_string())?;
    let cwd = session
        .cwd
        .lock()
        .map_err(|_| crate::messages::kernel_terminal::SESSION_STATE_CORRUPTED.to_string())?
        .clone();
    for _ in 0..2 {
        let needs_spawn = match slot.as_ref() {
            Some(proc) => !proc.usable(),
            None => true,
        };
        if needs_spawn {
            let proc = spawn_shell_proc(shell, distro, &cwd)?;
            *slot = Some(proc);
        }
        let proc = Arc::clone(slot.as_ref().expect("driver present"));
        if proc.begin_command(command).is_ok() {
            return Ok(proc);
        }
        *slot = None;
    }
    Err(crate::messages::kernel_terminal::SESSION_ENDED.to_string())
}

/// One command started through exec_command and possibly still running.
struct CommandSession {
    session_key: String,
    session: Arc<KernelSession>,
    proc: Arc<ShellProc>,
    command: String,
    shell: String,
    cwd: String,
    output: Arc<Mutex<String>>,
    status: Arc<Mutex<CommandStatus>>,
    cancel: Arc<AtomicBool>,
    started: Instant,
    timeout: Duration,
}

impl CommandSession {
    fn write_input(&self, data: &[u8]) -> Result<(), String> {
        self.proc.write_input(data)
    }
}

pub struct KernelTerminal {
    sessions: Arc<Mutex<HashMap<String, Arc<KernelSession>>>>,
    commands: Mutex<HashMap<i32, Arc<CommandSession>>>,
    next_command_id: AtomicI32,
}

impl Default for KernelTerminal {
    fn default() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
            commands: Mutex::new(HashMap::new()),
            next_command_id: AtomicI32::new(1),
        }
    }
}

impl Drop for KernelTerminal {
    fn drop(&mut self) {
        self.close_all();
    }
}

/// Watch one async command until it finishes, is cancelled or times out, then
/// release the session for the next command.
fn spawn_command_supervisor(cmd_session: Arc<CommandSession>) {
    std::thread::spawn(move || {
        let proc = Arc::clone(&cmd_session.proc);
        let mut emitted = 0usize;
        let mut cancelled = false;
        let mut timed_out = false;
        let mut final_exit: Option<i32> = None;
        let mut final_cwd: Option<String> = None;
        let mut finished_ok = false;
        loop {
            let view = poll_view(&proc);
            let total = view.output.chars().count();
            if total > emitted {
                let delta: String = view.output.chars().skip(emitted).collect();
                emitted = total;
                if let Ok(mut buffer) = cmd_session.output.lock() {
                    buffer.push_str(&delta);
                }
            }
            if view.finished {
                final_exit = view.exit_code;
                final_cwd = view.cwd.clone();
                finished_ok = true;
                break;
            }
            if cmd_session.cancel.load(Ordering::SeqCst) {
                cancelled = true;
                break;
            }
            if cmd_session.started.elapsed() >= cmd_session.timeout {
                timed_out = true;
                break;
            }
            let state = proc
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let _ = proc.cv.wait_timeout(state, POLL_INTERVAL);
        }
        if cancelled || timed_out {
            kill_process_tree(proc.pid);
            cmd_session.session.drop_proc(&proc);
        } else if !proc.usable() {
            cmd_session.session.drop_proc(&proc);
        }
        if let Some(new_cwd) = final_cwd.as_deref()
            && usable_session_dir(&cmd_session.shell, new_cwd)
            && let Ok(mut current) = cmd_session.session.cwd.lock()
        {
            *current = session_dir(&cmd_session.shell, new_cwd);
        }
        cmd_session.session.release();
        cmd_session.session.touch();
        let mut status = cmd_session
            .status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        status.running = false;
        status.exit_code = if cancelled || timed_out || !finished_ok {
            None
        } else {
            final_exit
        };
        status.timed_out = timed_out;
        status.cancelled = cancelled;
    });
}

impl KernelTerminal {
    /// Run a command inside the conversation session and return its output.
    pub fn exec(
        &self,
        request: KernelExecRequest,
        cancel: Option<Arc<AtomicBool>>,
        on_output: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<KernelExecResult, String> {
        let command = request.command.trim().to_string();
        if command.is_empty() {
            return Err(crate::messages::kernel_terminal::COMMAND_EMPTY.into());
        }
        if request.conversation_id.trim().is_empty() {
            return Err(crate::messages::kernel_terminal::CONVERSATION_ID_EMPTY.into());
        }
        let shell = normalized_shell(request.shell.as_deref());
        let distro = normalized_distro(request.distro.as_deref());
        if shell == "wsl" {
            crate::wsl::ensure_usable(distro.as_deref())?;
        }
        self.reclaim_idle();
        let key = session_key(&request.conversation_id, &shell, distro.as_deref());
        let requested_cwd = request
            .cwd
            .as_deref()
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| session_dir(&shell, dir));
        let session = self.session_for(&key, &shell, requested_cwd.as_deref())?;
        if let Some(dir) = requested_cwd.as_deref()
            && usable_session_dir(&shell, dir)
            && let Ok(mut current) = session.cwd.lock()
        {
            *current = dir.to_string();
        }
        let start_cwd = session
            .cwd
            .lock()
            .map_err(|_| crate::messages::kernel_terminal::SESSION_STATE_CORRUPTED.to_string())?
            .clone();
        session.try_begin()?;
        let outcome = self.run_in_session(
            &session,
            &shell,
            distro.as_deref(),
            &command,
            &start_cwd,
            request.timeout_ms,
            cancel,
            on_output,
        );
        session.release();
        session.touch();
        outcome
    }

    #[allow(clippy::too_many_arguments)]
    fn run_in_session(
        &self,
        session: &Arc<KernelSession>,
        shell: &str,
        distro: Option<&str>,
        command: &str,
        start_cwd: &str,
        timeout_ms: Option<u64>,
        cancel: Option<Arc<AtomicBool>>,
        on_output: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<KernelExecResult, String> {
        let proc = send_command(session, shell, distro, command)?;
        let started = Instant::now();
        let timeout =
            Duration::from_millis(timeout_ms.unwrap_or(300_000).clamp(1_000, MAX_TIMEOUT_MS));
        let mut emitted = 0usize;
        loop {
            let view = poll_view(&proc);
            if let Some(callback) = on_output {
                let total = view.output.chars().count();
                if total > emitted {
                    let delta: String = view.output.chars().skip(emitted).collect();
                    emitted = total;
                    callback(&delta);
                }
            }
            if view.finished {
                if let Some(new_cwd) = view.cwd.as_deref()
                    && usable_session_dir(shell, new_cwd)
                    && let Ok(mut current) = session.cwd.lock()
                {
                    *current = session_dir(shell, new_cwd);
                }
                if !proc.usable() {
                    session.drop_proc(&proc);
                }
                let cwd_after = session
                    .cwd
                    .lock()
                    .map(|cwd| cwd.clone())
                    .unwrap_or_else(|_| start_cwd.to_string());
                return Ok(KernelExecResult {
                    output: view.output.trim_end().to_string(),
                    exit_code: view.exit_code,
                    timed_out: false,
                    cancelled: false,
                    duration_ms: started.elapsed().as_millis() as u64,
                    cwd: cwd_after,
                });
            }
            if cancel
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::SeqCst))
            {
                kill_process_tree(proc.pid);
                session.drop_proc(&proc);
                return Ok(KernelExecResult {
                    output: view.output.trim_end().to_string(),
                    exit_code: None,
                    timed_out: false,
                    cancelled: true,
                    duration_ms: started.elapsed().as_millis() as u64,
                    cwd: start_cwd.to_string(),
                });
            }
            if started.elapsed() >= timeout {
                kill_process_tree(proc.pid);
                session.drop_proc(&proc);
                return Ok(KernelExecResult {
                    output: view.output.trim_end().to_string(),
                    exit_code: None,
                    timed_out: true,
                    cancelled: false,
                    duration_ms: started.elapsed().as_millis() as u64,
                    cwd: start_cwd.to_string(),
                });
            }
            let state = proc
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let _ = proc.cv.wait_timeout(state, POLL_INTERVAL);
        }
    }

    /// Start a command that may outlive this call. It runs in the
    /// conversation session directory; when it finishes, the directory it
    /// ended in becomes the session directory.
    pub fn exec_command(
        &self,
        request: KernelCommandRequest,
        on_output: Option<KernelOutputCallback>,
    ) -> Result<crate::terminal::TerminalSessionOutcome, String> {
        let command = request.command.trim().to_string();
        if command.is_empty() {
            return Err(crate::messages::kernel_terminal::COMMAND_EMPTY.into());
        }
        if request.conversation_id.trim().is_empty() {
            return Err(crate::messages::kernel_terminal::CONVERSATION_ID_EMPTY.into());
        }
        let shell = normalized_shell(request.shell.as_deref());
        let distro = normalized_distro(request.distro.as_deref());
        if shell == "wsl" {
            crate::wsl::ensure_usable(distro.as_deref())?;
        }
        self.reclaim_idle();
        let key = session_key(&request.conversation_id, &shell, distro.as_deref());
        let requested_cwd = request
            .cwd
            .as_deref()
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| session_dir(&shell, dir));
        let session = self.session_for(&key, &shell, requested_cwd.as_deref())?;
        if let Some(dir) = requested_cwd.as_deref()
            && usable_session_dir(&shell, dir)
            && let Ok(mut current) = session.cwd.lock()
        {
            *current = dir.to_string();
        }
        let cwd = session
            .cwd
            .lock()
            .map_err(|_| crate::messages::kernel_terminal::SESSION_STATE_CORRUPTED.to_string())?
            .clone();
        session.touch();
        session.try_begin()?;
        let result = (|| -> Result<crate::terminal::TerminalSessionOutcome, String> {
            let proc = send_command(&session, &shell, distro.as_deref(), &command)?;
            let started = Instant::now();
            let timeout = Duration::from_millis(
                request
                    .timeout_ms
                    .unwrap_or(300_000)
                    .clamp(1_000, MAX_TIMEOUT_MS),
            );
            let output = Arc::new(Mutex::new(String::new()));
            let status = Arc::new(Mutex::new(CommandStatus {
                running: true,
                ..Default::default()
            }));
            let cancel = Arc::new(AtomicBool::new(false));
            let id = self.next_command_id.fetch_add(1, Ordering::SeqCst);
            let cmd_session = Arc::new(CommandSession {
                session_key: key.clone(),
                session: Arc::clone(&session),
                proc: Arc::clone(&proc),
                command: command.clone(),
                shell: shell.clone(),
                cwd: cwd.clone(),
                output: Arc::clone(&output),
                status: Arc::clone(&status),
                cancel: Arc::clone(&cancel),
                started,
                timeout,
            });
            {
                let mut commands = self.commands.lock().map_err(|_| {
                    crate::messages::kernel_terminal::COMMAND_SESSION_STATE_CORRUPTED.to_string()
                })?;
                commands.insert(id, Arc::clone(&cmd_session));
            }
            spawn_command_supervisor(Arc::clone(&cmd_session));
            let (text, state) =
                self.wait_command(&cmd_session, 0, request.yield_time_ms, on_output.as_ref());
            let running = state.running;
            if !running {
                self.remove_command(id);
            }
            let (capped, truncated) =
                cap_output(text.trim_end().to_string(), request.max_output_chars);
            Ok(crate::terminal::TerminalSessionOutcome {
                session_id: if running { Some(id) } else { None },
                command,
                shell,
                cwd,
                output: capped,
                output_truncated: truncated,
                running,
                exit_code: state.exit_code,
                timed_out: state.timed_out,
                cancelled: state.cancelled,
                duration_ms: started.elapsed().as_millis() as u64,
            })
        })();
        if result.is_err() {
            session.release();
        }
        result
    }

    /// Wait for a running command, optionally writing input first. Returns
    /// the output produced since offset.
    fn wait_command(
        &self,
        session: &Arc<CommandSession>,
        offset: usize,
        yield_time_ms: u64,
        on_output: Option<&KernelOutputCallback>,
    ) -> (String, CommandStatus) {
        let deadline = Instant::now() + Duration::from_millis(yield_time_ms.clamp(250, 30_000));
        let mut emitted = offset;
        loop {
            let (text, next_offset, state) = {
                let data = session
                    .output
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let state = *session
                    .status
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let end = data.len();
                let text = if end > emitted {
                    data[emitted..end].to_string()
                } else {
                    String::new()
                };
                (text, end, state)
            };
            if !text.is_empty() {
                if let Some(callback) = on_output {
                    callback(&text);
                }
                emitted = next_offset;
            }
            if !state.running || Instant::now() >= deadline {
                let data = session
                    .output
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let text = if data.len() > offset {
                    data[offset..].to_string()
                } else {
                    String::new()
                };
                return (text, state);
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    /// Wait for a running command, optionally writing input first.
    pub fn write_stdin(
        &self,
        session_id: i32,
        chars: &str,
        yield_time_ms: u64,
        max_output_chars: usize,
        on_output: Option<KernelOutputCallback>,
    ) -> Result<crate::terminal::TerminalSessionOutcome, String> {
        let session = {
            let commands = self.commands.lock().map_err(|_| {
                crate::messages::kernel_terminal::COMMAND_SESSION_STATE_CORRUPTED.to_string()
            })?;
            commands.get(&session_id).cloned().ok_or_else(|| {
                crate::messages::kernel_terminal::SESSION_NOT_FOUND_OR_ENDED.to_string()
            })?
        };
        let running_now = session
            .status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .running;
        if !chars.is_empty() && running_now {
            session.write_input(chars.as_bytes())?;
        }
        let offset = session
            .output
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len();
        let (text, state) = self.wait_command(&session, offset, yield_time_ms, on_output.as_ref());
        let running = state.running;
        if !running {
            self.remove_command(session_id);
        }
        let (capped, truncated) = cap_output(text.trim_end().to_string(), max_output_chars);
        Ok(crate::terminal::TerminalSessionOutcome {
            session_id: Some(session_id),
            command: session.command.clone(),
            shell: session.shell.clone(),
            cwd: session.cwd.clone(),
            output: capped,
            output_truncated: truncated,
            running,
            exit_code: state.exit_code,
            timed_out: state.timed_out,
            cancelled: state.cancelled,
            duration_ms: session.started.elapsed().as_millis() as u64,
        })
    }

    /// Command, shell and directory behind a running command session.
    pub fn command_meta(&self, session_id: i32) -> Option<(String, String, String)> {
        let commands = self.commands.lock().ok()?;
        let session = commands.get(&session_id)?;
        Some((
            session.command.clone(),
            session.shell.clone(),
            session.cwd.clone(),
        ))
    }

    /// Ask a running command session to stop.
    pub fn cancel_command(&self, session_id: i32) -> bool {
        let Ok(commands) = self.commands.lock() else {
            return false;
        };
        match commands.get(&session_id) {
            Some(session) => {
                session.cancel.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    fn remove_command(&self, session_id: i32) {
        if let Ok(mut commands) = self.commands.lock() {
            commands.remove(&session_id);
        }
    }

    /// Directory the conversation session is currently in.
    pub fn current_dir(&self, conversation_id: &str) -> Option<String> {
        let sessions = self.sessions.lock().ok()?;
        let session = sessions.get(conversation_id)?;
        session.cwd.lock().ok().map(|cwd| cwd.clone())
    }

    /// Directory a conversation session for a specific shell is in.
    pub fn current_dir_for(
        &self,
        conversation_id: &str,
        shell: &str,
        distro: Option<&str>,
    ) -> Option<String> {
        let shell = normalized_shell(Some(shell));
        let distro = normalized_distro(distro);
        let key = session_key(conversation_id, &shell, distro.as_deref());
        let sessions = self.sessions.lock().ok()?;
        let session = sessions.get(&key)?;
        session.cwd.lock().ok().map(|cwd| cwd.clone())
    }

    /// Set the conversation current directory (used by the terminal panel).
    pub fn set_dir(&self, conversation_id: &str, dir: &str) -> bool {
        let Ok(sessions) = self.sessions.lock() else {
            return false;
        };
        let Some(session) = sessions.get(conversation_id) else {
            return false;
        };
        let Ok(mut cwd) = session.cwd.lock() else {
            return false;
        };
        *cwd = dir.to_string();
        true
    }

    /// Close one conversation session and any commands it still runs.
    pub fn close(&self, conversation_id: &str) {
        let prefix = format!("{conversation_id}::");
        let ids: Vec<i32> = {
            let Ok(commands) = self.commands.lock() else {
                return;
            };
            commands
                .iter()
                .filter(|(_, session)| {
                    session.session_key == conversation_id
                        || session.session_key.starts_with(&prefix)
                })
                .map(|(id, _)| *id)
                .collect()
        };
        for id in ids {
            self.cancel_command(id);
        }
        let removed: Vec<Arc<KernelSession>> = {
            if let Ok(mut sessions) = self.sessions.lock() {
                let keys: Vec<String> = sessions
                    .keys()
                    .filter(|key| *key == conversation_id || key.starts_with(&prefix))
                    .cloned()
                    .collect();
                keys.into_iter()
                    .filter_map(|key| sessions.remove(&key))
                    .collect()
            } else {
                Vec::new()
            }
        };
        for session in removed {
            session.shutdown();
        }
    }

    /// Stop every command and forget every session. Called when the
    /// application exits.
    pub fn close_all(&self) {
        if let Ok(mut commands) = self.commands.lock() {
            for (_, session) in commands.drain() {
                session.cancel.store(true, Ordering::SeqCst);
            }
        }
        let removed: Vec<Arc<KernelSession>> = if let Ok(mut sessions) = self.sessions.lock() {
            sessions.drain().map(|(_, session)| session).collect()
        } else {
            Vec::new()
        };
        for session in removed {
            session.shutdown();
        }
    }

    fn reclaim_idle(&self) {
        let now = Instant::now();
        let stale: Vec<String> = {
            let sessions = match self.sessions.lock() {
                Ok(sessions) => sessions,
                Err(_) => return,
            };
            sessions
                .iter()
                .filter(|(_, session)| {
                    now.duration_since(*session.last_used.lock().unwrap_or_else(|e| e.into_inner()))
                        > IDLE_RECLAIM
                })
                .map(|(id, _)| id.clone())
                .collect()
        };
        for id in stale {
            self.close(&id);
        }
    }

    fn session_for(
        &self,
        key: &str,
        shell: &str,
        cwd: Option<&str>,
    ) -> Result<Arc<KernelSession>, String> {
        if let Ok(sessions) = self.sessions.lock()
            && let Some(session) = sessions.get(key)
        {
            return Ok(Arc::clone(session));
        }
        let start = cwd
            .map(|value| session_dir(shell, value))
            .filter(|value| usable_session_dir(shell, value))
            .unwrap_or_else(|| {
                let home = default_cwd().to_string_lossy().into_owned();
                session_dir(shell, &home)
            });
        let session = Arc::new(KernelSession {
            cwd: Mutex::new(start),
            last_used: Mutex::new(Instant::now()),
            proc: Mutex::new(None),
            busy: Mutex::new(false),
        });
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.insert(key.to_string(), Arc::clone(&session));
        }
        Ok(session)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KernelTerminalInfo {
    pub conversation_id: String,
    pub shell: String,
    pub distro: Option<String>,
    pub cwd: String,
}

fn user_home() -> String {
    std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into())
}

/// What the terminal panel shows for a conversation: its shell and the
/// directory the kernel session is currently in.
#[tauri::command]
pub fn kernel_terminal_info(
    state: tauri::State<'_, crate::AppState>,
    conversation_id: String,
    default_cwd: Option<String>,
    shell: Option<String>,
    distro: Option<String>,
) -> Result<KernelTerminalInfo, String> {
    let shell = normalized_shell(shell.as_deref());
    let distro = normalized_distro(distro.as_deref());
    let default_dir =
        default_cwd.filter(|dir| !dir.trim().is_empty() && PathBuf::from(dir).is_dir());
    let cwd = state
        .kernel_terminal
        .current_dir_for(&conversation_id, &shell, distro.as_deref())
        .or_else(|| {
            if shell == "wsl" {
                default_dir
                    .as_deref()
                    .and_then(crate::wsl::windows_to_wsl_path)
                    .or_else(|| crate::wsl::windows_to_wsl_path(&user_home()))
            } else {
                default_dir.clone()
            }
        })
        .unwrap_or_else(user_home);
    Ok(KernelTerminalInfo {
        conversation_id,
        shell,
        distro,
        cwd,
    })
}

/// Run one command in the conversation kernel terminal from the settings
/// panel. It shares the session directory with the chat tools, so a cd in
/// either place is visible in the other.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn kernel_terminal_exec(
    state: tauri::State<'_, crate::AppState>,
    conversation_id: String,
    command: String,
    cwd: Option<String>,
    shell: Option<String>,
    distro: Option<String>,
    timeout_ms: Option<u64>,
    run_id: Option<String>,
) -> Result<crate::terminal::TerminalResult, String> {
    let enabled = {
        let conn = state
            .db
            .lock()
            .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
        crate::capabilities::capability_enabled(&conn, "terminal.exec")?
    };
    if !enabled {
        return Err(crate::messages::kernel_terminal::CAPABILITY_DISABLED.into());
    }
    let run_id = run_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let cancel = Arc::new(AtomicBool::new(false));
    state
        .terminal_cancellations
        .lock()
        .map_err(|_| crate::messages::kernel_terminal::CANCEL_STATE_CORRUPTED.to_string())?
        .insert(run_id.clone(), Arc::clone(&cancel));
    let kernel = Arc::clone(&state.kernel_terminal);
    let cancel_for_task = Arc::clone(&cancel);
    let shell = normalized_shell(shell.as_deref());
    let distro = normalized_distro(distro.as_deref());
    let conversation_for_task = conversation_id.clone();
    let command_for_task = command.clone();
    let cwd_for_task = cwd.clone();
    let shell_for_task = shell.clone();
    let distro_for_task = distro.clone();
    let joined = tauri::async_runtime::spawn_blocking(move || {
        kernel.exec(
            KernelExecRequest {
                conversation_id: conversation_for_task,
                command: command_for_task,
                shell: Some(shell_for_task),
                distro: distro_for_task,
                cwd: cwd_for_task,
                timeout_ms,
            },
            Some(cancel_for_task),
            None,
        )
    })
    .await
    .map_err(crate::messages::terminal_task_failed)?;
    if let Ok(mut map) = state.terminal_cancellations.lock()
        && map
            .get(&run_id)
            .is_some_and(|current| Arc::ptr_eq(current, &cancel))
    {
        map.remove(&run_id);
    }
    let result = joined?;
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| crate::messages::DB_LOCK_POISONED.to_string())?;
        crate::audit::append_audit(
            &conn,
            None,
            "user",
            "terminal.exec",
            Some("L2"),
            Some("allowed"),
            Some(&serde_json::json!({
                "command": command.chars().take(2000).collect::<String>(),
                "shell": shell,
                "distro": distro,
                "cwd": cwd,
                "conversationId": conversation_id,
                "exitCode": result.exit_code,
                "timedOut": result.timed_out,
                "cancelled": result.cancelled,
                "durationMs": result.duration_ms,
            })),
        )?;
    }
    Ok(crate::terminal::TerminalResult {
        output: result.output,
        exit_code: result.exit_code,
        timed_out: result.timed_out,
        cancelled: result.cancelled,
        duration_ms: result.duration_ms,
    })
}

/// Truncate output to a maximum number of characters.
fn cap_output(text: String, max_chars: usize) -> (String, bool) {
    let total = text.chars().count();
    if total <= max_chars {
        return (text, false);
    }
    let mut capped: String = text.chars().take(max_chars).collect();
    capped.push('…');
    (capped, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PowerShell reports long paths while std::env::temp_dir() may return an
    /// 8.3 short path on Windows CI runners; resolve it before comparing.
    fn long_display_path(path: &std::path::Path) -> String {
        let raw = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let text = raw.to_string_lossy().into_owned();
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
    }

    #[test]
    fn base64_encoder_matches_the_standard() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn strips_ansi_sequences_and_carriage_returns() {
        let raw = "\x1b]0;title\x07\x1b[32mok\x1b[0m\r\ndone\r\n";
        assert_eq!(strip_ansi(raw), "ok\ndone\n");
    }

    #[test]
    fn live_view_hides_partial_end_marker_and_returns_output() {
        let end_prefix = "__POLARIS_END_tok__:";
        let mut state = ProcState {
            begun: true,
            buf: b"plain output".to_vec(),
            ..Default::default()
        };
        assert_eq!(live_view(&state, end_prefix), "plain output");
        state.buf = b"hello\nworld\n__POLARIS_END_tok__".to_vec();
        assert_eq!(live_view(&state, end_prefix), "hello\nworld");
        state.buf = b"hello\n__POLARIS_E".to_vec();
        assert_eq!(live_view(&state, end_prefix), "hello");
    }

    #[test]
    fn parses_driver_markers_and_reports_exit_code_and_cwd() {
        let proc = ShellProc {
            token: "tok".into(),
            pid: 0,
            stdin: Mutex::new(None),
            state: Mutex::new(ProcState {
                alive: true,
                ..Default::default()
            }),
            cv: Condvar::new(),
        };
        proc.feed(b"startup banner\n__POLARIS_BEGIN_tok__hello");
        {
            let state = proc.state.lock().unwrap();
            assert!(state.begun);
            assert_eq!(String::from_utf8_lossy(&state.buf), "hello");
        }
        proc.feed(b" world\n__POLARIS_END_tok__:3:C:\\work\n");
        let view = poll_view(&proc);
        assert_eq!(view.output, "hello world");
        assert!(view.finished);
        assert_eq!(view.exit_code, Some(3));
        assert_eq!(view.cwd.as_deref(), Some("C:\\work"));
    }

    /// Runs real PowerShell processes: this is the behaviour the whole kernel
    /// depends on, so it is exercised end to end rather than mocked.
    #[test]
    fn real_session_reports_output_exit_code_and_keeps_directory() {
        let terminal = KernelTerminal::default();
        let request = |command: &str| KernelExecRequest {
            conversation_id: "it-conversation".into(),
            command: command.into(),
            shell: None,
            distro: None,
            cwd: None,
            timeout_ms: Some(30_000),
        };

        let first = terminal
            .exec(request("Write-Output 'hello-kernel'"), None, None)
            .expect("first command runs");
        assert_eq!(first.exit_code, Some(0), "output: {:?}", first.output);
        assert!(
            first.output.contains("hello-kernel"),
            "output: {:?}",
            first.output
        );

        // A failing command reports its own exit code.
        let failing = terminal
            .exec(request("Write-Output 'boom'; exit 3"), None, None)
            .expect("failing command runs");
        assert_eq!(failing.exit_code, Some(3), "output: {:?}", failing.output);

        // The directory one command changes to is where the next one starts:
        // this is what makes the conversation behave like one terminal.
        let temp = std::env::temp_dir().join("polaris-kernel-it");
        std::fs::create_dir_all(&temp).expect("temp dir");
        let temp_long = long_display_path(&temp);
        let cd = format!("Set-Location -LiteralPath '{}'", temp.display());
        terminal.exec(request(&cd), None, None).expect("cd runs");
        let here = terminal
            .exec(request("(Get-Location).Path"), None, None)
            .expect("pwd runs");
        assert!(
            here.output
                .to_lowercase()
                .contains(&temp_long.to_lowercase()),
            "expected {:?} to contain {:?}",
            here.output,
            temp_long
        );
        // A different conversation is unaffected by the first one's directory.
        let other = terminal
            .exec(
                KernelExecRequest {
                    conversation_id: "other-conversation".into(),
                    command: "(Get-Location).Path".into(),
                    shell: None,
                    distro: None,
                    cwd: None,
                    timeout_ms: Some(30_000),
                },
                None,
                None,
            )
            .expect("other conversation runs");
        assert!(
            !other
                .output
                .to_lowercase()
                .contains(&temp_long.to_lowercase()),
            "other conversation must not inherit the directory: {:?}",
            other.output
        );
        terminal.close_all();
    }

    #[test]
    fn persistent_powershell_process_is_reused_between_commands() {
        let terminal = KernelTerminal::default();
        let request = |command: &str| KernelExecRequest {
            conversation_id: "ps-reuse".into(),
            command: command.into(),
            shell: None,
            distro: None,
            cwd: None,
            timeout_ms: Some(30_000),
        };
        let first = terminal
            .exec(request("Write-Output $PID"), None, None)
            .expect("first command");
        let second = terminal
            .exec(request("Write-Output $PID"), None, None)
            .expect("second command");
        let pid1 = first.output.trim().to_string();
        let pid2 = second.output.trim().to_string();
        assert!(
            !pid1.is_empty() && pid1.chars().all(|c| c.is_ascii_digit()),
            "pid1: {:?}",
            first.output
        );
        assert_eq!(
            pid1, pid2,
            "the second command must reuse the same PowerShell process"
        );
        eprintln!(
            "powershell persistent first={}ms second={}ms",
            first.duration_ms, second.duration_ms
        );
        // Environment variables also persist inside the long-lived runspace.
        terminal
            .exec(request("$env:POLARIS_KERNEL_PERSIST = 'yes'"), None, None)
            .expect("set env");
        let env = terminal
            .exec(
                request("Write-Output $env:POLARIS_KERNEL_PERSIST"),
                None,
                None,
            )
            .expect("read env");
        assert!(env.output.contains("yes"), "output: {:?}", env.output);
        terminal.close_all();
    }

    #[test]
    fn real_command_session_can_be_waited_and_keeps_directory() {
        let terminal = KernelTerminal::default();
        let temp = std::env::temp_dir().join("polaris-kernel-async");
        std::fs::create_dir_all(&temp).expect("temp dir");
        let temp_long = long_display_path(&temp);
        let command = format!(
            "Set-Location -LiteralPath '{}'; Start-Sleep -Milliseconds 400; Write-Output 'later-output'",
            temp.display()
        );
        let started = terminal
            .exec_command(
                KernelCommandRequest {
                    conversation_id: "async-conversation".into(),
                    command,
                    shell: None,
                    distro: None,
                    cwd: None,
                    timeout_ms: Some(30_000),
                    yield_time_ms: 250,
                    max_output_chars: 12_000,
                },
                None,
            )
            .expect("command starts");
        let session_id = started
            .session_id
            .expect("long command returns a session id");

        let finished = terminal
            .write_stdin(session_id, "", 30_000, 12_000, None)
            .expect("wait returns");
        assert!(!finished.running, "command should be finished");
        assert_eq!(finished.exit_code, Some(0), "output: {:?}", finished.output);
        assert!(
            finished.output.contains("later-output"),
            "output: {:?}",
            finished.output
        );
        assert!(
            !finished.output.contains("__POLARIS_"),
            "the internal markers must never reach the output: {:?}",
            finished.output
        );

        // The directory the async command changed to is where the next
        // command of the same conversation starts.
        let here = terminal
            .exec(
                KernelExecRequest {
                    conversation_id: "async-conversation".into(),
                    command: "(Get-Location).Path".into(),
                    shell: None,
                    distro: None,
                    cwd: None,
                    timeout_ms: Some(30_000),
                },
                None,
                None,
            )
            .expect("pwd runs");
        assert!(
            here.output
                .to_lowercase()
                .contains(&temp_long.to_lowercase()),
            "expected {:?} to contain {:?}",
            here.output,
            temp_long
        );
        terminal.close_all();
    }

    fn wsl_factor_two_distributions_are_usable() -> bool {
        crate::wsl::status()
            .distros
            .iter()
            .any(|distro| distro.version == 2)
    }

    #[test]
    fn real_wsl_session_runs_commands_and_keeps_linux_directory() {
        if !wsl_factor_two_distributions_are_usable() {
            eprintln!("skipping: no WSL 2 distribution installed");
            return;
        }
        let terminal = KernelTerminal::default();
        let request = |command: &str| KernelExecRequest {
            conversation_id: "wsl-it".into(),
            command: command.into(),
            shell: Some("wsl".into()),
            distro: None,
            cwd: None,
            timeout_ms: Some(60_000),
        };

        let first = terminal
            .exec(request("echo hello-$((1+1))"), None, None)
            .expect("wsl command runs");
        assert_eq!(first.exit_code, Some(0), "output: {:?}", first.output);
        assert!(
            first.output.contains("hello-2"),
            "output: {:?}",
            first.output
        );
        assert!(
            !first.output.contains("Failed to translate"),
            "PATH cleanup must keep WSL warnings out of output: {:?}",
            first.output
        );
        assert!(
            !first.output.contains("__POLARIS_"),
            "internal marker leaked: {:?}",
            first.output
        );

        // The bash driver process is reused between commands.
        let pid1 = terminal
            .exec(request("echo $$"), None, None)
            .expect("wsl pid 1");
        let pid2 = terminal
            .exec(request("echo $$"), None, None)
            .expect("wsl pid 2");
        assert_eq!(
            pid1.output.trim(),
            pid2.output.trim(),
            "the WSL driver must be reused"
        );
        assert!(!pid1.output.trim().is_empty(), "pid1: {:?}", pid1.output);
        eprintln!(
            "wsl persistent first={}ms second={}ms",
            first.duration_ms, pid2.duration_ms
        );

        let failing = terminal
            .exec(request("echo boom; exit 3"), None, None)
            .expect("failing wsl command runs");
        assert_eq!(failing.exit_code, Some(3), "output: {:?}", failing.output);

        let cd = terminal
            .exec(request("cd /tmp"), None, None)
            .expect("cd runs in wsl");
        assert_eq!(cd.exit_code, Some(0), "output: {:?}", cd.output);
        assert_eq!(cd.cwd, "/tmp");
        let here = terminal.exec(request("pwd"), None, None).expect("pwd runs");
        assert!(here.output.contains("/tmp"), "output: {:?}", here.output);

        // A fresh conversation has its own WSL session directory, and the
        // PowerShell session of the same conversation is independent too.
        let other = terminal
            .exec(
                KernelExecRequest {
                    conversation_id: "wsl-other".into(),
                    command: "pwd".into(),
                    shell: Some("wsl".into()),
                    distro: None,
                    cwd: None,
                    timeout_ms: Some(60_000),
                },
                None,
                None,
            )
            .expect("other wsl session runs");
        assert!(
            !other.output.contains("/tmp"),
            "other conversation must not inherit /tmp: {:?}",
            other.output
        );
        let powershell = terminal
            .exec(
                KernelExecRequest {
                    conversation_id: "wsl-it".into(),
                    command: "(Get-Location).Path".into(),
                    shell: None,
                    distro: None,
                    cwd: None,
                    timeout_ms: Some(30_000),
                },
                None,
                None,
            )
            .expect("powershell session runs");
        assert!(
            !powershell.output.contains("/tmp"),
            "PowerShell session must not inherit the WSL directory: {:?}",
            powershell.output
        );
        terminal.close_all();
    }

    #[test]
    fn real_wsl_command_session_can_be_waited_and_keeps_linux_directory() {
        if !wsl_factor_two_distributions_are_usable() {
            eprintln!("skipping: no WSL 2 distribution installed");
            return;
        }
        let terminal = KernelTerminal::default();
        let started = terminal
            .exec_command(
                KernelCommandRequest {
                    conversation_id: "wsl-async".into(),
                    command: "cd /tmp; sleep 0.4; echo wsl-later".into(),
                    shell: Some("wsl".into()),
                    distro: None,
                    cwd: None,
                    timeout_ms: Some(60_000),
                    yield_time_ms: 250,
                    max_output_chars: 12_000,
                },
                None,
            )
            .expect("wsl command starts");
        assert_eq!(started.shell, "wsl");
        let session_id = started
            .session_id
            .expect("long wsl command returns a session id");
        let finished = terminal
            .write_stdin(session_id, "", 30_000, 12_000, None)
            .expect("wait returns");
        assert!(!finished.running, "command should be finished");
        assert_eq!(finished.exit_code, Some(0), "output: {:?}", finished.output);
        assert!(
            finished.output.contains("wsl-later"),
            "output: {:?}",
            finished.output
        );
        assert!(
            !finished.output.contains("__POLARIS_"),
            "the internal markers must never reach the output: {:?}",
            finished.output
        );

        let here = terminal
            .exec(
                KernelExecRequest {
                    conversation_id: "wsl-async".into(),
                    command: "pwd".into(),
                    shell: Some("wsl".into()),
                    distro: None,
                    cwd: None,
                    timeout_ms: Some(60_000),
                },
                None,
                None,
            )
            .expect("pwd runs");
        assert!(here.output.contains("/tmp"), "output: {:?}", here.output);
        terminal.close_all();
    }

    #[test]
    fn unknown_wsl_distro_is_refused_clearly() {
        let status = crate::wsl::status();
        if !status.available || status.distros.is_empty() {
            eprintln!("skipping: no WSL distribution installed");
            return;
        }
        let terminal = KernelTerminal::default();
        let error = terminal
            .exec(
                KernelExecRequest {
                    conversation_id: "wsl-missing".into(),
                    command: "echo should-not-run".into(),
                    shell: Some("wsl".into()),
                    distro: Some("Polaris-Missing-Distro".into()),
                    cwd: None,
                    timeout_ms: Some(30_000),
                },
                None,
                None,
            )
            .unwrap_err();
        assert!(error.contains("Polaris-Missing-Distro"), "error: {error}");
        terminal.close_all();
    }
}
