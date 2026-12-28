//! The launches of this daemon. Records live in memory: a transition is one change of
//! a record under one lock, saved and published before the next.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nerve_compat::{date, text};
use nerve_contracts::{
    LaunchCancelParams, LaunchDefinitionRunPolicy, LaunchEnvInfo, LaunchLogEventStream,
    LaunchLogQuery, LaunchLogsResult, LaunchPortConflictListener, LaunchReadinessOutcome,
    LaunchRecord, LaunchSignal, LaunchStatus, StartLaunchRequest,
};
use nerve_process::shell::PreparedShell;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use super::listening::{free_port, runtime_ports};
use super::logs::{LaunchLogRun, LaunchLogs, LogBundleStore, now_iso};
use super::readiness::{self, Feed, ReadinessRequest};
use super::system::{LaunchProcess, LaunchSystem, ProcessExit, SpawnRequest};
use super::{is_terminal, resolve_launch_working_directory};
use crate::ServiceError;
use crate::ports::{Counters, Notices};

const STOP_TIMEOUT: Duration = Duration::from_secs(5);
const PORT_POLL: Duration = Duration::from_secs(1);
/// The largest text of one live output notice.
const OUTPUT_NOTICE_BYTES: usize = 8 * 1024;
const ENV_NOT_PERSISTED: &str = "Launch environment was not persisted; restart is unavailable";
const RUNTIME_EXCEEDED: &str = "Launch exceeded maximum runtime.";
const PREPARED_MISMATCH: &str = "Prepared launch target does not match execution";

/// What to start.
#[derive(Clone, Debug, Default)]
pub struct LaunchInput {
    pub definition_id: Option<String>,
    pub name: Option<String>,
    pub display_name: Option<String>,
    pub group_id: Option<String>,
    pub group_name: Option<String>,
    pub project_id: Option<String>,
    pub cwd: String,
    pub command: String,
    /// Kept in memory only.
    pub env: Option<BTreeMap<String, String>>,
    pub ready_url: Option<String>,
    pub ready_on_url: Option<bool>,
    pub ready_pattern: Option<String>,
    pub ready_timeout_ms: Option<u64>,
    pub timeout_ms: Option<u64>,
    /// The invocation a permission check saw; never stored.
    pub prepared: Option<PreparedShell>,
    pub restarted_from_launch_id: Option<String>,
    pub restart_root_launch_id: Option<String>,
    pub restart_generation: Option<u64>,
}

