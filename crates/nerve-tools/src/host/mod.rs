//! The engine's [`nerve_core::ports::ToolHost`]: resolves where a call runs, binds what an
//! approval covers, and hands back the dispatch that runs exactly that.

mod bash;
mod settings;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::{
    ToolCallOrigin, ToolExecutionKind, ToolExecutionResult, ToolProgress, ToolRisk, ToolTrait,
};
use nerve_core::ports::{
    Dispatch, HostCall, PortError, PortResult, Prepared, ToolHost, ToolOutcome,
};
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_process::process::OutputStream;
use nerve_process::shell::{PrepareShell, prepare_shell};
use serde_json::{Map, Value};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_util::sync::CancellationToken;

use crate::ToolError;
use crate::catalog::{Catalog, ToolDefinition, normalize_arguments};
use crate::compat_js::{HtmlHost, PolicyHost};
use crate::exec::process::OutputSink;
use crate::exec::{self, FileContext, FileQueue};
pub use settings::{
    BashSettings, Capture, Captured, ForeignTools, HostSettings, Readiness, Ready, ShellCommand,
    ShellHost, StartShell,
};

/// The parts of the host that live as long as the server.
#[derive(Clone)]
pub struct HostServices {
    pub catalog: Arc<Catalog>,
    pub files: FileQueue,
    /// Runs the diff library; permission checks use another host.
    pub libraries: PolicyHost,
    pub html: HtmlHost,
    pub guard: UrlGuard,
    pub network: NetworkSettings,
    pub settings: Arc<dyn HostSettings>,
    pub shell: Arc<dyn ShellHost>,
    pub foreign: Arc<dyn ForeignTools>,
    pub commands: CommandSlots,
}

/// How many `bash` and `python_exec` calls run at once in the whole server; more wait in
/// order. A slot is held until the call returns, so a command that moved to the background
/// has given its slot back: servers may run for days.
#[derive(Clone)]
pub struct CommandSlots(Arc<Semaphore>);

impl CommandSlots {
    pub fn new(limit: usize) -> Self {
        Self(Arc::new(Semaphore::new(limit.max(1))))
    }

    /// Waits before the process starts, so that waiting uses up no time limit. The user's
    /// own commands do not wait. `Err` when the call is cancelled first.
    async fn acquire(
        &self,
        origin: ToolCallOrigin,
        cancel: &CancellationToken,
    ) -> Result<Option<OwnedSemaphorePermit>, PortError> {
        if origin == ToolCallOrigin::User {
            return Ok(None);
        }
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(bash::aborted()),
            slot = self.0.clone().acquire_owned() => Ok(slot.ok()),
        }
    }
}

pub struct EngineHost(HostServices);

impl EngineHost {
    pub fn new(services: HostServices) -> Self {
        Self(services)
    }
}

fn realpath(path: &Path) -> PortResult<PathBuf> {
    nerve_compat::path::realpath(path).map_err(|error| {
        let shown = path.to_string_lossy();
        PortError::new(nerve_compat::fs_error::node_fs_error(
            &error,
            "realpath",
            Some(&shown),
            None,
        ))
    })
}

fn port_error(error: ToolError) -> PortError {
    match error {
        ToolError::Cancelled { message } => PortError {
            message,
            details: None,
            cancelled: true,
        },
        ToolError::Failed {
            message, details, ..
        } => PortError {
            message,
            details,
            cancelled: false,
        },
    }
}

/// A call of a tool that runs here.
struct LocalDispatch {
    services: HostServices,
    definition: Arc<ToolDefinition>,
    call: HostCall,
    captured: Box<Captured>,
}

impl LocalDispatch {
    fn output_sink(&self) -> OutputSink {
        let progress = self.call.progress.clone();
        Arc::new(move |stream, chunk| {
            let stream = match stream {
                OutputStream::Stdout => "stdout",
                OutputStream::Stderr => "stderr",
            };
            progress(ToolProgress {
                chunk,
                stream: Some(stream.to_owned()),
            });
        })
    }

