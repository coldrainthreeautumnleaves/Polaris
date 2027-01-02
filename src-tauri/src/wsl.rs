//! Windows Subsystem for Linux discovery.
//!
//! The WSL terminal runs commands through wsl.exe. This module locates the
//! launcher, enumerates the installed distributions and validates the
//! distribution a command was asked to run in before a process is started.

use serde::Serialize;
use std::path::PathBuf;

/// One distribution reported by `wsl --list --verbose`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WslDistro {
    pub name: String,
    pub state: String,
    pub version: u32,
    pub is_default: bool,
}

/// What the terminal page needs to offer WSL: whether it is usable, the
/// installed distributions and the system default distribution.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WslStatus {
    pub available: bool,
    pub distros: Vec<WslDistro>,
    pub default_distro: Option<String>,
    pub error: Option<String>,
}

fn run_wsl(args: &[&str]) -> Result<(bool, String, String), String> {
    let program = crate::terminal::resolve_shell_program("wsl")
        .ok_or_else(|| crate::messages::wsl::NOT_INSTALLED.to_string())?;
    let mut command = std::process::Command::new(program);
    command.args(args);
    // Make wsl.exe print UTF-8 instead of the console's UTF-16.
    command.env("WSL_UTF8", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(crate::messages::wsl::launch_failed)?;
    Ok((
        output.status.success(),
        decode(&output.stdout),
        decode(&output.stderr),
    ))
}

fn decode(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_start_matches('\u{feff}')
        .replace('\0', "")
        .trim()
        .to_string()
}

/// Parse the table from `wsl --list --verbose`:
/// `* Ubuntu-22.04    Stopped         2`. Header and "no distributions"
/// messages do not end in a version number and are skipped.
fn parse_distros(output: &str) -> Vec<WslDistro> {
    let mut distros = Vec::new();
    for raw in output.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (is_default, rest) = match line.strip_prefix('*') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, line),
        };
        let tokens: Vec<&str> = rest.split_whitespace().collect();
        if tokens.len() < 3 {
            continue;
        }
        let Ok(version) = tokens[tokens.len() - 1].parse::<u32>() else {
            continue;
        };
        if !(1..=2).contains(&version) {
            continue;
        }
        let state = tokens[tokens.len() - 2].to_string();
        let name = tokens[..tokens.len() - 2].join(" ");
        if name.is_empty() {
            continue;
        }
        distros.push(WslDistro {
            name,
            state,
            version,
            is_default,
        });
    }
    distros
}

/// Installed distributions in the order WSL reports them. An empty list means
/// WSL itself is usable but no distribution has been installed yet.
pub fn list_distros() -> Result<Vec<WslDistro>, String> {
    let (success, stdout, stderr) = run_wsl(&["--list", "--verbose"])?;
    let distros = parse_distros(&stdout);
    if !distros.is_empty() {
        return Ok(distros);
    }
    // Newer WSL reports "no installed distributions" with a zero exit code and
    // no table; an installation that is missing fails `--version` as well.
    let (version_ok, _, _) = run_wsl(&["--version"])?;
    if success || version_ok {
        Ok(distros)
    } else {
        let detail = if stderr.is_empty() { stdout } else { stderr };
        Err(crate::messages::wsl::list_failed(&detail))
    }
}

pub fn status() -> WslStatus {
    match list_distros() {
        Ok(distros) => WslStatus {
            available: true,
            default_distro: distros
                .iter()
                .find(|distro| distro.is_default)
                .map(|distro| distro.name.clone()),
            distros,
            error: None,
        },
        Err(error) => WslStatus {
            available: false,
            distros: Vec::new(),
            default_distro: None,
            error: Some(error),
        },
    }
}

/// Fail with a clear message before spawning a process when WSL is missing or
/// the requested distribution is not installed. `None` means the default
/// distribution; at least one distribution must exist for that to work.
pub fn ensure_usable(distro: Option<&str>) -> Result<(), String> {
    let distros = list_distros()?;
    if distros.is_empty() {
        return Err(crate::messages::wsl::NO_DISTROS.to_string());
    }
    if let Some(name) = distro
        && !distros.iter().any(|distro| distro.name == name)
    {
        return Err(crate::messages::wsl::unknown_distro(name));
    }
    Ok(())
}

