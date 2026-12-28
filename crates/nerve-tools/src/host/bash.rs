//! `bash`: checked and prepared before admission, so that the approval shows what will run.

use nerve_compat::json::WholeNumber as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use nerve_compat::regex::BoundedRegex;
use nerve_compat::text;
use nerve_contracts::{ToolCallOrigin, ToolProgress};
use nerve_core::ports::{
    BackgroundProcess, Dispatch, PortError, PortResult, ProcessEnd, ProgressSink, ToolOutcome,
};
use nerve_process::process::OutputStream;
use nerve_process::shell::PreparedShell;
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use super::CommandSlots;
use super::settings::{BashSettings, Readiness, Ready, ShellCommand, ShellHost, StartShell};
use crate::catalog::ToolDefinition;
use crate::exec::process::OutputSink;
use crate::projection::{ProcessOutput, process_output};

const PATTERN_LIMIT: Duration = Duration::from_millis(200);

fn http(ready: &str) -> bool {
    let lower = ready.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// The argument checks of the reference, in its order. `bash` has no schema check at
/// admission.
pub fn check_arguments(
    definition: &ToolDefinition,
    settings: &BashSettings,
    args: &Map<String, Value>,
) -> PortResult<()> {
    let invalid = || PortError::new("Invalid bash arguments");
    let built = definition
        .with_bash_settings(
            settings.auto_promotion,
            settings.promote_after_ms,
            settings.max_timeout_ms,
        )
        .map_err(|error| PortError::new(error.to_string()))?;
    let schema: Value = serde_json::from_str(built.parameters.get())
        .map_err(|error| PortError::new(error.to_string()))?;
    let known = |key: &String| schema["properties"].get(key).is_some();
    let typed = |key: &str, check: fn(&Value) -> bool| args.get(key).is_none_or(check);
    let max_seconds = settings.max_timeout_ms / 1000;
    let timeout_ok = settings.auto_promotion
        || args
            .get("timeout")
            .and_then(Value::as_f64)
            .is_some_and(|n| n.fract() == 0.0 && n >= 1.0 && n <= max_seconds as f64);
    if !args.keys().all(known)
        || !args.get("command").is_some_and(Value::is_string)
        || !typed("cwd", Value::is_string)
        || !typed("background", Value::is_boolean)
        || !typed("projectEnvironment", Value::is_boolean)
        || !typed("ready", Value::is_string)
        || !timeout_ok
    {
        return Err(invalid());
    }
    if text::trim(args["command"].as_str().unwrap_or_default()).is_empty() {
        return Err(PortError::new("bash requires a command"));
    }
    if args.contains_key("ready") && args.get("background") != Some(&Value::Bool(true)) {
        return Err(PortError::new("ready requires background:true"));
    }
    if let Some(ready) = args.get("ready").and_then(Value::as_str) {
        if http(ready) {
            nerve_net::Url::parse(ready).map_err(|_| PortError::new("Invalid URL"))?;
        } else {
            BoundedRegex::new(ready, "", PATTERN_LIMIT).map_err(|error| {
                PortError::new(format!("Invalid regular expression: /{ready}/: {error}"))
            })?;
        }
    }
    Ok(())
}

pub struct BashDispatch {
    pub shell: Arc<dyn ShellHost>,
    pub commands: CommandSlots,
    pub origin: ToolCallOrigin,
    pub prepared: PreparedShell,
    pub settings: BashSettings,
    pub args: Map<String, Value>,
    pub cwd: String,
    pub artifact_dir: std::path::PathBuf,
    pub cancel: CancellationToken,
    pub progress: ProgressSink,
}

pub(super) fn aborted() -> PortError {
    PortError {
        message: "This operation was aborted".to_owned(),
        details: None,
        cancelled: true,
    }
}

fn end_name(end: ProcessEnd) -> &'static str {
    match end {
        ProcessEnd::Completed => "completed",
        ProcessEnd::Failed => "failed",
        ProcessEnd::TimedOut => "timed_out",
        ProcessEnd::Cancelled => "cancelled",
    }
}

/// Live output until the call returns.
struct Live(Arc<AtomicBool>);

