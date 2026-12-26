//! Launches and launch definitions: their operations, the log route, and how the model
//! and the conversations reach them.

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use nerve_config::ConfigError;
use nerve_config::resources::{ResourceContext, ResourceProvider};
use nerve_contracts::operations::*;
use nerve_contracts::{
    CreateLaunchDefinitionRequest, LaunchLogQuery, SystemNotice, UpdateLaunchDefinitionRequest,
};
use nerve_core::store::conversations;
use nerve_core::{Engine, IdSource as _, Notice, RandomIds};
use nerve_extensions::runtime::ports::RunPorts;
use nerve_process::shell::{PrepareShell, prepare_shell};
use nerve_protocol::ports::{OperationRegistry, Register};
use nerve_tools::projection::{Page, ProcessOutput, process_output};
use nerve_workspace::ServiceError;
use nerve_workspace::launches::{
    CancelOptions, LaunchAgent, LaunchCaller, LaunchDefinitions, LaunchInput, LaunchOutcome,
    LaunchRuns, Launches, LaunchesDependencies, NativeLaunchSystem, ProjectDefinitionFiles,
};
use nerve_workspace::ports::{ConversationNotices, OutputFiles, OutputProjection, TaskNotice};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::{Dependencies, failed, internal, read, shaped};
use crate::diagnostics::performance::WorkspaceCounters;
use crate::http::error::json_response;

pub struct Started {
    launches: Launches,
    pub(super) definitions: LaunchDefinitions,
}

impl Started {
    pub(super) fn launches(&self) -> &Launches {
        &self.launches
    }

    pub(super) async fn shutdown(&self) {
        self.launches.shutdown().await;
    }
}

struct Delivery(Engine);

#[async_trait]
impl ConversationNotices for Delivery {
    async fn enqueue_task_result(
        &self,
        conversation_id: &str,
        notice: TaskNotice,
    ) -> Result<(), ServiceError> {
        let content: SystemNotice = serde_json::from_value(json!({
            "subtype": "task_result",
            "producer": notice.producer,
            "task": notice.task,
            "outcome": notice.outcome,
            "text": notice.text,
        }))
        .map_err(internal)?;
        let delivered = self.0.deliver_notice(Notice {
            conversation_id: conversation_id.to_owned(),
            input_id: RandomIds.create("input"),
            content,
            wake_when_idle: true,
        });
        delivered.await.map_err(internal)
    }
}

struct Projection;

async fn projected(input: ProcessOutput) -> Result<String, ServiceError> {
    let output = process_output(input).await.map_err(internal)?;
    Ok(output.text)
}

fn capture(files: &OutputFiles, status: &str) -> ProcessOutput {
    ProcessOutput {
        combined_file: files.combined.clone(),
        stdout_file: files.stdout.clone(),
        stderr_file: files.stderr.clone(),
        status: Some(status.to_owned()),
        ..ProcessOutput::default()
    }
}

#[async_trait]
impl OutputProjection for Projection {
    async fn project_output(
        &self,
        files: &OutputFiles,
        status: &str,
        exit_code: Option<i64>,
    ) -> Result<String, ServiceError> {
        projected(ProcessOutput {
            exit_code,
            ..capture(files, status)
        })
        .await
    }

    async fn project_output_page(
        &self,
        files: &OutputFiles,
        status: &str,
        offset: Option<u64>,
        limit: Option<u64>,
    ) -> Result<String, ServiceError> {
        let position = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
        projected(ProcessOutput {
            page: Some(Page {
                offset: offset.map(position),
                limit: limit.map(position),
            }),
            ..capture(files, status)
        })
        .await
    }
}

/// A member of the parameters, read as the service's own type.
fn member<T: DeserializeOwned>(params: &Value, name: &str) -> Result<T, ServiceError> {
    serde_json::from_value(params[name].clone()).map_err(internal)
}

fn text(params: &Value, name: &str) -> String {
    params[name].as_str().unwrap_or_default().to_owned()
}

fn launched(outcome: LaunchOutcome) -> Value {
    match outcome {
        LaunchOutcome::Started(launch) => json!({ "disposition": "started", "launch": launch }),
        LaunchOutcome::FocusedExisting(launch) => {
            json!({ "disposition": "focused_existing", "launch": launch })
        }
        LaunchOutcome::PortConflict(conflict) => json!({
            "disposition": "port_conflict",
            "conflict": { "port": conflict.port, "listeners": conflict.listeners },
        }),
    }
}

