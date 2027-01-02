//! Kernel terminal: the execution core of the application.
//!
//! Every conversation owns one terminal session. Commands the model or the
//! user run are executed inside that session, so the working directory carries
//! over from one command to the next within the same conversation, while
//! different conversations stay isolated from each other.
//!
//! Following the behaviour of the established terminal agents (Claude Code,
//! Codex, Gemini CLI) only the working directory is allowed to carry over.
//! Exported environment variables do not persist: a shell that keeps them
//! accumulates unpredictable state that is hard to reproduce.
//!
//! Each command runs as its own PowerShell process started in the session's
//! current directory. This is deliberate: a long-lived shell cannot read from
//! a ConPTY reliably, which makes it impossible to know where one command's
//! output ends. A dedicated process per command gives an exact exit code and
//! an exact end of output every time, while the session keeps the directory
//! between commands so the conversation still behaves like one terminal.

use portable_pty::{Child, ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// How long an idle conversation session is kept before it is forgotten.
const IDLE_RECLAIM: Duration = Duration::from_secs(30 * 60);
/// Poll interval while a command is running.
const POLL_INTERVAL: Duration = Duration::from_millis(25);
/// Largest amount of raw output kept for one command.
const MAX_RAW_OUTPUT_BYTES: usize = 2 * 1024 * 1024;
/// Hard ceiling for one command even when the caller asks for more.
const MAX_TIMEOUT_MS: u64 = 3_600_000;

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

/// A command started through `exec_command` that may still be running.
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

/// The state one conversation keeps between its commands.
struct KernelSession {
    cwd: Mutex<String>,
    last_used: Mutex<Instant>,
}

impl KernelSession {
    fn touch(&self) {
        if let Ok(mut used) = self.last_used.lock() {
            *used = Instant::now();
        }
    }
}

/// One command started through `exec_command` and possibly still running.
struct CommandSession {
    /// Key of the kernel session this command belongs to. PowerShell sessions
    /// use the conversation id; WSL sessions add shell and distribution.
    session_key: String,
    command: String,
    shell: String,
    cwd: String,
    output: Arc<Mutex<Vec<u8>>>,
    status: Arc<Mutex<CommandStatus>>,
    input_tx: Mutex<Option<mpsc::Sender<Vec<u8>>>>,
    cancel: Arc<AtomicBool>,
    started: Instant,
}

impl CommandSession {
    fn write_input(&self, data: &[u8]) -> Result<(), String> {
        let sender = self
            .input_tx
            .lock()
            .map_err(|_| crate::messages::kernel_terminal::INPUT_STATE_CORRUPTED.to_string())?
            .clone()
            .ok_or_else(|| crate::messages::kernel_terminal::SESSION_ENDED.to_string())?;
        sender
            .send(data.to_vec())
            .map_err(|_| crate::messages::kernel_terminal::SESSION_ENDED.to_string())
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

/// Encode text as Base64 of its UTF-16LE form, what PowerShell's
/// `-EncodedCommand` expects. Sending the command this way avoids every
/// quoting problem a command line can introduce.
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

/// The script that runs one command and then reports where it ended up, so
/// the session can carry the new directory over to the next command.
fn build_session_script(command: &str) -> String {
    let escaped = command.replace('\'', "''");
    format!(
        "$global:LASTEXITCODE = $null; \
         $ok = $true; \
         try {{ & ([scriptblock]::Create('{escaped}')) }} \
         catch {{ $ok = $false; Write-Output ($_ | Out-String) }}; \
         $code = if ($null -ne $global:LASTEXITCODE) {{ $global:LASTEXITCODE }} \
                elseif ($ok -and $?) {{ 0 }} else {{ 1 }}; \
         Write-Output (''); \
         Write-Output ('__POLARIS_CWD__' + (Get-Location).Path); \
         exit $code"
    )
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

/// A process attached to a pseudo terminal, ready to run one command.
struct SpawnedProcess {
    child: Box<dyn Child + Send + Sync>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    pid: Option<u32>,
    reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
}

fn spawn_pty_process(
    program: &PathBuf,
    script: &str,
    cwd: &PathBuf,
    shell: &str,
    distro: Option<&str>,
) -> Result<SpawnedProcess, String> {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 40,
            cols: 160,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(crate::messages::kernel_terminal::open_failed)?;
    let mut builder = CommandBuilder::new(program);
    if shell == "wsl" {
        builder.env("WSL_UTF8", "1");
        if let Some(path) = crate::wsl::sanitized_path_env() {
            builder.env("PATH", path);
        }
        if let Some(name) = distro {
            builder.args(["-d", name]);
        }
        let cwd_text = cwd.to_string_lossy().into_owned();
        // Plain-ASCII launcher (base64 inside a process substitution): Windows
        // -> WSL quoting cannot alter the script and stdin stays the PTY.
        let launcher = crate::wsl::launcher_for(script);
        builder.args([
            "--cd",
            cwd_text.as_str(),
            "--",
            "bash",
            "-lc",
            launcher.as_str(),
        ]);
        // wsl.exe itself must run from an existing Windows directory; the
        // Linux working directory is selected with --cd.
        let process_dir = if cwd.is_dir() {
            cwd.clone()
        } else {
            default_cwd()
        };
        builder.cwd(&process_dir);
    } else {
        // No profile and no interactive prompt: a profile may print a banner or
        // redefine built-in cmdlets, and a prompt would echo the command into
        // the output.
        builder.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &encode_command(script),
        ]);
        builder.cwd(cwd);
    }
    builder.env("TERM", "xterm-256color");
    let child = pair
        .slave
        .spawn_command(builder)
        .map_err(crate::messages::kernel_terminal::start_process_failed)?;
    drop(pair.slave);
    let killer = child.clone_killer();
    let pid = child.process_id();
    let reader = pair
        .master
        .try_clone_reader()
        .map_err(crate::messages::kernel_terminal::connect_output_failed)?;
    let writer = pair
        .master
        .take_writer()
        .map_err(crate::messages::kernel_terminal::connect_input_failed)?;
    let master = pair.master;
    Ok(SpawnedProcess {
        child,
        killer,
        pid,
        reader,
        writer,
        master,
    })
}

/// Read output from the PTY on its own thread. A ConPTY child asks the
/// terminal for the cursor position with ESC [ 6 n and waits for an answer,
/// so every query is answered here; without it PowerShell never starts
/// running the command. Reading also blocks until output arrives and does not
/// return when the child exits, which is why it cannot share the command's
/// thread.
fn spawn_reader(
    mut reader: Box<dyn Read + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
    mut on_chunk: impl FnMut(Vec<u8>) + Send + 'static,
) {
    std::thread::spawn(move || {
        let _master = master;
        let mut chunk = [0u8; 4096];
        let mut seen: Vec<u8> = Vec::new();
        let mut answered = 0usize;
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    seen.extend_from_slice(&chunk[..n]);
                    let queries = seen.windows(4).filter(|w| *w == b"\x1b[6n").count();
                    if queries > answered {
                        if let Ok(mut writer) = writer.lock() {
                            for _ in answered..queries {
                                let _ = writer.write_all(b"\x1b[1;1R");
                                let _ = writer.flush();
                            }
                        }
                        answered = queries;
                    }
                    on_chunk(chunk[..n].to_vec());
                }
                Err(_) => break,
            }
        }
    });
}

