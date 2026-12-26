//! The connections to MCP servers: shared by resolved entry, started on first use, closed
//! after ten idle minutes, and dropped as soon as their entry changes or loses its approval.
//! Port of `mcp-server-hub.ts` and `mcp-hub-support.ts`.

use super::catalog::{
    Block, Catalog, CatalogEntry, CatalogView, Enablement, Project, block, block_message,
    settings_page,
};
use super::config::{self, Audience, Expansion, Redactor, Resolved, Scope, Unset};
use super::connection::{self, Failure, Handler, Live};
use super::index::{ToolIndex, sha256_hex};
use super::process::Stderr;
use super::secrets::McpSecrets;
use crate::quick::{HostErrorCode, SdkError};
use crate::runtime::ports::McpAgent;
use async_trait::async_trait;
use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use rmcp::RoleClient;
use rmcp::service::Peer;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_IDLE: Duration = Duration::from_secs(10 * 60);

/// One script run's view of MCP: its project and the conversation's switches.
#[derive(Clone)]
pub struct McpRun {
    pub project: Option<Project>,
    pub project_directory: PathBuf,
    pub enablement: Enablement,
}

/// What Settings shows about an entry's connection.
#[derive(Default)]
pub struct Status {
    /// `connected`, `idle` or `failed`.
    pub state: &'static str,
    pub error: Option<String>,
    /// `{ name, version }`.
    pub server: Option<Value>,
    pub instructions: Option<String>,
    pub tool_count: Option<usize>,
    pub unset: Option<Unset>,
}

/// What a test of an entry found.
pub struct Inspection {
    pub server: Option<Value>,
    pub instructions: Option<String>,
    pub tools: Vec<Value>,
    pub resources: Vec<Value>,
}

#[derive(Clone)]
struct Prepared {
    entry: CatalogEntry,
    resolved: Resolved,
    project_directory: PathBuf,
    /// The hub's generation when prepared; a later one means approvals may have changed.
    generation: u64,
    /// Connections are shared by this key.
    key: String,
    /// Where the entry's tools are indexed: of the entry's digest, never of expanded values.
    index_key: String,
    redact: Redactor,
}

type Connected = Shared<BoxFuture<'static, Result<(), String>>>;

struct Connection {
    key: String,
    entry: CatalogEntry,
    project_directory: PathBuf,
    index_key: String,
    redact: Redactor,
    timeout: Duration,
    superseded: AtomicBool,
    busy: AtomicUsize,
    /// Raised by every use; an idle close applies to the use it was scheduled after.
    used: AtomicU64,
    tools: Mutex<Option<Vec<Value>>>,
    live: Mutex<Option<Live>>,
    connected: OnceLock<Connected>,
}

impl Connection {
    fn peer(&self) -> Option<Peer<RoleClient>> {
        let live = self.live.lock().expect("live");
        live.as_ref().map(Live::peer)
    }

    fn ready(&self) -> Option<Peer<RoleClient>> {
        self.peer().filter(|peer| !peer.is_transport_closed())
    }

    /// Ready once and gone since.
    fn dead(&self) -> bool {
        self.peer().is_some_and(|peer| peer.is_transport_closed())
    }

    fn close(&self) {
        let live = self.live.lock().expect("live").take();
        if let Some(live) = live {
            tokio::spawn(live.close());
        }
    }
}

struct Failed {
    message: String,
    entry: CatalogEntry,
    project_directory: PathBuf,
}

pub struct Hub {
    version: String,
    pub catalog: Catalog,
    secrets: McpSecrets,
    index: ToolIndex,
    idle: Duration,
    connections: Mutex<HashMap<String, Arc<Connection>>>,
    failures: Mutex<HashMap<String, Failed>>,
    generation: AtomicU64,
    closed: AtomicBool,
}

fn failure(code: HostErrorCode, message: impl Into<String>) -> SdkError {
    SdkError::new(code, message)
}

fn shutting_down() -> SdkError {
    failure(HostErrorCode::ServerError, "Nerve is shutting down.")
}

/// The same entry of the same file: name, scope, project and content.
fn same_entry(a: &CatalogEntry, b: &CatalogEntry) -> bool {
    a.server.name == b.server.name
        && a.scope == b.scope
        && a.project_id == b.project_id
        && a.digest == b.digest
}

