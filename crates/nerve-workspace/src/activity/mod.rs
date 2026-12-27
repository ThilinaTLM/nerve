//! The Activity inbox of this server session. A reporting registry, not a scheduler:
//! producers own their work and tell this what happens to it.

mod producers;

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use nerve_contracts::{
    Activity, ActivityCancelResult, ActivityError, ActivityProgress, ActivityScope, ActivityStatus,
    UnreadableConversation,
};
use serde_json::json;

pub use producers::{
    ConversationIdentity, ConversationIndex, MaintenanceActivity, UnreadableConversations,
};

use crate::ServiceError;
use crate::launches::logs::now_iso;
use crate::ports::Notices;

const FINISHED_LIMIT: usize = 200;

#[derive(Clone, Debug, Default)]
pub struct ActivityStart {
    pub id: Option<String>,
    pub kind: String,
    pub title: String,
    pub scope: Option<ActivityScope>,
    pub parent_id: Option<String>,
    pub settings_page: Option<String>,
    pub queued: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub queued: bool,
    pub phase: Option<String>,
    pub message: Option<String>,
    pub progress: Option<ActivityProgress>,
    pub cancellable: Option<bool>,
}

/// What a producer lets the user do.
#[async_trait]
pub trait ActivityActions: Send + Sync {
    fn can_cancel(&self) -> bool {
        false
    }
    fn can_retry(&self) -> bool {
        false
    }
    /// Asks for cancellation; `false` means refused. Completion stays with the producer.
    async fn cancel(&self) -> Result<bool, ServiceError> {
        Ok(false)
    }
    /// Starts the work again and returns the new activity's id.
    async fn retry(&self) -> Result<String, ServiceError> {
        Err(ServiceError::internal("Retry is not available"))
    }
}

pub struct NoActions;

impl ActivityActions for NoActions {}

struct Entry {
    activity: Activity,
    /// `None` for notices.
    actions: Option<(u64, Arc<dyn ActivityActions>)>,
}

#[derive(Default)]
struct State {
    /// Oldest first; a finished activity moves to the end.
    entries: Vec<Entry>,
    pending: HashSet<String>,
    notices: HashSet<String>,
    closed: bool,
    owners: u64,
}

impl State {
    fn position(&self, id: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.activity.id == id)
    }
}