fn cap_output(text: String, max_chars: usize) -> (String, bool) {
    let total = text.chars().count();
    if total <= max_chars {
        return (text, false);
    }
    let mut capped: String = text.chars().take(max_chars).collect();
    capped.push('…');
    (capped, true)
}

/// Split the directory report off the end of a command's output.
fn split_cwd_report(cleaned: &str) -> (String, String) {
    match cleaned.rfind("__POLARIS_CWD__") {
        Some(index) => (
            cleaned[..index].trim_end().to_string(),
            cleaned[index + "__POLARIS_CWD__".len()..]
                .trim()
                .to_string(),
        ),
        None => (cleaned.trim_end().to_string(), String::new()),
    }
}

const CWD_MARKER: &str = "__POLARIS_CWD__";

/// Remove the internal directory report from command output. Async commands
/// return their output in pieces, so the report can arrive in any piece; it is
/// never part of what the model or the user should see.
fn strip_cwd_report(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find(CWD_MARKER) {
        out.push_str(&rest[..index]);
        let after = &rest[index + CWD_MARKER.len()..];
        rest = match after.find('\n') {
            Some(newline) => &after[newline + 1..],
            None => "",
        };
    }
    out.push_str(rest);
    out.trim_end().to_string()
}

/// A chunk can end in the middle of the directory marker. Hold those bytes
/// back so the next poll reads the marker whole instead of leaking a fragment.
fn hold_back_partial_marker(data: &[u8], end: usize) -> usize {
    let marker = CWD_MARKER.as_bytes();
    for keep in (1..marker.len()).rev() {
        if end >= keep && data[end - keep..end] == marker[..keep] {
            return end - keep;
        }
    }
    end
}