fn approved_as(current: &CatalogEntry, entry: &CatalogEntry) -> bool {
    same_entry(current, entry) && block_reason(current).is_none()
}

fn block_reason(entry: &CatalogEntry) -> Option<Block> {
    let everything = Enablement {
        defaults: Some(true),
        ..Enablement::default()
    };
    block(entry, &everything)
}

fn index_key(entry: &CatalogEntry, resolved: &Resolved, project_directory: &Path) -> String {
    let directory = match resolved {
        Resolved::Stdio { .. } => project_directory.to_string_lossy().into_owned(),
        Resolved::Http { .. } => String::new(),
    };
    let key = json!([
        entry.server.name,
        entry.scope.as_str(),
        entry.project_id,
        entry.digest,
        directory,
    ]);
    sha256_hex(&nerve_compat::json::stringify(&key).unwrap_or_default())
}

/// Calls share a connection when the resolved entry is the same; a stdio server also per
/// project (its roots).
fn connection_key(name: &str, resolved: &Resolved, project_directory: &Path) -> String {
    let directory = match resolved {
        Resolved::Stdio { .. } => project_directory.to_string_lossy().into_owned(),
        Resolved::Http { .. } => String::new(),
    };
    format!("{name:?} {resolved:?} {directory:?}")
}

/// No such server: names the ones that exist, or where to add one.
fn not_found(name: &str, view: &CatalogView) -> SdkError {
    let prefix = format!("server \"{name}\"");
    let files = || std::iter::once(&view.user).chain(view.project.iter());
    let invalid = files()
        .flat_map(|file| &file.problems)
        .find(|problem| problem.starts_with(&prefix));
    let message = if let Some(problem) = invalid {
        format!("MCP server \"{name}\": {problem}.")
    } else if !view.active.is_empty() {
        let names: Vec<&str> = view.active.iter().map(|e| e.server.name.as_str()).collect();
        format!(
            "No MCP server \"{name}\". Configured: {}.",
            names.join(", ")
        )
    } else {
        let problems: Vec<String> = files()
            .filter(|file| !file.problems.is_empty())
            .map(|file| {
                format!(
                    "{} is invalid: {}",
                    file.path.display(),
                    file.problems.join("; ")
                )
            })
            .collect();
        if problems.is_empty() {
            format!(
                "No MCP servers are configured. Add them to {} (see the configure-nerve skill).",
                view.user.path.display()
            )
        } else {
            format!("{}.", problems.join(". "))
        }
    };
    failure(HostErrorCode::NotFound, message)
}

/// A tool as scripts see it.
fn to_tool(server: &str, tool: &Value) -> Value {
    let mut out = Map::new();
    out.insert("server".into(), server.into());
    out.insert("name".into(), tool["name"].clone());
    for key in ["title", "description"] {
        if tool[key].as_str().is_some_and(|text| !text.is_empty()) {
            out.insert(key.into(), tool[key].clone());
        }
    }
    out.insert("inputSchema".into(), tool["inputSchema"].clone());
    for key in ["outputSchema", "annotations"] {
        if !tool[key].is_null() {
            out.insert(key.into(), tool[key].clone());
        }
    }
    Value::Object(out)
}

fn picked(server: &str, resource: &Value, keys: &[&str]) -> Value {
    let mut out = Map::new();
    out.insert("server".into(), server.into());
    out.insert("uri".into(), resource["uri"].clone());
    out.insert("name".into(), resource["name"].clone());
    for key in keys {
        let value = &resource[*key];
        if value.is_number() || value.as_str().is_some_and(|text| !text.is_empty()) {
            out.insert((*key).into(), value.clone());
        }
    }
    Value::Object(out)
}

/// What a connection of `peer` offers: `tools` or `resources`.
fn offers(peer: &Peer<RoleClient>, capability: &str) -> bool {
    peer.peer_info().is_some_and(|info| match capability {
        "tools" => info.capabilities.tools.is_some(),
        _ => info.capabilities.resources.is_some(),
    })
}

fn server_of(peer: &Peer<RoleClient>) -> (Option<Value>, Option<String>) {
    let Some(info) = peer.peer_info() else {
        return (None, None);
    };
    let server = info
        .server_info
        .as_ref()
        .map(|server| json!({ "name": server.name, "version": server.version }));
    let instructions = info.instructions.clone().filter(|text| !text.is_empty());
    (server, instructions)
}

