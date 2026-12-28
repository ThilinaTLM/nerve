use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{Environment, Platform, process_environment};
use crate::executable::environment_value;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShellConfig {
    pub shell: String,
    pub args: Vec<String>,
}

impl ShellConfig {
    fn new(shell: impl Into<String>) -> Self {
        Self {
            shell: shell.into(),
            args: vec!["-c".to_string()],
        }
    }
}

/// The text is shown to users and models as it is.
#[derive(Debug, Eq, PartialEq, thiserror::Error)]
#[error("{0}")]
pub struct ShellError(pub String);

/// Exit status and standard output of a probe; `None` when it could not run.
type RunCommand<'a> = dyn Fn(&str, &[&str]) -> Option<(i32, String)> + 'a;

/// How the machine is inspected; tests replace it.
pub struct ShellLookup<'a> {
    pub platform: Platform,
    pub path_exists: Box<dyn Fn(&str) -> bool + 'a>,
    pub run_command: Box<RunCommand<'a>>,
}

impl ShellLookup<'_> {
    pub fn system() -> Self {
        Self {
            platform: Platform::current(),
            path_exists: Box::new(|path| Path::new(path).exists()),
            run_command: Box::new(run_probe),
        }
    }
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

fn run_probe(command: &str, args: &[&str]) -> Option<(i32, String)> {
    let mut builder = Command::new(command);
    builder
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        builder.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = builder.spawn().ok()?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    // `which` and `where` print a few lines, far below the pipe buffer.
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let output = child.wait_with_output().ok()?;
    Some((
        output.status.code()?,
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

/// `\` or `/` separated Windows paths compare case-insensitively.
fn normalize_windows(path: &str) -> String {
    path.replace('/', "\\")
        .split('\\')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("\\")
        .to_lowercase()
}

fn find_bash_on_path(env: &Environment, lookup: &ShellLookup<'_>) -> Option<String> {
    let result = match lookup.platform {
        Platform::Windows => (lookup.run_command)("where", &["bash.exe"]),
        Platform::MacOs => (lookup.run_command)("which", &["-a", "bash"]),
        Platform::Linux => (lookup.run_command)("which", &["bash"]),
    };
    let (status, stdout) = result?;
    if status != 0 || stdout.is_empty() {
        return None;
    }
    stdout
        .lines()
        .map(str::trim)
        .find(|path| {
            if path.is_empty() {
                return false;
            }
            match lookup.platform {
                Platform::MacOs => *path != "/bin/bash" && (lookup.path_exists)(path),
                Platform::Linux => true,
                Platform::Windows => {
                    // Both WSL launchers start a different operating system: the one in
                    // System32 and the Store's app execution alias.
                    let is_alias = normalize_windows(path).contains("\\microsoft\\windowsapps\\");
                    let root = environment_value(env, "SystemRoot")
                        .or_else(|| environment_value(env, "WINDIR"));
                    let is_wsl = root.filter(|root| !root.is_empty()).is_some_and(|root| {
                        normalize_windows(path)
                            == normalize_windows(&format!("{root}\\System32\\bash.exe"))
                    });
                    !is_wsl && !is_alias && (lookup.path_exists)(path)
                }
            }
        })
        .map(str::to_string)
}

/// Splits a Windows path into its directory and last part, on any platform.
fn split_windows(path: &str) -> (&str, &str) {
    let trimmed = path.trim_end_matches(['\\', '/']);
    match trimmed.rfind(['\\', '/']) {
        Some(index) => (&trimmed[..index], &trimmed[index + 1..]),
        None => ("", trimmed),
    }
}

fn is_windows_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with(['\\', '/'])
        || (bytes.len() > 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/'))
}

/// The bash commands run with: the configured path, else the platform's.
pub fn resolve_shell_config(
    shell_path: Option<&str>,
    env: &Environment,
    lookup: &ShellLookup<'_>,
) -> Result<ShellConfig, ShellError> {
    let exists = |path: &str| (lookup.path_exists)(path);
    if let Some(custom) = shell_path
        .map(nerve_compat::text::trim)
        .filter(|path| !path.is_empty())
    {
        return if exists(custom) {
            Ok(ShellConfig::new(custom))
        } else {
            Err(ShellError(format!("Custom shell path not found: {custom}")))
        };
    }
    // Windows names are in any case: a Git Bash parent passes `PROGRAMFILES`.
    let value = |name: &str| environment_value(env, name).filter(|value| !value.is_empty());

    if lookup.platform == Platform::Windows {
        let mut candidates = Vec::new();
        for name in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = value(name) {
                candidates.push(format!("{root}\\Git\\bin\\bash.exe"));
            }
        }
        if let Some(root) = value("LOCALAPPDATA") {
            let root = root.trim_end_matches(['\\', '/']);
            candidates.push(format!("{root}\\Programs\\Git\\bin\\bash.exe"));
        }
        if let Some(found) = candidates.iter().find(|path| exists(path)) {
            return Ok(ShellConfig::new(found.clone()));
        }
        if let Some(found) = find_bash_on_path(env, lookup) {
            return Ok(ShellConfig::new(found));
        }
        if let Some((0, stdout)) = (lookup.run_command)("where", &["git.exe"]) {
            for git in stdout.lines().map(str::trim) {
                if !is_windows_absolute(git) || !exists(git) {
                    continue;
                }
                let (directory, _) = split_windows(git);
                // Git for Windows exposes cmd/git.exe or bin/git.exe on PATH.
                let (root, name) = split_windows(directory);
                if !name.eq_ignore_ascii_case("cmd") && !name.eq_ignore_ascii_case("bin") {
                    continue;
                }
                for relative in ["bin\\bash.exe", "usr\\bin\\bash.exe"] {
                    let candidate = format!("{root}\\{relative}");
                    candidates.push(candidate.clone());
                    if exists(&candidate) {
                        return Ok(ShellConfig::new(candidate));
                    }
                }
            }
        }
        let searched: Vec<String> = candidates.iter().map(|path| format!("  {path}")).collect();
        return Err(ShellError(format!(
            "No bash shell found. Options:\n  1. Install Git for Windows: https://git-scm.com/download/win\n  2. Add bash.exe to PATH (Git Bash, MSYS2, Cygwin, etc.)\n  3. Set runtime.shellPath in Nerve settings\n\nSearched Git Bash in:\n{}",
            searched.join("\n")
        )));
    }

    // macOS ships an old /bin/bash; prefer a newer bash from PATH.
    if lookup.platform == Platform::MacOs
        && let Some(found) = find_bash_on_path(env, lookup)
    {
        return Ok(ShellConfig::new(found));
    }
    if exists("/bin/bash") {
        return Ok(ShellConfig::new("/bin/bash"));
    }
    if lookup.platform != Platform::MacOs
        && let Some(found) = find_bash_on_path(env, lookup)
    {
        return Ok(ShellConfig::new(found));
    }
    Ok(ShellConfig::new("sh"))
}

/// The real path of the shell that would be used, or `None` when there is none.
pub fn resolve_shell_path(shell_path: Option<&str>) -> Option<String> {
    let config =
        resolve_shell_config(shell_path, &process_environment(), &ShellLookup::system()).ok()?;
    nerve_compat::path::realpath(&config.shell)
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
}
