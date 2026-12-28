//! `python_exec`: a script under a runner that enforces the call's network and write rules.
//! The rules keep an agent's ordinary mistakes out; they are not a sandbox.

mod runtime;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use nerve_compat::regex::Regex;
use nerve_compat::{json as js_json, number, order, text};
use nerve_contracts::{AgentResultProfileId, ToolExecutionResult};
use nerve_process::executable::{environment_value, set_environment_value};
use nerve_process::process::{MEMORY_LIMIT_NOTICE, SpawnSpec, spawn};
use nerve_process::shell::process_environment;
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use super::cwd::resolve_command_cwd;
use super::files::failed;
use super::path::{not_found_message, resolve_tool_path};
use super::process::{OutputSink, ProcessResult, Wording, build_result, python_policy, run_to_end};
use crate::ToolError;
pub use runtime::{PythonRuntime, RuntimeOptions, resolve_runtime, unavailable_message};

const RUNNER: &str = include_str!("runner.py");
const DEFAULT_TIMEOUT_SECONDS: f64 = 60.0;
const MAX_TIMEOUT_SECONDS: f64 = 600.0;
const MAX_ARTIFACTS: usize = 100;

static SENSITIVE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::with_flags(
        "authorization|cookie|token|apikey|api_key|password|passwd|secret|credential|private.?key|nerve_daemon_token",
        "i",
    )
    .expect("the pattern is valid")
});

/// What one call needs.
#[derive(Clone)]
pub struct PythonContext {
    pub cwd: PathBuf,
    /// Resolved by the caller; without one the call answers with [`unavailable_message`].
    pub runtime: PythonRuntime,
    pub allow_network: bool,
    pub allow_file_write: bool,
    /// The call's `files` folder; else a temporary one that is removed when empty.
    pub artifact_dir: Option<PathBuf>,
    pub cancel: CancellationToken,
    pub output: Option<OutputSink>,
}

enum Source {
    Inline(String),
    File(PathBuf),
}

fn source(args: &Value, cwd: &Path) -> Result<Source, ToolError> {
    let (code, path) = (args.get("code"), args.get("path"));
    if code.is_some() == path.is_some() {
        return Err(ToolError::message(
            "Provide exactly one of tool arguments 'code' or 'path'.",
        ));
    }
    let non_empty = |value: &Value, name: &str| {
        value
            .as_str()
            .filter(|v| !text::trim(v).is_empty())
            .map(str::to_owned)
            .ok_or_else(|| {
                ToolError::message(format!(
                    "Tool argument '{name}' must be a non-empty string."
                ))
            })
    };
    if let Some(code) = code {
        return non_empty(code, "code").map(Source::Inline);
    }
    let input = path.unwrap_or(&Value::Null);
    let resolved = resolve_tool_path(cwd, &non_empty(input, "path")?);
    let Ok(info) = std::fs::metadata(&resolved) else {
        return Err(ToolError::message(not_found_message(
            input, &resolved, false,
        )));
    };
    if !info.is_file() {
        return Err(ToolError::message(format!(
            "Tool argument 'path' must point to a Python script file: {}",
            resolved.display()
        )));
    }
    Ok(Source::File(resolved))
}

fn timeout_seconds(value: Option<&Value>) -> f64 {
    match value.and_then(Value::as_f64).filter(|n| n.is_finite()) {
        Some(seconds) if seconds.floor() > 0.0 => seconds.floor().min(MAX_TIMEOUT_SECONDS),
        _ => DEFAULT_TIMEOUT_SECONDS,
    }
}

fn env_overrides(value: Option<&Value>) -> Result<Map<String, Value>, ToolError> {
    let invalid = |message: &str| Err(ToolError::message(format!("Tool argument 'env' {message}")));
    let Some(value) = value else {
        return Ok(Map::new());
    };
    let Some(map) = value.as_object() else {
        return invalid("must be an object of string values.");
    };
    for (key, raw) in map {
        let Some(raw) = raw.as_str() else {
            return invalid("must be an object of string values.");
        };
        if raw.contains('\0') {
            return invalid("contains an invalid value.");
        }
        if key.is_empty() || key.contains(['=', '\0']) {
            return invalid("contains an invalid environment key.");
        }
        if SENSITIVE_KEY.find(key).is_some() {
            return invalid(&format!(
                "contains sensitive-looking key '{key}'. The python_exec tool only accepts non-secret env overrides."
            ));
        }
    }
    Ok(map.clone())
}

