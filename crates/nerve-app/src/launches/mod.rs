//! The shared launches model: runs (`launch.list`), each project's saved
//! launches (the catalog), configuration health and the operations on them.
//! The status bar, the Launches panel and the launch output tabs read it.
//!
//! The pure parts are GPUI-free and unit-tested: [`types`] (reading the
//! daemon's records), [`projection`] and [`tree`] (ports of the web's
//! `launch-panel-controller.ts` and `launch-tree.ts`) and [`menu`] (of
//! `launch-menu.ts`). This module drives them with the workbench channel,
//! after the web's `launch-events.ts`, `launch-catalog-cache.ts`,
//! `launches.svelte.ts` and `workbench-launch-panel-adapter.svelte.ts`.
//!
//! Operations return a task that resolves when the daemon has answered and
//! the state is refreshed; a failure is also left in [`LaunchModel::notice`]
//! for the panel to show (the web toasts it). The tasks cancel when dropped:
//! `detach` them or await them in another task.

pub mod menu;
pub mod projection;
pub mod tree;
pub mod types;

use std::collections::HashMap;

use gpui::{Context, Entity, EventEmitter, Task};
use nerve_client::contracts::Operation;
use nerve_client::contracts::operations::{
    LaunchCancel, LaunchCatalogMove, LaunchDefinitionCreate, LaunchDefinitionDelete,
    LaunchDefinitionList, LaunchDefinitionUpdate, LaunchDelete, LaunchFolderCreate,
    LaunchFolderDelete, LaunchFolderRename, LaunchList, LaunchPrune, LaunchRestart,
    LaunchStartDefinition, ProjectConfigurationHealth, ProjectConfigurationResolve,
};
use nerve_client::{Client, ClientError};
use serde_json::{Value, json};

use self::projection::DefinitionRequest;
use self::tree::MovePlan;
use self::types::{
    Catalog, ConfigIssue, LaunchDefinition, LaunchFolder, LaunchRecord, PortConflict, PortListener,
};
use crate::hub::{Hub, HubEvent};
use crate::project_index::ProjectIndex;

/// What dependants (the launch output tabs) react to.
#[allow(dead_code)] // read by the launch output tabs
pub enum LaunchEvent {
    /// A run was started from a saved launch (or an existing one was focused).
    Started { launch_id: String },
    /// `launch.restart` made a new run of the same entry.
    Restarted { from: String, to: String },
    /// Runs were deleted: their output has nothing left to show.
    Removed { launch_ids: Vec<String> },
}

impl EventEmitter<LaunchEvent> for LaunchModel {}

/// An operation in flight: resolves with the failure's message, which the
/// model has also left in [`LaunchModel::notice`].
pub type Outcome = Task<Result<(), String>>;

/// One project's saved launches, as last read.
#[derive(Default)]
struct CatalogState {
    catalog: Option<Catalog>,
    error: Option<String>,
    /// Bumped by every read, so that only the newest answer applies.
    generation: u64,
}

pub struct LaunchModel {
    workbench: Client,
    /// The project the panel shows: the hub's selected one.
    project: Option<String>,
    launches: Vec<LaunchRecord>,
    catalogs: HashMap<String, CatalogState>,
    health: HashMap<String, Vec<ConfigIssue>>,
    /// A configuration action is in flight.
    resolving: bool,
    port_conflict: Option<PortConflict>,
    notice: Option<String>,
    /// The run whose output is open in the centre, for the row highlight.
    active_launch: Option<String>,
    refresh_task: Option<Task<()>>,
    tasks: Vec<Task<()>>,
}

