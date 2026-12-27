//! Storage usage and cleanup. Cleanup runs on the maintenance lane, which is
//! made here because this is what it asks of the rest of the server.

use nerve_compat::json::WholeNumber as _;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::operations::{StorageCleanup as Cleanup, StorageInfo, StorageUsageGet};
use nerve_contracts::{
    ApiError, ConversationStatus, MaintenanceRequest, Project, PruneProjectConversationsRequest,
};
use nerve_core::Engine;
use nerve_core::store::{conversations, projects};
use nerve_protocol::ports::{OperationRegistry, Register, RegisterError};
use nerve_storage::db::{Db, DbError};
use nerve_storage::paths::HomePaths;
use nerve_workspace::ServiceError;
use nerve_workspace::activity::Activities;
use nerve_workspace::maintenance::{Execution, Maintenance, MaintenanceTargets, PruneOutcome};
use nerve_workspace::ports::Notices;
use nerve_workspace::storage::{ConversationTitles, StorageCleanup, StorageUsage};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const DAY_MS: i64 = 86_400_000;

fn failed(error: ServiceError) -> ApiError {
    ApiError::new(error.status, error.code, error.message)
}

fn internal(error: impl std::fmt::Display) -> ServiceError {
    ServiceError::internal(error.to_string())
}

fn shaped<T: DeserializeOwned>(value: Value) -> Result<T, ApiError> {
    serde_json::from_value(value).map_err(|error| ApiError::internal(error.to_string()))
}

/// What a prune looks at, newest first.
struct Candidate {
    id: String,
    updated_at: String,
    completed: bool,
    /// Running or pinned conversations stay.
    held: bool,
}

struct Targets {
    db: Db,
    engine: Engine,
}

impl Targets {
    async fn candidates(&self, project: Option<String>) -> Result<Vec<Candidate>, String> {
        let found = self.db.call(move |session| {
            let db = session.conn();
            let read = || {
                let mut found = Vec::new();
                for (id, _) in conversations::identities(db)? {
                    let Some(row) = conversations::get(db, &id)? else {
                        continue;
                    };
                    if project.as_ref().is_some_and(|p| *p != row.project_id) {
                        continue;
                    }
                    found.push(Candidate {
                        held: row.status != ConversationStatus::Idle || row.pinned_at.is_some(),
                        completed: row.completed_at.is_some(),
                        updated_at: row.updated_at,
                        id,
                    });
                }
                Ok::<_, nerve_core::Error>(found)
            };
            Ok::<_, DbError>(read().map_err(|error| error.to_string()))
        });
        let mut found = found.await.map_err(|error| error.to_string())??;
        found.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(found)
    }
}

/// The candidates `request` removes, and how many it leaves because they are held.
fn prunable(
    candidates: Vec<Candidate>,
    request: &PruneProjectConversationsRequest,
    now: i64,
) -> (Vec<String>, u64) {
    let request = serde_json::to_value(request).unwrap_or_default();
    let number = |key: &str| request[key].whole_u64().unwrap_or(0);
    let (mut remove, mut skipped) = (Vec::new(), 0);
    for (index, candidate) in candidates.into_iter().enumerate() {
        let kept = match request["strategy"].as_str() {
            Some("olderThanDays") => {
                let cutoff = now - number("olderThanDays") as i64 * DAY_MS;
                let cutoff = nerve_compat::date::to_iso_string(cutoff).unwrap_or_default();
                candidate.updated_at >= cutoff
            }
            Some("keepLatest") => (index as u64) < number("keepLatest"),
            Some("completed") => !candidate.completed,
            _ => true,
        };
        if kept {
            continue;
        }
        if candidate.held {
            skipped += 1;
        } else {
            remove.push(candidate.id);
        }
    }
    (remove, skipped)
}

#[async_trait]
impl MaintenanceTargets for Targets {
    fn project(&self, project_id: &str) -> Result<Project, ServiceError> {
        let id = project_id.to_owned();
        let found = self.db.blocking_call(move |session| {
            Ok::<_, DbError>(projects::get(session.conn(), &id).map_err(|e| e.to_string()))
        });
        found
            .map_err(internal)?
            .map_err(internal)?
            .ok_or_else(|| ServiceError::internal("Project not found"))
    }