/// One operation: the parameters as JSON, the service's answer shaped as the result.
macro_rules! operation {
    ($registry:ident, $op:ty, $held:expr, |$service:ident, $params:ident| $body:expr) => {{
        let held = $held.clone();
        $registry.handle::<$op, _, _>(move |_, params| {
            let $service = held.clone();
            async move {
                let $params = serde_json::to_value(params).unwrap_or_default();
                let answer: Result<Value, ServiceError> = async { $body }.await;
                shaped(answer.map_err(failed)?)
            }
        })?;
    }};
}

fn register_launches(
    registry: &mut dyn OperationRegistry,
    launches: &Launches,
) -> super::Registered {
    operation!(registry, LaunchList, launches, |launches, _params| {
        Ok(json!({ "launches": launches.list(None, None) }))
    });
    let held = launches.clone();
    registry.handle::<LaunchStart, _, _>(move |_, params| {
        let launches = held.clone();
        async move {
            let started = launches.start(LaunchInput::from(params)).await;
            shaped(json!({ "launch": started.map_err(failed)? }))
        }
    })?;
    operation!(registry, LaunchGet, launches, |launches, params| {
        Ok(json!({ "launch": launches.require(&text(&params, "launchId"))? }))
    });
    let held = launches.clone();
    registry.handle::<LaunchCancel, _, _>(move |_, params| {
        let launches = held.clone();
        async move {
            let id = params.launch_id.clone();
            launches.require(&id).map_err(failed)?;
            let cancelled = launches.cancel(&id, CancelOptions::from(params)).await;
            shaped(json!({ "launch": cancelled.map_err(failed)? }))
        }
    })?;
    operation!(registry, LaunchRestart, launches, |launches, params| {
        let id = text(&params, "launchId");
        launches.require(&id)?;
        Ok(json!({ "launch": launches.restart(&id).await? }))
    });
    operation!(registry, LaunchPrune, launches, |launches, _params| {
        Ok(json!({ "removed": launches.prune().await? }))
    });
    operation!(registry, LaunchDelete, launches, |launches, params| {
        let id = text(&params, "launchId");
        launches.require(&id)?;
        launches.delete(&id).await?;
        Ok(json!({ "removed": true }))
    });
    operation!(registry, LaunchLogs, launches, |launches, params| {
        let mut query = params.clone();
        if let Some(query) = query.as_object_mut() {
            query.remove("launchId");
        }
        let query: LaunchLogQuery = serde_json::from_value(query).map_err(internal)?;
        let found = launches.logs(&text(&params, "launchId"), query).await?;
        serde_json::to_value(found).map_err(internal)
    });
    Ok(())
}

fn register_definitions(
    registry: &mut dyn OperationRegistry,
    definitions: &LaunchDefinitions,
    launches: &Launches,
) -> super::Registered {
    let both = (definitions.clone(), launches.clone());
    operation!(registry, LaunchStartDefinition, both, |both, params| {
        let (definitions, launches) = both;
        let outcome = definitions
            .launch(
                &launches,
                &text(&params, "projectId"),
                &text(&params, "definitionId"),
                member(&params, "terminateListeners")?,
            )
            .await?;
        Ok(launched(outcome))
    });
    operation!(
        registry,
        LaunchDefinitionList,
        definitions,
        |definitions, params| {
            let catalog = definitions.catalog(&text(&params, "projectId")).await?;
            Ok(json!({ "catalog": catalog }))
        }
    );
    operation!(registry, LaunchDefinitionCreate, both, |both, params| {
        let (definitions, launches) = both;
        let request: CreateLaunchDefinitionRequest =
            serde_json::from_value(params.clone()).map_err(internal)?;
        let (definition, revision) = definitions
            .create_from_launch(
                &launches,
                &text(&params, "projectId"),
                request,
                &text(&params, "expectedRevision"),
            )
            .await?;
        Ok(json!({ "definition": definition, "revision": revision }))
    });
    operation!(
        registry,
        LaunchDefinitionUpdate,
        definitions,
        |definitions, params| {
            let request: UpdateLaunchDefinitionRequest =
                serde_json::from_value(params.clone()).map_err(internal)?;
            let (definition, revision) = definitions
                .update(
                    &text(&params, "projectId"),
                    &text(&params, "definitionId"),
                    request,
                    &text(&params, "expectedRevision"),
                )
                .await?;
            Ok(json!({ "definition": definition, "revision": revision }))
        }
    );
    operation!(
        registry,
        LaunchDefinitionDelete,
        definitions,
        |definitions, params| {
            let revision = definitions
                .remove(
                    &text(&params, "projectId"),
                    &text(&params, "definitionId"),
                    &text(&params, "expectedRevision"),
                )
                .await?;
            Ok(json!({ "ok": true, "revision": revision }))
        }
    );
    operation!(
        registry,
        LaunchFolderCreate,
        definitions,
        |definitions, params| {
            let (folder, revision) = definitions
                .create_folder(
                    &text(&params, "projectId"),
                    &text(&params, "label"),
                    member(&params, "parentFolderId")?,
                    member(&params, "beforeSibling")?,
                    &text(&params, "expectedRevision"),
                )
                .await?;
            Ok(json!({ "folder": folder, "revision": revision }))
        }
    );
    operation!(
        registry,
        LaunchFolderRename,
        definitions,
        |definitions, params| {
            let (folder, revision) = definitions
                .rename_folder(
                    &text(&params, "projectId"),
                    &text(&params, "folderId"),
                    &text(&params, "label"),
                    &text(&params, "expectedRevision"),
                )
                .await?;
            Ok(json!({ "folder": folder, "revision": revision }))
        }
    );
    operation!(
        registry,
        LaunchFolderDelete,
        definitions,
        |definitions, params| {
            let revision = definitions
                .delete_folder(
                    &text(&params, "projectId"),
                    &text(&params, "folderId"),
                    &text(&params, "expectedRevision"),
                )
                .await?;
            Ok(json!({ "ok": true, "revision": revision }))
        }
    );
    operation!(
        registry,
        LaunchCatalogMove,
        definitions,
        |definitions, params| {
            let revision = definitions
                .move_entry(
                    &text(&params, "projectId"),
                    member(&params, "entry")?,
                    member(&params, "destinationFolderId")?,
                    member(&params, "beforeSibling")?,
                    &text(&params, "expectedRevision"),
                )
                .await?;
            Ok(json!({ "revision": revision }))
        }
    );
    Ok(())
}

