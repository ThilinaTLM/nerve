//! What one `/ws/conversations` session is sent, in the order things happened.
//!
//! A stream is live once it has been caught up: everything after what the
//! subscription covered is read from storage first, and later events pass if
//! they are newer than the last one sent.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use nerve_contracts::{
    ApiError, EventEnvelope, LiveDelta, conversation_stream, parse_conversation_stream,
};
use nerve_core::{Change, Engine, Event, ToolCallChange};
use nerve_protocol::ports::StreamSource;
use nerve_protocol::server::SessionSender;
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use super::hub::{Hub, notice};
use super::previews::{Preview, Previews};

pub enum Message {
    Change(Arc<Change>),
    Watch(String),
    /// The session activated these streams.
    CatchUp(Vec<String>),
    /// A notice of the hub that keeps its place among the changes.
    Notice(String, Value),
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

async fn sleep_until(deadline: Option<tokio::time::Instant>) {
    if let Some(deadline) = deadline {
        tokio::time::sleep_until(deadline).await;
    }
}

fn unreadable(error: impl std::fmt::Display) -> ApiError {
    ApiError::internal(error.to_string())
}

/// The stored events of the conversations.
pub struct Streams {
    pub engine: Engine,
    pub bounds: Bounds,
    /// The session's delivery queue: a subscribed conversation's project is watched.
    pub watch: UnboundedSender<Message>,
}

#[async_trait]
impl StreamSource for Streams {
    async fn bounds(&self, stream: &str) -> Result<Option<u64>, ApiError> {
        let Some(id) = parse_conversation_stream(stream) else {
            return Ok(None);
        };
        let snapshot = self
            .engine
            .snapshot(id)
            .await
            .inspect_err(|error| self.engine.report_failure(id, "stream.projection", error))
            .map_err(unreadable)?;
        let _ = self
            .watch
            .send(Message::Watch(snapshot.conversation.project_id));
        let latest = snapshot.last_sequence;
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
            .inspect_err(|error| self.engine.report_failure(id, "stream.projection", error))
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
    hub: Arc<Hub>,
    session: SessionSender,
    bounds: Bounds,
    /// The last sequence sent on each caught-up stream.
    sent: HashMap<String, u64>,
    projects: HashSet<String>,
    /// The project of each conversation seen, to name it in a deletion.
    owners: HashMap<String, String>,
    summaries: HashMap<String, String>,
    previews: Previews,
}

pub async fn deliver(
    engine: Engine,
    hub: Arc<Hub>,
    session: SessionSender,
    bounds: Bounds,
    mut messages: UnboundedReceiver<Message>,
) {
    let mut delivery = Delivery {
        engine,
        hub,
        session,
        bounds,
        sent: HashMap::new(),
        projects: HashSet::new(),
        owners: HashMap::new(),
        summaries: HashMap::new(),
        previews: Previews::default(),
    };
    delivery.load_owners().await;
    let closed = delivery.session.clone();
    let closed = closed.closed();
    tokio::pin!(closed);
    loop {
        let due = delivery.previews.deadline();
        let message = tokio::select! {
            () = &mut closed => return,
            message = messages.recv() => message,
            () = sleep_until(due), if due.is_some() => {
                let previews = delivery.previews.due();
                delivery.send_previews(previews).await;
                continue;
            }
        };
        match message {
            None => return,
            Some(Message::Watch(project)) => {
                delivery.projects.insert(project);
            }
            Some(Message::CatchUp(streams)) => delivery.catch_up(streams).await,
            Some(Message::Change(change)) => delivery.change(&change).await,
            Some(Message::Notice(event_type, data)) => delivery.notify(&event_type, data),
        }
    }
}

impl Delivery {
    fn notify(&self, event_type: &str, data: Value) {
        self.session.notify(notice(event_type, data));
    }

    /// The project of every conversation there is: a deletion notice needs it
    /// after the row is gone.
    async fn load_owners(&mut self) {
        let Ok(projects) = self.engine.list_projects().await else {
            return;
        };
        for project in projects {
            let rows = self.engine.list_conversations(&project.id, None).await;
            for row in rows.unwrap_or_default() {
                self.owners.insert(row.id, row.project_id);
            }
        }
    }

    async fn catch_up(&mut self, streams: Vec<String>) {
        self.sent.retain(|stream, _| streams.contains(stream));
        for stream in streams {
            let Some(id) = parse_conversation_stream(&stream) else {
                continue;
            };
            let sequence = self
                .bounds
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&stream)
                .copied()
                .unwrap_or_default();
            if let Err(error) = self.replay(id, &stream, sequence).await {
                self.engine.report_failure(id, "stream.projection", &error);
                tracing::warn!(%error, stream, "Conversation stream unavailable");
                self.previews.invalidate(id, true, false);
                self.sent.remove(&stream);
                self.session.remove_stream(stream);
            }
        }
    }

    /// Sends what was appended after `sequence`, then the running compaction.
    async fn replay(
        &mut self,
        id: &str,
        stream: &str,
        mut sequence: u64,
    ) -> Result<(), nerve_core::Error> {
        loop {
            let page = self.engine.events_since(id, sequence).await?;
            let Some(last) = page.last() else {
                break;
            };
            sequence = last.sequence;
            for event in page {
                match envelope(event) {
                    Ok(event) => self.session.publish(stream.to_owned(), event),
                    Err(error) => tracing::warn!(%error, "cannot send an event"),
                }
            }
        }
        self.sent.insert(stream.to_owned(), sequence);
        if let Some(compaction) = self.engine.snapshot(id).await?.compaction {
            self.notify(
                "conversation.compaction",
                json!({ "conversationId": id, "compaction": compaction }),
            );
        }
        Ok(())
    }

