use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use nerve_contracts::{
    ActivityStatus, MaintenanceOperationStatus as Status, MaintenanceRequest, Project,
    PruneProjectConversationsRequest, StorageCleanupRequest,
};
use nerve_storage::paths::HomePaths;
use serde_json::{Value, json};

use super::*;
use crate::ServiceError;
use crate::activity::Activities;
use crate::maintenance::{Execution, Maintenance, MaintenanceTargets, PruneOutcome};
use crate::ports::Notices;

struct Titles;

#[async_trait]
impl ConversationTitles for Titles {
    async fn list(&self) -> Result<Vec<(String, Option<String>)>, ServiceError> {
        Ok(vec![("conv_big".to_owned(), Some("Big".to_owned()))])
    }
}

#[derive(Default)]
struct Targets {
    /// Pruning waits for one permit.
    gate: Option<Arc<tokio::sync::Semaphore>>,
    pruned: Mutex<Vec<Option<String>>>,
    /// A known project, whose deletion fails.
    failing: Option<Project>,
}

#[async_trait]
impl MaintenanceTargets for Targets {
    fn project(&self, _project_id: &str) -> Result<Project, ServiceError> {
        self.failing
            .clone()
            .ok_or_else(|| ServiceError::internal("Project not found"))
    }

    async fn delete_project(&self, _project_id: &str) -> Result<(), String> {
        if self.failing.is_some() {
            return Err("Safe test failure".to_owned());
        }
        Ok(())
    }

    async fn prune_conversations(
        &self,
        project_id: Option<&str>,
        _request: PruneProjectConversationsRequest,
        _execution: &Execution,
    ) -> Result<PruneOutcome, String> {
        self.pruned
            .lock()
            .expect("pruned")
            .push(project_id.map(str::to_owned));
        if let Some(gate) = &self.gate {
            gate.acquire().await.expect("permit").forget();
        }
        Ok(PruneOutcome {
            removed_conversation_count: 1,
            skipped_count: 2,
        })
    }
}

struct Silent;

impl Notices for Silent {
    fn publish(&self, _kind: &str, _data: Value) {}
    fn publish_ephemeral(&self, _kind: &str, _data: Value) {}
}

fn write(root: &Path, path: &str, size: usize) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    std::fs::write(path, vec![b'x'; size]).expect("file");
}

fn home() -> (tempfile::TempDir, StorageUsage) {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path();
    write(root, "data/nerve.sqlite", 100);
    write(root, "data/conversations/conv_big/files/a", 40);
    write(root, "data/conversations/conv_small/b", 3);
    write(root, "data/stray", 7);
    write(root, "logs/application-2000-01-01.jsonl", 5);
    write(root, "logs/application-2999-01-01.jsonl", 6);
    write(root, "logs/events.jsonl.1", 9);
    write(root, "cache/usage/x.json", 11);
    write(root, "tmp/scratch", 2);
    write(root, "unknown.txt", 1);
    let usage = StorageUsage::new(HomePaths::new(root), Arc::new(Titles));
    (dir, usage)
}

#[tokio::test]
async fn usage_is_grouped_and_kept_until_invalidated() {
    let (dir, usage) = home();
    let report = serde_json::to_value(usage.compute(false).await.expect("usage")).expect("json");
    let bytes: Vec<(String, u64)> = report["categories"]
        .as_array()
        .expect("categories")
        .iter()
        .map(|c| {
            (
                c["key"].as_str().expect("key").to_owned(),
                c["bytes"].as_u64().expect("bytes"),
            )
        })
        .collect();
    let expected = [
        ("database", 100),
        ("payloads", 43),
        ("logs", 20),
        ("cache", 11),
        ("temporaryFiles", 2),
        ("other", 8),
    ];
    assert_eq!(bytes, expected.map(|(key, size)| (key.to_owned(), size)));
    assert_eq!(report["totalBytes"], 184);
    assert_eq!(
        report["conversations"]["largest"][0],
        json!({ "conversationId": "conv_big", "title": "Big", "bytes": 40 })
    );
    assert_eq!(report["cleanupTargets"][1]["itemCount"], 2);
    assert_eq!(report["cleanupTargets"][2]["bytes"], 9);

    write(dir.path(), "tmp/more", 4);
    assert_eq!(usage.compute(false).await.expect("cached").total_bytes, 184);
    assert_eq!(usage.compute(true).await.expect("forced").total_bytes, 188);
}