/// Gives every script run its `launches` namespace.
fn bind_agent(
    dependencies: &Dependencies<'_>,
    definitions: &LaunchDefinitions,
    runs: Arc<LaunchRuns>,
) {
    let definitions = Arc::new(definitions.clone());
    let (db, projects) = (dependencies.db.clone(), dependencies.projects.clone());
    dependencies.extensions.bind_run_ports(Arc::new(
        move |call, settings: &Value, ports: &mut RunPorts| {
            let id = call.conversation_id.clone();
            let found = read(&db, move |session| {
                conversations::get(session.conn(), &id).map_err(internal)
            });
            let Some(project) = found
                .ok()
                .flatten()
                .and_then(|conversation| projects.get(&conversation.project_id))
            else {
                return;
            };
            let configured = settings["tools"]["bash"]["settings"]["shellPath"].as_str();
            let shell = prepare_shell(PrepareShell {
                command: String::new(),
                cwd: call.cwd.clone(),
                env: Default::default(),
                shell_path: configured.map(str::to_owned),
                login: true,
                project_environment: Some(false),
            });
            ports.launches = Some(Arc::new(LaunchAgent {
                definitions: definitions.clone(),
                project,
                runs: runs.clone(),
                caller: LaunchCaller {
                    conversation_id: call.conversation_id.clone(),
                    origin: call.origin,
                },
                shell_path: shell.ok().map(|shell| shell.program().to_owned()),
            }));
        },
    ));
}

/// The project's launch catalog in the configuration review. It is read fresh on every use,
/// so reload equals check. The service comes later than the registry that asks.
#[derive(Clone, Default)]
pub struct LaunchResources(Arc<OnceLock<LaunchDefinitions>>);

impl LaunchResources {
    async fn problem(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        let (true, Some(definitions), Some(project_id)) =
            (context.project_scope, self.0.get(), &context.project_id)
        else {
            return Ok(Vec::new());
        };
        if let Some(directory) = &context.project_directory
            && !tokio::fs::try_exists(directory).await.unwrap_or(true)
        {
            return Err(ConfigError::msg(format!(
                "ENOENT: no such file or directory, realpath '{}'",
                directory.display()
            )));
        }
        let found = definitions.problem(project_id).await;
        let found = found.map_err(|error| ConfigError::msg(error.message))?;
        Ok(found
            .into_iter()
            .map(|problem| {
                json!({
                    "kind": "launch-catalog",
                    "id": "definitions.json",
                    "scope": "project",
                    "path": problem.path,
                    "state": "invalid",
                    "diagnostics": [{
                        "level": "error",
                        "code": "invalid-value",
                        "message": format!(
                            "Invalid ({}). Until it is fixed, the project has no launch definitions.",
                            problem.reason
                        ),
                    }],
                })
            })
            .collect())
    }
}