struct Inner {
    notices: Arc<dyn Notices>,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct Activities(Arc<Inner>);

/// Something the user should know about, shown until its producer removes it.
#[derive(Debug, Default)]
pub struct Notice {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub message: Option<String>,
    pub scope: Option<ActivityScope>,
    pub settings_page: Option<String>,
    pub unreadable_conversations: Option<Vec<UnreadableConversation>>,
}

/// The producer's side of one activity.
#[derive(Clone)]
pub struct ActivityHandle {
    id: String,
    owner: u64,
    activities: Activities,
}

fn is_running(activity: &Activity) -> bool {
    matches!(
        activity.status,
        ActivityStatus::Queued | ActivityStatus::Running
    )
}

fn status(queued: bool) -> ActivityStatus {
    if queued {
        ActivityStatus::Queued
    } else {
        ActivityStatus::Running
    }
}

fn refused(reason: &str) -> ActivityCancelResult {
    ActivityCancelResult {
        accepted: false,
        activity_id: None,
        reason: Some(reason.to_owned()),
    }
}

impl Activities {
    pub fn new(notices: Arc<dyn Notices>) -> Self {
        Self(Arc::new(Inner {
            notices,
            state: Mutex::default(),
        }))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Called under the lock, so that clients see changes in order.
    fn emit(&self, activity: &Activity, removed: bool) {
        let mut value = json!(activity);
        if removed {
            value["revision"] = json!(activity.revision + 1);
        }
        self.0.notices.publish(
            "activity.updated",
            json!({ "activity": value, "removed": removed }),
        );
    }

    fn evict(&self, state: &mut State) {
        let finished: Vec<_> = state
            .entries
            .iter()
            .map(|entry| &entry.activity)
            .filter(|activity| !is_running(activity) && !state.notices.contains(&activity.id))
            .map(|activity| activity.id.clone())
            .collect();
        let excess = finished.len().saturating_sub(FINISHED_LIMIT);
        for id in &finished[..excess] {
            if let Some(at) = state.position(id) {
                let entry = state.entries.remove(at);
                self.emit(&entry.activity, true);
            }
        }
    }

    pub fn start(
        &self,
        input: ActivityStart,
        actions: Arc<dyn ActivityActions>,
    ) -> Result<ActivityHandle, ServiceError> {
        let mut state = self.lock();
        if state.closed {
            return Err(ServiceError::internal("Activity service is closed."));
        }
        let id = input
            .id
            .unwrap_or_else(|| format!("activity_{}", uuid::Uuid::new_v4()));
        if state.position(&id).is_some() {
            return Err(ServiceError::internal(format!(
                "Activity already exists: {id}"
            )));
        }
        let now = now_iso();
        let mut value = json!({
            "id": id,
            "kind": input.kind,
            "title": input.title,
            "status": status(input.queued),
            "revision": 1,
            "startedAt": now,
            "updatedAt": now,
            "actions": { "cancel": actions.can_cancel(), "retry": false },
        });
        if let Some(scope) = input.scope {
            value["scope"] = json!(scope);
        }
        if let Some(parent) = input.parent_id {
            value["parentId"] = json!(parent);
        }
        if let Some(page) = input.settings_page {
            value["settingsPage"] = json!(page);
        }
        let activity: Activity = serde_json::from_value(value)
            .map_err(|error| ServiceError::internal(error.to_string()))?;
        state.owners += 1;
        let owner = state.owners;
        self.emit(&activity, false);
        state.entries.push(Entry {
            activity,
            actions: Some((owner, actions)),
        });
        Ok(ActivityHandle {
            id,
            owner,
            activities: self.clone(),
        })
    }

    /// A notice stays until its producer removes it.
    pub fn report_notice(&self, notice: Notice) -> Result<(), ServiceError> {
        let id = notice.id.as_str();
        let mut state = self.lock();
        if state.closed {
            return Ok(());
        }
        let previous = state.position(id);
        if previous.is_some() && !state.notices.contains(id) {
            return Err(ServiceError::internal("Activity ID is already owned"));
        }
        let now = now_iso();
        let (revision, started) = previous.map_or((0, now.clone()), |at| {
            let activity = &state.entries[at].activity;
            (activity.revision, activity.started_at.clone())
        });
        let mut value = json!({
            "id": id,
            "kind": notice.kind,
            "title": notice.title,
            "notice": true,
            "status": "failed",
            "revision": revision + 1,
            "startedAt": started,
            "updatedAt": now,
            "actions": { "cancel": false, "retry": false },
        });
        if let Some(message) = notice.message {
            value["message"] = json!(message);
        }
        if let Some(scope) = notice.scope {
            value["scope"] = json!(scope);
        }
        if let Some(page) = notice.settings_page {
            value["settingsPage"] = json!(page);
        }
        if let Some(conversations) = notice.unreadable_conversations {
            value["unreadableConversations"] = json!(conversations);
        }
        let activity: Activity = serde_json::from_value(value)
            .map_err(|error| ServiceError::internal(error.to_string()))?;
        state.notices.insert(id.to_owned());
        self.emit(&activity, false);
        let entry = Entry {
            activity,
            actions: None,
        };
        match previous {
            Some(at) => state.entries[at] = entry,
            None => state.entries.push(entry),
        }
        Ok(())
    }

    pub fn remove_notice(&self, id: &str) {
        let removed = self.lock().notices.remove(id);
        if removed {
            self.dismiss(id);
        }
    }

    /// Newest first.
    pub fn list(&self) -> Vec<Activity> {
        let state = self.lock();
        state
            .entries
            .iter()
            .rev()
            .map(|entry| entry.activity.clone())
            .collect()
    }

    pub async fn cancel(&self, id: &str) -> ActivityCancelResult {
        self.act(id, true).await
    }

    pub async fn retry(&self, id: &str) -> ActivityCancelResult {
        self.act(id, false).await
    }

    async fn act(&self, id: &str, cancel: bool) -> ActivityCancelResult {
        let actions = {
            let mut state = self.lock();
            let found = state.position(id).and_then(|at| {
                let entry = &state.entries[at];
                let allowed = if cancel {
                    entry.activity.actions.cancel
                } else {
                    entry.activity.actions.retry
                };
                entry
                    .actions
                    .as_ref()
                    .filter(|_| allowed)
                    .map(|(_, actions)| actions.clone())
            });
            let Some(actions) = found else {
                return refused("Action is no longer available.");
            };
            if !state.pending.insert(id.to_owned()) {
                return refused("An action is already in progress.");
            }
            actions
        };
        let result = if cancel {
            actions.cancel().await.map(|accepted| {
                accepted
                    .then(|| id.to_owned())
                    .ok_or("The producer could not cancel this activity.")
            })
        } else {
            actions.retry().await.map(Ok)
        };
        let mut state = self.lock();
        let answer = match result {
            Ok(Ok(activity_id)) => {
                if cancel && let Some(at) = state.position(id) {
                    let activity = &mut state.entries[at].activity;
                    if is_running(activity) {
                        activity.revision += 1;
                        activity.actions.cancel = false;
                        self.emit(activity, false);
                    }
                }
                ActivityCancelResult {
                    accepted: true,
                    activity_id: Some(activity_id),
                    reason: None,
                }
            }
            Ok(Err(reason)) => refused(reason),
            Err(_) => refused("Activity action failed. Check producer status and permissions."),
        };
        state.pending.remove(id);
        self.evict(&mut state);
        answer
    }

    /// Removes a finished activity; returns how many were removed.
    pub fn dismiss(&self, id: &str) -> u64 {
        let mut state = self.lock();
        let Some(at) = state.position(id) else {
            return 0;
        };
        if is_running(&state.entries[at].activity) || state.notices.contains(id) {
            return 0;
        }
        let entry = state.entries.remove(at);
        self.emit(&entry.activity, true);
        1
    }

    pub fn clear(&self) -> u64 {
        let ids: Vec<_> = self
            .lock()
            .entries
            .iter()
            .map(|entry| entry.activity.id.clone())
            .collect();
        ids.iter().map(|id| self.dismiss(id)).sum()
    }

    /// What still runs is interrupted; no action works afterwards.
    pub fn dispose(&self) {
        let mut state = self.lock();
        if state.closed {
            return;
        }
        state.closed = true;
        for entry in &mut state.entries {
            let activity = &mut entry.activity;
            if !is_running(activity) && !activity.actions.cancel && !activity.actions.retry {
                continue;
            }
            let now = now_iso();
            if is_running(activity) {
                activity.status = ActivityStatus::Interrupted;
            }
            activity.revision += 1;
            activity.updated_at.clone_from(&now);
            activity.finished_at.get_or_insert(now);
            activity.actions.cancel = false;
            activity.actions.retry = false;
            self.emit(activity, false);
        }
        for entry in &mut state.entries {
            entry.actions = None;
        }
        self.evict(&mut state);
    }
}

impl ActivityHandle {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Changes the activity while it runs and this handle still owns it.
    fn change(&self, change: impl FnOnce(&mut Activity, &dyn ActivityActions) -> bool) {
        let activities = &self.activities;
        let mut state = activities.lock();
        let Some(at) = state.position(&self.id) else {
            return;
        };
        let entry = &mut state.entries[at];
        let Some((owner, actions)) = &entry.actions else {
            return;
        };
        if *owner != self.owner || !is_running(&entry.activity) {
            return;
        }
        let actions = actions.clone();
        entry.activity.revision += 1;
        entry.activity.updated_at = now_iso();
        let finished = change(&mut entry.activity, &*actions);
        activities.emit(&entry.activity, false);
        if finished {
            let entry = state.entries.remove(at);
            state.entries.push(entry);
            activities.evict(&mut state);
        }
    }