    async fn execute(&self) -> Option<Result<ToolExecutionResult, ToolError>> {
        let call = &self.call;
        let args = &call.args;
        let files = FileContext {
            cwd: PathBuf::from(&call.cwd),
            files: self.services.files.clone(),
            libraries: self.services.libraries.clone(),
            cancel: call.cancel.clone(),
        };
        Some(match self.definition.name.as_str() {
            "read" => exec::read::read(&files, args).await,
            "write" => exec::write::write(&files, args).await,
            "edit" => exec::edit::edit(&files, args).await,
            "grep" => exec::search::grep(&files, args).await,
            "find" => exec::search::find(&files, args).await,
            "ls" => exec::ls::ls(&files, args).await,
            "web_fetch" => {
                let context = exec::web::WebContext {
                    guard: self.services.guard.clone(),
                    network: self.services.network.clone(),
                    html: self.services.html.clone(),
                    artifact_dir: Some(call.artifact_dir.clone()),
                    allow_private_network: self.captured.allow_private_network,
                    cancel: call.cancel.clone(),
                };
                exec::web::web_fetch(&context, args).await
            }
            "python_exec" => {
                let Some(runtime) = self.captured.python.clone() else {
                    return Some(Err(python_unavailable(&self.captured)));
                };
                let context = exec::python::PythonContext {
                    cwd: PathBuf::from(&call.cwd),
                    runtime,
                    allow_network: true,
                    allow_file_write: true,
                    artifact_dir: Some(call.artifact_dir.clone()),
                    cancel: call.cancel.clone(),
                    output: Some(self.output_sink()),
                };
                exec::python::python_exec(&context, args).await
            }
            _ => return None,
        })
    }
}

fn python_unavailable(captured: &Captured) -> ToolError {
    ToolError::coded(
        "PYTHON_UNAVAILABLE",
        exec::python::unavailable_message(captured.quick_script_enabled),
        Value::Null,
        false,
    )
}

/// File tools of the reference name their `path` first. The order is stored in
/// `result.json` and decides which keys a preview keeps.
fn path_first(result: &mut Value) {
    if let Value::Object(map) = result
        && let Some(path) = map.get("path").cloned()
    {
        let rest = std::mem::take(map);
        map.insert("path".into(), path);
        map.extend(rest.into_iter().filter(|(key, _)| key != "path"));
    }
}

#[async_trait]
impl Dispatch for LocalDispatch {
    async fn run(self: Box<Self>, approved_by_user: bool) -> PortResult<ToolOutcome> {
        let _slot = if self.definition.name.as_str() == "python_exec" {
            let slots = &self.services.commands;
            slots.acquire(self.call.origin, &self.call.cancel).await?
        } else {
            None
        };
        match self.execute().await {
            Some(result) => {
                let result = result.map_err(port_error)?;
                let mut result = serde_json::to_value(result)
                    .map_err(|error| PortError::new(error.to_string()))?;
                path_first(&mut result);
                Ok(ToolOutcome::Completed { result })
            }
            None => {
                let this = *self;
                let cwd = PathBuf::from(&this.call.cwd);
                this.services
                    .foreign
                    .run(this.definition, this.call, &cwd, approved_by_user)
                    .await
            }
        }
    }
}