impl From<StartLaunchRequest> for LaunchInput {
    fn from(request: StartLaunchRequest) -> Self {
        Self {
            definition_id: request.definition_id,
            name: request.name,
            display_name: request.display_name,
            group_id: request.group_id,
            group_name: request.group_name,
            project_id: request.project_id,
            cwd: request.cwd,
            command: request.command,
            env: request.env.map(|env| env.into_iter().collect()),
            ready_url: request.ready_url,
            ready_on_url: request.ready_on_url,
            ready_pattern: request.ready_pattern,
            ready_timeout_ms: request.ready_timeout_ms,
            timeout_ms: request.timeout_ms,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PortConflict {
    pub port: u64,
    pub listeners: Vec<LaunchPortConflictListener>,
}

#[derive(Clone, Debug)]
pub enum LaunchOutcome {
    Started(LaunchRecord),
    FocusedExisting(LaunchRecord),
    PortConflict(PortConflict),
}

#[derive(Clone, Debug, Default)]
pub struct CancelOptions {
    pub signal: Option<LaunchSignal>,
    pub timeout: Option<Duration>,
    pub reason: Option<String>,
}

impl From<LaunchCancelParams> for CancelOptions {
    fn from(params: LaunchCancelParams) -> Self {
        Self {
            signal: params.signal,
            timeout: params.timeout_ms.map(Duration::from_millis),
            reason: params.reason,
        }
    }
}

pub struct LaunchesDependencies {
    pub system: Arc<dyn LaunchSystem>,
    pub notices: Arc<dyn Notices>,
    pub counters: Arc<dyn Counters>,
    /// `data/launches` in the Nerve home.
    pub log_root: PathBuf,
}

#[derive(Clone)]
struct Managed {
    process: Arc<dyn LaunchProcess>,
    exit: watch::Receiver<Option<ProcessExit>>,
    log: LaunchLogRun,
    feed: Feed,
}

struct Entry {
    record: LaunchRecord,
    managed: Option<Managed>,
    /// Why the server stopped it, until it ends.
    stop_reason: Option<LaunchStatus>,
    env: Option<BTreeMap<String, String>>,
}

type Pending = watch::Receiver<Option<Result<LaunchOutcome, ServiceError>>>;

struct Inner {
    system: Arc<dyn LaunchSystem>,
    notices: Arc<dyn Notices>,
    counters: Arc<dyn Counters>,
    bundles: LogBundleStore,
    logs: LaunchLogs,
    entries: Mutex<HashMap<String, Entry>>,
    /// Starts of one project definition that are still being admitted.
    pending: Mutex<HashMap<(String, String), Pending>>,
    closing: AtomicBool,
    observer: std::sync::OnceLock<LaunchObserver>,
}

pub type LaunchObserver = Arc<dyn Fn(&str, &LaunchRecord) + Send + Sync>;

#[derive(Clone)]
pub struct Launches(Arc<Inner>);

fn unknown(id: &str) -> ServiceError {
    ServiceError::internal(format!("Unknown launch: {id}"))
}

fn signal_name(signal: Option<LaunchSignal>) -> &'static str {
    signal.map_or("SIGTERM", |signal| signal.as_str())
}

fn new_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    let mut random = uuid::Uuid::new_v4().as_u64_pair().0;
    let mut suffix = String::new();
    for _ in 0..10 {
        suffix.push(char::from_digit((random % 36) as u32, 36).unwrap_or('0'));
        random /= 36;
    }
    format!("launch_{millis}_{suffix}")
}

/// Splits text into notices of at most 8 KiB.
fn output_chunks(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let end = text.floor_char_boundary(OUTPUT_NOTICE_BYTES);
        let (chunk, rest) = text.split_at(end);
        text = rest;
        Some(chunk)
    })
}

impl Launches {
    pub fn new(dependencies: LaunchesDependencies) -> Self {
        Self(Arc::new(Inner {
            system: dependencies.system,
            notices: dependencies.notices,
            logs: LaunchLogs::new(dependencies.counters.clone()),
            counters: dependencies.counters,
            bundles: LogBundleStore::new(dependencies.log_root),
            entries: Mutex::default(),
            pending: Mutex::default(),
            closing: AtomicBool::new(false),
            observer: std::sync::OnceLock::new(),
        }))
    }

