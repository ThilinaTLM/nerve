//! The one destructive lane of the server. Executors own the work, never the scheduling.
//! The latest operation lives in memory.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use nerve_contracts::{
    MaintenanceCurrentItem, MaintenanceOperation, MaintenanceOperationStatus as Status,
    MaintenanceRequest, MaintenanceResult, Project, PruneProjectConversationsRequest,
    StorageCleanupTarget,
};
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::ServiceError;
use crate::activity::{Activities, MaintenanceActivity};
use crate::launches::logs::now_iso;
use crate::ports::Notices;
use crate::storage::StorageCleanup;

const UPDATED_NOTICE: &str = "maintenance.updated";
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

pub struct PruneOutcome {
    pub removed_conversation_count: u64,
    pub skipped_count: u64,
}

/// What maintenance removes that conversations and projects own.
#[async_trait]
pub trait MaintenanceTargets: Send + Sync {
    fn project(&self, project_id: &str) -> Result<Project, ServiceError>;
    async fn delete_project(&self, project_id: &str) -> Result<(), String>;
    /// `project_id` is `None` for every project.
    async fn prune_conversations(
        &self,
        project_id: Option<&str>,
        request: PruneProjectConversationsRequest,
        execution: &Execution,
    ) -> Result<PruneOutcome, String>;
}

/// The fields a running operation reports.
#[derive(Default)]
pub struct Progress {
    pub phase: Option<String>,
    pub message: Option<String>,
    pub completed_items: Option<u64>,
    pub total_items: Option<u64>,
    pub completed_targets: Option<u64>,
    pub total_targets: Option<u64>,
    /// `Some(None)` clears it.
    pub current_target: Option<Option<StorageCleanupTarget>>,
    pub current_item: Option<Option<MaintenanceCurrentItem>>,
    pub removed_conversation_count: Option<u64>,
    pub removed_launch_count: Option<u64>,
    pub skipped_active_agent_count: Option<u64>,
    pub skipped_active_launch_count: Option<u64>,
    pub freed_bytes: Option<u64>,
    pub result: Option<MaintenanceResult>,
    pub warnings: Option<Vec<String>>,
    pub cancellable: Option<bool>,
}

fn set<T>(target: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *target = value;
    }
}

struct State {
    operation: Option<MaintenanceOperation>,
    /// False while an operation runs.
    idle: watch::Sender<bool>,
    closing: bool,
    published_at: Option<Instant>,
}

struct Inner {
    targets: Arc<dyn MaintenanceTargets>,
    cleanup: StorageCleanup,
    notices: Arc<dyn Notices>,
    activity: MaintenanceActivity,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct Maintenance(Arc<Inner>);

/// The handle an executor reports through.
#[derive(Clone)]
pub struct Execution {
    service: Maintenance,
    operation_id: String,
}

impl Execution {
    pub fn operation_id(&self) -> &str {
        &self.operation_id
    }

    pub fn cancelled(&self) -> bool {
        let state = self.service.lock();
        state
            .operation
            .as_ref()
            .is_some_and(|operation| operation.cancellation_requested)
    }

    pub fn report(&self, progress: Progress) {
        self.service.report(progress);
    }
}

fn active(operation: &MaintenanceOperation) -> bool {
    matches!(
        operation.status,
        Status::Queued | Status::Running | Status::Cancelling
    )
}

/// How many cleanup targets the parameters ask for.
fn target_count(request: &MaintenanceRequest) -> u64 {
    let MaintenanceRequest::StorageCleanup { parameters } = request else {
        return 0;
    };
    let value = serde_json::to_value(parameters).unwrap_or_default();
    value.as_object().map_or(0, |fields| {
        let asked = |value: &&Value| !matches!(value, Value::Null | Value::Bool(false));
        fields.values().filter(asked).count() as u64
    })
}

impl Maintenance {
    pub fn new(
        targets: Arc<dyn MaintenanceTargets>,
        cleanup: StorageCleanup,
        notices: Arc<dyn Notices>,
        activities: Activities,
    ) -> Self {
        Self(Arc::new_cyclic(|service: &Weak<Inner>| {
            let service = service.clone();
            let cancel = Arc::new(move |id: &str| match service.upgrade() {
                Some(inner) => Maintenance(inner).cancel(id).map(|_| ()),
                None => Ok(()),
            });
            Inner {
                targets,
                cleanup,
                notices,
                activity: MaintenanceActivity::new(activities, cancel),
                state: Mutex::new(State {
                    operation: None,
                    idle: watch::channel(true).0,
                    closing: false,
                    published_at: None,
                }),
            }
        }))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self) -> Option<MaintenanceOperation> {
        self.lock().operation.clone()
    }