impl Hub {
    pub fn new(
        version: String,
        catalog: Catalog,
        secrets: McpSecrets,
        cache_directory: PathBuf,
    ) -> Arc<Self> {
        Arc::new(Self {
            version,
            catalog,
            secrets,
            index: ToolIndex::new(cache_directory),
            idle: DEFAULT_IDLE,
            connections: Mutex::default(),
            failures: Mutex::default(),
            generation: AtomicU64::new(0),
            closed: AtomicBool::new(false),
        })
    }

    pub fn secrets(&self) -> &McpSecrets {
        &self.secrets
    }

    /// `mcp.*` of one script run.
    pub fn agent(self: &Arc<Self>, run: McpRun) -> Arc<dyn McpAgent> {
        Arc::new(Agent {
            hub: self.clone(),
            run,
        })
    }

    pub async fn has_enabled_servers(&self, run: &McpRun) -> bool {
        let view = self.catalog.load(run.project.as_ref()).await;
        view.active
            .iter()
            .any(|entry| block(entry, &run.enablement) != Some(Block::Disabled))
    }

    async fn summaries(self: &Arc<Self>, run: &McpRun) -> Vec<Value> {
        let view = self.catalog.load(run.project.as_ref()).await;
        let rows = view
            .active
            .iter()
            .map(|entry| (entry, false))
            .chain(view.waiting.iter().map(|entry| (entry, true)));
        let mut summaries = Vec::new();
        for (entry, duplicate) in rows {
            let mut out = Map::new();
            out.insert("name".into(), entry.server.name.clone().into());
            if let Some(text) = entry
                .server
                .config
                .get("description")
                .and_then(Value::as_str)
                && !text.is_empty()
            {
                out.insert("description".into(), text.into());
            }
            let transport = if entry.server.http { "http" } else { "stdio" };
            out.insert("transport".into(), transport.into());
            out.insert("scope".into(), entry.scope.as_str().into());
            if duplicate {
                out.insert("duplicate".into(), true.into());
            }
            if let Some(reason) = block(entry, &run.enablement) {
                let state = match reason {
                    Block::Disabled => "disabled",
                    Block::NeedsReview => "needs_review",
                    Block::Declined => "declined",
                };
                out.insert("state".into(), state.into());
                let message = block_message(entry, reason, &run.enablement, Audience::Agent);
                out.insert("error".into(), message.into());
            } else {
                let status = self.status(entry, &run.project_directory).await;
                out.insert("state".into(), status.state.into());
                if let Some(error) = status.error.filter(|error| !error.is_empty()) {
                    out.insert("error".into(), error.into());
                }
                if let Some(server) = status.server {
                    out.insert("server".into(), server);
                }
                if let Some(instructions) = status.instructions {
                    out.insert("instructions".into(), instructions.into());
                }
            }
            summaries.push(Value::Object(out));
        }
        summaries
    }

    fn matching(&self, entry: &CatalogEntry) -> Vec<Arc<Connection>> {
        let connections = self.connections.lock().expect("connections");
        connections
            .values()
            .filter(|connection| same_entry(&connection.entry, entry))
            .cloned()
            .collect()
    }

    pub async fn status(&self, entry: &CatalogEntry, project_directory: &Path) -> Status {
        let prepared = match self.prepare(entry, project_directory).await {
            Ok(prepared) => prepared,
            Err(error) => {
                let (message, unset) = match error {
                    PrepareError::Unset(unset) => (unset.describe(Audience::Agent), Some(unset)),
                    PrepareError::Secrets(message) => (message, None),
                };
                return Status {
                    state: "failed",
                    error: Some(message),
                    unset,
                    ..Status::default()
                };
            }
        };
        let live = self
            .matching(entry)
            .into_iter()
            .find_map(|c| c.ready().map(|peer| (c, peer)));
        let index_key = live
            .as_ref()
            .map_or(&prepared.index_key, |(c, _)| &c.index_key);
        let tool_count = self.index.get(index_key).await.map(|tools| tools.len());
        if let Some((_, peer)) = live {
            let (server, instructions) = server_of(&peer);
            return Status {
                state: "connected",
                server,
                instructions,
                tool_count,
                ..Status::default()
            };
        }
        let failures = self.failures.lock().expect("failures");
        let failed = failures.values().find(|f| same_entry(&f.entry, entry));
        Status {
            state: if failed.is_some() { "failed" } else { "idle" },
            error: failed.map(|f| f.message.clone()),
            tool_count,
            ..Status::default()
        }
    }

