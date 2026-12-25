//! The open sessions. Notices reach the workbench sessions; what the engine
//! changes reaches the conversation sessions.

use crate::access::push::ProjectNames;
use crate::access::service::AccessService;
use nerve_contracts::{AccessPresenceReportParams, ConversationSummary};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::sync::{OnceLock, RwLock};

use nerve_contracts::NotifyEvent;
use nerve_core::{Change, ChangeSink};
use nerve_protocol::ids::{dashed_id, iso_now};
use nerve_protocol::ports::NoticeSink;
use nerve_protocol::server::SessionSender;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use super::conversation::Message;

struct Session {
    sender: SessionSender,
    /// The delivery queue of a conversation session; `None` on the workbench.
    delivery: Option<UnboundedSender<Message>>,
}

#[derive(Default)]
pub struct Hub {
    sessions: Mutex<HashMap<String, Session>>,
    /// Told about attention and presence; absent without device access.
    access: OnceLock<Arc<AccessService>>,
    project_names: Arc<ProjectNameCache>,
    /// Release what a closed connection asked for.
    on_removed: OnceLock<Box<dyn Fn(&str) + Send + Sync>>,
    /// Hears every changed conversation summary, on the database thread.
    on_summary: OnceLock<Box<dyn Fn(&ConversationSummary) + Send + Sync>>,
    /// As `on_summary`, for the completion sources.
    on_child_summary: OnceLock<Box<dyn Fn(&ConversationSummary) + Send + Sync>>,
}

#[derive(Default)]
struct ProjectNameCache(RwLock<HashMap<String, String>>);

impl ProjectNameCache {
    fn set(&self, id: &str, name: &str) {
        let mut names = self.0.write().unwrap_or_else(|e| e.into_inner());
        names.insert(id.to_owned(), name.to_owned());
    }
}

impl ProjectNames for ProjectNameCache {
    fn project_name(&self, project_id: &str) -> Option<String> {
        let names = self.0.read().unwrap_or_else(|e| e.into_inner());
        names.get(project_id).cloned()
    }
}

/// A notice as it goes to one session.
pub fn notice(event_type: &str, data: Value) -> NotifyEvent {
    NotifyEvent {
        id: dashed_id("evt"),
        ts: iso_now(),
        type_: event_type.to_owned(),
        data,
    }
}

impl Hub {
    fn sessions(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn add(
        &self,
        owner: &str,
        sender: SessionSender,
        delivery: Option<UnboundedSender<Message>>,
    ) {
        self.sessions()
            .insert(owner.to_owned(), Session { sender, delivery });
    }

    pub fn on_removed(&self, release: impl Fn(&str) + Send + Sync + 'static) {
        let _ = self.on_removed.set(Box::new(release));
    }

    pub fn on_summary(&self, observe: impl Fn(&ConversationSummary) + Send + Sync + 'static) {
        let _ = self.on_summary.set(Box::new(observe));
    }

    pub fn on_child_summary(&self, observe: impl Fn(&ConversationSummary) + Send + Sync + 'static) {
        let _ = self.on_child_summary.set(Box::new(observe));
    }

    pub fn remove(&self, owner: &str) {
        self.sessions().remove(owner);
        if let Some(release) = self.on_removed.get() {
            release(owner);
        }
        if let Some(access) = self.access.get() {
            access.push.release(owner);
        }
    }

    /// Connects Web Push: the summaries known now are its quiet baseline.
    pub fn attach_push(&self, access: Arc<AccessService>, known: Vec<ConversationSummary>) {
        access.push.seed(known, self.project_names.clone());
        let _ = self.access.set(access);
    }

    pub fn project_named(&self, id: &str, name: &str) {
        self.project_names.set(id, name);
    }

    pub fn report_presence(&self, owner: &str, presence: AccessPresenceReportParams) {
        if let Some(access) = self.access.get() {
            access.push.report_presence(owner, presence);
        }
    }

    pub fn user_stopped(&self, conversation: &str) {
        if let Some(access) = self.access.get() {
            access.push.note_user_stop(conversation);
        }
    }

    pub fn conversation_deleted(&self, conversation: &str) {
        if let Some(access) = self.access.get() {
            access.push.forget(conversation);
        }
    }

    /// The connection asked about a project: its summaries now go there.
    pub fn watch(&self, owner: Option<&str>, project: &str) {
        let Some(owner) = owner else {
            return;
        };
        if let Some(Session {
            delivery: Some(delivery),
            ..
        }) = self.sessions().get(owner)
        {
            let _ = delivery.send(Message::Watch(project.to_owned()));
        }
    }

    /// Says goodbye on every session and waits for the sockets to close.
    pub async fn shutdown(&self) {
        let senders: Vec<SessionSender> = self
            .sessions()
            .values()
            .map(|session| session.sender.clone())
            .collect();
        let closing = senders
            .iter()
            .map(|sender| sender.shutdown("Daemon shutting down"));
        futures::future::join_all(closing).await;
    }
}

impl NoticeSink for Hub {
    fn publish(&self, event_type: &str, data: Value) {
        for session in self.sessions().values() {
            if session.delivery.is_none() {
                session.sender.notify(notice(event_type, data.clone()));
            }
        }
    }

    fn publish_to(&self, connections: &[String], event_type: &str, data: Value) {
        let sessions = self.sessions();
        for session in connections.iter().filter_map(|id| sessions.get(id)) {
            session.sender.notify(notice(event_type, data.clone()));
        }
    }
}

/// The engine's changes, in its order.
pub struct Changes(pub Arc<Hub>);

impl ChangeSink for Changes {
    fn send(&self, change: Change) {
        if let Change::ConversationChanged { summary } = &change
            && let Some(observe) = self.0.on_child_summary.get()
        {
            observe(summary);
        }
        if let Change::ConversationChanged { summary } = &change
            && let Some(observe) = self.0.on_summary.get()
        {
            observe(summary);
        }
        if let Change::ConversationChanged { summary } = &change
            && let Some(access) = self.0.access.get()
        {
            access.push.observe(summary);
        }
        let change = Arc::new(change);
        for session in self.0.sessions().values() {
            if let Some(delivery) = &session.delivery {
                let _ = delivery.send(Message::Change(change.clone()));
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/hub.rs"]
mod tests;