/// The server's environment with the call's overrides and the interpreter's settings.
fn environment(
    mut env: HashMap<String, String>,
    overrides: &Map<String, Value>,
    windows: bool,
) -> HashMap<String, String> {
    // Python on Windows otherwise reads and writes files in the ANSI code page.
    if windows && environment_value(&env, "PYTHONUTF8").is_none() {
        env.insert("PYTHONUTF8".into(), "1".into());
    }
    for (key, value) in overrides {
        let value = value.as_str().unwrap_or_default();
        set_environment_value(&mut env, key, value, windows);
    }
    set_environment_value(&mut env, "PYTHONIOENCODING", "utf-8", windows);
    set_environment_value(&mut env, "PYTHONDONTWRITEBYTECODE", "1", windows);
    env
}

/// The files under `directory`, at most 100, without following links.
fn visit(directory: &Path, found: &mut Vec<(String, u64)>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        if found.len() >= MAX_ARTIFACTS {
            return;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            visit(&entry.path(), found);
        } else if kind.is_file() {
            let size = entry.metadata().map_or(0, |info| info.len());
            found.push((entry.path().to_string_lossy().into_owned(), size));
        }
    }
}

fn list_artifacts(directory: &Path) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    visit(directory, &mut found);
    found.sort_by(|a, b| order::locale_compare(&a.0, &b.0));
    found
}

fn footer_lines(artifacts: &[(String, u64)]) -> Vec<String> {
    if artifacts.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![format!("Python artifacts ({}):", artifacts.len())];
    lines.extend(
        artifacts
            .iter()
            .map(|(path, size)| format!("- {path} ({})", number::format_byte_size(*size))),
    );
    if artifacts.len() >= MAX_ARTIFACTS {
        lines.push(format!(
            "- ... artifact list capped at {MAX_ARTIFACTS} files"
        ));
    }
    lines
}

fn claim(path: &str, size: u64, index: usize) -> Value {
    let extension = Path::new(path)
        .extension()
        .map(|e| text::to_lower_case(&e.to_string_lossy()))
        .unwrap_or_default();
    let (kind, media_type) = match extension.as_str() {
        "md" | "markdown" => ("markdown", "text/markdown".to_owned()),
        "json" => ("json", "application/json".to_owned()),
        "jsonl" => ("jsonl", "application/x-ndjson".to_owned()),
        "txt" | "log" | "csv" | "tsv" | "py" | "js" | "ts" => ("text", "text/plain".to_owned()),
        "jpg" => ("image", "image/jpeg".to_owned()),
        "png" | "jpeg" | "gif" | "webp" => ("image", format!("image/{extension}")),
        _ => ("binary", "application/octet-stream".to_owned()),
    };
    let textual = matches!(kind, "markdown" | "json" | "jsonl" | "text");
    let mut format = json!({ "kind": kind, "mediaType": media_type });
    if textual {
        format["encoding"] = "utf-8".into();
    }
    let tools = if kind == "image" {
        json!(["read"])
    } else if textual {
        json!(["read", "grep"])
    } else {
        json!([])
    };
    json!({
        "id": format!("python_artifact_{}", index + 1),
        "role": "primary_result",
        "path": path,
        "format": format,
        "bytes": size,
        "label": format!("Python artifact {}", index + 1),
        "recommendedTools": tools,
    })
}

fn temporary(prefix: &str, parent: &Path) -> Result<PathBuf, ToolError> {
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(parent)
        .map(tempfile::TempDir::keep)
        .map_err(|error| failed(&error, "mkdtemp", Some(parent)))
}

/// Removes a directory when the call ends, however it ends.
struct Removed(Option<PathBuf>);

impl Drop for Removed {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

fn create_private(directory: &Path) -> Result<(), ToolError> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(directory)
        .map_err(|error| failed(&error, "mkdir", Some(directory)))
}