    /// Starts an approved entry and lists what it offers; the error is worded for the user.
    pub async fn inspect(
        self: &Arc<Self>,
        entry: &CatalogEntry,
        project_directory: &Path,
    ) -> Result<Inspection, String> {
        if let Some(reason) = block_reason(entry) {
            let none = Enablement::default();
            return Err(block_message(entry, reason, &none, Audience::User));
        }
        let prepared = match self.prepare(entry, project_directory).await {
            Ok(prepared) => prepared,
            Err(PrepareError::Unset(unset)) => return Err(unset.describe(Audience::User)),
            Err(PrepareError::Secrets(message)) => return Err(message),
        };
        let cancel = CancellationToken::new();
        let name = entry.server.name.clone();
        let hub = self.clone();
        self.run(prepared, &cancel, async |connection, peer| {
            let tools = hub.tools(&connection, &peer, &cancel).await?;
            let resources = if offers(&peer, "resources") {
                connection::list(&peer, "resources/list", connection.timeout, &cancel)
                    .await?
                    .iter()
                    .map(|r| picked(&name, r, &["description", "mimeType"]))
                    .collect()
            } else {
                Vec::new()
            };
            let (server, instructions) = server_of(&peer);
            Ok(Inspection {
                server,
                instructions,
                tools,
                resources,
            })
        })
        .await
        .map_err(|error| error.message().message)
    }

    pub fn disconnect(&self, entry: &CatalogEntry) -> bool {
        let connections = self.matching(entry);
        self.failures
            .lock()
            .expect("failures")
            .retain(|_, f| !same_entry(&f.entry, entry));
        for connection in &connections {
            connection.superseded.store(true, Ordering::SeqCst);
            self.drop_connection(connection);
        }
        !connections.is_empty()
    }

    async fn current(
        &self,
        entry: &CatalogEntry,
        project_directory: &Path,
    ) -> Option<CatalogEntry> {
        let project = entry.project_id.clone().map(|id| Project {
            id,
            directory: project_directory.to_owned(),
        });
        let view = self.catalog.load(project.as_ref()).await;
        view.active
            .into_iter()
            .find(|candidate| candidate.server.name == entry.server.name)
    }