async fn finished(maintenance: &Maintenance) -> Value {
    loop {
        let operation = maintenance.get().expect("operation");
        if !matches!(
            operation.status,
            Status::Queued | Status::Running | Status::Cancelling
        ) {
            return serde_json::to_value(operation).expect("json");
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

fn everything() -> MaintenanceRequest {
    let parameters: StorageCleanupRequest = serde_json::from_value(json!({
        "conversationsOlderThanDays": 30, "logsOlderThanDays": 30, "truncateEventLog": true,
        "clearCrashReports": false, "clearCache": true, "clearTmp": true,
    }))
    .expect("parameters");
    MaintenanceRequest::StorageCleanup { parameters }
}

fn maintenance(usage: &StorageUsage, targets: Arc<Targets>) -> (Maintenance, Activities) {
    let activities = Activities::new(Arc::new(Silent));
    let service = Maintenance::new(
        targets,
        StorageCleanup::new(usage.clone()),
        Arc::new(Silent),
        activities.clone(),
    );
    (service, activities)
}

#[tokio::test]
async fn cleanup_removes_only_what_was_asked() {
    let (dir, usage) = home();
    let targets = Arc::new(Targets::default());
    let (maintenance, activities) = maintenance(&usage, targets.clone());
    let started = maintenance.start(everything()).expect("started");
    assert_eq!(started.total_targets, 5);
    assert!(maintenance.start(everything()).is_err());
    let done = finished(&maintenance).await;
    assert_eq!(done["status"], "succeeded");
    assert_eq!(done["message"], "Cleanup completed with issues.");
    assert_eq!(
        done["warnings"],
        json!(["2 active conversations were kept."])
    );
    assert_eq!(done["freedBytes"], 27);
    assert_eq!(done["completedTargets"], 5);
    let root = dir.path();
    assert!(!root.join("logs/application-2000-01-01.jsonl").exists());
    assert!(root.join("logs/application-2999-01-01.jsonl").exists());
    assert!(!root.join("logs/events.jsonl.1").exists());
    assert!(root.join("cache").exists() && !root.join("cache/usage").exists());
    assert!(!root.join("tmp").exists());
    assert_eq!(*targets.pruned.lock().expect("pruned"), [None]);
    assert_eq!(activities.list().len(), 1);
}

#[tokio::test]
async fn cancelling_stops_before_the_next_target() {
    let (dir, usage) = home();
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    let targets = Arc::new(Targets {
        gate: Some(gate.clone()),
        ..Default::default()
    });
    let (maintenance, activities) = maintenance(&usage, targets.clone());
    let started = maintenance.start(everything()).expect("started");
    while targets.pruned.lock().expect("pruned").is_empty() {
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    let activity = activities.list().remove(0);
    assert!(activities.cancel(&activity.id).await.accepted);
    gate.add_permits(1);
    maintenance.shutdown().await;
    let done = finished(&maintenance).await;
    assert_eq!(done["id"], started.id.as_str());
    assert_eq!(done["status"], "cancelled");
    assert_eq!(done["result"]["targets"][1]["outcome"], "cancelled");
    assert!(dir.path().join("tmp/scratch").exists());
    assert!(maintenance.start(everything()).is_err());
}

#[tokio::test]
async fn a_failed_project_deletion_cannot_be_cancelled_and_stays_visible() {
    let (_dir, usage) = home();
    let project = serde_json::from_value(json!({
        "id": "proj_test", "name": "Synthetic project", "directory": "/synthetic",
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
    }))
    .expect("project");
    let targets = Arc::new(Targets {
        failing: Some(project),
        ..Default::default()
    });
    let (maintenance, activities) = maintenance(&usage, targets);
    let request = MaintenanceRequest::DeleteProject {
        project_id: "proj_test".to_owned(),
    };
    let started = maintenance.start(request).expect("started");
    assert!(!activities.cancel(&started.id).await.accepted);
    maintenance.shutdown().await;
    let activity = activities.list().remove(0);
    assert_eq!(activity.status, ActivityStatus::Failed);
    let scope = activity.scope.expect("scope");
    assert_eq!(scope.project_name.as_deref(), Some("Synthetic project"));
    let message = activity.error.expect("error").message;
    assert!(message.contains("See Settings"), "{message}");
    assert!(!message.contains("Safe test failure"));
}