fn message(error: &ClientError) -> String {
    match error {
        ClientError::Protocol { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

impl LaunchModel {
    /// Follows `hub`: its selected project, workbench (re)connects and
    /// notices.
    pub fn new(
        hub: &Entity<Hub>,
        index: &Entity<ProjectIndex>,
        workbench: Client,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(index, |this, index, cx| {
            let project = index.read(cx).selected().map(str::to_string);
            this.follow(project, false, cx);
        })
        .detach();
        cx.subscribe(hub, |this, hub, event, cx| match event {
            HubEvent::WorkbenchConnected => {
                let project = hub.read(cx).selected_project(cx).map(str::to_string);
                this.refresh_launches(cx);
                // Health events may have been missed for other projects too.
                for other in this.health.keys().cloned().collect::<Vec<_>>() {
                    if Some(&other) != project.as_ref() {
                        this.load_health(&other, cx);
                    }
                }
                this.follow(project, true, cx);
            }
            HubEvent::WorkbenchNotice { event_type, data } => {
                this.notice_arrived(event_type, data, cx)
            }
            _ => {}
        })
        .detach();
        let mut this = Self {
            workbench,
            project: None,
            launches: Vec::new(),
            catalogs: HashMap::new(),
            health: HashMap::new(),
            resolving: false,
            port_conflict: None,
            notice: None,
            active_launch: None,
            refresh_task: None,
            tasks: Vec::new(),
        };
        // The channel may already be up.
        this.refresh_launches(cx);
        this
    }

    // ---------- reading ----------

    /// Every run of every project.
    pub fn launches(&self) -> &[LaunchRecord] {
        &self.launches
    }

    pub fn launch(&self, id: &str) -> Option<&LaunchRecord> {
        self.launches.iter().find(|l| l.id == id)
    }

    /// Runs of `project`, in the daemon's order.
    pub fn project_launches(&self, project: &str) -> Vec<LaunchRecord> {
        self.launches
            .iter()
            .filter(|l| l.project_id.as_deref() == Some(project))
            .cloned()
            .collect()
    }

    /// Runs of `project` whose process is alive.
    pub fn running_count(&self, project: &str) -> usize {
        self.launches
            .iter()
            .filter(|l| l.status.is_active() && l.project_id.as_deref() == Some(project))
            .count()
    }

    pub fn catalog(&self, project: &str) -> Option<&Catalog> {
        self.catalogs.get(project)?.catalog.as_ref()
    }

    /// Why the catalog could not be read; the last good snapshot may remain.
    pub fn catalog_error(&self, project: &str) -> Option<&str> {
        self.catalogs.get(project)?.error.as_deref()
    }

    /// A catalog snapshot to edit against: valid and current.
    pub fn catalog_authoritative(&self, project: &str) -> bool {
        self.catalog(project).is_some() && self.catalog_error(project).is_none()
    }

    /// Nothing has been read for `project` yet.
    pub fn catalog_loading(&self, project: &str) -> bool {
        self.catalogs
            .get(project)
            .is_none_or(|s| s.catalog.is_none() && s.error.is_none())
    }

    pub fn definitions(&self, project: &str) -> Vec<LaunchDefinition> {
        self.catalog(project)
            .map(|c| c.definitions.clone())
            .unwrap_or_default()
    }

    /// Every definition in the loaded catalogs, across projects: mention
    /// chips resolve a definition id without knowing the prompt's project.
    pub fn all_definitions(&self) -> impl Iterator<Item = &LaunchDefinition> {
        self.catalogs
            .values()
            .filter_map(|state| state.catalog.as_ref())
            .flat_map(|catalog| catalog.definitions.iter())
    }

    pub fn folders(&self, project: &str) -> Vec<LaunchFolder> {
        self.catalog(project)
            .map(|c| c.folders.clone())
            .unwrap_or_default()
    }

    /// The launch definitions file is unusable: nothing can be shown or written.
    pub fn configuration_issue(&self, project: &str) -> Option<&ConfigIssue> {
        self.health
            .get(project)?
            .iter()
            .find(|i| i.blocks_launches())
    }

    pub fn port_conflict(&self, project: &str) -> Option<&PortConflict> {
        self.port_conflict
            .as_ref()
            .filter(|c| c.definition.scope.project_id == project)
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn dismiss_notice(&mut self, cx: &mut Context<Self>) {
        if self.notice.take().is_some() {
            cx.notify();
        }
    }

    /// The run whose output is open in the centre; its row reads as open.
    pub fn active_launch(&self) -> Option<&str> {
        self.active_launch.as_deref()
    }

    pub fn set_active_launch(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if self.active_launch != id {
            self.active_launch = id;
            cx.notify();
        }
    }

    // ---------- reading from the daemon ----------

    fn follow(&mut self, project: Option<String>, force: bool, cx: &mut Context<Self>) {
        if project == self.project && !force {
            return;
        }
        self.project = project.clone();
        self.port_conflict = None;
        cx.notify();
        if let Some(project) = project {
            // Cached launches show at once; they are read again.
            self.reload_catalog(&project, cx);
            self.load_health(&project, cx);
        }
    }

    /// Reads `launch.list`. One request at a time keeps the newest answer.
    pub fn refresh_launches(&mut self, cx: &mut Context<Self>) {
        let workbench = self.workbench.clone();
        self.refresh_task = Some(cx.spawn(async move |this, cx| {
            let result = workbench
                .request_json::<LaunchList>(json!({}))
                .await
                .map(|value| types::parse_launches(&value));
            let _ = this.update(cx, |this, cx| match result {
                Ok(launches) => this.apply_launches(launches, cx),
                Err(e) => tracing::debug!("launch.list: {e}"),
            });
        }));
    }

    fn apply_launches(&mut self, launches: Vec<LaunchRecord>, cx: &mut Context<Self>) {
        if self
            .active_launch
            .as_ref()
            .is_some_and(|id| !launches.iter().any(|l| &l.id == id))
        {
            self.active_launch = None;
        }
        self.launches = launches;
        cx.notify();
    }

    // ---------- the catalog ----------

    fn begin_read(&mut self, project: &str) -> u64 {
        let state = self.catalogs.entry(project.to_string()).or_default();
        state.generation += 1;
        state.generation
    }

    /// Applies a read when it is the newest (an older one's answer is
    /// stale: the newer read owns the state). Resolves with the revision.
    fn apply_catalog(
        &mut self,
        project: &str,
        generation: u64,
        result: Result<Catalog, String>,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let state = self.catalogs.entry(project.to_string()).or_default();
        if state.generation != generation {
            return result.map(|c| c.revision);
        }
        let outcome = match result {
            Ok(catalog) => {
                let revision = catalog.revision.clone();
                state.catalog = Some(catalog);
                state.error = None;
                Ok(revision)
            }
            // The last good snapshot stays; editing is off until a read works.
            Err(e) => {
                state.error = Some(e.clone());
                Err(e)
            }
        };
        cx.notify();
        outcome
    }

    /// Reads the project's catalog again (the web's `invalidateLaunchCatalog`).
    pub fn reload_catalog(&mut self, project: &str, cx: &mut Context<Self>) {
        let generation = self.begin_read(project);
        let client = self.workbench.clone();
        let project = project.to_string();
        self.tasks.retain(|t| !t.is_ready());
        self.tasks.push(cx.spawn(async move |this, cx| {
            let result = read_catalog(&client, &project).await;
            let _ = this.update(cx, |this, cx| {
                let _ = this.apply_catalog(&project, generation, result, cx);
            });
        }));
    }

    fn load_health(&mut self, project: &str, cx: &mut Context<Self>) {
        let workbench = self.workbench.clone();
        let project = project.to_string();
        self.tasks.retain(|t| !t.is_ready());
        self.tasks.push(cx.spawn(async move |this, cx| {
            let result = workbench
                .request_json::<ProjectConfigurationHealth>(json!({ "projectId": project }))
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(health) => this.apply_health(&health, cx),
                Err(e) => tracing::debug!("project.configuration.health: {e}"),
            });
        }));
    }

    /// Replaces a project's issues (the operation's result or the notice).
    /// The catalog is read again when the launch file's health changed.
    fn apply_health(&mut self, health: &Value, cx: &mut Context<Self>) {
        let Some((project, issues)) = types::parse_health(health) else {
            return;
        };
        let blocked = |issues: &[ConfigIssue]| issues.iter().any(ConfigIssue::blocks_launches);
        let changed = blocked(&issues) != self.health.get(&project).is_some_and(|i| blocked(i));
        self.health.insert(project.clone(), issues);
        cx.notify();
        if changed {
            self.reload_catalog(&project, cx);
        }
    }

    fn notice_arrived(&mut self, event_type: &str, data: &Value, cx: &mut Context<Self>) {
        match event_type {
            "launch.output" => {}
            t if t.starts_with("launch.") => self.refresh_launches(cx),
            "launchCatalog.changed" => {
                if let Some(project) = data["projectId"].as_str()
                    && (self.catalogs.contains_key(project)
                        || self.project.as_deref() == Some(project))
                {
                    self.reload_catalog(project, cx);
                }
            }
            "project.configuration.health" => self.apply_health(data, cx),
            _ => {}
        }
    }

    /// Reads everything again (the panel's reload button).
    pub fn refresh_all(&mut self, cx: &mut Context<Self>) -> Outcome {
        self.refresh_launches(cx);
        let Some(project) = self.project.clone() else {
            return Task::ready(Ok(()));
        };
        self.load_health(&project, cx);
        let generation = self.begin_read(&project);
        let client = self.workbench.clone();
        self.finish(
            "Could not reload launch configurations",
            cx.spawn(async move |this, cx| {
                let result = read_catalog(&client, &project).await;
                this.update(cx, |this, cx| {
                    this.apply_catalog(&project, generation, result, cx)
                        .map(drop)
                })
                .unwrap_or(Ok(()))
            }),
            cx,
        )
    }

    // ---------- editing the catalog ----------

    /// Runs `op` against the catalog's revision (`intent_revision` when the
    /// edit was planned on a given snapshot), then reads the catalog again
    /// whatever happened.
    fn edit<F, Fut>(
        &mut self,
        what: &'static str,
        intent_revision: Option<String>,
        cx: &mut Context<Self>,
        op: F,
    ) -> Outcome
    where
        F: FnOnce(Client, String, String) -> Fut + 'static,
        Fut: std::future::Future<Output = Result<(), String>> + 'static,
    {
        let Some(project) = self.project.clone() else {
            return Task::ready(Ok(()));
        };
        let revision = intent_revision.or_else(|| {
            self.catalog_authoritative(&project)
                .then(|| self.catalog(&project).map(|c| c.revision.clone()))
                .flatten()
        });
        let Some(revision) = revision else {
            return self.finish(
                what,
                Task::ready(Err("Refresh the launch catalog before editing.".into())),
                cx,
            );
        };
        let client = self.workbench.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = op(client.clone(), project.clone(), revision).await;
            let Ok(generation) = this.update(cx, |this, _| this.begin_read(&project)) else {
                return result;
            };
            let catalog = read_catalog(&client, &project).await;
            let _ = this.update(cx, |this, cx| {
                let _ = this.apply_catalog(&project, generation, catalog, cx);
            });
            result
        });
        self.finish(what, task, cx)
    }

    /// Wraps `task` so that a failure is left in the notice.
    fn finish(&mut self, what: &'static str, task: Outcome, cx: &mut Context<Self>) -> Outcome {
        cx.spawn(async move |this, cx| {
            let result = task.await;
            if let Err(e) = &result {
                let text = format!("{what}: {e}");
                let _ = this.update(cx, |this, cx| {
                    this.notice = Some(text);
                    cx.notify();
                });
            }
            result
        })
    }

    pub fn create_definition(
        &mut self,
        input: DefinitionRequest,
        parent_folder_id: Option<String>,
        source_launch_id: Option<String>,
        cx: &mut Context<Self>,
    ) -> Outcome {
        self.edit(
            "Could not save launch",
            None,
            cx,
            move |client, project, revision| async move {
                let mut body = input.json();
                body["parentFolderId"] = json!(parent_folder_id);
                body["beforeSibling"] = Value::Null;
                if let Some(source) = source_launch_id {
                    body["sourceLaunchId"] = source.into();
                }
                catalog_call::<LaunchDefinitionCreate>(&client, &project, &revision, body)
                    .await
                    .map(drop)
            },
        )
    }

    pub fn update_definition(
        &mut self,
        definition_id: String,
        input: DefinitionRequest,
        cx: &mut Context<Self>,
    ) -> Outcome {
        self.edit(
            "Could not update launch",
            None,
            cx,
            move |client, project, revision| async move {
                let mut body = input.json();
                body["definitionId"] = definition_id.into();
                catalog_call::<LaunchDefinitionUpdate>(&client, &project, &revision, body)
                    .await
                    .map(drop)
            },
        )
    }

    /// Deletes saved launches one by one; run history and logs stay.
    pub fn delete_definitions(&mut self, ids: Vec<String>, cx: &mut Context<Self>) -> Outcome {
        self.edit(
            "Could not remove saved launch",
            None,
            cx,
            move |client, project, mut revision| async move {
                for id in ids {
                    let body = json!({ "definitionId": id });
                    let result =
                        catalog_call::<LaunchDefinitionDelete>(&client, &project, &revision, body)
                            .await?;
                    revision = result["revision"].as_str().unwrap_or(&revision).to_string();
                }
                Ok(())
            },
        )
    }

    pub fn create_folder(
        &mut self,
        label: String,
        parent_folder_id: Option<String>,
        cx: &mut Context<Self>,
    ) -> Outcome {
        self.edit("Could not update launch organization", None, cx, move |client, project, revision| async move {
            let body = json!({ "label": label, "parentFolderId": parent_folder_id, "beforeSibling": null });
            catalog_call::<LaunchFolderCreate>(&client, &project, &revision, body)
                .await
                .map(drop)
        })
    }

    pub fn rename_folder(
        &mut self,
        folder_id: String,
        label: String,
        cx: &mut Context<Self>,
    ) -> Outcome {
        self.edit(
            "Could not update launch organization",
            None,
            cx,
            move |client, project, revision| async move {
                let body = json!({ "folderId": folder_id, "label": label });
                catalog_call::<LaunchFolderRename>(&client, &project, &revision, body)
                    .await
                    .map(drop)
            },
        )
    }

    pub fn delete_folder(&mut self, folder_id: String, cx: &mut Context<Self>) -> Outcome {
        self.edit(
            "Could not update launch organization",
            None,
            cx,
            move |client, project, revision| async move {
                let body = json!({ "folderId": folder_id });
                catalog_call::<LaunchFolderDelete>(&client, &project, &revision, body)
                    .await
                    .map(drop)
            },
        )
    }

    /// Applies a planned move, one entry at a time before the same anchor
    /// (each move changes the revision, and the next one follows it). Only
    /// the first is bound to `expected_revision`, the one the plan was made on.
    pub fn move_entries(
        &mut self,
        plan: MovePlan,
        expected_revision: Option<String>,
        cx: &mut Context<Self>,
    ) -> Outcome {
        self.edit(
            "Could not update launch organization",
            expected_revision,
            cx,
            move |client, project, mut revision| async move {
                for entry in &plan.entries {
                    let body = json!({
                        "entry": entry.json(),
                        "destinationFolderId": plan.destination_folder_id,
                        "beforeSibling": plan.before_sibling.as_ref().map(types::EntryRef::json),
                    });
                    let result =
                        catalog_call::<LaunchCatalogMove>(&client, &project, &revision, body)
                            .await?;
                    revision = result["revision"].as_str().unwrap_or(&revision).to_string();
                }
                Ok(())
            },
        )
    }

    // ---------- configuration health ----------

    /// Reloads the project's configuration file, or resets it to defaults
    /// (the caller confirmed).
    pub fn resolve_issue(
        &mut self,
        issue: &ConfigIssue,
        reset: bool,
        cx: &mut Context<Self>,
    ) -> Outcome {
        let workbench = self.workbench.clone();
        let params = issue.resolve_params(reset);
        self.resolving = true;
        cx.notify();
        let task = cx.spawn(async move |this, cx| {
            let result = workbench
                .request_json::<ProjectConfigurationResolve>(params)
                .await
                .map_err(|e| message(&e));
            this.update(cx, |this, cx| {
                this.resolving = false;
                cx.notify();
                result.map(|health| this.apply_health(&health, cx))
            })
            .unwrap_or(Ok(()))
        });
        self.finish("Could not update project configuration", task, cx)
    }

    /// Every known project's configuration issues, by project id.
    pub fn configuration_issues(&self) -> Vec<&ConfigIssue> {
        let mut projects: Vec<_> = self.health.iter().collect();
        projects.sort_by(|a, b| a.0.cmp(b.0));
        projects
            .into_iter()
            .flat_map(|(_, issues)| issues)
            .collect()
    }

    /// A configuration action is in flight.
    pub fn resolving(&self) -> bool {
        self.resolving
    }

    // ---------- runs ----------

    /// Runs `op`, then reads the runs again and announces what it did.
    fn act<F, Fut>(&mut self, what: &'static str, cx: &mut Context<Self>, op: F) -> Outcome
    where
        F: FnOnce(Client) -> Fut + 'static,
        Fut: std::future::Future<Output = Result<Effects, String>> + 'static,
    {
        let client = self.workbench.clone();
        let task = cx.spawn(async move |this, cx| {
            let effects = op(client.clone()).await?;
            let launches = read_launches(&client).await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(launches) = launches {
                    this.apply_launches(launches, cx);
                }
                for event in effects.events {
                    cx.emit(event);
                }
                if let Some(warning) = effects.warning {
                    this.notice = Some(warning);
                    cx.notify();
                }
            });
            Ok(())
        });
        self.finish(what, task, cx)
    }

    /// Starts a saved launch. A taken port leaves a [`PortConflict`] to
    /// confirm instead; `terminate` is that confirmation.
    pub fn start_definition(
        &mut self,
        definition: LaunchDefinition,
        terminate: Option<Vec<PortListener>>,
        cx: &mut Context<Self>,
    ) -> Outcome {
        let project = definition.scope.project_id.clone();
        let client = self.workbench.clone();
        let task = cx.spawn(async move |this, cx| {
            let mut params = json!({ "projectId": project, "definitionId": definition.id });
            if let Some(listeners) = terminate {
                params["terminateListeners"] = json!(listeners);
            }
            let result = client
                .request_json::<LaunchStartDefinition>(params)
                .await
                .map_err(|e| message(&e));
            let launches = match &result {
                Ok(value) if value["disposition"] != "port_conflict" => {
                    Some(read_launches(&client).await)
                }
                _ => None,
            };
            this.update(cx, |this, cx| {
                let value = result?;
                if value["disposition"] == "port_conflict" {
                    let conflict = &value["conflict"];
                    let listeners: Vec<PortListener> =
                        serde_json::from_value(conflict["listeners"].clone())
                            .map_err(|e| format!("unreadable port conflict: {e}"))?;
                    this.port_conflict = Some(PortConflict {
                        definition,
                        port: conflict["port"].as_u64().unwrap_or(0) as u32,
                        listeners,
                    });
                    return Ok(());
                }
                this.port_conflict = None;
                if let Some(Ok(launches)) = launches {
                    this.apply_launches(launches, cx);
                }
                if let Some(id) = value["launch"]["id"].as_str() {
                    cx.emit(LaunchEvent::Started {
                        launch_id: id.to_string(),
                    });
                }
                Ok(())
            })
            .unwrap_or(Ok(()))
        });
        self.finish("Could not run launch", task, cx)
    }

    /// Hands over the pending port conflict, for the user to confirm; the
    /// confirmation is [`Self::start_definition`] with its listeners.
    pub fn take_port_conflict(&mut self, cx: &mut Context<Self>) -> Option<PortConflict> {
        let conflict = self.port_conflict.take();
        if conflict.is_some() {
            cx.notify();
        }
        conflict
    }

    /// Stops a run; `force` kills it at once.
    pub fn cancel_launch(
        &mut self,
        launch_id: String,
        force: bool,
        cx: &mut Context<Self>,
    ) -> Outcome {
        self.act("Could not stop launch", cx, move |client| async move {
            let mut params = json!({ "launchId": launch_id });
            if force {
                params["signal"] = "SIGKILL".into();
                params["reason"] = "force_kill".into();
            }
            call::<LaunchCancel>(&client, params).await?;
            Ok(Effects::default())
        })
    }

    pub fn restart_launch(&mut self, launch_id: String, cx: &mut Context<Self>) -> Outcome {
        self.act("Could not restart launch", cx, move |client| async move {
            let result = call::<LaunchRestart>(&client, json!({ "launchId": launch_id })).await?;
            let mut effects = Effects::default();
            if let Some(to) = result["launch"]["id"].as_str() {
                effects.events.push(LaunchEvent::Restarted {
                    from: launch_id,
                    to: to.to_string(),
                });
            }
            Ok(effects)
        })
    }

    pub fn remove_launch(&mut self, launch_id: String, cx: &mut Context<Self>) -> Outcome {
        self.act("Could not remove launch", cx, move |client| async move {
            call::<LaunchDelete>(&client, json!({ "launchId": launch_id })).await?;
            Ok(Effects::removed(vec![launch_id]))
        })
    }

    /// Deletes finished runs, each on its own: some may fail.
    pub fn cleanup_runs(&mut self, launch_ids: Vec<String>, cx: &mut Context<Self>) -> Outcome {
        self.act(
            "Could not remove old launch runs",
            cx,
            move |client| async move {
                let mut removed = Vec::new();
                let mut failed = 0;
                for id in launch_ids {
                    match call::<LaunchDelete>(&client, json!({ "launchId": id })).await {
                        Ok(_) => removed.push(id),
                        Err(e) => {
                            tracing::debug!("launch.delete: {e}");
                            failed += 1;
                        }
                    }
                }
                let mut effects = Effects::removed(removed);
                if failed > 0 {
                    effects.warning = Some(format!(
                        "Could not remove {failed} old launch run{}",
                        if failed == 1 { "" } else { "s" }
                    ));
                }
                Ok(effects)
            },
        )
    }

    /// Deletes every finished ad-hoc run.
    pub fn prune_launches(&mut self, cx: &mut Context<Self>) -> Outcome {
        self.act(
            "Could not prune launch history",
            cx,
            move |client| async move {
                let result = call::<LaunchPrune>(&client, json!({})).await?;
                let removed = result["removed"]
                    .as_array()
                    .map(|ids| {
                        ids.iter()
                            .filter_map(|id| id.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(Effects::removed(removed))
            },
        )
    }
}

/// What an operation on runs tells the rest of the app.
#[derive(Default)]
struct Effects {
    events: Vec<LaunchEvent>,
    /// A partial failure, left in the notice.
    warning: Option<String>,
}

impl Effects {
    fn removed(launch_ids: Vec<String>) -> Self {
        Self {
            events: if launch_ids.is_empty() {
                Vec::new()
            } else {
                vec![LaunchEvent::Removed { launch_ids }]
            },
            warning: None,
        }
    }
}

async fn call<O: Operation>(client: &Client, params: Value) -> Result<Value, String> {
    client
        .request_json::<O>(params)
        .await
        .map_err(|e| message(&e))
}

/// A catalog operation: `params` plus the project and the revision it edits.
async fn catalog_call<O: Operation>(
    client: &Client,
    project: &str,
    revision: &str,
    mut params: Value,
) -> Result<Value, String> {
    params["projectId"] = project.into();
    params["expectedRevision"] = revision.into();
    call::<O>(client, params).await
}

async fn read_catalog(client: &Client, project: &str) -> Result<Catalog, String> {
    let value = call::<LaunchDefinitionList>(client, json!({ "projectId": project })).await?;
    types::parse_catalog(&value)
}

async fn read_launches(client: &Client) -> Result<Vec<LaunchRecord>, String> {
    Ok(types::parse_launches(
        &call::<LaunchList>(client, json!({})).await?,
    ))
}
