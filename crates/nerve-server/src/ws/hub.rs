//! The open sessions. Notices reach the workbench sessions; what the engine
//! changes reaches the conversation sessions.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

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

    pub fn remove(&self, owner: &str) {
        self.sessions().remove(owner);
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
        let change = Arc::new(change);
        for session in self.0.sessions().values() {
            if let Some(delivery) = &session.delivery {
                let _ = delivery.send(Message::Change(change.clone()));
            }
        }
    }
}