#[async_trait]
impl ToolHost for EngineHost {
    async fn prepare(&self, call: HostCall) -> PortResult<Prepared> {
        let services = &self.0;
        let name = call.tool_name.clone();
        // Core tools and the direct tools of extensions: the catalog decides on names.
        let definition = services
            .catalog
            .definition(&name, Some(&call.project_dir))
            .filter(|d| d.execution_kind == ToolExecutionKind::Local)
            .ok_or_else(|| PortError::new(format!("Tool unavailable: {name}")))?;
        // Normalized once, so that the executed arguments are the approved ones.
        let mut args = normalize_arguments(&definition, call.args.clone());
        let project = realpath(Path::new(&call.project_dir))?;
        let shell = name == "bash";
        let own_cwd = shell || name == "python_exec";
        let requested = args
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|_| own_cwd)
            .map(|cwd| {
                let base = if shell {
                    &project
                } else {
                    Path::new(&call.cwd)
                };
                exec::path::resolve_native_path(base, cwd)
            });
        let cwd = realpath(&requested.unwrap_or_else(|| PathBuf::from(&call.cwd)))?;
        if shell && !cwd.starts_with(&project) {
            return Err(PortError::new("cwd must resolve inside the project"));
        }
        let cwd = cwd.to_string_lossy().into_owned();
        let mut object = args.as_object().cloned().unwrap_or_default();
        // `bash` checks the type of the model's own `cwd` first.
        if own_cwd && object.get("cwd").is_none_or(Value::is_string) {
            object.insert("cwd".into(), cwd.clone().into());
            args = Value::Object(object.clone());
        }
        loop {
            if call.cancel.is_cancelled() {
                return Err(PortError {
                    message: "This operation was aborted".to_owned(),
                    details: None,
                    cancelled: true,
                });
            }
            let captured = match services.settings.capture(&call, &object, &cwd).await? {
                Capture::Ready(captured) => captured,
                Capture::Blocked(request) => return Ok(Prepared::Blocked(request)),
            };
            let is_current = captured.is_current.clone();
            let mut target: Map<String, Value> = captured.target.clone();
            target.insert("cwd".into(), cwd.clone().into());
            let dispatch: Box<dyn Dispatch> = if shell {
                let settings = captured.bash.clone();
                bash::check_arguments(&definition, &settings, &object)?;
                let request = PrepareShell {
                    command: object["command"].as_str().unwrap_or_default().to_owned(),
                    cwd: cwd.clone(),
                    env: Default::default(),
                    shell_path: settings.shell_path.clone(),
                    login: true,
                    project_environment: object.get("projectEnvironment").and_then(Value::as_bool),
                };
                let project_environment = request.project_environment != Some(false);
                let prepared = tokio::task::spawn_blocking(move || prepare_shell(request))
                    .await
                    .map_err(|error| PortError::new(error.to_string()))?
                    .map_err(|_| {
                        PortError::new(
                            "bash: no usable shell is configured. Ask the user to set a shell path in Settings → Tools → bash.",
                        )
                    })?;
                let launch = serde_json::to_value(prepared.launch())
                    .map_err(|error| PortError::new(error.to_string()))?;
                target.insert("processLaunch".into(), launch);
                target.insert("projectEnvironment".into(), project_environment.into());
                Box::new(bash::BashDispatch {
                    shell: services.shell.clone(),
                    commands: services.commands.clone(),
                    origin: call.origin,
                    prepared,
                    settings,
                    args: object.clone(),
                    cwd: cwd.clone(),
                    artifact_dir: call.artifact_dir.clone(),
                    cancel: call.cancel.clone(),
                    progress: call.progress.clone(),
                })
            } else {
                if name == "python_exec" && captured.python.is_none() {
                    return Err(port_error(python_unavailable(&captured)));
                }
                Box::new(LocalDispatch {
                    services: services.clone(),
                    definition: definition.clone(),
                    call: HostCall {
                        tool_call_id: call.tool_call_id.clone(),
                        conversation_id: call.conversation_id.clone(),
                        origin: call.origin,
                        tool_name: name.clone(),
                        project_dir: call.project_dir.clone(),
                        args: args.clone(),
                        cwd: cwd.clone(),
                        cancel: call.cancel.clone(),
                        progress: call.progress.clone(),
                        artifact_dir: call.artifact_dir.clone(),
                        conversation_dir: call.conversation_dir.clone(),
                        capture_id: call.capture_id.clone(),
                    },
                    captured,
                })
            };
            if !is_current() {
                continue;
            }
            return Ok(Prepared::Ready {
                args,
                cwd,
                target: target.into(),
                dispatch,
            });
        }
    }

    fn is_replay_safe(&self, tool_name: &str) -> bool {
        self.0.catalog.definition(tool_name, None).is_some_and(|d| {
            d.base_risk == ToolRisk::Read
                && !d.traits.contains(&ToolTrait::WriteCapable)
                && !d.traits.contains(&ToolTrait::Suspending)
        })
    }
}

#[cfg(all(test, unix))]
#[path = "tests/mod.rs"]
mod tests;