    /// Sends previews and waits for them to be written: events would otherwise
    /// overtake them.
    async fn send_previews(&self, previews: Vec<Preview>) {
        let mut sent = false;
        for preview in previews {
            if self.is_live(&preview.conversation_id) {
                let data = json!({
                    "conversationId": preview.conversation_id,
                    "delta": preview.delta,
                });
                self.notify("conversation.live", data);
                sent = true;
            }
        }
        if sent {
            self.session.flush().await;
        }
    }

    /// What an appended event says about the previews of its conversation.
    async fn settle_previews(&mut self, conversation_id: &str, event: &Event) {
        let active = self.is_live(conversation_id);
        let event = serde_json::to_value(event).unwrap_or_default();
        match event["type"].as_str() {
            Some("assistant_message") => {
                let turn = event["turnId"].as_str();
                let last = self.previews.answered(conversation_id, turn, active);
                self.send_previews(last).await;
            }
            Some("system_event") if event["payload"]["subtype"] == "execution_state" => {
                match event["payload"]["transition"].as_str() {
                    Some("retrying" | "started") => {
                        self.previews.invalidate(conversation_id, false, active);
                    }
                    Some("completed" | "cancelled" | "failed" | "interrupted") => {
                        self.previews.invalidate(conversation_id, true, active);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Sends a state notice and waits until it is written: the session would
    /// otherwise replace it with the next one of its scope, also when the two
    /// were apart in the engine.
    async fn notify_state(&self, event_type: &str, data: Value) {
        self.notify(event_type, data);
        self.session.flush().await;
    }

    async fn change(&mut self, change: &Change) {
        match change {
            Change::EventAppended {
                conversation_id,
                event,
            } => {
                self.settle_previews(conversation_id, event).await;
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
                let mut summary = summary.clone();
                self.hub.cached_summary(&mut summary);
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
                self.previews.invalidate(conversation_id, false, false);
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
                    self.notify_state(
                        "conversation.compaction",
                        json!({ "conversationId": conversation_id, "compaction": compaction }),
                    )
                    .await;
                }
            }
            Change::HeadChanged {
                conversation_id,
                head_event_id,
            } => {
                // Another branch: nothing of the turn being written belongs here.
                let active = self.is_live(conversation_id);
                self.previews.invalidate(conversation_id, true, active);
                self.notify_state(
                    "conversation.head",
                    json!({ "conversationId": conversation_id, "headEventId": head_event_id }),
                )
                .await;
            }
            Change::ConfigChanged {
                conversation_id,
                config,
            } => {
                let mut config = config.clone();
                self.hub.cached_config(&mut config);
                self.notify_state(
                    "conversation.config",
                    json!({ "conversationId": conversation_id, "config": config }),
                )
                .await;
            }
            Change::ToolCallChanged {
                conversation_id,
                tool_call,
            } => {
                let tool_call = match tool_call {
                    ToolCallChange::Updated(call) => json!(call),
                    ToolCallChange::Removed { id } => json!({ "id": id, "removed": true }),
                };
                self.notify_state(
                    "conversation.toolCall",
                    json!({ "conversationId": conversation_id, "toolCall": tool_call }),
                )
                .await;
            }
            Change::QueueChanged {
                conversation_id,
                queue,
            } => {
                self.notify_state(
                    "conversation.queue",
                    json!({ "conversationId": conversation_id, "queue": queue }),
                )
                .await;
            }
            Change::AsyncBashChanged {
                conversation_id,
                async_bash,
            } => {
                self.notify_state(
                    "conversation.asyncBash",
                    json!({ "conversationId": conversation_id, "asyncBash": async_bash }),
                )
                .await;
            }
            Change::Live {
                conversation_id,
                delta,
            } => {
                if !self.is_live(conversation_id) {
                    return;
                }
                let data = json!({ "conversationId": conversation_id, "delta": delta });
                match delta {
                    LiveDelta::ToolCallArguments { .. } => {
                        let kept = self.previews.snapshot(conversation_id, delta.clone());
                        if kept.is_err() {
                            self.session.close(1013, "resync_required");
                        }
                        // The first of an interval goes out at once, before what is queued.
                        let due = self.previews.deadline();
                        if due.is_some_and(|due| due <= tokio::time::Instant::now()) {
                            let previews = self.previews.due();
                            self.send_previews(previews).await;
                        }
                    }
                    // Reaches the client before the previews of the new attempt.
                    LiveDelta::AssistantReset { .. } => {
                        self.previews.invalidate(conversation_id, false, true);
                        self.notify("conversation.live", data);
                        self.session.flush().await;
                    }
                    _ => self.notify("conversation.live", data),
                }
            }
        }
    }

    fn is_live(&self, conversation_id: &str) -> bool {
        self.sent
            .contains_key(&conversation_stream(conversation_id))
    }
}

#[cfg(test)]
#[path = "tests/conversation.rs"]
mod tests;
