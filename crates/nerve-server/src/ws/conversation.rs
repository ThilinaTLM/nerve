//! What one `/ws/conversations` session is sent, in the order things happened.
//!
//! A stream is live once it has been caught up: everything after what the
//! subscription covered is read from storage first, and later events pass if
//! they are newer than the last one sent.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use nerve_contracts::{ApiError, EventEnvelope, conversation_stream, parse_conversation_stream};
use nerve_core::{Change, Engine, Event, ToolCallChange};
use nerve_protocol::ports::StreamSource;
use nerve_protocol::server::SessionSender;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

use super::hub::notice;

pub enum Message {
    Change(Arc<Change>),
    Watch(String),
    /// The session activated these streams.
    CatchUp(Vec<String>),
}

/// The latest sequence the session was told per stream, when it subscribed.
pub type Bounds = Arc<Mutex<HashMap<String, u64>>>;

fn envelope(event: Event) -> Result<EventEnvelope, ApiError> {
    let event = event.transferred();
    Ok(EventEnvelope {
        seq: event.sequence,
        id: event.id.clone(),
        ts: event.created_at.clone(),
        type_: "conversation.event".to_owned(),
        data: serde_json::to_value(&event)
            .map_err(|error| ApiError::internal(error.to_string()))?,
    })
}

fn unreadable(error: impl std::fmt::Display) -> ApiError {
    ApiError::internal(error.to_string())
}

/// The stored events of the conversations.
pub struct Streams {
    pub engine: Engine,
    pub bounds: Bounds,
}

#[async_trait]
impl StreamSource for Streams {
    async fn bounds(&self, stream: &str) -> Result<Option<u64>, ApiError> {
        let Some(id) = parse_conversation_stream(stream) else {
            return Ok(None);
        };
        let latest = self
            .engine
            .snapshot(id)
            .await
            .map_err(unreadable)?
            .last_sequence;
        self.bounds
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(stream.to_owned(), latest);
        Ok(Some(latest))
    }

    async fn read(
        &self,
        stream: &str,
        after_seq: u64,
        max_events: u64,
    ) -> Result<Vec<EventEnvelope>, ApiError> {
        let id = parse_conversation_stream(stream).unwrap_or_default();
        let events = self
            .engine
            .events_since(id, after_seq)
            .await
            .map_err(unreadable)?;
        events
            .into_iter()
            .take(max_events as usize)
            .map(envelope)
            .collect()
    }
}

struct Delivery {
    engine: Engine,
    session: SessionSender,
    bounds: Bounds,
    /// The last sequence sent on each caught-up stream.
    sent: HashMap<String, u64>,
    projects: HashSet<String>,
    /// The project of each conversation seen, to name it in a deletion.
    owners: HashMap<String, String>,
    summaries: HashMap<String, String>,
}

pub async fn deliver(
    engine: Engine,
    session: SessionSender,
    bounds: Bounds,
    mut messages: UnboundedReceiver<Message>,
) {
    let mut delivery = Delivery {
        engine,
        session,
        bounds,
        sent: HashMap::new(),
        projects: HashSet::new(),
        owners: HashMap::new(),
        summaries: HashMap::new(),
    };
    let closed = delivery.session.clone();
    let closed = closed.closed();
    tokio::pin!(closed);
    loop {
        let message = tokio::select! {
            () = &mut closed => return,
            message = messages.recv() => message,
        };
        match message {
            None => return,
            Some(Message::Watch(project)) => {
                delivery.projects.insert(project);
            }
            Some(Message::CatchUp(streams)) => delivery.catch_up(streams).await,
            Some(Message::Change(change)) => delivery.change(&change),
        }
    }
}

impl Delivery {
    fn notify(&self, event_type: &str, data: Value) {
        self.session.notify(notice(event_type, data));
    }