    /// Publishes while the state is locked, so that publications keep their order.
    fn publish(&self, state: &mut State) {
        let Some(operation) = &state.operation else {
            return;
        };
        state.published_at = Some(Instant::now());
        if let Err(error) = self.0.activity.report(operation) {
            tracing::warn!("Maintenance activity failed: {error}");
        }
        self.0
            .notices
            .publish(UPDATED_NOTICE, json!({ "operation": operation }));
    }

    fn patch(&self, state: &mut State, change: impl FnOnce(&mut MaintenanceOperation)) {
        if let Some(operation) = &mut state.operation {
            change(operation);
            operation.revision += 1;
            operation.updated_at = now_iso();
        }
    }

    fn update(&self, change: impl FnOnce(&mut MaintenanceOperation)) {
        let mut state = self.lock();
        self.patch(&mut state, change);
        self.publish(&mut state);
    }

    /// A new phase, item stage or target is published at once, the rest throttled.
    fn report(&self, progress: Progress) {
        let mut state = self.lock();
        let Some(operation) = &state.operation else {
            return;
        };
        let stage = |item: &Option<MaintenanceCurrentItem>| item.as_ref().map(|i| i.stage.clone());
        let immediate = progress
            .phase
            .as_ref()
            .is_some_and(|phase| *phase != operation.phase)
            || progress
                .current_item
                .as_ref()
                .is_some_and(|item| stage(item) != stage(&operation.current_item))
            || progress
                .current_target
                .is_some_and(|target| target != operation.current_target);
        self.patch(&mut state, |operation| {
            set(&mut operation.phase, progress.phase);
            set(&mut operation.message, progress.message);
            set(&mut operation.completed_items, progress.completed_items);
            set(&mut operation.total_items, progress.total_items.map(Some));
            set(&mut operation.completed_targets, progress.completed_targets);
            set(&mut operation.total_targets, progress.total_targets);
            set(&mut operation.current_target, progress.current_target);
            set(&mut operation.current_item, progress.current_item);
            set(
                &mut operation.removed_conversation_count,
                progress.removed_conversation_count,
            );
            set(
                &mut operation.removed_launch_count,
                progress.removed_launch_count,
            );
            set(
                &mut operation.skipped_active_agent_count,
                progress.skipped_active_agent_count,
            );
            set(
                &mut operation.skipped_active_launch_count,
                progress.skipped_active_launch_count,
            );
            set(&mut operation.freed_bytes, progress.freed_bytes);
            set(&mut operation.result, progress.result.map(Some));
            set(&mut operation.warnings, progress.warnings);
            set(&mut operation.cancellable, progress.cancellable);
        });
        if immediate
            || state
                .published_at
                .is_none_or(|at| at.elapsed() >= PROGRESS_INTERVAL)
        {
            self.publish(&mut state);
        }
    }

    pub fn start(&self, request: MaintenanceRequest) -> Result<MaintenanceOperation, ServiceError> {
        let mut state = self.lock();
        if state.closing {
            return Err(ServiceError::internal("The daemon is shutting down."));
        }
        if !*state.idle.borrow() {
            let current = state.operation.as_ref();
            return Err(ServiceError::internal(format!(
                "Cleanup is already in progress: {} ({})",
                current.map_or("", |operation| operation.message.as_str()),
                current.map_or("", |operation| operation.id.as_str()),
            )));
        }
        let (kind, project) = match &request {
            MaintenanceRequest::StorageCleanup { .. } => ("storage_cleanup", None),
            MaintenanceRequest::PruneConversations { project_id, .. } => (
                "prune_conversations",
                Some(self.0.targets.project(project_id)?),
            ),
            MaintenanceRequest::DeleteProject { project_id } => {
                ("delete_project", Some(self.0.targets.project(project_id)?))
            }
        };
        let now = now_iso();
        let mut value = json!({
            "id": format!("maintenanceop_{}", uuid::Uuid::new_v4()),
            "revision": 1,
            "kind": kind,
            "request": request,
            "status": "queued",
            "createdAt": now,
            "updatedAt": now,
            "phase": "queued",
            "message": "Cleanup is queued.",
            "cancellable": kind != "delete_project",
            "cancellationRequested": false,
            "completedItems": 0,
            "completedTargets": 0,
            "totalTargets": target_count(&request),
            "removedConversationCount": 0,
            "removedLaunchCount": 0,
            "skippedActiveAgentCount": 0,
            "skippedActiveLaunchCount": 0,
            "freedBytes": 0,
            "warnings": [],
        });
        if let Some(project) = project {
            value["project"] = json!(project);
        }
        let operation: MaintenanceOperation = serde_json::from_value(value)
            .map_err(|error| ServiceError::internal(error.to_string()))?;
        state.idle.send_replace(false);
        state.operation = Some(operation.clone());
        self.publish(&mut state);
        drop(state);
        let service = self.clone();
        let execution = Execution {
            service: self.clone(),
            operation_id: operation.id.clone(),
        };
        tokio::spawn(async move { service.run(request, execution).await });
        Ok(operation)
    }