impl KernelTerminal {
    /// Run a command inside the conversation's session and return its output.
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
        let cwd = session
            .cwd
            .lock()
            .map_err(|_| crate::messages::kernel_terminal::SESSION_STATE_CORRUPTED.to_string())?
            .clone();
        let result = self.run_command(
            &command,
            &shell,
            distro.as_deref(),
            &cwd,
            request.timeout_ms,
            cancel,
            on_output,
        )?;
        // Carry the directory the command ended in over to the next command.
        let ended_in = result.cwd.trim();
        if usable_session_dir(&shell, ended_in)
            && let Ok(mut current) = session.cwd.lock()
        {
            *current = session_dir(&shell, ended_in);
        }
        session.touch();
        Ok(KernelExecResult {
            cwd: session
                .cwd
                .lock()
                .map(|cwd| cwd.clone())
                .unwrap_or_default(),
            ..result
        })
    }

    /// Start the command as its own process attached to a PTY and wait for it.
    #[allow(clippy::too_many_arguments)]
    fn run_command(
        &self,
        command: &str,
        shell: &str,
        distro: Option<&str>,
        cwd: &str,
        timeout_ms: Option<u64>,
        cancel: Option<Arc<AtomicBool>>,
        on_output: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<KernelExecResult, String> {
        let program = if shell == "wsl" {
            crate::terminal::resolve_shell_program("wsl")
                .ok_or_else(|| crate::messages::wsl::NOT_INSTALLED.to_string())?
        } else {
            crate::terminal::resolve_shell_program("powershell")
                .ok_or_else(|| crate::messages::kernel_terminal::POWERSHELL_NOT_FOUND.to_string())?
        };
        let cwd_path = PathBuf::from(cwd);
        let cwd_path = if (shell == "wsl" && cwd_path.to_string_lossy().starts_with('/'))
            || cwd_path.is_dir()
        {
            cwd_path
        } else {
            default_cwd()
        };
        let script = if shell == "wsl" {
            crate::wsl::script_for(command)
        } else {
            build_session_script(command)
        };

        let SpawnedProcess {
            mut child,
            mut killer,
            pid,
            reader,
            writer,
            master,
        } = spawn_pty_process(&program, &script, &cwd_path, shell, distro)?;
        let writer = Arc::new(Mutex::new(writer));

        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let tx_reader = tx.clone();
        spawn_reader(reader, writer, master, move |data| {
            let _ = tx_reader.send(data);
        });
        drop(tx);

        // A PTY reader does not report the end of a command when the child
        // exits, so a dedicated thread waits for the process itself and
        // signals the command loop with the real exit code.
        let (exit_tx, exit_rx) = mpsc::channel::<Option<i32>>();
        std::thread::spawn(move || {
            let code = child.wait().ok().map(|status| status.exit_code() as i32);
            let _ = exit_tx.send(code);
        });

        let started = Instant::now();
        let timeout =
            Duration::from_millis(timeout_ms.unwrap_or(300_000).clamp(1_000, MAX_TIMEOUT_MS));
        let mut raw: Vec<u8> = Vec::new();
        let mut exit_code: Option<i32> = None;
        let mut cancelled = false;
        let mut timed_out = false;
        loop {
            if let Ok(code) = exit_rx.try_recv() {
                exit_code = code;
                break;
            }
            match rx.recv_timeout(POLL_INTERVAL) {
                Ok(data) => {
                    if raw.len() + data.len() > MAX_RAW_OUTPUT_BYTES {
                        let overflow = raw.len() + data.len() - MAX_RAW_OUTPUT_BYTES;
                        raw.drain(..overflow.min(raw.len()));
                    }
                    raw.extend_from_slice(&data);
                    if let Some(callback) = on_output {
                        callback(&strip_ansi(&String::from_utf8_lossy(&data)));
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    // The reader closed before the exit signal arrived: wait
                    // briefly for the process to report its code.
                    if let Ok(code) = exit_rx.recv_timeout(Duration::from_secs(2)) {
                        exit_code = code;
                    }
                    break;
                }
            }
            if let Some(flag) = &cancel
                && flag.load(Ordering::SeqCst)
            {
                if let Some(pid) = pid {
                    kill_process_tree(pid);
                }
                let _ = killer.kill();
                cancelled = true;
                break;
            }
            if started.elapsed() >= timeout {
                if let Some(pid) = pid {
                    kill_process_tree(pid);
                }
                let _ = killer.kill();
                timed_out = true;
                break;
            }
        }
        // Output written just before the process exited may still be in
        // flight; give the reader a moment and collect it.
        if !cancelled && !timed_out {
            std::thread::sleep(Duration::from_millis(40));
            while let Ok(data) = rx.try_recv() {
                if raw.len() + data.len() > MAX_RAW_OUTPUT_BYTES {
                    let overflow = raw.len() + data.len() - MAX_RAW_OUTPUT_BYTES;
                    raw.drain(..overflow.min(raw.len()));
                }
                raw.extend_from_slice(&data);
                if let Some(callback) = on_output {
                    callback(&strip_ansi(&String::from_utf8_lossy(&data)));
                }
            }
        }

        let cleaned = strip_ansi(&String::from_utf8_lossy(&raw));
        let (output, new_cwd) = split_cwd_report(&cleaned);
        Ok(KernelExecResult {
            output,
            exit_code,
            timed_out,
            cancelled,
            duration_ms: started.elapsed().as_millis() as u64,
            cwd: new_cwd,
        })
    }

    /// Start a command that may outlive this call. It runs in the
    /// conversation's session directory; when it finishes, the directory it
    /// ended in becomes the session's directory.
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

        let program = if shell == "wsl" {
            crate::terminal::resolve_shell_program("wsl")
                .ok_or_else(|| crate::messages::wsl::NOT_INSTALLED.to_string())?
        } else {
            crate::terminal::resolve_shell_program("powershell")
                .ok_or_else(|| crate::messages::kernel_terminal::POWERSHELL_NOT_FOUND.to_string())?
        };
        let cwd_path = PathBuf::from(&cwd);
        let cwd_path = if (shell == "wsl" && cwd_path.to_string_lossy().starts_with('/'))
            || cwd_path.is_dir()
        {
            cwd_path
        } else {
            default_cwd()
        };
        let script = if shell == "wsl" {
            crate::wsl::script_for(&command)
        } else {
            build_session_script(&command)
        };
        let SpawnedProcess {
            child,
            killer,
            pid,
            reader,
            writer,
            master,
        } = spawn_pty_process(&program, &script, &cwd_path, &shell, distro.as_deref())?;

        let output = Arc::new(Mutex::new(Vec::<u8>::new()));
        let status = Arc::new(Mutex::new(CommandStatus {
            running: true,
            ..Default::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let (input_tx, input_rx) = mpsc::channel::<Vec<u8>>();
        let writer = Arc::new(Mutex::new(writer));

        // Reader: buffer everything the command prints and answer cursor
        // queries so the child can start.
        let reader_output = Arc::clone(&output);
        spawn_reader(reader, Arc::clone(&writer), master, move |data| {
            if let Ok(mut buffer) = reader_output.lock() {
                buffer.extend_from_slice(&data);
            }
        });
        // Writer: feed input sent through `write_stdin`.
        let writer_input = Arc::clone(&writer);
        std::thread::spawn(move || {
            for data in input_rx {
                let Ok(mut writer) = writer_input.lock() else {
                    break;
                };
                if writer.write_all(&data).is_err() {
                    break;
                }
                let _ = writer.flush();
            }
        });

        let id = self.next_command_id.fetch_add(1, Ordering::SeqCst);
        let started = Instant::now();
        let session = Arc::new(CommandSession {
            session_key: key.clone(),
            command: command.clone(),
            shell: shell.clone(),
            cwd: cwd.clone(),
            output: Arc::clone(&output),
            status: Arc::clone(&status),
            input_tx: Mutex::new(Some(input_tx)),
            cancel: Arc::clone(&cancel),
            started,
        });
        if let Ok(mut commands) = self.commands.lock() {
            commands.insert(id, Arc::clone(&session));
        }

        // Supervisor: notices the process exit, cancellation or timeout, and
        // carries the final directory over to the conversation's session.
        let timeout = Duration::from_millis(
            request
                .timeout_ms
                .unwrap_or(300_000)
                .clamp(1_000, MAX_TIMEOUT_MS),
        );
        let supervisor_status = Arc::clone(&status);
        let supervisor_cancel = Arc::clone(&cancel);
        let supervisor_output = Arc::clone(&output);
        let supervisor_killer = Arc::new(Mutex::new(killer));
        let supervisor_session_key = key.clone();
        let supervisor_shell = shell.clone();
        let supervisor_sessions = Arc::clone(&self.sessions);
        let mut child = child;
        std::thread::spawn(move || {
            let mut exit_code: Option<i32> = None;
            let mut cancelled = false;
            let mut timed_out = false;
            loop {
                match child.try_wait() {
                    Ok(Some(exit)) => {
                        exit_code = Some(exit.exit_code() as i32);
                        break;
                    }
                    Ok(None) => {}
                    Err(_) => {
                        exit_code = Some(1);
                        break;
                    }
                }
                if supervisor_cancel.load(Ordering::SeqCst) {
                    if let Some(pid) = pid {
                        kill_process_tree(pid);
                    }
                    if let Ok(mut killer) = supervisor_killer.lock() {
                        let _ = killer.kill();
                    }
                    cancelled = true;
                    break;
                }
                if started.elapsed() >= timeout {
                    if let Some(pid) = pid {
                        kill_process_tree(pid);
                    }
                    if let Ok(mut killer) = supervisor_killer.lock() {
                        let _ = killer.kill();
                    }
                    timed_out = true;
                    break;
                }
                std::thread::sleep(POLL_INTERVAL);
            }
            // Give the reader a moment to flush the last output, then keep the
            // directory the command ended in for the next command. Only then is
            // the command marked finished, so callers never observe a finished
            // command whose final output or directory has not landed yet.
            std::thread::sleep(Duration::from_millis(40));
            let text = {
                let data = supervisor_output.lock().unwrap_or_else(|e| e.into_inner());
                strip_ansi(&String::from_utf8_lossy(&data))
            };
            let (_, ended_in) = split_cwd_report(&text);
            if usable_session_dir(&supervisor_shell, &ended_in)
                && let Ok(sessions) = supervisor_sessions.lock()
                && let Some(session) = sessions.get(&supervisor_session_key)
                && let Ok(mut current) = session.cwd.lock()
            {
                *current = session_dir(&supervisor_shell, &ended_in);
            }
            let mut current = supervisor_status.lock().unwrap_or_else(|e| e.into_inner());
            current.running = false;
            current.exit_code = exit_code;
            current.cancelled = cancelled;
            current.timed_out = timed_out;
        });

        let (text, state) =
            self.wait_command(&session, 0, request.yield_time_ms, on_output.as_ref());
        let running = state.running;
        if !running {
            self.apply_command_cwd(&session);
            self.remove_command(id);
        }
        let (capped, truncated) = cap_output(strip_cwd_report(&text), request.max_output_chars);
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
    }

    /// Wait for a running command, optionally writing input first. Returns
    /// the output produced since `offset`.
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
                let data = session.output.lock().unwrap_or_else(|e| e.into_inner());
                let state = *session.status.lock().unwrap_or_else(|e| e.into_inner());
                // While the command is still running a chunk can end in the
                // middle of the directory marker: keep those bytes for the
                // next poll instead of emitting a fragment.
                let next_offset = if state.running {
                    hold_back_partial_marker(&data, data.len()).max(emitted)
                } else {
                    data.len()
                };
                let text = if next_offset > emitted {
                    String::from_utf8_lossy(&data[emitted..next_offset]).into_owned()
                } else {
                    String::new()
                };
                (text, next_offset, state)
            };
            if !text.is_empty() {
                if let Some(callback) = on_output {
                    callback(&text);
                }
                emitted = next_offset;
            }
            if !state.running || Instant::now() >= deadline {
                let data = session.output.lock().unwrap_or_else(|e| e.into_inner());
                let text = if data.len() > offset {
                    String::from_utf8_lossy(&data[offset..]).into_owned()
                } else {
                    String::new()
                };
                return (text, state);
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    /// Carry the directory a finished command ended in over to the
    /// conversation's session. Done synchronously before the caller gets the
    /// final result, so the next command already starts in the new directory.
    fn apply_command_cwd(&self, session: &CommandSession) {
        let text = {
            let data = session.output.lock().unwrap_or_else(|e| e.into_inner());
            strip_ansi(&String::from_utf8_lossy(&data))
        };
        let (_, ended_in) = split_cwd_report(&text);
        if !usable_session_dir(&session.shell, &ended_in) {
            return;
        }
        if let Ok(sessions) = self.sessions.lock()
            && let Some(parent) = sessions.get(&session.session_key)
            && let Ok(mut current) = parent.cwd.lock()
        {
            *current = session_dir(&session.shell, &ended_in);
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
        let offset = session
            .output
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len();
        if !chars.is_empty() {
            session.write_input(chars.as_bytes())?;
        }
        let (text, state) = self.wait_command(&session, offset, yield_time_ms, on_output.as_ref());
        let running = state.running;
        if !running {
            self.apply_command_cwd(&session);
            self.remove_command(session_id);
        }
        let (capped, truncated) = cap_output(strip_cwd_report(&text), max_output_chars);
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

    /// Directory the conversation's session is currently in.
    pub fn current_dir(&self, conversation_id: &str) -> Option<String> {
        let sessions = self.sessions.lock().ok()?;
        let session = sessions.get(conversation_id)?;
        session.cwd.lock().ok().map(|cwd| cwd.clone())
    }

    /// Directory a conversation's session for a specific shell is in.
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

    /// Set the conversation's current directory (used by the terminal panel).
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

    /// Close one conversation's session and any commands it still runs.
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
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.retain(|key, _| key != conversation_id && !key.starts_with(&prefix));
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
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.clear();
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

/// Run one command in the conversation's kernel terminal from the settings
/// panel. It shares the session directory with the chat tools, so a `cd` in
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

#[cfg(test)]
mod tests {
    use super::*;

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
        let cd = format!("Set-Location -LiteralPath '{}'", temp.display());
        terminal.exec(request(&cd), None, None).expect("cd runs");
        let here = terminal
            .exec(request("(Get-Location).Path"), None, None)
            .expect("pwd runs");
        assert!(
            here.output
                .to_lowercase()
                .contains(&temp.to_string_lossy().to_lowercase()),
            "expected {:?} to contain {:?}",
            here.output,
            temp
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
                .contains(&temp.to_string_lossy().to_lowercase()),
            "other conversation must not inherit the directory: {:?}",
            other.output
        );
        terminal.close_all();
    }

    #[test]
    fn real_command_session_can_be_waited_and_keeps_directory() {
        let terminal = KernelTerminal::default();
        let temp = std::env::temp_dir().join("polaris-kernel-async");
        std::fs::create_dir_all(&temp).expect("temp dir");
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
            .write_stdin(session_id, "", 10_000, 12_000, None)
            .expect("wait returns");
        assert!(!finished.running, "command should be finished");
        assert_eq!(finished.exit_code, Some(0), "output: {:?}", finished.output);
        assert!(
            finished.output.contains("later-output"),
            "output: {:?}",
            finished.output
        );
        assert!(
            !finished.output.contains(CWD_MARKER),
            "the internal directory report must never reach the output: {:?}",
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
                .contains(&temp.to_string_lossy().to_lowercase()),
            "expected {:?} to contain {:?}",
            here.output,
            temp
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
            !first.output.contains(CWD_MARKER),
            "internal marker leaked: {:?}",
            first.output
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
            .write_stdin(session_id, "", 20_000, 12_000, None)
            .expect("wait returns");
        assert!(!finished.running, "command should be finished");
        assert_eq!(finished.exit_code, Some(0), "output: {:?}", finished.output);
        assert!(
            finished.output.contains("wsl-later"),
            "output: {:?}",
            finished.output
        );
        assert!(
            !finished.output.contains(CWD_MARKER),
            "the internal directory report must never reach the output: {:?}",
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

    #[test]
    fn cwd_report_is_stripped_from_async_output() {
        let text = "kernel-async-ok\n\n__POLARIS_CWD__C:\\Users\\demo\n";
        assert_eq!(strip_cwd_report(text), "kernel-async-ok");
        let plain = "just output\n";
        assert_eq!(strip_cwd_report(plain), "just output");
        // A chunk ending in the middle of the marker is held back.
        let chunk = b"hello __POLARIS_C";
        assert_eq!(
            hold_back_partial_marker(chunk, chunk.len()),
            chunk.len() - "__POLARIS_C".len()
        );
        let complete = b"hello __POLARIS_CWD__C:\\x\n";
        assert_eq!(
            hold_back_partial_marker(complete, complete.len()),
            complete.len()
        );
    }
}