pub async fn python_exec(
    context: &PythonContext,
    args: &Value,
) -> Result<ToolExecutionResult, ToolError> {
    let cwd = resolve_command_cwd(&context.cwd, args.get("cwd"))?;
    let source = source(args, &cwd)?;
    let timeout = timeout_seconds(args.get("timeout"));
    let overrides = env_overrides(args.get("env"))?;
    let aborted = || ToolError::Cancelled {
        message: "Python execution aborted.".to_owned(),
    };
    if context.cancel.is_cancelled() {
        return Err(aborted());
    }

    let work = temporary("nerve-python-", &std::env::temp_dir())?;
    let _work = Removed(Some(work.clone()));
    let artifact_dir = match &context.artifact_dir {
        Some(directory) => {
            create_private(directory)?;
            directory.clone()
        }
        None => {
            let base = std::env::temp_dir().join("nerve-python-artifacts");
            create_private(&base)?;
            temporary("run-", &base)?
        }
    };
    let mut empty_dir = Removed(context.artifact_dir.is_none().then(|| artifact_dir.clone()));

    let write = |path: &Path, content: &str| {
        std::fs::write(path, content).map_err(|error| failed(&error, "open", Some(path)))
    };
    let runner = work.join("runner.py");
    write(&runner, RUNNER)?;
    let (user_path, input_mode) = match &source {
        Source::Inline(code) => {
            let path = work.join("user.py");
            write(&path, code)?;
            (path, "inline")
        }
        Source::File(path) => (path.clone(), "file"),
    };

    let artifact_dir_text = artifact_dir.to_string_lossy().into_owned();
    let policy = json!({
        "allowNetwork": context.allow_network,
        "allowFileWrite": context.allow_file_write,
        "artifactDir": artifact_dir_text,
    });
    let mut env = environment(process_environment(), &overrides, cfg!(windows));
    let flag = |on: bool| if on { "1" } else { "0" }.to_owned();
    env.insert(
        "NERVE_PYTHON_ALLOW_NETWORK".into(),
        flag(context.allow_network),
    );
    env.insert(
        "NERVE_PYTHON_ALLOW_FILEWRITE".into(),
        flag(context.allow_file_write),
    );
    env.insert(
        "NERVE_PYTHON_ARTIFACT_DIR".into(),
        artifact_dir_text.clone(),
    );

    let mut command_args = context.runtime.args.clone();
    command_args.extend([
        "-u".to_owned(),
        "-B".to_owned(),
        runner.to_string_lossy().into_owned(),
        user_path.to_string_lossy().into_owned(),
        js_json::stringify_value(&policy),
    ]);
    let process = spawn(SpawnSpec {
        command: context.runtime.command.to_string_lossy().into_owned(),
        args: command_args,
        cwd: Some(cwd.to_string_lossy().into_owned()),
        env: Some(env),
        policy: python_policy(timeout * 1000.0),
        detach_output_after_exit: false,
    })
    .map_err(|error| ToolError::message(error.to_string()))?;
    let wording = Wording {
        subject: "Python",
        aborted: "Python execution aborted.",
    };
    let closed = run_to_end(
        process,
        &context.cancel,
        Some(timeout),
        wording,
        context.output.as_ref(),
    )
    .await?;

    let artifacts = list_artifacts(&artifact_dir);
    if !artifacts.is_empty() {
        empty_dir.0 = None;
    }
    let mut env_keys: Vec<&String> = overrides.keys().collect();
    env_keys.sort_by(|a, b| order::compare_code_units(a, b));
    let mut details = Map::new();
    details.insert(
        "executable".into(),
        context.runtime.display_path.clone().into(),
    );
    details.insert("version".into(), context.runtime.version.clone().into());
    details.insert("timeoutSeconds".into(), json!(timeout as u64));
    details.insert("allowNetwork".into(), context.allow_network.into());
    details.insert("allowFileWrite".into(), context.allow_file_write.into());
    details.insert("envKeys".into(), json!(env_keys));
    details.insert("inputMode".into(), input_mode.into());
    if let Source::File(path) = &source {
        details.insert("scriptPath".into(), path.to_string_lossy().into());
    }
    if !artifacts.is_empty() {
        details.insert("artifactDir".into(), artifact_dir_text.into());
    }
    details.insert(
        "artifacts".into(),
        artifacts
            .iter()
            .map(|(path, size)| json!({ "path": path, "size": size }))
            .collect(),
    );
    let claims: Vec<Value> = artifacts
        .iter()
        .enumerate()
        .map(|(index, (path, size))| claim(path, *size, index))
        .collect();
    details.insert("outputLimits".into(), json!({ "artifacts": claims }));

    let mut footer_lines = footer_lines(&artifacts);
    if closed.memory_limit {
        footer_lines.push(MEMORY_LIMIT_NOTICE.to_owned());
    }
    build_result(ProcessResult {
        closed,
        subject: "Python",
        file_prefix: "nerve-python",
        artifact_dir: Some(&artifact_dir),
        details,
        footer_lines,
        profile: Some(AgentResultProfileId::ScriptOutput),
    })
    .await
}

#[cfg(all(test, unix))]
#[path = "tests/mod.rs"]
mod tests;
