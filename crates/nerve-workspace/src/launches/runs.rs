//! Starts, stops and reads the runs of a project's launches for agents, and tells the
//! conversation that started a run when it exits on its own. Ownership is memory only.

use nerve_compat::json::WholeNumber as _;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nerve_contracts::{
    LaunchDefinition, LaunchRecord, LaunchStatus, Project, SystemNoticeTaskResultTask, TaskOutcome,
    ToolCallOrigin,
};
use nerve_process::shell::{PrepareShell, prepare_shell};
use serde_json::{Value, json};
use tokio::time::Instant;

use super::{
    CancelOptions, LaunchInput, LaunchOutcome, Launches, is_terminal,
    resolve_launch_working_directory,
};
use crate::ServiceError;
use crate::ports::{ConversationNotices, OutputFiles, OutputProjection, TaskNotice};

const PORT_WAIT: Duration = Duration::from_secs(30);

/// The label, or the command when there is no label: the name the user sees.
pub fn definition_name(definition: &LaunchDefinition) -> String {
    let label = definition.label.as_deref().map(nerve_compat::text::trim);
    match label {
        Some(label) if !label.is_empty() => label.to_owned(),
        _ => nerve_compat::text::trim(&definition.command).to_owned(),
    }
}

pub fn run_name(launch: &LaunchRecord) -> String {
    [&launch.display_name, &launch.name]
        .into_iter()
        .flatten()
        .map(|name| nerve_compat::text::trim(name))
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| nerve_compat::text::trim(&launch.command))
        .to_owned()
}

/// `LaunchRun` as a script sees it.
pub(super) fn launch_run(launch: &LaunchRecord, name: Option<&str>) -> Value {
    let mut run = json!({
        "runId": launch.id,
        "name": name.map_or_else(|| run_name(launch), str::to_owned),
        "command": launch.command,
        "status": launch.status,
        "startedAt": launch.started_at,
    });
    let record = json!(launch);
    if record["readiness"]["outcome"] == "ready"
        && let Some(url) = record["readiness"]["readyUrl"].as_str()
        && !url.is_empty()
    {
        run["readyUrl"] = url.into();
    }
    if let Some(port) = record["runtime"]["listeningPorts"][0].get("port") {
        run["port"] = port.clone();
    }
    if !record["exitCode"].is_null() {
        run["exitCode"] = record["exitCode"].clone();
    }
    run
}

pub(super) fn output_files(launch: &LaunchRecord) -> OutputFiles {
    let path = |path: &str| (!path.is_empty()).then(|| PathBuf::from(path));
    OutputFiles {
        combined: launch.combined_path.as_deref().and_then(path),
        stdout: path(&launch.stdout_path),
        stderr: path(&launch.stderr_path),
    }
}

/// What a start acts on: a definition (and its run to replace), or a run of no definition.
#[derive(Clone)]
pub enum StartTarget {
    Definition(Box<LaunchDefinition>, Option<Box<LaunchRecord>>),
    Run(Box<LaunchRecord>),
}

/// Who asks for a start: notices of runs a model started go to its conversation.
#[derive(Clone, Debug)]
pub struct LaunchCaller {
    pub conversation_id: String,
    pub origin: ToolCallOrigin,
}

/// A start resolved before it is authorized; [`LaunchRuns::start`] runs exactly it, even
/// if the definition changes meanwhile.
pub struct Prepared {
    pub name: String,
    /// `None` when the run already runs and nothing would be started.
    pub input: Option<LaunchInput>,
    project_id: String,
    target: StartTarget,
    restart: bool,
}

#[derive(Default)]
struct State {
    owners: HashMap<String, String>,
    stopped: HashSet<String>,
    early_exits: HashMap<String, LaunchRecord>,
    starting: u32,
}

pub struct LaunchRuns {
    launches: Launches,
    notices: Arc<dyn ConversationNotices>,
    output: Arc<dyn OutputProjection>,
    state: Mutex<State>,
    runtime: tokio::runtime::Handle,
}

/// Forgets early exits once no start is under way.
struct Starting<'a>(&'a LaunchRuns);

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.starting -= 1;
        if state.starting == 0 {
            state.early_exits.clear();
            state.stopped.clear();
        }
    }
}

