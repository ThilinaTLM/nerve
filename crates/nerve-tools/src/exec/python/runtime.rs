//! Which Python runs `python_exec`: the configured one, else `uv`'s, else the system's.

use nerve_compat::json::WholeNumber as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nerve_process::executable::{
    Environment, Locator, Run, RunResult, locate, run, versions_newest_first,
};
use serde_json::Value;

const MIN_VERSION: (i64, i64) = (3, 9);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const PROBE: &str = "import json, sys; print(json.dumps({'executable': sys.executable, 'version': sys.version.split()[0], 'versionInfo': list(sys.version_info[:3])}))";

/// A usable interpreter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonRuntime {
    pub command: PathBuf,
    pub args: Vec<String>,
    pub display_path: String,
    pub version: String,
    /// `manual`, `uv`, `path` or `windows_launcher`.
    pub source: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct RuntimeOptions {
    pub cwd: PathBuf,
    /// The interpreter from the settings; nothing else is tried when it is set.
    pub manual_path: Option<String>,
    pub env: Environment,
    pub home: Option<PathBuf>,
}

struct Candidate {
    command: &'static str,
    args: &'static [&'static str],
    source: &'static str,
    known_paths: Vec<String>,
}

fn candidates(options: &RuntimeOptions) -> Vec<Candidate> {
    let candidate = |command, source, known_paths: Vec<String>| Candidate {
        command,
        args: &[],
        source,
        known_paths,
    };
    if cfg!(windows) {
        let launcher = |command| Candidate {
            command,
            args: &["-3"],
            source: "windows_launcher",
            known_paths: Vec::new(),
        };
        return vec![
            candidate("python.exe", "path", windows_paths(options)),
            candidate("python3.exe", "path", Vec::new()),
            launcher("py.exe"),
            launcher("py"),
        ];
    }
    let known: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/opt/homebrew/bin/python3",
            "/usr/local/bin/python3",
            "/usr/bin/python3",
            "/Library/Frameworks/Python.framework/Versions/Current/bin/python3",
        ]
    } else {
        &["/usr/local/bin/python3", "/usr/bin/python3", "/bin/python3"]
    };
    vec![
        candidate(
            "python3",
            "path",
            known.iter().map(|p| (*p).to_owned()).collect(),
        ),
        candidate("python", "path", Vec::new()),
    ]
}

