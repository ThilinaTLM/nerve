//! What the host needs from its neighbours, as traits the server adapts: the settings of a
//! call (`nerve-config`), the background commands (the workbench services) and the tools of others (`nerve-extensions`).

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::ConfigurationBlockedRequest;
use nerve_core::ports::{BackgroundProcess, HostCall, PortResult, ToolOutcome};
use nerve_process::shell::{PreparedShell, ShellLaunchContext};
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use crate::catalog::ToolDefinition;
use crate::exec::process::OutputSink;
use crate::exec::python::PythonRuntime;

/// The `bash` settings of a conversation.
#[derive(Debug, Clone, Default)]
pub struct BashSettings {
    pub shell_path: Option<String>,
    pub auto_promotion: bool,
    pub promote_after_ms: u64,
    pub max_timeout_ms: u64,
}

/// One consistent reading of the configuration.
pub struct Captured {
    pub bash: BashSettings,
    /// `None` when no interpreter is usable.
    pub python: Option<PythonRuntime>,
    pub quick_script_enabled: bool,
    pub allow_private_network: bool,
    /// What an approval is bound to, without the parts the host adds: `toolConfiguration`,
    /// `extensions`, `accounts`, `python`, `shellPath`.
    pub target: Map<String, Value>,
    /// Whether the reading still holds; a changed one is read again.
    pub is_current: Arc<dyn Fn() -> bool + Send + Sync>,
}

pub enum Capture {
    Ready(Box<Captured>),
    Blocked(ConfigurationBlockedRequest),
}

#[async_trait]
pub trait HostSettings: Send + Sync {
    /// Also refuses tools that are not enabled for a model's call.
    async fn capture(
        &self,
        call: &HostCall,
        args: &Map<String, Value>,
        cwd: &str,
    ) -> PortResult<Capture>;
}

/// The command `bash` starts.
pub struct StartShell {
    /// The invocation the permission check saw.
    pub prepared: PreparedShell,
    pub artifact_dir: std::path::PathBuf,
    pub timeout: Option<std::time::Duration>,
    pub on_output: Option<OutputSink>,
}

/// What shows that a background command is ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ready {
    /// An ECMAScript pattern over the captured output.
    Pattern(String),
    /// Any response from this URL.
    Url(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Readiness {
    Ready { url: Option<String> },
    TimedOut,
    Exited,
}

#[async_trait]
pub trait ShellCommand: BackgroundProcess {
    fn launch(&self) -> &ShellLaunchContext;
    /// Waits at most 60 s. A failure or a stop cancels the command.
    async fn await_readiness(
        &self,
        ready: &Ready,
        cancel: &CancellationToken,
    ) -> PortResult<Readiness>;
}

#[async_trait]
pub trait ShellHost: Send + Sync {
    /// The command's combined output goes to `<artifact_dir>/output.txt`.
    async fn start(&self, command: StartShell) -> PortResult<Arc<dyn ShellCommand>>;
}

/// The local tools other areas run: `quick_script` and extension tools.
#[async_trait]
pub trait ForeignTools: Send + Sync {
    async fn run(
        &self,
        definition: Arc<ToolDefinition>,
        call: HostCall,
        cwd: &Path,
        approved_by_user: bool,
    ) -> PortResult<ToolOutcome>;
}