/// Translate an absolute Windows drive path into its WSL mount path, e.g.
/// `D:\\work` becomes `/mnt/d/work`. Returns `None` for anything else.
pub fn windows_to_wsl_path(path: &str) -> Option<String> {
    let trimmed = path.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return None;
    }
    if bytes[2] != b'\\' && bytes[2] != b'/' {
        return None;
    }
    let drive = (bytes[0] as char).to_ascii_lowercase();
    let rest = trimmed[3..].replace('\\', "/");
    let rest = rest.trim_end_matches('/');
    if rest.is_empty() {
        Some(format!("/mnt/{drive}"))
    } else {
        Some(format!("/mnt/{drive}/{rest}"))
    }
}

/// PATH for wsl.exe with entries that do not exist on Windows removed. WSL
/// prints a "Failed to translate" warning for every missing entry in PATH,
/// which would otherwise leak into command output.
pub fn sanitized_path_env() -> Option<String> {
    let path = std::env::var_os("PATH")?;
    let kept: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|dir| dir.is_dir())
        .collect();
    if kept.is_empty() {
        return None;
    }
    std::env::join_paths(kept)
        .ok()
        .map(|joined| joined.to_string_lossy().into_owned())
}

/// One bash command followed by a report of the Linux directory it ended in,
/// using the same marker protocol as the PowerShell kernel session script.
pub fn script_for(command: &str) -> String {
    format!(
        "{command}\n__polaris_status=$?\nprintf '\\n__POLARIS_CWD__%s\\n' \"$PWD\"\nexit $__polaris_status\n"
    )
}

/// Launcher handed to `bash -lc`: the script is base64-encoded so Windows
/// quoting cannot alter it, and sourced in the current shell so stdin stays
/// the PTY (for exec_command) and the command's exit status is preserved.
pub fn launcher_for(script: &str) -> String {
    format!(
        "source <(printf %s {} | base64 -d)",
        base64(script.as_bytes())
    )
}

fn base64(input: &[u8]) -> String {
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

/// Query WSL from the settings terminal page without blocking the UI thread.
#[tauri::command]
pub async fn wsl_status() -> WslStatus {
    tauri::async_runtime::spawn_blocking(status)
        .await
        .unwrap_or_else(|_| WslStatus {
            available: false,
            distros: Vec::new(),
            default_distro: None,
            error: Some(crate::messages::wsl::STATUS_FAILED.to_string()),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_verbose_distro_table() {
        let text = "  NAME            STATE           VERSION\n\
                    * Ubuntu-22.04    Stopped         2\n\
                    Debian            Running         2\n\
                    Legacy Linux      Stopped         1\n";
        let distros = parse_distros(text);
        assert_eq!(distros.len(), 3);
        assert_eq!(distros[0].name, "Ubuntu-22.04");
        assert!(distros[0].is_default);
        assert_eq!(distros[0].state, "Stopped");
        assert_eq!(distros[0].version, 2);
        assert_eq!(distros[1].name, "Debian");
        assert!(!distros[1].is_default);
        assert_eq!(distros[2].name, "Legacy Linux");
        assert_eq!(distros[2].version, 1);
    }

    #[test]
    fn ignores_header_and_empty_messages() {
        let text = "Windows Subsystem for Linux has no installed distributions.\nUse 'wsl.exe --list --online' to list available distributions.\n";
        assert!(parse_distros(text).is_empty());
    }

    #[test]
    fn translates_windows_drive_paths_to_mount_paths() {
        assert_eq!(
            windows_to_wsl_path(r"D:\代码\desktop-agent-platform"),
            Some("/mnt/d/代码/desktop-agent-platform".into())
        );
        assert_eq!(windows_to_wsl_path(r"C:\"), Some("/mnt/c".into()));
        assert_eq!(windows_to_wsl_path("/root"), None);
        assert_eq!(windows_to_wsl_path(r"\\server\share"), None);
        assert_eq!(windows_to_wsl_path("relative\\dir"), None);
    }

    #[test]
    fn unknown_distro_is_reported() {
        // Pure message check: does not require WSL to be installed.
        let message = crate::messages::wsl::unknown_distro("Missing-Distro");
        assert!(message.contains("Missing-Distro"));
    }
}