    /// Closes what changed or lost its approval. Call after every change of files or
    /// approvals.
    pub async fn reconcile(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let connections: Vec<Arc<Connection>> = {
            let connections = self.connections.lock().expect("connections");
            connections.values().cloned().collect()
        };
        for connection in connections {
            let current = self
                .current(&connection.entry, &connection.project_directory)
                .await;
            if current
                .as_ref()
                .is_some_and(|c| approved_as(c, &connection.entry))
            {
                continue;
            }
            connection.superseded.store(true, Ordering::SeqCst);
            self.drop_connection(&connection);
            self.failures
                .lock()
                .expect("failures")
                .remove(&connection.key);
            if current.is_none_or(|c| c.digest != connection.entry.digest) {
                self.index.delete(&connection.index_key).await;
            }
        }
        let failures: Vec<(String, CatalogEntry, PathBuf)> = {
            let failures = self.failures.lock().expect("failures");
            failures
                .iter()
                .map(|(key, f)| (key.clone(), f.entry.clone(), f.project_directory.clone()))
                .collect()
        };
        for (key, entry, directory) in failures {
            let current = self.current(&entry, &directory).await;
            if !current.is_some_and(|c| approved_as(&c, &entry)) {
                self.failures.lock().expect("failures").remove(&key);
            }
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Ends every connection; the daemon stops.
    pub async fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let connections: Vec<Arc<Connection>> = {
            let mut connections = self.connections.lock().expect("connections");
            connections.drain().map(|(_, c)| c).collect()
        };
        let closing = connections
            .iter()
            .filter_map(|c| c.live.lock().expect("live").take())
            .map(Live::close);
        futures::future::join_all(closing).await;
    }

    async fn target(&self, name: &str, run: &McpRun) -> Result<Prepared, SdkError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(shutting_down());
        }
        let view = self.catalog.load(run.project.as_ref()).await;
        let entry = view
            .active
            .iter()
            .find(|candidate| candidate.server.name == name)
            .ok_or_else(|| not_found(name, &view))?;
        if let Some(reason) = block(entry, &run.enablement) {
            let message = block_message(entry, reason, &run.enablement, Audience::Agent);
            return Err(failure(
                HostErrorCode::Forbidden,
                format!(
                    "MCP server \"{name}\": {message} Retrying does not help until then; tell the user."
                ),
            ));
        }
        self.prepare(entry, &run.project_directory)
            .await
            .map_err(|error| {
                let message = match error {
                    PrepareError::Unset(unset) => unset.describe(Audience::Agent),
                    PrepareError::Secrets(message) => message,
                };
                failure(
                    HostErrorCode::ServerError,
                    format!("MCP server \"{name}\": {message}."),
                )
            })
    }

    async fn prepare(
        &self,
        entry: &CatalogEntry,
        project_directory: &Path,
    ) -> Result<Prepared, PrepareError> {
        let generation = self.generation.load(Ordering::SeqCst);
        let secrets = self
            .secrets
            .values(
                entry.scope,
                entry.project_id.as_deref(),
                &config::secret_names(&entry.server),
            )
            .await
            .map_err(|error| PrepareError::Secrets(error.to_string()))?;
        let env = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        let expansion = Expansion { env, secrets };
        let resolved = config::resolve(
            &entry.server,
            project_directory,
            &expansion,
            settings_page(entry.scope),
        )
        .map_err(PrepareError::Unset)?;
        Ok(Prepared {
            key: connection_key(&entry.server.name, &resolved, project_directory),
            index_key: index_key(entry, &resolved, project_directory),
            redact: Redactor::new(&entry.server, &expansion),
            entry: entry.clone(),
            resolved,
            project_directory: project_directory.to_owned(),
            generation,
        })
    }

    async fn assert_still_approved(&self, target: &mut Prepared) -> Result<(), SdkError> {
        for _ in 0..3 {
            let generation = self.generation.load(Ordering::SeqCst);
            if target.generation == generation {
                return Ok(());
            }
            target.generation = generation;
            let current = self.current(&target.entry, &target.project_directory).await;
            if current
                .as_ref()
                .is_some_and(|c| approved_as(c, &target.entry))
            {
                continue;
            }
            let shown = current.as_ref().unwrap_or(&target.entry);
            let reason = match current.as_ref().and_then(block_reason) {
                Some(Block::Declined) => Block::Declined,
                _ => Block::NeedsReview,
            };
            let none = Enablement::default();
            return Err(failure(
                HostErrorCode::Forbidden,
                format!(
                    "MCP server \"{}\": the entry changed or lost its approval while the call started. {} Retrying does not help until then; tell the user.",
                    target.entry.server.name,
                    block_message(shown, reason, &none, Audience::Agent)
                ),
            ));
        }
        Ok(())
    }

    fn drop_connection(&self, connection: &Arc<Connection>) {
        connection.used.fetch_add(1, Ordering::SeqCst);
        let mut connections = self.connections.lock().expect("connections");
        if connections
            .get(&connection.key)
            .is_some_and(|c| Arc::ptr_eq(c, connection))
        {
            connections.remove(&connection.key);
        }
        drop(connections);
        connection.close();
    }

    fn schedule_idle(self: &Arc<Self>, connection: &Arc<Connection>) {
        if connection.busy.load(Ordering::SeqCst) > 0 || self.closed.load(Ordering::SeqCst) {
            return;
        }
        let used = connection.used.fetch_add(1, Ordering::SeqCst) + 1;
        let (hub, held) = (Arc::downgrade(self), Arc::downgrade(connection));
        let idle = self.idle;
        tokio::spawn(async move {
            tokio::time::sleep(idle).await;
            if let (Some(hub), Some(connection)) = (hub.upgrade(), held.upgrade())
                && connection.used.load(Ordering::SeqCst) == used
                && connection.busy.load(Ordering::SeqCst) == 0
            {
                hub.drop_connection(&connection);
            }
        });
    }

    /// The shared connection of a target, started when there is none.
    async fn connect(self: &Arc<Self>, target: &Prepared) -> Result<Arc<Connection>, SdkError> {
        let stale = {
            let connections = self.connections.lock().expect("connections");
            connections.get(&target.key).filter(|c| c.dead()).cloned()
        };
        if let Some(stale) = stale {
            self.drop_connection(&stale);
        }
        let verb = match target.resolved {
            Resolved::Stdio { .. } => "start",
            Resolved::Http { .. } => "connect",
        };
        let (connection, connected) = {
            let mut connections = self.connections.lock().expect("connections");
            match connections.get(&target.key) {
                Some(connection) => {
                    let connected = connection.connected.get().cloned();
                    (connection.clone(), connected)
                }
                None => {
                    let seconds = target
                        .entry
                        .server
                        .config
                        .get("timeout")
                        .and_then(Value::as_f64)
                        .filter(|seconds| *seconds > 0.0);
                    let connection = Arc::new(Connection {
                        key: target.key.clone(),
                        entry: target.entry.clone(),
                        project_directory: target.project_directory.clone(),
                        index_key: target.index_key.clone(),
                        redact: target.redact.clone(),
                        timeout: seconds.map_or(DEFAULT_TIMEOUT, Duration::from_secs_f64),
                        superseded: AtomicBool::new(false),
                        busy: AtomicUsize::new(0),
                        used: AtomicU64::new(0),
                        tools: Mutex::default(),
                        live: Mutex::default(),
                        connected: OnceLock::new(),
                    });
                    let task = tokio::spawn(
                        self.clone()
                            .start(connection.clone(), target.resolved.clone()),
                    );
                    let connected: Connected = async move {
                        task.await
                            .unwrap_or_else(|_| Err("the connection failed".to_owned()))
                    }
                    .boxed()
                    .shared();
                    let _ = connection.connected.set(connected.clone());
                    connections.insert(target.key.clone(), connection.clone());
                    (connection, Some(connected))
                }
            }
        };
        let result = match connected {
            Some(connected) => connected.await,
            None => Err("the connection failed".to_owned()),
        };
        result.map(|()| connection).map_err(|message| {
            failure(
                HostErrorCode::ServerError,
                format!(
                    "MCP server \"{}\" could not {verb}: {message}",
                    target.entry.server.name
                ),
            )
        })
    }

    async fn start(
        self: Arc<Self>,
        connection: Arc<Connection>,
        resolved: Resolved,
    ) -> Result<(), String> {
        let stdio = matches!(resolved, Resolved::Stdio { .. });
        let (hub, held) = (Arc::downgrade(&self), Arc::downgrade(&connection));
        let changed: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if let (Some(hub), Some(connection)) = (hub.upgrade(), held.upgrade()) {
                *connection.tools.lock().expect("tools") = None;
                tokio::spawn(async move { hub.refresh_index(&connection).await });
            }
        });
        let root = stdio.then_some(connection.project_directory.as_path());
        let handler = Handler::new(&self.version, root, changed);
        let stderr = Stderr::default();
        let opened = tokio::time::timeout(
            CONNECT_TIMEOUT,
            connection::open(&resolved, handler, stderr.clone()),
        )
        .await
        .unwrap_or_else(|_| Err(format!("no answer within {} s", CONNECT_TIMEOUT.as_secs())));
        let result = match opened {
            Ok(live) => {
                if self.closed.load(Ordering::SeqCst)
                    || connection.superseded.load(Ordering::SeqCst)
                {
                    live.close().await;
                    Err(if self.closed.load(Ordering::SeqCst) {
                        "Nerve is shutting down".to_owned()
                    } else {
                        "The entry changed or lost its approval while it started".to_owned()
                    })
                } else {
                    *connection.live.lock().expect("live") = Some(live);
                    Ok(())
                }
            }
            Err(message) => {
                let tail = stderr.tail();
                let tail = nerve_compat::text::trim(&tail);
                let message = if tail.is_empty() {
                    message
                } else {
                    format!("{message}\nstderr: {tail}")
                };
                let reason = connection.redact.redact(&message);
                let verb = if stdio { "start" } else { "connect" };
                tracing::warn!(
                    server = %connection.entry.server.name,
                    error = %reason,
                    "MCP server failed to {verb}"
                );
                Err(reason)
            }
        };
        match &result {
            Ok(()) => {
                self.failures
                    .lock()
                    .expect("failures")
                    .remove(&connection.key);
                let (hub, connection) = (self.clone(), connection.clone());
                tokio::spawn(async move { hub.refresh_index(&connection).await });
            }
            Err(message) => {
                self.drop_connection(&connection);
                if !connection.superseded.load(Ordering::SeqCst) {
                    let failed = Failed {
                        message: message.clone(),
                        entry: connection.entry.clone(),
                        project_directory: connection.project_directory.clone(),
                    };
                    let mut failures = self.failures.lock().expect("failures");
                    failures.insert(connection.key.clone(), failed);
                }
            }
        }
        result
    }

    async fn tools(
        &self,
        connection: &Connection,
        peer: &Peer<RoleClient>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Value>, Failure> {
        if let Some(tools) = connection.tools.lock().expect("tools").clone() {
            return Ok(tools);
        }
        if !offers(peer, "tools") {
            return Ok(Vec::new());
        }
        let name = &connection.entry.server.name;
        let tools: Vec<Value> = connection::list(peer, "tools/list", connection.timeout, cancel)
            .await?
            .iter()
            .map(|tool| to_tool(name, tool))
            .collect();
        *connection.tools.lock().expect("tools") = Some(tools.clone());
        if let Err(error) = self.index.set(&connection.index_key, &tools).await {
            tracing::warn!(%error, "the MCP tool index was not written");
        }
        Ok(tools)
    }

    async fn refresh_index(&self, connection: &Arc<Connection>) {
        let held = {
            let connections = self.connections.lock().expect("connections");
            connections.contains_key(&connection.key)
        };
        let Some(peer) = connection.ready().filter(|_| held) else {
            return;
        };
        let cancel = CancellationToken::new();
        if self.tools(connection, &peer, &cancel).await.is_err() {
            self.index.delete(&connection.index_key).await;
        }
    }

    /// Runs `work` on the target's connection, which stays open meanwhile.
    async fn run<T>(
        self: &Arc<Self>,
        mut target: Prepared,
        cancel: &CancellationToken,
        work: impl AsyncFnOnce(Arc<Connection>, Peer<RoleClient>) -> Result<T, Failure>,
    ) -> Result<T, RunError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(shutting_down().into());
        }
        if cancel.is_cancelled() {
            return Err(failure(HostErrorCode::ServerError, "This operation was aborted").into());
        }
        self.assert_still_approved(&mut target).await?;
        let connection = self.connect(&target).await?;
        connection.busy.fetch_add(1, Ordering::SeqCst);
        connection.used.fetch_add(1, Ordering::SeqCst);
        let result = match connection.peer() {
            Some(peer) => work(connection.clone(), peer).await,
            None => Err(Failure::Closed("MCP connection closed".to_owned())),
        };
        if matches!(result, Err(Failure::Closed(_))) {
            self.drop_connection(&connection);
        }
        connection.busy.fetch_sub(1, Ordering::SeqCst);
        self.schedule_idle(&connection);
        result.map_err(|error| RunError {
            name: target.entry.server.name.clone(),
            redact: target.redact,
            failure: RunFailure::Request(error),
        })
    }
}

