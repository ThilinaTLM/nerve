//! The open sessions. Notices reach the workbench sessions; what the engine
//! changes reaches the conversation sessions.

use crate::access::push::ProjectNames;
use crate::access::service::AccessService;
use nerve_config::agent::AgentService;
use nerve_contracts::{
    AccessPresenceReportParams, ConversationHistoryConfig, ConversationSnapshot,
    ConversationSummary,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::sync::{OnceLock, RwLock};

use nerve_contracts::NotifyEvent;
use nerve_core::{Change, ChangeSink};
use nerve_protocol::ids::{dashed_id, iso_now};
use nerve_protocol::ports::NoticeSink;
use nerve_protocol::server::SessionSender;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use super::conversation::Message;
use super::demand::Demand;

struct Session {
    sender: SessionSender,
    /// The delivery queue of a conversation session; `None` on the workbench.
    delivery: Option<UnboundedSender<Message>>,
    /// Which project notices a workbench session asked for.
    demand: Arc<Demand>,
}

type Release = dyn Fn(&str) + Send + Sync;
type Observe = dyn Fn(&ConversationSummary) + Send + Sync;

#[derive(Default)]
pub struct Hub {
    sessions: Mutex<HashMap<String, Session>>,
    /// Told about attention and presence; absent without device access.
    access: OnceLock<Arc<AccessService>>,
    /// The cached agent fields shown with conversations.
    agents: OnceLock<AgentService>,
    project_names: Arc<ProjectNameCache>,
    /// Release what a closed connection asked for.
    on_removed: OnceLock<Box<Release>>,
    /// Hears every changed conversation summary, on the database thread.
    on_summary: OnceLock<Box<Observe>>,
    /// As `on_summary`, for the completion sources.
    on_child_summary: OnceLock<Box<Observe>>,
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
        demand: Arc<Demand>,
    ) {
        let session = Session {
            sender,
            delivery,
            demand,
        };
        self.sessions().insert(owner.to_owned(), session);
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

    pub fn attach_agents(&self, agents: AgentService) {
        let _ = self.agents.set(agents);
    }

    /// Overlays the cached agent fields. A display projection only: nothing is
    /// loaded or resolved, and what is not cached stays unknown.
    fn overlay<T: Serialize + DeserializeOwned>(&self, id: &str, value: &mut T) {
        let Some(agents) = self.agents.get() else {
            return;
        };
        let (Ok(Value::Object(mut merged)), Value::Object(cached)) =
            (serde_json::to_value(&*value), agents.summary(id))
        else {
            return;
        };
        merged.extend(cached);
        if let Ok(merged) = serde_json::from_value(Value::Object(merged)) {
            *value = merged;
        }
    }

    pub fn cached_summary(&self, summary: &mut ConversationSummary) {
        let id = summary.id.clone();
        self.overlay(&id, summary);
    }

    pub fn cached_config(&self, config: &mut ConversationHistoryConfig) {
        let id = config.conversation_id.clone();
        self.overlay(&id, config);
    }

    /// Resolves a conversation's settings once, so that its cached fields are known.
    pub async fn resolve_summary(&self, id: &str) {
        if let Some(agents) = self.agents.get() {
            // Display work: a conversation that cannot be resolved stays without fields.
            let _ = agents.effective(id).await;
        }
    }

    /// A snapshot as clients see it: the conversation's own prompt and
    /// instructions, the cached fields and an explicit "no compaction".
    pub async fn cached_snapshot(&self, snapshot: &mut ConversationSnapshot) {
        snapshot.compaction.get_or_insert(None);
        if let Some(agents) = self.agents.get()
            && let Ok(Some(context)) = agents.context(&snapshot.conversation.id).await
        {
            let text = |key: &str| Some(context[key].as_str().map(str::to_owned));
            snapshot.config.system_prompt = text("systemPrompt");
            snapshot.config.instructions = text("instructions");
        }
        self.cached_config(&mut snapshot.config);
        for child in &mut snapshot.children {
            self.cached_summary(child);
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
        // Changed agent and conversation settings are news of the conversations
        // channel, in order with its other events.
        let conversations = matches!(
            event_type,
            "agentConfiguration.changed" | "conversationDefaults.changed"
        );
        for session in self.sessions().values() {
            match &session.delivery {
                Some(delivery) if conversations => {
                    let message = Message::Notice(event_type.to_owned(), data.clone());
                    let _ = delivery.send(message);
                }
                None if !conversations && session.demand.accepts(event_type, &data) => {
                    session.sender.notify(notice(event_type, data.clone()));
                }
                _ => {}
            }
        }
    }

    fn publish_to(&self, connections: &[String], event_type: &str, data: Value) {
        let sessions = self.sessions();
        for session in connections.iter().filter_map(|id| sessions.get(id)) {
            if session.demand.accepts(event_type, &data) {
                session.sender.notify(notice(event_type, data.clone()));
            }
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
