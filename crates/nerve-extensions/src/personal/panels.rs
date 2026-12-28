//! The panels of running extensions. One runtime serves all panels of an extension in a
//! project, and every window shows the same state.

use super::runtime::{MAX_RUNTIMES, Runtime};
use super::{Code, Panel};
use crate::catalog::{Catalog, ErrorLog};
use crate::host::{Deltas, ExtensionModels, Selection};
use async_trait::async_trait;
use nerve_contracts::{ExtensionPanelView, PanelEventKind, PanelNode};
use nerve_sandbox::HostCalls;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio_util::sync::CancellationToken;

/// A handler's part up to its first wait.
const HANDLER: Duration = Duration::from_secs(5);
const RENDER: Duration = Duration::from_secs(5);

/// One project as its extensions see it.
pub struct PanelScope {
    pub directory: PathBuf,
    /// The installed extensions that are switched on.
    pub enabled: HashSet<String>,
    pub models: Option<Arc<dyn ExtensionModels>>,
}

/// Implemented by `nerve-server`.
#[async_trait]
pub trait PanelPorts: Send + Sync {
    async fn scope(&self, project_id: &str) -> Result<PanelScope, String>;
    /// Tells the clients that a panel looks different.
    fn changed(&self, project_id: &str, extension_id: &str, panel_id: &str, revision: u64);
}

fn locked<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct Shown {
    revision: u64,
    /// The last failed handler.
    error: Option<String>,
}

/// What the code of one running extension calls.
struct Host {
    project_id: String,
    extension_id: String,
    ports: Arc<dyn PanelPorts>,
    models: Option<Arc<dyn ExtensionModels>>,
    errors: Arc<ErrorLog>,
    revisions: Arc<AtomicU64>,
    shown: Mutex<HashMap<String, Shown>>,
    stopped: CancellationToken,
}

impl Host {
    /// Records a change and tells the clients.
    fn change(&self, panel: &str, error: Option<String>) {
        let revision = self.revisions.fetch_add(1, Ordering::Relaxed) + 1;
        {
            let mut shown = locked(&self.shown);
            let state = shown.entry(panel.to_owned()).or_default();
            state.revision = revision;
            if error.is_some() {
                state.error = error;
            }
        }
        self.ports
            .changed(&self.project_id, &self.extension_id, panel, revision);
    }

    async fn complete(&self, args: &Value) -> Result<Value, String> {
        let models = self.models.as_ref();
        let models = models.ok_or("The models are not ready yet. Try again in a moment.")?;
        let chosen = match &args["model"] {
            Value::Null => models.default_model().await,
            model => Some(model.clone()),
        };
        let chosen = chosen.ok_or("No model is selected. Choose a default model in Settings.")?;
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let model = Selection {
            provider: text(&chosen["provider"]).unwrap_or_default(),
            model_id: text(&chosen["modelId"]).unwrap_or_default(),
            reasoning_level: text(&chosen["reasoningLevel"]),
        };
        let silent: Deltas = Arc::new(|_, _| {});
        let answer = models
            .complete_text(
                model,
                text(&args["system"]),
                text(&args["prompt"]).unwrap_or_default(),
                args["maxTokens"].as_u64(),
                silent,
                &self.stopped,
            )
            .await
            .map_err(|error| match error.fix {
                Some(fix) => format!("{} {fix}", error.message),
                None => error.message,
            })?;
        Ok(answer["text"].clone())
    }
}

/// The runtime holds this; the runtime's owner ends the calls it left open.
struct Calls(Arc<Host>);

#[async_trait]
impl HostCalls for Calls {
    async fn call(&self, _: u32, method: String, args: String) -> Result<String, String> {
        let args: Value = serde_json::from_str(&args).map_err(|e| e.to_string())?;
        let host = &self.0;
        let text = |key: &str| args[key].as_str().unwrap_or_default();
        let result = match method.as_str() {
            "panel.changed" => {
                host.change(text("panel"), None);
                Value::Null
            }
            "panel.failed" => {
                let message = text("message");
                host.errors
                    .record(&host.extension_id, "handler", "Error", message);
                host.change(text("panel"), Some(message.to_owned()));
                Value::Null
            }
            "log" => {
                let (extension, text) = (host.extension_id.as_str(), text("text"));
                match args["level"].as_str() {
                    Some("error" | "warn") => tracing::warn!(extension, "{text}"),
                    Some("debug") => tracing::debug!(extension, "{text}"),
                    _ => tracing::info!(extension, "{text}"),
                }
                Value::Null
            }
            "model.complete" => host.complete(&args).await?,
            other => return Err(format!("nerve has no {other}.")),
        };
        Ok(result.to_string())
    }
}

struct Running {
    hash: String,
    runtime: Runtime,
    host: Arc<Host>,
    used: AtomicU64,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.host.stopped.cancel();
    }
}

type Key = (String, String);

pub struct Panels {
    catalog: Arc<Catalog>,
    ports: Arc<dyn PanelPorts>,
    running: Mutex<HashMap<Key, Arc<Running>>>,
    /// One extension starts at a time.
    starting: tokio::sync::Mutex<()>,
    revisions: Arc<AtomicU64>,
    uses: AtomicU64,
}

impl Panels {
    pub fn new(catalog: Arc<Catalog>, ports: Arc<dyn PanelPorts>) -> Self {
        // Also grows over a restart, so that a client never takes a new panel for an old one.
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let first = now.map_or(1, |now| now.as_millis() as u64);
        Self {
            catalog,
            ports,
            running: Mutex::default(),
            starting: tokio::sync::Mutex::default(),
            revisions: Arc::new(AtomicU64::new(first)),
            uses: AtomicU64::new(0),
        }
    }