fn windows_paths(options: &RuntimeOptions) -> Vec<String> {
    let env = |name: &str| options.env.get(name).filter(|v| !v.is_empty());
    let home = options
        .home
        .clone()
        .or_else(|| {
            env("USERPROFILE")
                .or_else(|| env("HOME"))
                .map(PathBuf::from)
        })
        .or_else(std::env::home_dir)
        .unwrap_or_default();
    let roots = [
        env("LOCALAPPDATA").map(|dir| Path::new(dir).join("Programs/Python")),
        env("ProgramFiles").map(PathBuf::from),
        env("ProgramFiles(x86)").map(PathBuf::from),
    ];
    let mut paths: Vec<PathBuf> = Vec::new();
    for root in roots.into_iter().flatten() {
        let installed = |name: &String| {
            let lower = name.to_ascii_lowercase();
            lower
                .strip_prefix("python3")
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        };
        paths.extend(
            versions_newest_first(&root)
                .into_iter()
                .filter(installed)
                .map(|name| root.join(name).join("python.exe")),
        );
    }
    if let Some(local) = env("LOCALAPPDATA") {
        paths.push(Path::new(local).join("Microsoft/WindowsApps/python.exe"));
    }
    paths.push(home.join(".local/bin/python.exe"));
    paths
        .into_iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

async fn find(command: String, locator: Locator) -> Option<PathBuf> {
    tokio::task::spawn_blocking(move || locate(&command, &locator))
        .await
        .ok()
        .flatten()
}

fn failure(result: &RunResult, executable: &Path) -> String {
    let stderr = nerve_compat::text::trim(&result.stderr);
    if !stderr.is_empty() {
        return stderr.to_owned();
    }
    result.error.clone().unwrap_or_else(|| {
        let status = result
            .status
            .map_or_else(|| "null".to_owned(), |status| status.to_string());
        format!(
            "Python probe failed for {} with status {status}",
            executable.display()
        )
    })
}

/// Asks an interpreter for its path and version.
async fn probe(
    executable: PathBuf,
    args: &[&str],
    source: &'static str,
    env: &Environment,
) -> Result<PythonRuntime, String> {
    let mut all = args.to_vec();
    all.extend(["-c", PROBE]);
    let result = run(
        &executable,
        &all,
        Run {
            cwd: None,
            env: env.clone(),
            timeout: Some(PROBE_TIMEOUT),
        },
    )
    .await;
    if result.error.is_some() || result.status != Some(0) {
        return Err(failure(&result, &executable));
    }
    let parsed: Value = serde_json::from_str(nerve_compat::text::trim(&result.stdout))
        .map_err(|error| format!("Python probe returned invalid JSON: {error}"))?;
    let info: Vec<i64> = parsed["versionInfo"]
        .as_array()
        .map(|parts| parts.iter().filter_map(Value::whole_i64).collect())
        .unwrap_or_default();
    let (Some(path), Some(version), true) = (
        parsed["executable"].as_str(),
        parsed["version"].as_str(),
        info.len() >= 3,
    ) else {
        return Err("Python probe returned invalid metadata.".to_owned());
    };
    if (info[0], info[1]) < MIN_VERSION {
        return Err(format!(
            "Python {version} is too old; Python {}.{}+ is required.",
            MIN_VERSION.0, MIN_VERSION.1
        ));
    }
    let display_path = if path.is_empty() {
        executable.to_string_lossy().into_owned()
    } else {
        path.to_owned()
    };
    Ok(PythonRuntime {
        command: executable,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        display_path,
        version: version.to_owned(),
        source,
    })
}

async fn uv_python(options: &RuntimeOptions, locator: &Locator) -> Option<String> {
    let uv = find("uv".to_owned(), locator.clone()).await?;
    let mut env = options.env.clone();
    env.insert("UV_PYTHON_DOWNLOADS".to_owned(), "never".to_owned());
    let result = run(
        &uv,
        &["python", "find", "--no-project"],
        Run {
            cwd: Some(options.cwd.clone()),
            env,
            timeout: Some(PROBE_TIMEOUT),
        },
    )
    .await;
    if result.error.is_some() || result.status != Some(0) {
        return None;
    }
    result
        .stdout
        .lines()
        .map(nerve_compat::text::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

/// The interpreter, or why there is none. Never downloads one.
pub async fn resolve_runtime(options: &RuntimeOptions) -> Result<PythonRuntime, String> {
    let locator = Locator {
        env: options.env.clone(),
        home: options.home.clone(),
        cwd: options.cwd.clone(),
        ..Locator::default()
    };
    let manual = options
        .manual_path
        .as_deref()
        .map(nerve_compat::text::trim)
        .filter(|path| !path.is_empty());
    if let Some(manual) = manual {
        let Some(executable) = find(manual.to_owned(), locator).await else {
            return Err(format!("Python executable not found: {manual}"));
        };
        return probe(executable, &[], "manual", &options.env).await;
    }
    let mut last = "No Python executable found.".to_owned();
    if let Some(path) = uv_python(options, &locator).await
        && let Some(executable) = find(path, locator.clone()).await
    {
        match probe(executable, &[], "uv", &options.env).await {
            Ok(runtime) => return Ok(runtime),
            Err(error) => last = error,
        }
    }
    for candidate in candidates(options) {
        let locator = Locator {
            additional_paths: candidate.known_paths,
            ..locator.clone()
        };
        let Some(executable) = find(candidate.command.to_owned(), locator).await else {
            continue;
        };
        match probe(executable, candidate.args, candidate.source, &options.env).await {
            Ok(runtime) => return Ok(runtime),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// The error of a call without an interpreter. The one place an agent learns it has no
/// Python, so it also names the fallback for scripted edits while `quick_script` is on.
pub fn unavailable_message(quick_script_enabled: bool) -> String {
    let fallback = if quick_script_enabled {
        r#" For multi-file or pattern edits without Python, quick_script has files.edit (sdk.docs("files/editing"))."#
    } else {
        ""
    };
    format!(
        "python_exec: no usable Python interpreter is configured. Ask the user to set one in Settings → Tools → python_exec.{fallback}"
    )
}
