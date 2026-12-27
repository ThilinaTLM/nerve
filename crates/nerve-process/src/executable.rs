//! Finding and probing external programs: `PATH`, then the folders where package and
//! version managers put them. The order decides which program runs, so keep it.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nerve_compat::order::{LocaleOptions, locale_compare_with};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};

pub type Environment = HashMap<String, String>;

const WINDOWS_EXTENSIONS: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];
const MAX_BUFFER: usize = 4 * 1024 * 1024;
/// Orphaned descendants can hold the pipes open after a timeout.
const TIMEOUT_CLOSE_GRACE: Duration = Duration::from_secs(2);

/// Where to look for a program.
#[derive(Clone, Debug, Default)]
pub struct Locator {
    pub env: Environment,
    /// Else `HOME` of `env`.
    pub home: Option<PathBuf>,
    /// For a relative path.
    pub cwd: PathBuf,
    /// Searched after `PATH`.
    pub additional_directories: Vec<PathBuf>,
    /// Full paths tried last.
    pub additional_paths: Vec<String>,
}

/// The value of `name`, whatever its case (Windows writes `Path`).
pub fn environment_value<'a>(env: &'a Environment, name: &str) -> Option<&'a str> {
    env.get(name)
        .or_else(|| {
            env.iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        })
        .map(String::as_str)
}

/// Sets `name`. With `ignore_case` (Windows), other spellings of the name go first: a
/// program would otherwise get either value.
pub fn set_environment_value(env: &mut Environment, name: &str, value: &str, ignore_case: bool) {
    if ignore_case {
        env.retain(|key, _| !key.eq_ignore_ascii_case(name));
    }
    env.insert(name.to_owned(), value.to_owned());
}

fn names(command: &str, env: &Environment) -> Vec<String> {
    if !cfg!(windows) {
        return vec![command.to_owned()];
    }
    let lower = command.to_ascii_lowercase();
    if WINDOWS_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
        return vec![command.to_owned()];
    }
    let path_ext = environment_value(env, "PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD");
    let mut seen = HashSet::new();
    path_ext
        .split(';')
        .map(|ext| ext.trim().to_ascii_lowercase())
        .filter(|ext| WINDOWS_EXTENSIONS.contains(&ext.as_str()))
        .map(|ext| format!("{command}{ext}"))
        .filter(|name| seen.insert(name.clone()))
        .collect()
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(info) = std::fs::metadata(path) else {
        return false;
    };
    info.is_file() && may_execute(path)
}