    /// The extension id and the panel, for every extension that is on.
    pub async fn list(&self, project_id: &str) -> Result<Vec<(String, Panel)>, String> {
        let scope = self.ports.scope(project_id).await?;
        let composed = self.catalog.compose(Some(&scope.directory)).await;
        let mut listed = Vec::new();
        for extension in &composed.extensions {
            let Some(code) = composed.personal.get(&extension.id) else {
                continue;
            };
            if scope.enabled.contains(&extension.id) {
                let panels = code.panels.iter().cloned();
                listed.extend(panels.map(|panel| (extension.id.clone(), panel)));
            }
        }
        Ok(listed)
    }

    async fn running(&self, project_id: &str, extension_id: &str) -> Result<Arc<Running>, String> {
        let scope = self.ports.scope(project_id).await?;
        let composed = self.catalog.compose(Some(&scope.directory)).await;
        let key = (project_id.to_owned(), extension_id.to_owned());
        let code: Option<&Arc<Code>> = composed.personal.get(extension_id);
        let Some(code) = code.filter(|_| scope.enabled.contains(extension_id)) else {
            locked(&self.running).remove(&key);
            return Err(format!(
                "The extension {extension_id} is off, waits for your approval or has an error. See Settings → Extensions."
            ));
        };
        let _one = self.starting.lock().await;
        let used = self.uses.fetch_add(1, Ordering::Relaxed);
        let found = locked(&self.running).get(&key).cloned();
        if let Some(found) = found
            && found.hash == code.hash
            && !found.runtime.is_stopped()
        {
            found.used.store(used, Ordering::Relaxed);
            return Ok(found);
        }
        {
            let mut running = locked(&self.running);
            running.remove(&key);
            if running.len() >= MAX_RUNTIMES {
                let oldest = running
                    .iter()
                    .min_by_key(|(_, one)| one.used.load(Ordering::Relaxed))
                    .map(|(key, _)| key.clone());
                oldest.and_then(|key| running.remove(&key));
            }
        }
        let host = Arc::new(Host {
            project_id: project_id.to_owned(),
            extension_id: extension_id.to_owned(),
            ports: self.ports.clone(),
            models: scope.models,
            errors: self.catalog.errors.clone(),
            revisions: self.revisions.clone(),
            shown: Mutex::default(),
            stopped: CancellationToken::new(),
        });
        let runtime = Runtime::start(code.modules.clone(), Arc::new(Calls(host.clone()))).await?;
        let started = Arc::new(Running {
            hash: code.hash.clone(),
            runtime,
            host,
            used: AtomicU64::new(used),
        });
        locked(&self.running).insert(key, started.clone());
        Ok(started)
    }

    async fn view(&self, running: &Running, panel: &str) -> ExtensionPanelView {
        // Read before drawing: a change while it draws has a later revision.
        let (revision, error) = {
            let mut shown = locked(&running.host.shown);
            let state = shown.entry(panel.to_owned()).or_default();
            if state.revision == 0 {
                state.revision = self.revisions.fetch_add(1, Ordering::Relaxed) + 1;
            }
            (state.revision, state.error.clone())
        };
        let drawn = running
            .runtime
            .call("__render", json!({ "panel": panel }), RENDER)
            .await
            .and_then(|tree| {
                nerve_contracts::decode::<PanelNode>(&tree).map_err(|issues| {
                    format!("render returned something Nerve cannot show: {issues}")
                })
            });
        match drawn {
            Ok(tree) => ExtensionPanelView {
                revision,
                tree: Some(tree),
                error,
            },
            Err(message) => {
                let host = &running.host;
                host.errors
                    .record(&host.extension_id, "render", "Error", &message);
                ExtensionPanelView {
                    revision,
                    tree: None,
                    error: Some(message),
                }
            }
        }
    }

    /// The panel as it is now; starts the extension when it does not run.
    pub async fn get(
        &self,
        project_id: &str,
        extension_id: &str,
        panel: &str,
    ) -> Result<ExtensionPanelView, String> {
        let running = self.running(project_id, extension_id).await?;
        Ok(self.view(&running, panel).await)
    }

    /// Starts the extension again, with the state its code begins with.
    pub async fn restart(
        &self,
        project_id: &str,
        extension_id: &str,
        panel: &str,
    ) -> Result<ExtensionPanelView, String> {
        locked(&self.running).remove(&(project_id.to_owned(), extension_id.to_owned()));
        self.get(project_id, extension_id, panel).await
    }

    /// Writes `values` into the state, runs the handler up to its first wait and answers
    /// with the panel after that. Later changes are announced through `PanelPorts::changed`.
    pub async fn event(
        &self,
        project_id: &str,
        extension_id: &str,
        panel: &str,
        key: &str,
        event: PanelEventKind,
        values: &Map<String, Value>,
    ) -> Result<ExtensionPanelView, String> {
        let running = self.running(project_id, extension_id).await?;
        if event != PanelEventKind::Change
            && let Some(shown) = locked(&running.host.shown).get_mut(panel)
        {
            shown.error = None;
        }
        let args = json!({ "panel": panel, "key": key, "event": event, "values": values });
        if let Err(message) = running.runtime.call("__event", args, HANDLER).await {
            running.host.change(panel, Some(message));
        }
        Ok(self.view(&running, panel).await)
    }

    /// Ends what a deleted project left running.
    pub fn project_deleted(&self, project_id: &str) {
        locked(&self.running).retain(|(project, _), _| project != project_id);
    }

    pub fn shutdown(&self) {
        locked(&self.running).clear();
    }
}