    async fn run(&self, request: MaintenanceRequest, execution: Execution) {
        // Lets a cancel of the queued operation arrive first.
        tokio::task::yield_now().await;
        self.update(|operation| {
            operation.status = if operation.cancellation_requested {
                Status::Cancelling
            } else {
                Status::Running
            };
            operation.phase = "preparing".to_owned();
            operation.message = "Preparing cleanup…".to_owned();
            operation.started_at = Some(now_iso());
        });
        let service = self.clone();
        // A panicking executor fails the operation, not the lane.
        let result = tokio::spawn(async move { service.execute(request, &execution).await })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
        let mut state = self.lock();
        self.patch(&mut state, |operation| {
            operation.phase = "completed".to_owned();
            operation.completed_at = Some(now_iso());
            operation.cancellable = false;
            match result {
                Ok(()) => {
                    operation.current_item = None;
                    operation.current_target = None;
                    let cancelled = operation.cancellation_requested;
                    operation.status = if cancelled {
                        Status::Cancelled
                    } else {
                        Status::Succeeded
                    };
                    operation.message = if cancelled {
                        "Cleanup stopped. Already removed data is not restored."
                    } else if operation.warnings.is_empty() {
                        "Cleanup completed."
                    } else {
                        "Cleanup completed with issues."
                    }
                    .to_owned();
                }
                Err(error) => {
                    tracing::warn!("Maintenance failed: {error}");
                    operation.status = Status::Failed;
                    operation.message =
                        "Cleanup failed. Some data may already have been removed.".to_owned();
                    operation.error = Some(error);
                }
            }
        });
        state.idle.send_replace(true);
        self.publish(&mut state);
    }

    async fn execute(
        &self,
        request: MaintenanceRequest,
        execution: &Execution,
    ) -> Result<(), String> {
        let targets = &self.0.targets;
        match request {
            MaintenanceRequest::StorageCleanup { parameters } => {
                self.0
                    .cleanup
                    .execute(parameters, targets.as_ref(), execution)
                    .await;
            }
            MaintenanceRequest::DeleteProject { project_id } => {
                targets.delete_project(&project_id).await?;
            }
            MaintenanceRequest::PruneConversations {
                project_id,
                parameters,
            } => {
                let outcome = targets
                    .prune_conversations(Some(&project_id), parameters, execution)
                    .await?;
                execution.report(Progress {
                    removed_conversation_count: Some(outcome.removed_conversation_count),
                    ..Default::default()
                });
            }
        }
        Ok(())
    }

    pub fn cancel(&self, operation_id: &str) -> Result<MaintenanceOperation, ServiceError> {
        let mut state = self.lock();
        let Some(operation) = state
            .operation
            .as_ref()
            .filter(|operation| operation.id == operation_id)
        else {
            return Err(ServiceError::internal("Maintenance operation not found."));
        };
        if !active(operation) {
            return Ok(operation.clone());
        }
        if !operation.cancellable {
            return Err(ServiceError::internal(
                "This operation cannot be interrupted safely.",
            ));
        }
        self.patch(&mut state, |operation| {
            operation.status = Status::Cancelling;
            operation.cancellation_requested = true;
            operation.message =
                "Stopping after the current safe item. Already removed data is not restored."
                    .to_owned();
        });
        // Not through `publish`: the activity may be the caller, holding its lock.
        let operation = state.operation.clone();
        if let Some(operation) = &operation {
            self.0
                .notices
                .publish(UPDATED_NOTICE, json!({ "operation": operation }));
        }
        operation.ok_or_else(|| ServiceError::internal("Maintenance operation not found."))
    }

    pub async fn shutdown(&self) {
        let (cancel, mut idle) = {
            let mut state = self.lock();
            state.closing = true;
            let cancel = state
                .operation
                .as_ref()
                .filter(|operation| active(operation) && operation.cancellable)
                .map(|operation| operation.id.clone());
            (cancel, state.idle.subscribe())
        };
        if let Some(id) = cancel {
            let _ = self.cancel(&id);
        }
        let _ = idle.wait_for(|idle| *idle).await;
    }
}