#[async_trait]
impl ResourceProvider for LaunchResources {
    fn kind(&self) -> &'static str {
        "launch-catalog"
    }

    async fn list(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        let broken = self.problem(context).await?;
        let (true, true, Some(directory)) = (
            broken.is_empty(),
            context.project_scope,
            &context.project_directory,
        ) else {
            return Ok(broken);
        };
        let path = directory.join(".nerve/launches/definitions.json");
        if !tokio::fs::try_exists(&path).await.unwrap_or(false) {
            return Ok(broken);
        }
        Ok(vec![json!({
            "kind": "launch-catalog",
            "id": "definitions.json",
            "scope": "project",
            "path": path.to_string_lossy(),
            "state": "active",
            "diagnostics": [],
        })])
    }

    async fn check(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        self.problem(context).await
    }

    async fn reload(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        self.problem(context).await
    }
}

pub(super) fn start(
    registry: &mut dyn OperationRegistry,
    dependencies: &Dependencies<'_>,
) -> anyhow::Result<Started> {
    let settings = dependencies.settings.clone();
    let shell_path = Arc::new(move || {
        settings
            .current()
            .settings()
            .ok()
            .and_then(|settings| settings.tools.bash.shell_path)
    });
    let launches = Launches::new(LaunchesDependencies {
        system: Arc::new(NativeLaunchSystem::new(shell_path)),
        notices: dependencies.notices.clone(),
        counters: Arc::new(WorkspaceCounters),
        log_root: dependencies.home.join("data").join("launches"),
    });
    let files = ProjectDefinitionFiles::new(
        dependencies.projects_migration.clone(),
        dependencies.projects.clone(),
    );
    let definitions = LaunchDefinitions::new(
        Arc::new(files),
        dependencies.projects.clone(),
        dependencies.notices.clone(),
    );
    let runs = LaunchRuns::new(
        launches.clone(),
        Arc::new(Delivery(dependencies.engine.clone())),
        Arc::new(Projection),
    );
    bind_agent(dependencies, &definitions, runs);
    register_launches(registry, &launches)?;
    let _ = dependencies.launch_resources.0.set(definitions.clone());
    register_definitions(registry, &definitions, &launches)?;
    Ok(Started {
        launches,
        definitions,
    })
}

fn refusal(status: u16, code: &str, message: &str) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    json_response(
        status,
        &json!({ "error": { "code": code, "message": message } }),
    )
}

async fn logs(
    State(launches): State<Launches>,
    Path(id): Path<String>,
    Query(params): Query<Vec<(String, String)>>,
) -> Response {
    let mut query = Map::new();
    // The first of a repeated parameter counts; a number that is none is left out.
    for (name, value) in params {
        let number = match name.as_str() {
            "sinceSeq" | "beforeSeq" | "contextLines" | "limit" => true,
            "mode" | "contains" | "regex" => false,
            _ => continue,
        };
        if query.contains_key(&name) {
            continue;
        }
        if !number {
            query.insert(name, value.into());
            continue;
        }
        let parsed = nerve_compat::text::trim(&value).parse::<f64>();
        if let Ok(parsed) = parsed
            && parsed.is_finite()
        {
            let whole = parsed.fract() == 0.0 && parsed >= 0.0;
            let value = if whole {
                json!(parsed as u64)
            } else {
                json!(parsed)
            };
            query.insert(name, value);
        }
    }
    let query = match nerve_contracts::normalize::<LaunchLogQuery>(&Value::Object(query)) {
        Ok(query) => query,
        Err(issues) => {
            let message = issues.0.first().map(|issue| issue.message.clone());
            return refusal(500, "INTERNAL_ERROR", &message.unwrap_or_default());
        }
    };
    let query: LaunchLogQuery = match serde_json::from_value(query) {
        Ok(query) => query,
        Err(error) => return refusal(500, "INTERNAL_ERROR", &error.to_string()),
    };
    if launches.get(&id).is_none() {
        return refusal(404, "TASK_NOT_FOUND", &format!("Launch '{id}' not found."));
    }
    match launches.logs(&id, query).await {
        Ok(found) => json_response(StatusCode::OK, &json!(found)),
        Err(error) => refusal(error.status, &error.code, &error.message),
    }
}

pub(super) fn router(started: &Started) -> Router {
    Router::new()
        .route("/api/launches/{launch_id}/logs", get(logs))
        .with_state(started.launches.clone())
}

#[cfg(test)]
#[path = "tests/launches.rs"]
mod tests;