    fn entries(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Removes the log bundles of earlier daemon runs, which nothing can reach.
    pub async fn reconcile_logs(&self) {
        let service = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            // Under the lock, so that a launch started meanwhile keeps its bundle.
            let entries = service.entries();
            let valid = entries.keys().cloned().collect();
            if let Err(error) = service.0.bundles.reconcile(&valid) {
                tracing::warn!("Launch log bundle reconciliation failed: {error}");
            }
        })
        .await;
    }

    pub fn get(&self, id: &str) -> Option<LaunchRecord> {
        self.entries().get(id).map(|entry| entry.record.clone())
    }

    pub fn require(&self, id: &str) -> Result<LaunchRecord, ServiceError> {
        self.get(id).ok_or_else(|| unknown(id))
    }

    /// Newest first.
    pub fn list(&self, project_id: Option<&str>, group_id: Option<&str>) -> Vec<LaunchRecord> {
        let mut records: Vec<_> = self
            .entries()
            .values()
            .map(|entry| &entry.record)
            .filter(|record| {
                project_id.is_none_or(|id| record.project_id.as_deref() == Some(id))
                    && group_id.is_none_or(|id| record.group_id.as_deref() == Some(id))
            })
            .cloned()
            .collect();
        records.sort_by(|a, b| (&b.started_at, &b.id).cmp(&(&a.started_at, &a.id)));
        records
    }

    pub async fn logs(
        &self,
        id: &str,
        query: LaunchLogQuery,
    ) -> Result<LaunchLogsResult, ServiceError> {
        let record = self.require(id)?;
        self.0.logs.query(&record, query).await
    }

    /// The one in-process consumer of launch changes, set at startup. It is called with
    /// every change except output, possibly under the registry lock: it must not call back.
    pub fn observe(&self, observer: LaunchObserver) {
        let _ = self.0.observer.set(observer);
    }

    fn observed(&self, kind: &str, record: &LaunchRecord) {
        if let Some(observer) = self.0.observer.get() {
            observer(kind, record);
        }
    }

    /// Whether something listens on a TCP port.
    pub fn port_in_use(&self, port: u16) -> Result<bool, ServiceError> {
        let listeners = self.0.system.listeners(Some(port));
        Ok(!listeners.map_err(ServiceError::internal)?.is_empty())
    }

    fn publish(&self, kind: &str, record: &LaunchRecord) {
        self.observed(kind, record);
        self.0.notices.publish(kind, json!({ "launch": record }));
    }

    /// Changes a launch that has not ended and publishes what `change` names.
    fn transition(
        &self,
        id: &str,
        change: impl FnOnce(&mut Entry) -> Option<(&'static str, Value)>,
    ) -> Option<LaunchRecord> {
        let mut entries = self.entries();
        let entry = entries.get_mut(id)?;
        if !is_terminal(entry.record.status)
            && let Some((kind, mut data)) = change(entry)
        {
            entry.record.updated_at = entry.record.finished_at.clone().unwrap_or_else(now_iso);
            data["launch"] = json!(entry.record);
            self.observed(kind, &entry.record);
            self.0.notices.publish(kind, data);
        }
        Some(entry.record.clone())
    }

    pub async fn start(&self, mut input: LaunchInput) -> Result<LaunchRecord, ServiceError> {
        if self.0.closing.load(Ordering::Acquire) {
            return Err(ServiceError::internal("Launch service is shutting down."));
        }
        let cwd = resolve_launch_working_directory(&input.cwd, None)?;
        if input
            .prepared
            .as_ref()
            .is_some_and(|prepared| prepared.command() != input.command || prepared.cwd() != cwd)
        {
            return Err(ServiceError::internal(PREPARED_MISMATCH));
        }
        input.cwd = cwd;
        if text::trim(&input.command).is_empty() {
            return Err(ServiceError::internal("Launch command must not be empty"));
        }
        let id = new_id();
        let record = new_record(&self.0.bundles, &id, &input)?;
        self.0.bundles.initialize(&id)?;
        {
            let mut entries = self.entries();
            entries.insert(
                id.clone(),
                Entry {
                    record: record.clone(),
                    managed: None,
                    stop_reason: None,
                    env: input.env.clone(),
                },
            );
            self.publish("launch.created", &record);
        }
        let spawned = self
            .0
            .system
            .spawn(SpawnRequest {
                command: input.command.clone(),
                cwd: input.cwd.clone(),
                env: input.env.clone().unwrap_or_default().into_iter().collect(),
                prepared: input.prepared.take(),
            })
            .await;
        let spawned = match spawned {
            Ok(spawned) => spawned,
            Err(error) => {
                self.transition(&id, |entry| {
                    entry.record.status = LaunchStatus::Failed;
                    entry.record.error = Some(error.message.clone());
                    entry.record.finished_at = Some(now_iso());
                    Some(("launch.failed", json!({})))
                });
                return Err(error);
            }
        };
        let managed = Managed {
            process: spawned.process,
            exit: spawned.exit,
            log: self.0.logs.run(&record, 0),
            feed: Feed::new(),
        };
        let started = {
            let mut entries = self.entries();
            entries.get_mut(&id).map(|entry| {
                entry.managed = Some(managed.clone());
                if !is_terminal(entry.record.status) {
                    entry.record.runtime = Some(spawned.runtime);
                    entry.record.status = LaunchStatus::Running;
                    entry.record.updated_at = now_iso();
                    self.publish("launch.started", &entry.record);
                }
                entry.record.clone()
            })
        };
        let started = started.ok_or_else(|| unknown(&id))?;
        // Subscribed before the output is read, so that no match is missed.
        let output = managed.feed.subscribe();
        tokio::spawn(self.clone().pump(id.clone(), managed, spawned.output));
        if started.readiness.outcome == LaunchReadinessOutcome::Pending {
            tokio::spawn(self.clone().watch_readiness(
                id.clone(),
                output,
                readiness_request(&input),
            ));
        }
        if let Some(timeout) = input.timeout_ms.filter(|timeout| *timeout > 0) {
            let elapsed = date::parse(&started.started_at)
                .map(|parsed| parsed.epoch_ms(0))
                .map_or(0, |at| (now_ms() - at).max(0) as u64);
            tokio::spawn(self.clone().watch_runtime(
                id.clone(),
                Duration::from_millis(timeout.saturating_sub(elapsed)),
            ));
        }
        tokio::spawn(self.clone().poll_ports(id));
        Ok(started)
    }

    /// Stores and publishes the output, then settles the launch once the process has
    /// exited and both pipes are closed.
    async fn pump(
        self,
        id: String,
        managed: Managed,
        mut output: mpsc::Receiver<(LaunchLogEventStream, Vec<u8>)>,
    ) {
        while let Some((stream, bytes)) = output.recv().await {
            if self.get(&id).is_none() {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes).into_owned();
            managed.feed.capture(&text);
            if let Err(error) = managed.log.capture(stream, bytes).await {
                tracing::warn!("Launch output of {id} could not be stored: {error}");
                continue;
            }
            for chunk in output_chunks(&text) {
                self.0.notices.publish_ephemeral(
                    "launch.output",
                    json!({ "launchId": id, "stream": stream, "text": chunk }),
                );
                self.0.counters.count("launch.outputPublication", 1);
            }
        }
        let Some(exit) = wait_exit(&managed.exit).await else {
            return;
        };
        if self.get(&id).is_some()
            && let Err(error) = managed.log.finish().await
        {
            tracing::error!("Launch finalization of {id} failed: {error}");
        }
        self.finish(&id, Some(&exit), None, None);
    }

    fn finish(
        &self,
        id: &str,
        exit: Option<&ProcessExit>,
        forced: Option<LaunchStatus>,
        reason: Option<&str>,
    ) -> Option<LaunchRecord> {
        self.transition(id, |entry| {
            let exit_code = exit.and_then(|exit| exit.exit_code);
            let status = forced
                .or(entry.stop_reason)
                .unwrap_or(if exit_code == Some(0) {
                    LaunchStatus::Completed
                } else {
                    LaunchStatus::Failed
                });
            let record = &mut entry.record;
            record.exit_code = Some(exit_code.map(i64::from));
            record.signal = Some(exit.and_then(|exit| exit.signal.clone()));
            record.finished_at = Some(now_iso());
            record.status = status;
            if let Some(reason) = reason.filter(|reason| !reason.is_empty()) {
                record.error = Some(reason.to_owned());
            } else if status == LaunchStatus::TimedOut {
                record.error = Some(RUNTIME_EXCEEDED.to_owned());
            }
            entry.stop_reason = None;
            let kind = match status {
                LaunchStatus::Completed => "launch.completed",
                LaunchStatus::TimedOut => "launch.timed_out",
                LaunchStatus::Cancelled => "launch.cancelled",
                _ => "launch.failed",
            };
            Some((kind, json!({})))
        })
    }

    async fn watch_readiness(
        self,
        id: String,
        output: watch::Receiver<String>,
        request: ReadinessRequest,
    ) {
        let result = readiness::wait(output, &request).await;
        self.transition(&id, |entry| {
            let record = &mut entry.record;
            if record.status == LaunchStatus::Stopping {
                return None;
            }
            match result {
                Ok(Some(matched)) => {
                    record.readiness.outcome = LaunchReadinessOutcome::Ready;
                    record.readiness.matched = Some(matched);
                    record.readiness.ready_at = Some(now_iso());
                    record.status = LaunchStatus::Ready;
                    Some(("launch.ready", json!({})))
                }
                Ok(None) => {
                    record.readiness.outcome = LaunchReadinessOutcome::Timeout;
                    Some(("launch.readiness_failed", json!({})))
                }
                Err(error) => {
                    tracing::error!("Launch readiness of {} failed: {error}", record.id);
                    record.readiness.outcome = LaunchReadinessOutcome::Unavailable;
                    Some((
                        "launch.readiness_failed",
                        json!({ "reason": text_prefix(&error.message) }),
                    ))
                }
            }
        });
    }

    async fn watch_runtime(self, id: String, timeout: Duration) {
        tokio::time::sleep(timeout).await;
        self.transition(&id, |entry| {
            if entry.record.status == LaunchStatus::Stopping {
                return None;
            }
            entry.stop_reason = Some(LaunchStatus::TimedOut);
            entry.record.status = LaunchStatus::Stopping;
            entry.record.error = Some(RUNTIME_EXCEEDED.to_owned());
            Some((
                "launch.stop_requested",
                json!({ "signal": "SIGTERM", "reason": "runtime_timeout" }),
            ))
        });
        let managed = {
            let entries = self.entries();
            entries
                .get(&id)
                .filter(|entry| {
                    !is_terminal(entry.record.status)
                        && entry.stop_reason == Some(LaunchStatus::TimedOut)
                })
                .and_then(|entry| entry.managed.clone())
        };
        let Some(managed) = managed else {
            return;
        };
        match stop(&managed, None, STOP_TIMEOUT).await {
            Ok(Some(exit)) => {
                self.finish(&id, Some(&exit), Some(LaunchStatus::TimedOut), None);
            }
            Ok(None) => {}
            Err(error) => {
                tracing::error!("Launch runtime timeout of {id} failed: {error}");
                self.transition(&id, |entry| {
                    entry.record.error = Some(format!(
                        "Runtime timeout watcher failed: {}",
                        text_prefix(&error.message)
                    ));
                    None
                });
            }
        }
    }

    /// Reads the listening ports every second while the launch runs.
    async fn poll_ports(self, id: String) {
        loop {
            tokio::time::sleep(PORT_POLL).await;
            if self.0.closing.load(Ordering::Acquire) {
                return;
            }
            let (runtime, process) = match self.entries().get(&id) {
                Some(entry) if !is_terminal(entry.record.status) => (
                    entry.record.runtime.clone(),
                    entry
                        .managed
                        .as_ref()
                        .map(|managed| managed.process.clone()),
                ),
                _ => return,
            };
            let (Some(runtime), Some(process)) = (runtime, process) else {
                continue;
            };
            let system = self.0.system.clone();
            let ports =
                tokio::task::spawn_blocking(move || runtime_ports(&*system, &*process, &runtime));
            let Ok(Ok(ports)) = ports.await else { continue };
            self.transition(&id, |entry| {
                let runtime = entry.record.runtime.as_mut()?;
                let key = |ports: &[nerve_contracts::LaunchListeningPort]| {
                    ports
                        .iter()
                        .map(|port| {
                            (
                                port.protocol.as_str(),
                                port.address.clone(),
                                port.port,
                                port.pid,
                            )
                        })
                        .collect::<std::collections::BTreeSet<_>>()
                };
                if key(runtime.listening_ports.as_deref().unwrap_or_default()) == key(&ports) {
                    return None;
                }
                runtime.listening_ports = Some(ports);
                Some(("launch.runtime_updated", json!({})))
            });
        }
    }

    /// Stops the process tree. The launch is `cancelled` only once its root process is
    /// seen to exit; otherwise it stays `stopping`.
    pub async fn cancel(
        &self,
        id: &str,
        options: CancelOptions,
    ) -> Result<LaunchRecord, ServiceError> {
        let mut managed = None;
        let record = self
            .transition(id, |entry| {
                let hard = options.signal == Some(LaunchSignal::Sigkill);
                if entry.record.status == LaunchStatus::Stopping && !hard {
                    return None;
                }
                managed = Some(entry.managed.clone());
                entry.stop_reason = Some(LaunchStatus::Cancelled);
                entry.record.status = LaunchStatus::Stopping;
                let mut data = json!({ "signal": signal_name(options.signal) });
                if let Some(reason) = &options.reason {
                    data["reason"] = json!(reason);
                }
                Some(("launch.stop_requested", data))
            })
            .ok_or_else(|| unknown(id))?;
        let Some(Some(managed)) = managed else {
            return Ok(record);
        };
        let timeout = options.timeout.unwrap_or(STOP_TIMEOUT);
        if let Some(exit) = stop(&managed, options.signal, timeout).await?
            && let Some(finished) = self.finish(
                id,
                Some(&exit),
                Some(LaunchStatus::Cancelled),
                options.reason.as_deref(),
            )
        {
            return Ok(finished);
        }
        Ok(self.get(id).unwrap_or(record))
    }

    /// The input that repeats a launch.
    pub fn prepare_restart(&self, id: &str) -> Result<LaunchInput, ServiceError> {
        let entries = self.entries();
        let entry = entries.get(id).ok_or_else(|| unknown(id))?;
        let previous = &entry.record;
        if previous.env_info.as_ref().is_some_and(|env| !env.persisted) {
            return Err(ServiceError::internal(ENV_NOT_PERSISTED));
        }
        Ok(LaunchInput {
            definition_id: previous.definition_id.clone(),
            name: previous.name.clone(),
            display_name: previous.display_name.clone(),
            group_id: previous.group_id.clone(),
            group_name: previous.group_name.clone(),
            project_id: previous.project_id.clone(),
            cwd: previous.cwd.clone(),
            command: previous.command.clone(),
            env: entry.env.clone(),
            ready_url: previous.readiness.ready_url.clone(),
            ready_on_url: previous.readiness.ready_on_url,
            ready_pattern: previous.readiness.ready_pattern.clone(),
            ready_timeout_ms: previous.readiness.timeout_ms,
            timeout_ms: previous.timeout_ms,
            prepared: None,
            restarted_from_launch_id: Some(previous.id.clone()),
            restart_root_launch_id: previous
                .restart_root_launch_id
                .clone()
                .or_else(|| Some(previous.id.clone())),
            restart_generation: Some(previous.restart_generation.unwrap_or(0) + 1),
        })
    }

    pub async fn restart(&self, id: &str) -> Result<LaunchRecord, ServiceError> {
        let input = self.prepare_restart(id)?;
        self.restart_with(id, input).await
    }

    /// Restarts with an input made by [`Self::prepare_restart`] and admitted since.
    pub async fn restart_with(
        &self,
        id: &str,
        input: LaunchInput,
    ) -> Result<LaunchRecord, ServiceError> {
        if input.restarted_from_launch_id.as_deref() != Some(id) {
            return Err(ServiceError::internal(
                "Prepared restart source does not match execution",
            ));
        }
        if !is_terminal(self.require(id)?.status) {
            let options = CancelOptions {
                reason: Some("restart".to_owned()),
                ..Default::default()
            };
            if !is_terminal(self.cancel(id, options).await?.status) {
                return Err(ServiceError::internal(
                    "Launch is still running and cannot be restarted",
                ));
            }
        }
        self.start(input).await
    }

    /// Removes an ended launch with its logs.
    pub async fn delete(&self, id: &str) -> Result<(), ServiceError> {
        let entry = {
            let mut entries = self.entries();
            let status = entries.get(id).ok_or_else(|| unknown(id))?.record.status;
            if !is_terminal(status) {
                return Err(ServiceError::internal(
                    "Active launches must be cancelled before deletion",
                ));
            }
            entries.remove(id)
        };
        if let Some(entry) = entry {
            if let Some(managed) = entry.managed {
                managed.log.release().await;
            }
            self.0.logs.forget(Path::new(&entry.record.logs_path));
        }
        self.0.bundles.remove(id)?;
        self.0
            .notices
            .publish("launch.removed", json!({ "launchId": id }));
        Ok(())
    }

    /// Deletes every ended launch and returns their ids.
    pub async fn prune(&self) -> Result<Vec<String>, ServiceError> {
        let ended: Vec<_> = self
            .list(None, None)
            .into_iter()
            // Oldest first, as launches were added.
            .rev()
            .filter(|record| is_terminal(record.status))
            .map(|record| record.id)
            .collect();
        for id in &ended {
            self.delete(id).await?;
        }
        Ok(ended)
    }

    /// Tags every run of the launch's restart lineage with a definition.
    pub fn associate_definition(&self, id: &str, definition_id: &str) -> Result<(), ServiceError> {
        let mut entries = self.entries();
        let root = |record: &LaunchRecord| {
            record
                .restart_root_launch_id
                .clone()
                .unwrap_or_else(|| record.id.clone())
        };
        let lineage = root(&entries.get(id).ok_or_else(|| unknown(id))?.record);
        for entry in entries.values_mut() {
            if root(&entry.record) != lineage {
                continue;
            }
            entry.record.definition_id = Some(definition_id.to_owned());
            entry.record.updated_at = now_iso();
            self.publish("launch.updated", &entry.record);
        }
        Ok(())
    }

    /// Starts a definition. One with a port, or with the `single` policy, focuses its
    /// active run; a port held by others is reported, or taken over when approved.
    pub async fn launch_definition(
        &self,
        input: LaunchInput,
        policy: LaunchDefinitionRunPolicy,
        port: Option<u16>,
        approved: Option<Vec<LaunchPortConflictListener>>,
    ) -> Result<LaunchOutcome, ServiceError> {
        if policy == LaunchDefinitionRunPolicy::Concurrent && port.is_none() {
            return Ok(LaunchOutcome::Started(self.start(input).await?));
        }
        let project = input.project_id.clone().unwrap_or_default();
        let definition = input.definition_id.clone().unwrap_or_default();
        let active = self
            .list(input.project_id.as_deref(), None)
            .into_iter()
            .find(|record| {
                record.definition_id == input.definition_id && !is_terminal(record.status)
            });
        if let Some(active) = active {
            return Ok(LaunchOutcome::FocusedExisting(active));
        }
        let key = (project, definition);
        let (report, waiting) = {
            let mut pending = self
                .0
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            match pending.get(&key) {
                Some(waiting) => (None, waiting.clone()),
                None => {
                    let (report, waiting) = watch::channel(None);
                    pending.insert(key.clone(), waiting.clone());
                    (Some(report), waiting)
                }
            }
        };
        let Some(report) = report else {
            let mut waiting = waiting;
            let outcome = waiting.wait_for(Option::is_some).await;
            let outcome = outcome.ok().and_then(|value| value.clone());
            return match outcome {
                Some(Ok(LaunchOutcome::Started(record))) => {
                    Ok(LaunchOutcome::FocusedExisting(record))
                }
                Some(outcome) => outcome,
                None => Err(ServiceError::internal("The launch was not started")),
            };
        };
        // A task of its own, so that a caller that goes away does not strand the others.
        let service = self.clone();
        let task = tokio::spawn(async move {
            let outcome = service.admit(input, port, approved).await;
            service
                .0
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&key);
            let _ = report.send(Some(outcome.clone()));
            outcome
        });
        task.await
            .map_err(|error| ServiceError::internal(error.to_string()))?
    }

    async fn admit(
        &self,
        input: LaunchInput,
        port: Option<u16>,
        approved: Option<Vec<LaunchPortConflictListener>>,
    ) -> Result<LaunchOutcome, ServiceError> {
        if let Some(port) = port {
            let listeners = free_port(&*self.0.system, port, approved.as_deref()).await?;
            if !listeners.is_empty() {
                return Ok(LaunchOutcome::PortConflict(PortConflict {
                    port: port.into(),
                    listeners,
                }));
            }
        }
        Ok(LaunchOutcome::Started(self.start(input).await?))
    }

    /// Refuses new starts, kills what runs and closes the logs.
    pub async fn shutdown(&self) {
        self.0.closing.store(true, Ordering::Release);
        let mut cancelled = JoinSet::new();
        for record in self.list(None, None) {
            if is_terminal(record.status) {
                continue;
            }
            let service = self.clone();
            cancelled.spawn(async move {
                let options = CancelOptions {
                    signal: Some(LaunchSignal::Sigkill),
                    timeout: Some(Duration::from_millis(100)),
                    reason: Some("daemon_shutdown".to_owned()),
                };
                if let Err(error) = service.cancel(&record.id, options).await {
                    tracing::warn!("Launch {} could not be stopped: {error}", record.id);
                }
            });
        }
        while cancelled.join_next().await.is_some() {}
        self.0.logs.close_all().await;
    }
}