enum PrepareError {
    Unset(Unset),
    Secrets(String),
}

enum RunFailure {
    /// Already worded.
    Refused(SdkError),
    Request(Failure),
}

struct RunError {
    name: String,
    redact: Redactor,
    failure: RunFailure,
}

impl From<SdkError> for RunError {
    fn from(error: SdkError) -> Self {
        Self {
            name: String::new(),
            redact: Redactor::default(),
            failure: RunFailure::Refused(error),
        }
    }
}

impl RunError {
    fn message(self) -> SdkError {
        match self.failure {
            RunFailure::Refused(error) => error,
            RunFailure::Request(error) => failure(
                HostErrorCode::ServerError,
                format!(
                    "MCP server \"{}\": {}",
                    self.name,
                    self.redact.redact(&error.message())
                ),
            ),
        }
    }
}

struct Agent {
    hub: Arc<Hub>,
    run: McpRun,
}

#[async_trait]
impl McpAgent for Agent {
    async fn list_servers(&self) -> Result<Vec<Value>, SdkError> {
        Ok(self.hub.summaries(&self.run).await)
    }

    async fn list_tools(
        &self,
        server: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<Value>, SdkError> {
        let hub = &self.hub;
        let target = hub.target(server, &self.run).await?;
        let ready = {
            let connections = hub.connections.lock().expect("connections");
            connections
                .get(&target.key)
                .is_some_and(|c| c.ready().is_some())
        };
        if !ready && let Some(tools) = hub.index.get(&target.index_key).await {
            return Ok(tools);
        }
        hub.run(target, cancel, async |connection, peer| {
            hub.tools(&connection, &peer, cancel).await
        })
        .await
        .map_err(RunError::message)
    }

    async fn call_tool(
        &self,
        server: &str,
        tool: &str,
        args: Map<String, Value>,
        cancel: &CancellationToken,
    ) -> Result<Value, SdkError> {
        let hub = &self.hub;
        let target = hub.target(server, &self.run).await?;
        let redact = target.redact.clone();
        let prefix = format!("MCP server \"{server}\"");
        let outcome = hub
            .run(target, cancel, async |connection, peer| {
                let timeout = connection.timeout;
                let result = connection::call_tool(&peer, tool, args, timeout, cancel).await;
                match result {
                    Err(error) if error.invalid_params() => {
                        let tools = hub.tools(&connection, &peer, cancel).await.ok();
                        Ok(Err((error, tools)))
                    }
                    // As before, a tool call that finds its HTTP session expired
                    // leaves the connection as it is.
                    Err(Failure::Closed(message)) if message == "MCP session expired" => {
                        Err(Failure::Other(message))
                    }
                    other => other.map(Ok),
                }
            })
            .await;
        match outcome {
            Ok(Ok(result)) => Ok(result),
            Ok(Err((error, tools))) => {
                let names: Option<Vec<&str>> = tools
                    .as_ref()
                    .map(|tools| tools.iter().filter_map(|t| t["name"].as_str()).collect());
                Err(match names {
                    Some(names) if !names.contains(&tool) => {
                        let list = if names.is_empty() {
                            "none".to_owned()
                        } else {
                            names.join(", ")
                        };
                        failure(
                            HostErrorCode::NotFound,
                            format!("{prefix} has no tool \"{tool}\". Its tools: {list}."),
                        )
                    }
                    _ => failure(
                        HostErrorCode::ServerError,
                        format!(
                            "{prefix}: {} (invalid arguments: check the tool's inputSchema with mcp.tools.get).",
                            redact.redact(&error.message())
                        ),
                    ),
                })
            }
            Err(error) => Err(match error.failure {
                RunFailure::Request(ref request @ (Failure::Timeout(_) | Failure::Aborted)) => {
                    failure(
                        HostErrorCode::ServerError,
                        format!(
                            "{prefix}: {}. The tool may have run; check its effect before calling it again.",
                            redact.redact(&request.message())
                        ),
                    )
                }
                _ => error.message(),
            }),
        }
    }

    async fn list_resources(
        &self,
        server: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<Value>, SdkError> {
        let target = self.hub.target(server, &self.run).await?;
        self.hub
            .run(target, cancel, async |connection, peer| {
                if !offers(&peer, "resources") {
                    return Ok(Vec::new());
                }
                let timeout = connection.timeout;
                let found = connection::list(&peer, "resources/list", timeout, cancel).await?;
                let keys = ["title", "description", "mimeType", "size"];
                Ok(found.iter().map(|r| picked(server, r, &keys)).collect())
            })
            .await
            .map_err(RunError::message)
    }

    async fn read_resource(
        &self,
        server: &str,
        uri: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<Value>, SdkError> {
        let target = self.hub.target(server, &self.run).await?;
        self.hub
            .run(target, cancel, async |connection, peer| {
                connection::read_resource(&peer, uri, connection.timeout, cancel).await
            })
            .await
            .map_err(RunError::message)
    }
}

/// The scope a settings target's own entries have.
pub(crate) fn scope_of(project: Option<&Project>) -> Scope {
    if project.is_some() {
        Scope::Project
    } else {
        Scope::User
    }
}
