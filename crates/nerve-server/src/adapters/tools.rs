//! What the tool host of `nerve-tools` (area 07) needs from its neighbours: the
//! settings of a call (area 04) and the background commands (area 10).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use nerve_config::agent::service::{AgentService, Effective};
use nerve_config::capture::{Captures, StoredCapture, is_tool_enabled};
use nerve_config::paths::ConfigPaths;
use nerve_core::ports::{
    BackgroundProcess, HostCall, PortError, PortResult, ProcessEnd, ProcessExit, Processes,
};
use nerve_process::shell::{PrepareShell, ShellLaunchContext, prepare_shell, process_environment};
use nerve_tools::exec::python::{PythonRuntime, RuntimeOptions, resolve_runtime};
use nerve_tools::host::{
    BashSettings, Capture, Captured, HostSettings, Readiness, Ready, ShellCommand, ShellHost,
    StartShell,
};
use nerve_workspace::process_host::{
    BackgroundCommand, CommandStatus, ProcessHost, Readiness as ProcessReadiness, ReadinessStatus,
    StartCommand,
};
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use super::extensions::Host;
use super::facts::Facts;

fn failed(error: impl std::fmt::Display) -> PortError {
    PortError::new(error.to_string())
}

fn coded(code: &str, message: String) -> PortError {
    PortError {
        message,
        details: Some(json!({ "code": code })),
        cancelled: false,
    }
}

pub struct ConversationSettings {
    pub agents: AgentService,
    pub facts: Arc<Facts>,
    pub captures: Arc<OnceLock<Captures>>,
    pub extensions: Arc<Host>,
    pub paths: ConfigPaths,
    /// Raised by every change of an account or a credential.
    pub credential_epoch: CredentialEpoch,
}

pub type CredentialEpoch = Arc<dyn Fn() -> u64 + Send + Sync>;

/// The call names a request whose settings are gone, as after a restart.
fn missing_capture(paths: &ConfigPaths, conversation_id: &str) -> PortResult<Capture> {
    let folder = paths
        .conversation_config_dir(conversation_id)
        .map_err(failed)?;
    let path = folder.join("agent.json");
    let diagnostics = json!({ "diagnostics": [{
        "scope": "conversation",
        "scopeId": conversation_id,
        "document": "agent.json",
        "path": path,
        "code": "missing-request-capture",
        "pointer": "",
        "affectedCapability": "tool-execution",
        "recoveryChoices": ["retry", "reload", "repair"],
    }] });
    Ok(Capture::Blocked(
        serde_json::from_value(diagnostics).map_err(failed)?,
    ))
}

/// The interpreter a request capture pinned, back from [`python_target`].
fn pinned_python(value: &Value) -> Option<PythonRuntime> {
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    let source = ["manual", "uv", "path", "windows_launcher"]
        .into_iter()
        .find(|source| value["source"] == *source)?;
    Some(PythonRuntime {
        command: PathBuf::from(text("command")?),
        args: serde_json::from_value(value["args"].clone()).ok()?,
        display_path: text("displayPath")?,
        version: text("version")?,
        source,
    })
}

/// The interpreter as an approval records it.
pub(super) fn python_target(runtime: &PythonRuntime) -> Value {
    json!({
        "available": true,
        "command": runtime.command.to_string_lossy(),
        "args": runtime.args,
        "displayPath": runtime.display_path,
        "version": runtime.version,
        "source": runtime.source,
    })
}

/// The shell `bash` would use: the configured or the default one.
async fn shell_path(cwd: &str, configured: Option<String>) -> PortResult<String> {
    let request = PrepareShell {
        command: String::new(),
        cwd: cwd.to_owned(),
        env: Default::default(),
        shell_path: configured,
        login: true,
        project_environment: Some(false),
    };
    tokio::task::spawn_blocking(move || prepare_shell(request))
        .await
        .map_err(failed)?
        .map(|shell| shell.program().to_owned())
        .map_err(|_| shell_unavailable())
}

