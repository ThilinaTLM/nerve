//! What launches do with operating-system processes and ports. Tests replace it.

use std::collections::HashMap;
use std::sync::Arc;

use nerve_contracts::{LaunchLogEventStream, LaunchRuntime, LaunchRuntimeIdentity};
use nerve_process::process::{
    self, InspectionEvidence, ManagedTarget, OutputStream, RequestedOutputPolicy, RequestedPolicy,
    TcpListenerInfo,
};
use nerve_process::shell::{PrepareShell, PreparedShell, format_spawn_failure, prepare_shell};
use serde_json::json;
use tokio::sync::{mpsc, watch};

use crate::ServiceError;

#[derive(Clone, Debug, PartialEq)]
pub struct ProcessExit {
    pub exit_code: Option<i32>,
    pub signal: Option<String>,
}

pub struct SpawnRequest {
    pub command: String,
    pub cwd: String,
    pub env: HashMap<String, String>,
    /// The invocation a permission check saw; without one it is prepared now.
    pub prepared: Option<PreparedShell>,
}

pub trait LaunchProcess: Send + Sync {
    /// Signals the whole process tree.
    fn terminate(&self, signal: &str) -> Result<(), String>;
    /// The processes of the launch, asked where no process group names them (Windows).
    fn process_ids(&self) -> Result<Vec<u32>, String> {
        Ok(Vec::new())
    }
}

pub struct SpawnedLaunch {
    pub runtime: LaunchRuntime,
    pub process: Arc<dyn LaunchProcess>,
    /// Closes when both pipes are closed.
    pub output: mpsc::Receiver<(LaunchLogEventStream, Vec<u8>)>,
    /// The exit of the root process.
    pub exit: watch::Receiver<Option<ProcessExit>>,
}

#[async_trait::async_trait]
pub trait LaunchSystem: Send + Sync {
    async fn spawn(&self, request: SpawnRequest) -> Result<SpawnedLaunch, ServiceError>;
    /// Whether the root process of a launch is still the one that was started.
    fn is_alive(&self, runtime: &LaunchRuntime) -> Result<bool, String>;
    fn listeners(&self, port: Option<u16>) -> Result<Vec<TcpListenerInfo>, String>;
    fn terminate_listener(&self, listener: &TcpListenerInfo, signal: &str) -> Result<(), String>;
}

/// The configured shell, read at each start.
pub type ShellPath = Arc<dyn Fn() -> Option<String> + Send + Sync>;

pub struct NativeLaunchSystem {
    shell_path: ShellPath,
}

impl NativeLaunchSystem {
    pub fn new(shell_path: ShellPath) -> Self {
        Self { shell_path }
    }
}

/// Best effort: contains a runaway server without failing where cgroups are missing.
fn launch_policy() -> RequestedPolicy {
    RequestedPolicy {
        enforcement: Some("best-effort".to_owned()),
        low_priority: false,
        memory_bytes: Some(4.0 * 1024.0 * 1024.0 * 1024.0),
        max_cpu_cores: Some(4.0),
        max_processes: Some(256.0),
        wall_time_ms: None,
        output: Some(RequestedOutputPolicy {
            queue_bytes: Some(4.0 * 1024.0 * 1024.0),
            batch_bytes: Some(256.0 * 1024.0),
            total_bytes: None,
            overflow: None,
        }),
    }
}

/// The platform name clients and records use.
fn platform_name() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    }
}

fn runtime_identity(identity: &str) -> Result<serde_json::Value, ServiceError> {
    // `exited:<pid>`: the child exited before the system reported its identity. Record
    // one that never matches a live process, so that a reused pid is never signalled.
    if identity.starts_with("exited:") {
        if cfg!(target_os = "linux") {
            return Ok(json!({ "kind": "linux", "startTimeTicks": 0 }));
        }
        if cfg!(target_os = "macos") {
            return Ok(
                json!({ "kind": "darwin", "startFingerprint": format!("darwin:{identity}") }),
            );
        }
    }
    if let Some(ticks) = identity.strip_prefix("linux:")
        && let Ok(ticks) = ticks.parse::<u64>()
    {
        return Ok(json!({ "kind": "linux", "startTimeTicks": ticks }));
    }
    if identity.starts_with("darwin:") {
        return Ok(json!({ "kind": "darwin", "startFingerprint": identity }));
    }
    if identity.starts_with("win32:") {
        return Ok(json!({ "kind": "win32", "creationDate": identity }));
    }
    Err(ServiceError::internal(format!(
        "Native runtime returned an unsupported identity: {identity}"
    )))
}