impl LaunchRuns {
    /// Observes `launches`. Must be called inside a tokio runtime.
    pub fn new(
        launches: Launches,
        notices: Arc<dyn ConversationNotices>,
        output: Arc<dyn OutputProjection>,
    ) -> Arc<Self> {
        let runs = Arc::new(Self {
            launches: launches.clone(),
            notices,
            output,
            state: Mutex::default(),
            runtime: tokio::runtime::Handle::current(),
        });
        let observer = Arc::downgrade(&runs);
        launches.observe(Arc::new(move |kind, record| {
            let Some(runs) = observer.upgrade() else {
                return;
            };
            if let Some((owner, launch)) = runs.settle(kind, record) {
                let announcing = runs.clone();
                runs.runtime
                    .spawn(async move { announcing.announce(owner, launch).await });
            }
        }));
        runs
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn launches(&self) -> &Launches {
        &self.launches
    }

    pub(super) fn output(&self) -> &Arc<dyn OutputProjection> {
        &self.output
    }

    /// Books a change and returns the exit that a conversation must hear about.
    fn settle(&self, kind: &str, launch: &LaunchRecord) -> Option<(String, LaunchRecord)> {
        let mut state = self.state();
        if kind == "launch.stop_requested" {
            state.owners.remove(&launch.id);
            if state.starting > 0 {
                state.stopped.insert(launch.id.clone());
            }
            return None;
        }
        if !is_terminal(launch.status) {
            return None;
        }
        let Some(owner) = state.owners.remove(&launch.id) else {
            if state.starting > 0 && !state.stopped.contains(&launch.id) {
                state.early_exits.insert(launch.id.clone(), launch.clone());
            }
            return None;
        };
        matches!(
            launch.status,
            LaunchStatus::Completed | LaunchStatus::Failed | LaunchStatus::TimedOut
        )
        .then(|| (owner, launch.clone()))
    }

    async fn announce(&self, owner: String, launch: LaunchRecord) {
        let status = launch.status.as_str();
        let exit_code = json!(launch)["exitCode"].whole_i64();
        let outcome = match launch.status {
            LaunchStatus::Completed => TaskOutcome::Completed,
            LaunchStatus::TimedOut => TaskOutcome::TimedOut,
            _ => TaskOutcome::Failed,
        };
        let output = match self
            .output
            .project_output(&output_files(&launch), status, exit_code)
            .await
        {
            Ok(output) => output,
            Err(error) => {
                tracing::warn!(%error, "launch exit output unavailable");
                return;
            }
        };
        let name = run_name(&launch);
        let quote = nerve_compat::json::quote;
        let notice = TaskNotice {
            producer: launch.id.clone(),
            text: format!(
                "Launch {} (run {}, command {}) exited: {status}\n{output}",
                quote(&name),
                launch.id,
                quote(&launch.command)
            ),
            task: SystemNoticeTaskResultTask::Launch {
                id: launch.id.clone(),
                name,
                command: launch.command.clone(),
                exit_code,
            },
            outcome,
        };
        if let Err(error) = self.notices.enqueue_task_result(&owner, notice).await {
            tracing::warn!(%error, "launch exit notice not queued");
        }
    }

    pub async fn prepare_start(
        &self,
        project: &Project,
        target: StartTarget,
        restart: bool,
        shell_path: &str,
    ) -> Result<Prepared, ServiceError> {
        let name = match &target {
            StartTarget::Definition(definition, _) => definition_name(definition),
            StartTarget::Run(run) => run_name(run),
        };
        let prepared = |input| Prepared {
            name: name.clone(),
            input,
            project_id: project.id.clone(),
            target: target.clone(),
            restart,
        };
        let mut input = match &target {
            StartTarget::Run(run) if !restart && !is_terminal(run.status) => {
                return Ok(prepared(None));
            }
            StartTarget::Run(run) => self.launches.prepare_restart(&run.id)?,
            StartTarget::Definition(definition, _) => LaunchInput {
                definition_id: Some(definition.id.clone()),
                project_id: Some(project.id.clone()),
                cwd: resolve_launch_working_directory(
                    definition.cwd.as_deref().unwrap_or(&project.directory),
                    Some(&project.directory),
                )?,
                command: definition.command.clone(),
                display_name: Some(name.clone()),
                ..LaunchInput::default()
            },
        };
        let request = PrepareShell {
            command: input.command.clone(),
            cwd: input.cwd.clone(),
            env: input.env.clone().unwrap_or_default().into_iter().collect(),
            shell_path: Some(shell_path.to_owned()),
            login: false,
            project_environment: None,
        };
        let shell = tokio::task::spawn_blocking(move || prepare_shell(request))
            .await
            .map_err(|error| ServiceError::internal(error.to_string()))?
            .map_err(|error| ServiceError::internal(error.to_string()))?;
        input.command = shell.command().to_owned();
        input.cwd = shell.cwd().to_owned();
        input.prepared = Some(shell);
        Ok(prepared(Some(input)))
    }

    /// Answers `LaunchStartResult`.
    pub async fn start(
        self: Arc<Self>,
        prepared: Prepared,
        caller: LaunchCaller,
    ) -> Result<Value, ServiceError> {
        let Prepared {
            name,
            input,
            project_id,
            target,
            restart,
        } = prepared;
        let result = |launch: &LaunchRecord, outcome: &str| {
            let mut run = launch_run(launch, Some(&name));
            run["outcome"] = outcome.into();
            run
        };
        let Some(input) = input else {
            let StartTarget::Run(run) = &target else {
                return Err(ServiceError::internal("A start without a launch"));
            };
            return Ok(result(run, "already_running"));
        };
        let (definition, run) = match target {
            StartTarget::Definition(definition, run) => (Some(definition), run),
            StartTarget::Run(run) => (None, Some(run)),
        };
        if restart
            && let Some(run) = &run
            && (definition.is_some() || run.definition_id.is_some())
            && !is_terminal(run.status)
        {
            let options = CancelOptions {
                reason: Some("restart".to_owned()),
                ..CancelOptions::default()
            };
            let stopped = self.launches.cancel(&run.id, options).await?;
            if !is_terminal(stopped.status) {
                return Err(ServiceError::internal(format!(
                    "Launch {} is still running (run {}) and cannot be restarted; stop it, then start it.",
                    nerve_compat::json::quote(&name),
                    run.id
                )));
            }
        }
        self.state().starting += 1;
        let _starting = Starting(&self);
        // The start runs to its end even if the caller goes away.
        let launches = self.launches.clone();
        let port = definition
            .as_ref()
            .and_then(|definition| definition.port)
            .and_then(|port| u16::try_from(port).ok());
        let policy = definition.as_ref().map(|definition| definition.run_policy);
        let run_id = run.map(|run| run.id).unwrap_or_default();
        let mut input = input;
        input.project_id = input.project_id.or(Some(project_id));
        let outcome = self
            .runtime
            .spawn(async move {
                match policy {
                    Some(policy) => launches.launch_definition(input, policy, port, None).await,
                    // A run of no definition repeats its own request.
                    None => launches
                        .restart_with(&run_id, input)
                        .await
                        .map(LaunchOutcome::Started),
                }
            })
            .await
            .map_err(|error| ServiceError::internal(error.to_string()))??;
        let started = match outcome {
            LaunchOutcome::Started(launch) => launch,
            LaunchOutcome::FocusedExisting(launch) => {
                return Ok(result(&launch, "already_running"));
            }
            LaunchOutcome::PortConflict(conflict) => {
                let listeners: Vec<String> = conflict
                    .listeners
                    .iter()
                    .map(|listener| {
                        format!(
                            "PID {} ({})",
                            listener.pid,
                            listener.process_name.as_deref().unwrap_or("unknown")
                        )
                    })
                    .collect();
                return Err(ServiceError::internal(format!(
                    "Launch {} was not started: port {} is in use by {}. Do not stop foreign processes; tell the user, or stop the launch that holds the port.",
                    nerve_compat::json::quote(&name),
                    conflict.port,
                    listeners.join(", ")
                )));
            }
        };
        if caller.origin != ToolCallOrigin::User && !self.state().stopped.contains(&started.id) {
            let exited = {
                let mut state = self.state();
                state
                    .owners
                    .insert(started.id.clone(), caller.conversation_id);
                state.early_exits.get(&started.id).cloned()
            }
            .or_else(|| self.launches.get(&started.id));
            if let Some(exited) = exited
                && is_terminal(exited.status)
                && let Some((owner, launch)) = self.settle("launch.exited", &exited)
            {
                self.announce(owner, launch).await;
            }
        }
        let listening = match port {
            Some(port) => Some(self.wait_for_port(port, &started.id).await?),
            None => None,
        };
        let latest = self.launches.get(&started.id).unwrap_or(started);
        let mut run = result(&latest, "started");
        if let Some(listening) = listening {
            run["listening"] = listening.into();
        }
        Ok(run)
    }

    async fn wait_for_port(&self, port: u16, launch_id: &str) -> Result<bool, ServiceError> {
        let deadline = Instant::now() + PORT_WAIT;
        while Instant::now() < deadline {
            if self.launches.port_in_use(port)? {
                return Ok(true);
            }
            if self
                .launches
                .get(launch_id)
                .is_some_and(|latest| is_terminal(latest.status))
            {
                return Ok(false);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            tokio::time::sleep(left.min(Duration::from_millis(250))).await;
        }
        Ok(false)
    }

    /// Answers `{ stopped, run? }`.
    pub async fn stop(
        &self,
        run: Option<&LaunchRecord>,
        name: Option<&str>,
    ) -> Result<Value, ServiceError> {
        let Some(run) = run.filter(|run| !is_terminal(run.status)) else {
            let mut answer = json!({ "stopped": false });
            if let Some(run) = run {
                answer["run"] = launch_run(run, name);
            }
            return Ok(answer);
        };
        let stopped = self
            .launches
            .cancel(&run.id, CancelOptions::default())
            .await?;
        Ok(json!({ "stopped": true, "run": launch_run(&stopped, name) }))
    }

    /// Answers `{ run, output }`.
    pub async fn logs(
        &self,
        run: &LaunchRecord,
        offset: Option<u64>,
        limit: Option<u64>,
        name: Option<&str>,
    ) -> Result<Value, ServiceError> {
        let output = self
            .output()
            .project_output_page(&output_files(run), run.status.as_str(), offset, limit)
            .await?;
        Ok(json!({ "run": launch_run(run, name), "output": output }))
    }
}