fn shell_unavailable() -> PortError {
    coded(
        "SHELL_UNAVAILABLE",
        "bash: no usable shell is configured. Ask the user to set a shell path in \
         Settings → Tools → bash."
            .to_owned(),
    )
}

#[async_trait]
impl HostSettings for ConversationSettings {
    async fn capture(
        &self,
        call: &HostCall,
        _args: &Map<String, Value>,
        cwd: &str,
    ) -> PortResult<Capture> {
        // A credential that changes from here on ends this preparation.
        let epoch = self.credential_epoch.clone();
        let captured_at = epoch();
        self.facts.refresh().await.map_err(failed)?;
        let conversation_id = call.conversation_id.as_str();
        // A call of a model request runs with what that request was built with.
        let pinned: Option<Arc<StoredCapture>> = match &call.capture_id {
            Some(id) => {
                let found = self.captures.get().and_then(|captures| captures.get(id));
                match found.filter(|capture| capture.conversation_id == conversation_id) {
                    Some(capture) => Some(capture),
                    None => return missing_capture(&self.paths, conversation_id),
                }
            }
            None => None,
        };
        let (settings, fence) = match &pinned {
            Some(capture) => (capture.settings.clone(), None),
            None => {
                let captured = self
                    .agents
                    .capture_effective(conversation_id)
                    .await
                    .map_err(failed)?;
                let Effective::Available { resolution, .. } = &captured.view else {
                    let diagnostics = json!({ "diagnostics": captured.view.diagnostics() });
                    return Ok(Capture::Blocked(
                        serde_json::from_value(diagnostics).map_err(failed)?,
                    ));
                };
                (resolution.settings.clone(), Some(captured.fence.clone()))
            }
        };
        let settings = &settings;
        let name = call.tool_name.as_str();
        // Advertising is not authorization: a model can name a tool it was not offered.
        if call.origin == nerve_contracts::ToolCallOrigin::Model
            && !is_tool_enabled(name, settings, &[])
        {
            return Err(coded(
                "TOOL_NOT_ENABLED",
                format!("{name}: not enabled for this conversation"),
            ));
        }
        let bash = &settings["tools"]["bash"]["settings"];
        let shell = match (name, &pinned) {
            ("bash", None) => {
                Some(shell_path(cwd, bash["shellPath"].as_str().map(str::to_owned)).await?)
            }
            ("bash", Some(capture)) => Some(
                capture.runtimes.shell["path"]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(shell_unavailable)?,
            ),
            _ => None,
        };
        let python = if let Some(capture) = &pinned {
            let pinned = capture.runtimes.python.as_ref();
            pinned
                .filter(|_| name == "python_exec")
                .and_then(pinned_python)
        } else if name == "python_exec" {
            let options = RuntimeOptions {
                cwd: PathBuf::from(cwd),
                manual_path: settings["tools"]["python_exec"]["settings"]["interpreterPath"]
                    .as_str()
                    .map(str::to_owned),
                env: process_environment(),
                home: std::env::home_dir(),
            };
            resolve_runtime(&options).await.ok()
        } else {
            None
        };
        let conversation =
            nerve_config::ports::ConversationFacts::conversation(&*self.facts, conversation_id)
                .await
                .map_err(failed)?
                .ok_or_else(|| PortError::new("Conversation context not found"))?;
        let definition = self.extensions.definition(name, &call.project_dir);
        let from_extension = definition.is_some_and(|d| d.extension.is_some());
        let offered = self
            .extensions
            .approval_target(call, &conversation.project_id, from_extension)
            .await?;
        let mut target = Map::new();
        let configuration = settings["tools"].get(name).cloned().unwrap_or(Value::Null);
        target.insert("toolConfiguration".into(), configuration);
        if let Some(offered) = offered {
            target.insert("extensions".into(), offered.extensions);
            target.insert("accounts".into(), offered.accounts);
        }
        let interpreter = python.as_ref().map(python_target);
        target.insert("python".into(), interpreter.unwrap_or(Value::Null));
        target.insert("shellPath".into(), json!(shell));
        Ok(Capture::Ready(Box::new(Captured {
            bash: BashSettings {
                shell_path: shell,
                auto_promotion: bash["autoPromotion"]["enabled"].as_bool().unwrap_or(true),
                promote_after_ms: bash["autoPromotion"]["afterMs"]
                    .as_f64()
                    .map_or(120_000, |ms| ms as u64),
                max_timeout_ms: bash["maxTimeoutMs"]
                    .as_f64()
                    .map_or(900_000, |ms| ms as u64),
            },
            python,
            quick_script_enabled: settings["tools"]["quick_script"]["enabled"] != false,
            allow_private_network: false,
            target,
            is_current: Arc::new(move || {
                fence.as_ref().is_none_or(|fence| fence.is_current()) && epoch() == captured_at
            }),
        })))
    }
}