    async fn catch_up(&mut self, streams: Vec<String>) {
        self.sent.retain(|stream, _| streams.contains(stream));
        for stream in streams {
            let Some(id) = parse_conversation_stream(&stream) else {
                continue;
            };
            let mut sequence = self
                .bounds
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&stream)
                .copied()
                .unwrap_or_default();
            loop {
                let page = match self.engine.events_since(id, sequence).await {
                    Ok(page) => page,
                    Err(error) => {
                        tracing::warn!(%error, "cannot catch up a conversation stream");
                        break;
                    }
                };
                let Some(last) = page.last() else {
                    break;
                };
                sequence = last.sequence;
                for event in page {
                    match envelope(event) {
                        Ok(event) => self.session.publish(stream.clone(), event),
                        Err(error) => tracing::warn!(%error, "cannot send an event"),
                    }
                }
            }
            self.sent.insert(stream, sequence);
        }
    }

    fn change(&mut self, change: &Change) {
        match change {
            Change::EventAppended {
                conversation_id,
                event,
            } => {
                let stream = conversation_stream(conversation_id);
                let Some(sent) = self.sent.get_mut(&stream) else {
                    return;
                };
                if event.sequence <= *sent {
                    return;
                }
                *sent = event.sequence;
                match envelope(event.clone()) {
                    Ok(event) => self.session.publish(stream, event),
                    Err(error) => tracing::warn!(%error, "cannot send an event"),
                }
            }
            Change::ConversationChanged { summary } => {
                self.owners
                    .insert(summary.id.clone(), summary.project_id.clone());
                if !self.projects.contains(&summary.project_id) {
                    return;
                }
                // Unchanged summaries are republished often and cost the client.
                let serialized = json!(summary).to_string();
                if self.summaries.get(&summary.id) == Some(&serialized) {
                    return;
                }
                self.summaries.insert(summary.id.clone(), serialized);
                self.notify(
                    "conversation.changed",
                    json!({ "projectId": summary.project_id, "summary": summary }),
                );
            }
            Change::ConversationDeleted { conversation_id } => {
                let project = self.owners.remove(conversation_id);
                self.summaries.remove(conversation_id);
                let stream = conversation_stream(conversation_id);
                self.sent.remove(&stream);
                self.session.remove_stream(stream);
                if let Some(project) = project.filter(|p| self.projects.contains(p)) {
                    self.notify(
                        "conversation.deleted",
                        json!({ "projectId": project, "conversationId": conversation_id }),
                    );
                }
            }
            Change::CompactionChanged {
                conversation_id,
                compaction,
            } => {
                if self.is_live(conversation_id) {
                    self.notify(
                        "conversation.compaction",
                        json!({ "conversationId": conversation_id, "compaction": compaction }),
                    );
                }
            }
            Change::HeadChanged {
                conversation_id,
                head_event_id,
            } => self.notify(
                "conversation.head",
                json!({ "conversationId": conversation_id, "headEventId": head_event_id }),
            ),
            Change::ConfigChanged {
                conversation_id,
                config,
            } => self.notify(
                "conversation.config",
                json!({ "conversationId": conversation_id, "config": config }),
            ),
            Change::ToolCallChanged {
                conversation_id,
                tool_call,
            } => {
                let tool_call = match tool_call {
                    ToolCallChange::Updated(call) => json!(call),
                    ToolCallChange::Removed { id } => json!({ "id": id, "removed": true }),
                };
                self.notify(
                    "conversation.toolCall",
                    json!({ "conversationId": conversation_id, "toolCall": tool_call }),
                );
            }
            Change::QueueChanged {
                conversation_id,
                queue,
            } => self.notify(
                "conversation.queue",
                json!({ "conversationId": conversation_id, "queue": queue }),
            ),
            Change::AsyncBashChanged {
                conversation_id,
                async_bash,
            } => self.notify(
                "conversation.asyncBash",
                json!({ "conversationId": conversation_id, "asyncBash": async_bash }),
            ),
            Change::Live {
                conversation_id,
                delta,
            } => {
                if self.is_live(conversation_id) {
                    self.notify(
                        "conversation.live",
                        json!({ "conversationId": conversation_id, "delta": delta }),
                    );
                }
            }
        }
    }

    fn is_live(&self, conversation_id: &str) -> bool {
        self.sent
            .contains_key(&conversation_stream(conversation_id))
    }
}
