//! Execution state and the conversation status derived from it.

use crate::change::Change;
use crate::error::Result;
use crate::store;
use crate::store::events::NewEvent;
use crate::unit::Unit;
use crate::event::Event;
use nerve_contracts::{
    ConversationEventType, ConversationStatus, LlmRepresentation, ToolCallState,
};
use serde_json::{Map, Value};

/// The execution an `execution_state` event leaves open, if it is one.
pub(crate) fn open_execution_of(event: Option<&Event>) -> Option<&str> {
    let (transition, execution) = event?.execution_state()?;
    matches!(transition, "started" | "waiting" | "retrying").then_some(execution)
}

impl Unit<'_> {
    pub fn open_execution_id(&mut self, conversation_id: &str) -> Result<Option<String>> {
        let latest = store::events::latest_execution(self.db, conversation_id)?;
        Ok(open_execution_of(latest.as_ref()).map(str::to_owned))
    }

    /// Derives the stored status. A damaged conversation is reported and left alone.
    pub fn refresh(&mut self, conversation_id: &str, publish: bool) -> bool {
        match self.refresh_status(conversation_id, publish) {
            Ok(()) => true,
            Err(error) => {
                self.report_failure(conversation_id, "status.refresh", &error);
                false
            }
        }
    }

    fn refresh_status(&mut self, id: &str, publish: bool) -> Result<()> {
        let Some(mut conversation) = store::conversations::get(self.db, id)? else {
            return Ok(());
        };
        let last = store::events::latest_execution(self.db, id)?;
        let rows = store::tool_calls::list(self.db, id)?;
        let waiting = rows.iter().any(|row| {
            matches!(
                row.state,
                ToolCallState::AwaitingApproval | ToolCallState::AwaitingInput
            )
        });
        let mut status = ConversationStatus::Idle;
        if waiting {
            status = ConversationStatus::Waiting;
        } else if open_execution_of(last.as_ref()).is_some()
            || !rows.is_empty()
            || self.processing(id)
        {
            status = ConversationStatus::Running;
        } else if let Some(last) = &last
            && let Some((transition, _)) = last.execution_state()
            && conversation
                .status_cleared_at
                .as_ref()
                .is_none_or(|cleared| last.created_at > *cleared)
        {
            match transition {
                "failed" => status = ConversationStatus::Failed,
                "interrupted" => status = ConversationStatus::Interrupted,
                _ => {}
            }
        }
        let sequence = store::events::last_sequence(self.db, id)?;
        if status == conversation.status && sequence == conversation.status_event_sequence {
            return Ok(());
        }
        conversation.status = status;
        conversation.status_event_sequence = sequence;
        store::conversations::update(self.db, &conversation)?;
        if publish {
            self.publish_summary(id);
        }
        Ok(())
    }

    pub fn append_event(
        &mut self,
        conversation_id: &str,
        kind: ConversationEventType,
        llm: LlmRepresentation,
        turn_id: Option<String>,
        input_id: Option<String>,
        payload: Value,
    ) -> Result<Event> {
        store::events::append(
            self.db,
            NewEvent {
                id: self.engine.new_id("evt"),
                conversation_id: conversation_id.to_owned(),
                previous_event_id: None,
                kind,
                llm_representation: llm,
                turn_id,
                input_id,
                payload,
                created_at: self.engine.now(),
            },
        )
    }

    /// Starts an execution; its id is the event's.
    pub fn start_execution(&mut self, conversation_id: &str) -> Result<String> {
        Ok(self
            .write_execution(conversation_id, "started", None, Value::Null)?
            .id)
    }

    /// Records a transition of an open execution with its details (`retry`, `waiting`,
    /// `failure`). A terminal one tells the parent in the same job.
    pub fn transition(
        &mut self,
        conversation_id: &str,
        transition: &str,
        execution_id: &str,
        details: Value,
    ) -> Result<Event> {
        self.write_execution(conversation_id, transition, Some(execution_id), details)
    }

    fn write_execution(
        &mut self,
        conversation_id: &str,
        transition: &str,
        execution_id: Option<&str>,
        details: Value,
    ) -> Result<Event> {
        let mut payload = Map::new();
        payload.insert("subtype".into(), "execution_state".into());
        payload.insert("transition".into(), transition.into());
        if let Some(execution_id) = execution_id {
            payload.insert("executionId".into(), execution_id.into());
        }
        if let Value::Object(details) = details {
            payload.extend(details);
        }
        let event = self.append_event(
            conversation_id,
            ConversationEventType::SystemEvent,
            LlmRepresentation::None,
            None,
            None,
            payload.into(),
        )?;
        // A terminal report may queue a wake input for the parent: update the status
        // silently first and publish once the report is queued.
        self.refresh(conversation_id, false);
        if matches!(
            transition,
            "completed" | "failed" | "cancelled" | "interrupted"
        ) {
            self.end_live_output(conversation_id);
            let execution = execution_id.unwrap_or(&event.id).to_owned();
            self.execution_finished(conversation_id, &execution, transition)?;
        }
        self.publish_summary(conversation_id);
        self.publish(Change::EventAppended {
            conversation_id: conversation_id.to_owned(),
            event: event.clone(),
        });
        Ok(event)
    }
}