/// Background commands, started by `bash` and followed by the engine.
#[derive(Clone, Default)]
pub struct Commands(pub ProcessHost);

struct Command {
    host: ProcessHost,
    command: BackgroundCommand,
}

#[async_trait]
impl BackgroundProcess for Command {
    fn process_ref(&self) -> &str {
        self.command.process_ref()
    }

    fn output_file(&self) -> &Path {
        self.command.output_file()
    }

    async fn wait(&self) -> PortResult<ProcessExit> {
        let exit = self.command.wait().await.map_err(failed)?;
        Ok(ProcessExit {
            exit_code: exit.exit_code.map(i64::from),
            status: match exit.status {
                CommandStatus::Completed => ProcessEnd::Completed,
                CommandStatus::Failed => ProcessEnd::Failed,
                CommandStatus::TimedOut => ProcessEnd::TimedOut,
                CommandStatus::Cancelled => ProcessEnd::Cancelled,
            },
        })
    }

    async fn cancel(&self) -> PortResult<()> {
        self.command.cancel().await.map_err(failed)
    }
}

#[async_trait]
impl ShellCommand for Command {
    fn launch(&self) -> &ShellLaunchContext {
        self.command.launch()
    }

    async fn await_readiness(
        &self,
        ready: &Ready,
        cancel: &CancellationToken,
    ) -> PortResult<Readiness> {
        let ready = match ready {
            Ready::Pattern(pattern) => ProcessReadiness::Pattern(pattern.clone()),
            Ready::Url(url) => ProcessReadiness::Url(url.clone()),
        };
        let result = self
            .host
            .await_readiness(&self.command, &ready, None, cancel)
            .await
            .map_err(failed)?;
        Ok(match result.status {
            ReadinessStatus::Ready => Readiness::Ready { url: result.url },
            ReadinessStatus::TimedOut => Readiness::TimedOut,
            ReadinessStatus::Exited => Readiness::Exited,
        })
    }
}

#[async_trait]
impl ShellHost for Commands {
    async fn start(&self, command: StartShell) -> PortResult<Arc<dyn ShellCommand>> {
        let started = self
            .0
            .start(StartCommand {
                prepared: command.prepared,
                artifact_dir: command.artifact_dir,
                timeout: command.timeout,
                on_progress: command.on_output,
            })
            .await
            .map_err(failed)?;
        Ok(Arc::new(Command {
            host: self.0.clone(),
            command: started,
        }))
    }
}

#[async_trait]
impl Processes for Commands {
    async fn reattach(&self, process_ref: &str) -> PortResult<Option<Arc<dyn BackgroundProcess>>> {
        Ok(self.0.reattach(process_ref).map(|command| {
            Arc::new(Command {
                host: self.0.clone(),
                command,
            }) as Arc<dyn BackgroundProcess>
        }))
    }
}

#[cfg(test)]
#[path = "tests/tools.rs"]
mod tests;