    /// A producer's progress line: it replaces the bar, also with none.
    pub fn progress_line(&self, phase: String, progress: Option<ActivityProgress>) {
        self.change(|activity, actions| {
            activity.status = status(false);
            activity.phase = Some(phase);
            activity.progress = progress;
            activity.actions.cancel = actions.can_cancel() && activity.actions.cancel;
            false
        });
    }

    pub fn progress(&self, patch: Progress) {
        self.change(|activity, actions| {
            activity.status = status(patch.queued);
            if patch.phase.is_some() {
                activity.phase = patch.phase;
            }
            if patch.message.is_some() {
                activity.message = patch.message;
            }
            if patch.progress.is_some() {
                activity.progress = patch.progress;
            }
            activity.actions.cancel =
                actions.can_cancel() && patch.cancellable.unwrap_or(activity.actions.cancel);
            false
        });
    }

    fn finish(&self, status: ActivityStatus, error: Option<ActivityError>) {
        self.change(|activity, actions| {
            activity.status = status;
            activity.error = error;
            activity.finished_at = Some(activity.updated_at.clone());
            activity.actions.cancel = false;
            activity.actions.retry = actions.can_retry() && status != ActivityStatus::Succeeded;
            true
        });
    }

    pub fn succeed(&self) {
        self.finish(ActivityStatus::Succeeded, None);
    }

    pub fn fail(&self, message: impl Into<String>) {
        let error = serde_json::from_value(json!({ "message": message.into() })).ok();
        self.finish(ActivityStatus::Failed, error);
    }

    /// As [`fail`](Self::fail), with what kind of failure it is.
    pub fn fail_as(&self, category: &str, message: impl Into<String>) {
        let error = json!({ "message": message.into(), "category": category });
        let error = serde_json::from_value(error).ok();
        self.finish(ActivityStatus::Failed, error);
    }

    pub fn cancelled(&self) {
        self.finish(ActivityStatus::Cancelled, None);
    }

    pub fn interrupt(&self) {
        self.finish(ActivityStatus::Interrupted, None);
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