#[cfg(unix)]
fn may_execute(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` is a NUL-terminated string that outlives the call.
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}

#[cfg(not(unix))]
fn may_execute(_path: &Path) -> bool {
    true
}

/// `path.resolve`: `.` and `..` are removed by name, without following links.
fn resolve(base: &Path, path: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for part in base.join(path).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The program `command` names, if there is one. Blocking.
pub fn locate(command: &str, locator: &Locator) -> Option<PathBuf> {
    let command = command.trim();
    if command.is_empty() {
        return None;
    }
    let env = &locator.env;
    let found = |path: PathBuf| is_executable_file(&path).then_some(path);
    if Path::new(command).is_absolute() || command.contains(['/', '\\']) {
        let base = if Path::new(command).is_absolute() {
            PathBuf::from(command)
        } else {
            resolve(&locator.cwd, command)
        };
        return names(&base.to_string_lossy(), env)
            .into_iter()
            .find_map(|candidate| found(candidate.into()));
    }
    let candidates = names(command, env);
    search_directories(locator)
        .iter()
        .find_map(|directory| {
            candidates
                .iter()
                .find_map(|candidate| found(directory.join(candidate)))
        })
        .or_else(|| {
            locator.additional_paths.iter().find_map(|path| {
                names(path, env)
                    .into_iter()
                    .find_map(|candidate| found(candidate.into()))
            })
        })
}

fn home(locator: &Locator) -> PathBuf {
    let from = |name: &str| locator.env.get(name).map(PathBuf::from);
    locator
        .home
        .clone()
        .or_else(|| {
            if cfg!(windows) {
                from("USERPROFILE").or_else(|| from("HOME"))
            } else {
                from("HOME").or_else(|| from("USERPROFILE"))
            }
        })
        .or_else(std::env::home_dir)
        .unwrap_or_default()
}

fn conventional_directories(env: &Environment, home: &Path) -> Vec<PathBuf> {
    let set = |name: &str| {
        let value = if cfg!(windows) {
            environment_value(env, name)
        } else {
            env.get(name).map(String::as_str)
        };
        value.filter(|value| !value.is_empty())
    };
    let under = |name: &str, child: &str| set(name).map(|value| Path::new(value).join(child));
    let explicit = [
        set("PNPM_HOME").map(PathBuf::from),
        under("VOLTA_HOME", "bin"),
        under("BUN_INSTALL", "bin"),
        set("UV_INSTALL_DIR").map(PathBuf::from),
    ];
    let in_home = |path: &str| Some(home.join(path));
    let rest = if cfg!(windows) {
        vec![
            in_home(".local/bin"),
            under("APPDATA", "npm"),
            under("LOCALAPPDATA", "pnpm"),
            in_home(".bun/bin"),
            in_home(".volta/bin"),
            in_home("scoop/shims"),
            under("ChocolateyInstall", "bin"),
            under("LOCALAPPDATA", "Microsoft/WindowsApps"),
        ]
    } else {
        let mac = |path: PathBuf| cfg!(target_os = "macos").then_some(path);
        vec![
            in_home(".local/bin"),
            in_home(".cargo/bin"),
            in_home(".bun/bin"),
            in_home(".volta/bin"),
            in_home(".asdf/shims"),
            in_home(".pyenv/shims"),
            in_home(".local/share/mise/shims"),
            mac(home.join("Library/pnpm")),
            mac("/opt/homebrew/bin".into()),
            Some("/usr/local/bin".into()),
            Some("/usr/bin".into()),
            Some("/bin".into()),
        ]
    };
    explicit.into_iter().chain(rest).flatten().collect()
}

/// The subdirectories of `root`, highest version first.
pub fn versions_newest_first(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let numeric = LocaleOptions {
        numeric: true,
        ..LocaleOptions::default()
    };
    names.sort_by(|a, b| locale_compare_with(b, a, numeric));
    names
}

fn version_manager_directories(home: &Path) -> Vec<PathBuf> {
    if cfg!(windows) {
        return Vec::new();
    }
    [
        (".nvm/versions/node", "bin"),
        (".fnm/node-versions", "installation/bin"),
    ]
    .into_iter()
    .flat_map(|(root, suffix)| {
        let root = home.join(root);
        versions_newest_first(&root)
            .into_iter()
            .map(move |version| root.join(version).join(suffix))
    })
    .collect()
}

/// The folders a bare program name is looked up in, in order. Blocking.
pub fn search_directories(locator: &Locator) -> Vec<PathBuf> {
    let home = home(locator);
    let delimiter = if cfg!(windows) { ';' } else { ':' };
    let inherited = environment_value(&locator.env, "PATH").unwrap_or_default();
    let mut seen = HashSet::new();
    inherited
        .split(delimiter)
        .map(PathBuf::from)
        .chain(locator.additional_directories.iter().cloned())
        .chain(conventional_directories(&locator.env, &home))
        .chain(version_manager_directories(&home))
        .filter_map(|path| {
            let text = path.to_string_lossy().trim().to_owned();
            let key = if cfg!(windows) {
                text.to_lowercase()
            } else {
                text.clone()
            };
            (!text.is_empty() && seen.insert(key)).then(|| PathBuf::from(text))
        })
        .collect()
}

/// `env` with the program's own folder first on `PATH`, so that it finds its siblings.
pub fn executable_environment(program: &Path, mut env: Environment) -> Environment {
    let key = env
        .keys()
        .find(|key| key.eq_ignore_ascii_case("PATH"))
        .cloned()
        .unwrap_or_else(|| "PATH".to_owned());
    let delimiter = if cfg!(windows) { ';' } else { ':' };
    if let Some(parent) = program.parent().filter(|p| !p.as_os_str().is_empty()) {
        let parent = parent.to_string_lossy();
        let value = match env.get(&key).filter(|value| !value.is_empty()) {
            Some(existing) => format!("{parent}{delimiter}{existing}"),
            None => parent.into_owned(),
        };
        env.insert(key, value);
    }
    env
}

/// How a short run ended.
#[derive(Debug, Clone, Default)]
pub struct RunResult {
    pub stdout: String,
    pub stderr: String,
    /// `None` when a signal ended it, it timed out or it did not start.
    pub status: Option<i32>,
    /// Why it did not start.
    pub error: Option<String>,
    pub timed_out: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Run {
    pub cwd: Option<PathBuf>,
    pub env: Environment,
    pub timeout: Option<Duration>,
}

async fn capture(stream: Option<impl AsyncRead + Unpin>, into: &mut Vec<u8>) {
    let Some(mut stream) = stream else { return };
    let mut chunk = [0; 8192];
    // Read past the limit, so that the child never blocks on a full pipe.
    while let Ok(read @ 1..) = stream.read(&mut chunk).await {
        let room = MAX_BUFFER.saturating_sub(into.len());
        into.extend_from_slice(&chunk[..read.min(room)]);
    }
}

fn terminate(child: &mut Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        // SAFETY: signals the child this process owns and has not yet reaped.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    }
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        // Shims run through cmd.exe, so the whole tree goes.
        use std::os::windows::process::CommandExt;
        // Its report must not reach the server's output.
        let _ = std::process::Command::new("taskkill")
            .args(["/pid", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .status();
    }
}

/// Runs a program to its end with bounded output, for version probes and lookups.
pub async fn run(program: &Path, args: &[&str], options: Run) -> RunResult {
    let mut command = Command::new(program);
    command
        .args(args)
        .env_clear()
        .envs(executable_environment(program, options.env))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(cwd) = options.cwd {
        command.current_dir(cwd);
    }
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut result = RunResult::default();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            result.error = Some(format!("spawn {}: {error}", program.display()));
            return result;
        }
    };
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    {
        let finished = async {
            let (status, (), ()) = tokio::join!(
                child.wait(),
                capture(stdout, &mut out),
                capture(stderr, &mut err)
            );
            status
        };
        tokio::pin!(finished);
        let limit = options.timeout.unwrap_or(Duration::MAX);
        match tokio::time::timeout(limit, &mut finished).await {
            Ok(status) => result.status = status.ok().and_then(|status| status.code()),
            Err(_) => result.timed_out = true,
        }
    }
    if result.timed_out {
        terminate(&mut child);
        let _ = tokio::time::timeout(TIMEOUT_CLOSE_GRACE, child.wait()).await;
    }
    result.stdout = String::from_utf8_lossy(&out).into_owned();
    result.stderr = String::from_utf8_lossy(&err).into_owned();
    result
}

#[cfg(all(test, unix))]
#[path = "tests/executable.rs"]
mod tests;