fn runtime_of(target: &ManagedTarget) -> Result<LaunchRuntime, ServiceError> {
    let capabilities = nerve_process::capabilities::runtime_capabilities().capabilities;
    let has = |name: &str| capabilities.iter().any(|value| value == name);
    let containment = target.containment.as_str();
    let mut value = json!({
        "version": 2,
        "platform": platform_name(),
        "childPid": target.pid,
        "detached": containment == "process-group",
        "shell": true,
        "containment": containment,
        "spawnedAt": super::logs::now_iso(),
        "identity": runtime_identity(&target.identity)?,
        "capabilities": {
            "identity": has("stable-process-identity"),
            "processTree": has("process-tree-termination"),
            "listeningPorts": matches!(platform_name(), "linux" | "darwin" | "win32"),
            "detail": format!("native:{containment}"),
        },
    });
    if let Some(group) = target.process_group_id {
        value["processGroupId"] = json!(group);
    }
    serde_json::from_value(value).map_err(|error| ServiceError::internal(error.to_string()))
}

fn native_identity(identity: &LaunchRuntimeIdentity) -> String {
    match identity {
        LaunchRuntimeIdentity::Linux { start_time_ticks } => format!("linux:{start_time_ticks}"),
        LaunchRuntimeIdentity::Darwin { start_fingerprint } => start_fingerprint.clone(),
        LaunchRuntimeIdentity::Win32 { creation_date } => creation_date.clone(),
    }
}

/// The output receiver is moved out of the handle, which is then only used to signal.
struct Handle(std::sync::Mutex<process::ManagedProcess>);

impl LaunchProcess for Handle {
    fn terminate(&self, signal: &str) -> Result<(), String> {
        let process = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        process.terminate(signal).error.map_or(Ok(()), Err)
    }

    #[cfg(windows)]
    fn process_ids(&self) -> Result<Vec<u32>, String> {
        let process = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        process.process_ids().map_err(|error| error.to_string())
    }
}

#[async_trait::async_trait]
impl LaunchSystem for NativeLaunchSystem {
    async fn spawn(&self, request: SpawnRequest) -> Result<SpawnedLaunch, ServiceError> {
        let shell_path = (self.shell_path)();
        let spawned = tokio::task::spawn_blocking(move || {
            let prepared = match request.prepared {
                Some(prepared) => prepared,
                None => prepare_shell(PrepareShell {
                    command: request.command,
                    cwd: request.cwd,
                    env: request.env.into_iter().collect(),
                    shell_path,
                    login: false,
                    project_environment: None,
                })
                .map_err(|error| ServiceError::internal(error.to_string()))?,
            };
            let launch = prepared.launch().clone();
            process::spawn(prepared.spawn_spec(launch_policy(), false)).map_err(|_| {
                ServiceError::internal(format_spawn_failure(
                    &launch,
                    Some("GenericFailure"),
                    None,
                    None,
                ))
            })
        });
        let mut child = spawned
            .await
            .map_err(|error| ServiceError::internal(error.to_string()))??;
        let runtime = match runtime_of(&child.target()) {
            Ok(runtime) => runtime,
            Err(error) => {
                child.terminate("SIGKILL");
                return Err(error);
            }
        };
        let mut chunks = std::mem::replace(&mut child.output, mpsc::channel(1).1);
        let (send, output) = mpsc::channel(8);
        tokio::spawn(async move {
            while let Some(chunk) = chunks.recv().await {
                let stream = match chunk.stream {
                    OutputStream::Stdout => LaunchLogEventStream::Stdout,
                    OutputStream::Stderr => LaunchLogEventStream::Stderr,
                };
                if send.send((stream, chunk.data)).await.is_err() {
                    break;
                }
            }
        });
        let (report, exit) = watch::channel(None);
        let exited = child.exited();
        tokio::spawn(async move {
            let exit = exited.await;
            let _ = report.send(Some(ProcessExit {
                exit_code: exit.exit_code,
                signal: exit.signal,
            }));
        });
        Ok(SpawnedLaunch {
            runtime,
            process: Arc::new(Handle(std::sync::Mutex::new(child))),
            output,
            exit,
        })
    }

    fn is_alive(&self, runtime: &LaunchRuntime) -> Result<bool, String> {
        if runtime.platform != platform_name() {
            return Err(format!(
                "Cannot clean up launch spawned on {} from {}.",
                runtime.platform,
                platform_name()
            ));
        }
        let target = ManagedTarget {
            pid: u32::try_from(runtime.child_pid).map_err(|error| error.to_string())?,
            process_group_id: runtime
                .process_group_id
                .and_then(|group| u32::try_from(group).ok()),
            containment: process::Containment::from_boundary(
                runtime.containment.as_str().to_owned(),
            ),
            identity: native_identity(&runtime.identity),
        };
        let inspection = process::inspect(&target);
        match inspection.evidence {
            InspectionEvidence::AliveVerified => Ok(true),
            InspectionEvidence::ExitedVerified | InspectionEvidence::IdentityMismatch => Ok(false),
            InspectionEvidence::Unknown => Err(inspection.detail.unwrap_or_default()),
        }
    }

    fn listeners(&self, port: Option<u16>) -> Result<Vec<TcpListenerInfo>, String> {
        process::inspect_tcp_listeners(port)
    }

    fn terminate_listener(&self, listener: &TcpListenerInfo, signal: &str) -> Result<(), String> {
        process::terminate_tcp_listener(listener, signal)
            .error
            .map_or(Ok(()), Err)
    }
}