impl Live {
    fn new(progress: ProgressSink) -> (Self, OutputSink) {
        let open = Arc::new(AtomicBool::new(true));
        let gate = open.clone();
        let sink: OutputSink = Arc::new(move |stream, chunk| {
            if gate.load(Ordering::Acquire) {
                let stream = match stream {
                    OutputStream::Stdout => "stdout",
                    OutputStream::Stderr => "stderr",
                };
                progress(ToolProgress {
                    chunk,
                    stream: Some(stream.to_owned()),
                });
            }
        });
        (Self(open), sink)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The text and record of a command's capture so far.
async fn project(
    command: &Arc<dyn ShellCommand>,
    status: &str,
    exit_code: Option<i64>,
) -> PortResult<(String, Value, Value)> {
    let file = command.output_file().to_path_buf();
    let files = json!({ "combined": file.to_string_lossy() });
    let projected = process_output(ProcessOutput {
        combined_file: Some(file),
        status: Some(status.to_owned()),
        exit_code,
        ..ProcessOutput::default()
    })
    .await
    .map_err(|error| PortError::new(error.to_string()))?;
    let snapshot = serde_json::to_value(projected.snapshot)
        .map_err(|error| PortError::new(error.to_string()))?;
    Ok((projected.text, snapshot, files))
}

impl BashDispatch {
    fn start(&self, timeout: Option<Duration>, on_output: Option<OutputSink>) -> StartShell {
        StartShell {
            prepared: self.prepared.clone(),
            artifact_dir: self.artifact_dir.clone(),
            timeout,
            on_output,
        }
    }

    fn launch(command: &Arc<dyn ShellCommand>) -> PortResult<Value> {
        serde_json::to_value(command.launch()).map_err(|error| PortError::new(error.to_string()))
    }

    async fn background(self) -> PortResult<ToolOutcome> {
        let ready = self.args.get("ready").and_then(Value::as_str).map(|ready| {
            if http(ready) {
                Ready::Url(ready.to_owned())
            } else {
                Ready::Pattern(ready.to_owned())
            }
        });
        let command = self.shell.start(self.start(None, None)).await?;
        if self.cancel.is_cancelled() {
            command.cancel().await?;
            return Err(aborted());
        }
        // The same call still gets the verdict along with the process.
        let content = match &ready {
            None => String::new(),
            Some(ready) => match command.await_readiness(ready, &self.cancel).await? {
                Readiness::Ready { url: Some(url) } => format!("Ready: {url}"),
                Readiness::Ready { url: None } => "Ready: matched".to_owned(),
                Readiness::TimedOut => "Not ready after 60s".to_owned(),
                Readiness::Exited => format!("Exited: {}", end_name(command.wait().await?.status)),
            },
        };
        let result = json!({
            "content": content,
            "details": {
                "launch": Self::launch(&command)?,
                "backgroundStart": true,
                "processStatusIncluded": true,
                "cwd": self.cwd,
            },
        });
        let process: Arc<dyn BackgroundProcess> = command;
        Ok(ToolOutcome::Backgrounded { process, result })
    }

    async fn foreground(self) -> PortResult<ToolOutcome> {
        let (live, sink) = Live::new(self.progress.clone());
        let promote = self
            .settings
            .auto_promotion
            .then(|| Duration::from_millis(self.settings.promote_after_ms));
        let timeout = match promote {
            Some(_) => None,
            None => self.args["timeout"].whole_u64().map(Duration::from_secs),
        };
        let command = self.shell.start(self.start(timeout, Some(sink))).await?;
        let exit = tokio::select! {
            biased;
            () = self.cancel.cancelled() => None,
            exit = command.wait() => Some(Some(exit?)),
            () = tokio::time::sleep(promote.unwrap_or_default()), if promote.is_some() => Some(None),
        };
        drop(live);
        let Some(exit) = exit.filter(|_| !self.cancel.is_cancelled()) else {
            command.cancel().await?;
            return Err(aborted());
        };
        let launch = Self::launch(&command)?;
        let Some(exit) = exit else {
            let (content, snapshot, files) = project(&command, "running", None).await?;
            let result = json!({
                "content": content,
                "details": {
                    "agentProjectionSnapshot": snapshot,
                    "cwd": self.cwd,
                    "launch": launch,
                    "processStatusIncluded": true,
                    "outputFiles": files,
                },
            });
            let process: Arc<dyn BackgroundProcess> = command;
            return Ok(ToolOutcome::Backgrounded { process, result });
        };
        // The capture file holds the full output; the result keeps only its projection.
        let status = end_name(exit.status);
        let (content, snapshot, files) = project(&command, status, exit.exit_code).await?;
        let mut result = Map::new();
        if let Some(code) = exit.exit_code {
            result.insert("exitCode".into(), code.into());
        }
        result.insert("content".into(), content.into());
        result.insert(
            "details".into(),
            json!({
                "agentProjectionSnapshot": snapshot,
                "launch": launch,
                "exitCode": exit.exit_code,
                "status": status,
                "processStatusIncluded": true,
                "outputFiles": files,
                "cwd": self.cwd,
            }),
        );
        Ok(ToolOutcome::Completed {
            result: result.into(),
        })
    }
}

#[async_trait]
impl Dispatch for BashDispatch {
    async fn run(self: Box<Self>, _approved_by_user: bool) -> PortResult<ToolOutcome> {
        if self.cancel.is_cancelled() {
            return Err(aborted());
        }
        if self.args.get("background") == Some(&Value::Bool(true)) {
            self.background().await
        } else {
            let slots = self.commands.clone();
            let _slot = slots.acquire(self.origin, &self.cancel).await?;
            self.foreground().await
        }
    }
}