    async fn delete_project(&self, project_id: &str) -> Result<(), String> {
        let deleted = self.engine.delete_project(project_id).await;
        deleted.map_err(|error| error.to_string())
    }

    async fn prune_conversations(
        &self,
        project_id: Option<&str>,
        request: PruneProjectConversationsRequest,
        execution: &Execution,
    ) -> Result<PruneOutcome, String> {
        let candidates = self.candidates(project_id.map(str::to_owned)).await?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        let (remove, skipped) = prunable(candidates, &request, now);
        let mut removed = 0;
        for id in remove {
            if execution.cancelled() {
                break;
            }
            let deleted = self.engine.delete_conversation(&id).await;
            deleted.map_err(|error| error.to_string())?;
            removed += 1;
        }
        Ok(PruneOutcome {
            removed_conversation_count: removed,
            skipped_count: skipped,
        })
    }
}

struct Titles(Db);

#[async_trait]
impl ConversationTitles for Titles {
    async fn list(&self) -> Result<Vec<(String, Option<String>)>, ServiceError> {
        let found = self.0.call(|session| {
            let db = session.conn();
            let read = || {
                let mut titles = Vec::new();
                for (id, _) in conversations::identities(db)? {
                    let row = conversations::get(db, &id)?;
                    titles.push((id, row.map(|row| row.title)));
                }
                Ok::<_, nerve_core::Error>(titles)
            };
            Ok::<_, DbError>(read().map_err(|error| error.to_string()))
        });
        found.await.map_err(internal)?.map_err(internal)
    }
}

/// Registers `storage.*`. The maintenance lane it returns is the only one:
/// `maintenance.*` is registered over it, and `shutdown` ends it.
pub fn register(
    registry: &mut dyn OperationRegistry,
    home: &std::path::Path,
    db: Db,
    engine: &Engine,
    notices: Arc<dyn Notices>,
    activities: &Activities,
) -> Result<Maintenance, RegisterError> {
    let paths = HomePaths::new(home);
    let usage = StorageUsage::new(paths.clone(), Arc::new(Titles(db.clone())));
    let maintenance = Maintenance::new(
        Arc::new(Targets {
            db,
            engine: engine.clone(),
        }),
        StorageCleanup::new(usage.clone()),
        notices,
        activities.clone(),
    );
    registry.handle::<StorageUsageGet, _, _>(move |_, params| {
        let usage = usage.clone();
        async move {
            let params = serde_json::to_value(params).unwrap_or_default();
            let force = params["force"].as_bool() == Some(true);
            shaped(json!(usage.compute(force).await.map_err(failed)?))
        }
    })?;
    let held = maintenance.clone();
    registry.handle::<Cleanup, _, _>(move |_, params| {
        let maintenance = held.clone();
        async move {
            let parameters = shaped(serde_json::to_value(params).unwrap_or_default())?;
            let request = MaintenanceRequest::StorageCleanup { parameters };
            let operation = maintenance.start(request).map_err(failed)?;
            shaped(json!({ "operation": operation }))
        }
    })?;
    let engine = engine.clone();
    registry.handle::<StorageInfo, _, _>(move |_, _| {
        let (engine, paths) = (engine.clone(), paths.clone());
        async move {
            let projects = engine.list_projects().await;
            let projects = projects.map_err(|error| ApiError::internal(error.to_string()))?;
            // Only projects are counted; the other numbers are a leftover on the wire.
            // The schema requires all five.
            shaped(json!({
                "dataDir": paths.home,
                "sqlitePath": paths.sqlite,
                "counts": {
                    "projects": projects.len(),
                    "conversations": 0,
                    "agents": 0,
                    "events": 0,
                    "launches": 0,
                },
            }))
        }
    })?;
    Ok(maintenance)
}

#[cfg(test)]
#[path = "tests/storage.rs"]
mod tests;