async fn wait_exit(exit: &watch::Receiver<Option<ProcessExit>>) -> Option<ProcessExit> {
    let mut exit = exit.clone();
    let value = exit.wait_for(Option::is_some).await.ok()?;
    value.clone()
}

/// Signals, waits for the root process, and escalates to SIGKILL.
async fn stop(
    managed: &Managed,
    signal: Option<LaunchSignal>,
    timeout: Duration,
) -> Result<Option<ProcessExit>, ServiceError> {
    let first = signal_name(signal);
    for name in [first, "SIGKILL"] {
        managed
            .process
            .terminate(name)
            .map_err(ServiceError::internal)?;
        if let Ok(exit) = tokio::time::timeout(timeout, wait_exit(&managed.exit)).await {
            return Ok(exit);
        }
        if first == "SIGKILL" {
            break;
        }
    }
    Ok(None)
}

fn text_prefix(message: &str) -> &str {
    nerve_compat::utf16::truncate(message, 4_096)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn wants_readiness(input: &LaunchInput) -> bool {
    let given = |value: &Option<String>| value.as_deref().is_some_and(|value| !value.is_empty());
    given(&input.ready_url) || input.ready_on_url == Some(true) || given(&input.ready_pattern)
}

fn readiness_timeout_ms(input: &LaunchInput) -> u64 {
    let default = if input
        .ready_url
        .as_deref()
        .is_some_and(|url| !url.is_empty())
    {
        30_000
    } else {
        3_000
    };
    input.ready_timeout_ms.unwrap_or(default)
}

fn readiness_request(input: &LaunchInput) -> ReadinessRequest {
    ReadinessRequest {
        url: input.ready_url.clone().filter(|url| !url.is_empty()),
        on_url: input.ready_on_url == Some(true),
        pattern: input.ready_pattern.clone(),
        timeout: Duration::from_millis(readiness_timeout_ms(input)),
    }
}

fn new_record(
    bundles: &LogBundleStore,
    id: &str,
    input: &LaunchInput,
) -> Result<LaunchRecord, ServiceError> {
    let paths = bundles.paths(id)?;
    let file = |path: &Path| path.to_string_lossy().into_owned();
    let now = now_iso();
    let wants = wants_readiness(input);
    let mut readiness = json!({ "outcome": if wants { "pending" } else { "none" } });
    if let Some(url) = &input.ready_url {
        readiness["readyUrl"] = json!(url);
    }
    if let Some(on_url) = input.ready_on_url {
        readiness["readyOnUrl"] = json!(on_url);
    }
    if let Some(pattern) = &input.ready_pattern {
        readiness["readyPattern"] = json!(pattern);
    }
    if wants {
        readiness["timeoutMs"] = json!(readiness_timeout_ms(input));
    }
    let mut record: LaunchRecord = serde_json::from_value(json!({
        "id": id,
        "cwd": input.cwd,
        "command": input.command,
        "status": "starting",
        "readiness": readiness,
        "stdoutPath": file(&paths.stdout),
        "stderrPath": file(&paths.stderr),
        "combinedPath": file(&paths.combined),
        "logsPath": file(&paths.events),
        "startedAt": now,
        "updatedAt": now,
        "visibility": "background",
        "restartRootLaunchId": input.restart_root_launch_id.as_deref().unwrap_or(id),
        "restartGeneration": input.restart_generation.unwrap_or(0),
    }))
    .map_err(|error| ServiceError::internal(error.to_string()))?;
    record.definition_id = input.definition_id.clone();
    record.name = input.name.clone();
    record.display_name = input.display_name.clone();
    record.group_id = input.group_id.clone();
    record.group_name = input.group_name.clone();
    record.project_id = input.project_id.clone();
    record.timeout_ms = input.timeout_ms;
    record.restarted_from_launch_id = input.restarted_from_launch_id.clone();
    record.env_info = input.env.as_ref().map(|env| LaunchEnvInfo {
        keys: env.keys().cloned().collect(),
        persisted: false,
        redacted: Default::default(),
    });
    Ok(record)
}

#[cfg(test)]
#[path = "tests/service.rs"]
mod tests;
