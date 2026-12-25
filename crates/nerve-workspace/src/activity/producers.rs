//! What reports to the inbox besides packs: maintenance and unreadable conversations.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use nerve_compat::{text, utf16};
use nerve_contracts::{
    ActivityProgress, ActivityScope, MaintenanceOperation, MaintenanceOperationKind,
    MaintenanceOperationStatus, UnreadableConversation,
};

use super::{Activities, ActivityActions, ActivityHandle, ActivityStart, Notice, Progress};
use crate::ServiceError;

type Cancel = Arc<dyn Fn(&str) -> Result<(), ServiceError> + Send + Sync>;

struct CancelOperation {
    id: String,
    cancel: Option<Cancel>,
}

#[async_trait]
impl ActivityActions for CancelOperation {
    fn can_cancel(&self) -> bool {
        self.cancel.is_some()
    }

    async fn cancel(&self) -> Result<bool, ServiceError> {
        if let Some(cancel) = &self.cancel {
            cancel(&self.id)?;
        }
        Ok(true)
    }
}

/// Mirrors maintenance, whose operations stay authoritative.
pub struct MaintenanceActivity {
    activities: Activities,
    cancel: Cancel,
    current: Mutex<Option<(String, ActivityHandle)>>,
}

impl MaintenanceActivity {
    pub fn new(activities: Activities, cancel: Cancel) -> Self {
        Self {
            activities,
            cancel,
            current: Mutex::default(),
        }
    }

    pub fn report(&self, operation: &MaintenanceOperation) -> Result<(), ServiceError> {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        let handle = match &*current {
            Some((id, handle)) if *id == operation.id => handle.clone(),
            _ => {
                let title = match operation.kind {
                    MaintenanceOperationKind::StorageCleanup => "Clean storage",
                    MaintenanceOperationKind::DeleteProject => "Delete project",
                    MaintenanceOperationKind::PruneConversations => "Prune conversations",
                };
                let handle = self.activities.start(
                    ActivityStart {
                        id: Some(operation.id.clone()),
                        kind: format!("maintenance.{}", operation.kind.as_str()),
                        title: title.to_owned(),
                        queued: true,
                        scope: operation.project.as_ref().map(|project| ActivityScope {
                            project_id: Some(project.id.clone()),
                            project_name: Some(project.name.clone()),
                            repository_path: None,
                        }),
                        ..Default::default()
                    },
                    Arc::new(CancelOperation {
                        id: operation.id.clone(),
                        cancel: operation.cancellable.then(|| self.cancel.clone()),
                    }),
                )?;
                *current = Some((operation.id.clone(), handle.clone()));
                handle
            }
        };
        let total = operation.total_items.filter(|total| *total > 0);
        handle.progress(Progress {
            queued: operation.status == MaintenanceOperationStatus::Queued,
            phase: Some(operation.phase.clone()),
            message: Some(operation.message.clone()),
            cancellable: Some(operation.cancellable && !operation.cancellation_requested),
            progress: total.map(|total| ActivityProgress {
                completed: operation.completed_items as f64,
                total: total as f64,
            }),
        });
        match operation.status {
            MaintenanceOperationStatus::Succeeded => handle.succeed(),
            MaintenanceOperationStatus::Cancelled => handle.cancelled(),
            MaintenanceOperationStatus::Failed if operation.phase == "interrupted" => {
                handle.interrupt();
            }
            MaintenanceOperationStatus::Failed => handle.fail(
                "Maintenance failed. Some data may already have been removed. See Settings → Storage for details.",
            ),
            _ => {}
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct ConversationIdentity {
    pub title: String,
    pub project_id: String,
    pub project_name: String,
}

/// Reads of the conversations table that do not go through the failing projection.
#[async_trait]
pub trait ConversationIndex: Send + Sync {
    /// `Ok(None)` when the conversation is gone.
    async fn identity(&self, id: &str) -> Result<Option<ConversationIdentity>, ServiceError>;
    async fn delete(&self, id: &str) -> Result<(), ServiceError>;
}

#[derive(Default)]
struct Failures {
    /// In report order.
    errors: Vec<(String, String)>,
    activity_id: Option<String>,
}

/// One notice listing the conversations that could not be loaded.
pub struct UnreadableConversations {
    activities: Activities,
    index: Arc<dyn ConversationIndex>,
    failures: Mutex<Failures>,
    /// Publications keep their order.
    publishing: tokio::sync::Mutex<()>,
}

impl UnreadableConversations {
    pub fn new(activities: Activities, index: Arc<dyn ConversationIndex>) -> Self {
        Self {
            activities,
            index,
            failures: Mutex::default(),
            publishing: tokio::sync::Mutex::default(),
        }
    }

    fn failures(&self) -> std::sync::MutexGuard<'_, Failures> {
        self.failures.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub async fn report(&self, conversation_id: &str, error: &str) {
        let message = utf16::truncate(error, 500).to_owned();
        {
            let mut failures = self.failures();
            match failures
                .errors
                .iter_mut()
                .find(|(id, _)| id == conversation_id)
            {
                Some((_, known)) if *known == message => return,
                Some((_, known)) => *known = message,
                None => failures.errors.push((conversation_id.to_owned(), message)),
            }
        }
        self.publish().await;
    }

    fn remove(&self, conversation_id: &str) -> bool {
        let mut failures = self.failures();
        let before = failures.errors.len();
        failures.errors.retain(|(id, _)| id != conversation_id);
        failures.errors.len() != before
    }

    pub async fn forget(&self, conversation_id: &str) {
        if self.remove(conversation_id) {
            self.publish().await;
        }
    }

    /// Deletes the listed ones in order and stops at the first failure.
    pub async fn delete(&self, conversation_ids: &[String]) -> Result<u64, ServiceError> {
        let mut removed = 0;
        let mut seen = HashSet::new();
        for id in conversation_ids {
            let listed = self.failures().errors.iter().any(|(other, _)| other == id);
            if !seen.insert(id) || !listed {
                continue;
            }
            self.index.delete(id).await?;
            self.forget(id).await;
            removed += 1;
        }
        Ok(removed)
    }

    async fn publish(&self) {
        let _turn = self.publishing.lock().await;
        let errors = self.failures().errors.clone();
        let mut conversations = Vec::new();
        for (id, error) in errors {
            let identity = match self.index.identity(&id).await {
                Ok(Some(identity)) => identity,
                Ok(None) => {
                    self.remove(&id);
                    continue;
                }
                Err(_) => ConversationIdentity {
                    title: id.clone(),
                    project_id: String::new(),
                    project_name: "Unknown project".to_owned(),
                },
            };
            let title = text::trim(&identity.title);
            conversations.push(UnreadableConversation {
                title: if title.is_empty() { &id } else { title }.to_owned(),
                project_id: identity.project_id,
                project_name: identity.project_name,
                error,
                id,
            });
        }
        if conversations.is_empty() {
            let id = self.failures().activity_id.take();
            if let Some(id) = id {
                self.activities.remove_notice(&id);
            }
            return;
        }
        let id = self
            .failures()
            .activity_id
            .get_or_insert_with(|| format!("activity_unreadable_{}", uuid::Uuid::new_v4()))
            .clone();
        let count = conversations.len();
        let plural = if count == 1 { "" } else { "s" };
        let title = format!("{count} conversation{plural} couldn't be loaded");
        if let Err(error) =
            self.activities
                .report_notice(Notice {
                    id,
                    kind: "conversation.unreadable".to_owned(),
                    title,
                    unreadable_conversations: Some(conversations),
                    ..Default::default()
                })
        {
            tracing::warn!("{error}");
        }
    }
}
