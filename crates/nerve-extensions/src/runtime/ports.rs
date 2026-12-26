//! What `configuration.*`, `extensions.*`, `launches.*` and `mcp.*` act through. Each
//! port belongs to one conversation's run; results are the values the script gets.

use crate::quick::{NestedAuthorizer, SdkError};
use async_trait::async_trait;
use futures::future::BoxFuture;
use serde_json::{Map, Value};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

type Answer = Result<Value, SdkError>;

#[async_trait]
pub trait ConfigurationAgent: Send + Sync {
    /// `ConfigurationDescription`.
    async fn describe(&self) -> Answer;
    /// `{ resources }`, filtered by any of `kind`, `scope` and `state`.
    async fn list(&self, filter: Map<String, Value>) -> Answer;
    /// `{ tools }`.
    async fn tools(&self) -> Answer;
    /// What the policy decides for one call, without running it.
    async fn explain(&self, tool: &str, args: Map<String, Value>) -> Answer;
    /// `{ resources }` with a diagnostic; `scope` is `user` or `project`.
    async fn check(&self, scope: &str) -> Answer;
    async fn reload(&self, scope: &str) -> Answer;
}

#[async_trait]
pub trait ExtensionAgent: Send + Sync {
    async fn reload(&self, id: &str) -> Answer;
    async fn status(&self, id: &str) -> Answer;
}

/// A launch named by its label or id, or one of its runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSelector {
    pub name: Option<String>,
    pub run_id: Option<String>,
}

/// A start or restart, resolved but not run, so that it can be checked first.
pub struct PreparedStart {
    pub name: String,
    /// The command and its `cwd`; absent when nothing would be started.
    pub process: Option<(String, Option<String>)>,
    /// Answers `LaunchStartResult`.
    pub start: BoxFuture<'static, Answer>,
}

pub struct PreparedStop {
    pub name: String,
    pub target: String,
    /// Answers `{ stopped, run? }`.
    pub stop: BoxFuture<'static, Answer>,
}

#[async_trait]
pub trait LaunchesAgent: Send + Sync {
    /// `LaunchesCatalog`.
    async fn list(&self) -> Answer;
    async fn create(&self, input: Map<String, Value>) -> Answer;
    async fn update(&self, name: &str, input: Map<String, Value>) -> Answer;
    async fn remove(&self, name: &str) -> Answer;
    async fn create_folder(&self, input: Map<String, Value>) -> Answer;
    async fn move_entry(&self, name: &str, placement: Map<String, Value>) -> Answer;
    async fn prepare_start(
        &self,
        selector: LaunchSelector,
        restart: bool,
    ) -> Result<PreparedStart, SdkError>;
    async fn prepare_stop(&self, selector: LaunchSelector) -> Result<PreparedStop, SdkError>;
    /// `{ run, output }` of the latest run.
    async fn logs(
        &self,
        selector: LaunchSelector,
        offset: Option<u64>,
        limit: Option<u64>,
    ) -> Answer;
    /// The run as `LaunchRun` and its whole output.
    async fn read_output(&self, run_id: &str) -> Result<(Value, String), SdkError>;
}

/// The configured MCP servers of the run's project. Lists are the values the script
/// gets (`McpServer`, `McpTool`, `McpResource`, `McpResourceContent`).
#[async_trait]
pub trait McpAgent: Send + Sync {
    async fn list_servers(&self) -> Result<Vec<Value>, SdkError>;
    async fn list_tools(
        &self,
        server: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<Value>, SdkError>;
    /// `{ content, structuredContent?, isError? }`.
    async fn call_tool(
        &self,
        server: &str,
        tool: &str,
        args: Map<String, Value>,
        cancel: &CancellationToken,
    ) -> Answer;
    async fn list_resources(
        &self,
        server: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<Value>, SdkError>;
    /// Contents with `text` or a base64 `blob`.
    async fn read_resource(
        &self,
        server: &str,
        uri: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<Value>, SdkError>;
}

/// The ports of one run. An absent one makes its namespace refuse.
#[derive(Clone, Default)]
pub struct RunPorts {
    pub configuration: Option<Arc<dyn ConfigurationAgent>>,
    pub extensions: Option<Arc<dyn ExtensionAgent>>,
    pub launches: Option<Arc<dyn LaunchesAgent>>,
    pub mcp: Option<Arc<dyn McpAgent>>,
    /// The extensions of the run.
    pub extension_host: Option<Arc<crate::host::ExtensionSession>>,
    /// The run's authorizer, set by the executor, for calls that cover several servers.
    pub(crate) authorizer: Option<Arc<dyn NestedAuthorizer>>,
}

impl RunPorts {
    pub(crate) fn authorizer(&self) -> Option<&Arc<dyn NestedAuthorizer>> {
        self.authorizer.as_ref()
    }

    /// For calls outside a script (direct extension tools).
    pub(crate) fn set_authorizer(&mut self, authorizer: Arc<dyn NestedAuthorizer>) {
        self.authorizer = Some(authorizer);
    }
}
