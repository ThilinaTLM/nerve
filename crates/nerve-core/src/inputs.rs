//! The input queue: acceptance with deduplication, and delivery at boundaries.

use crate::change::Change;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::event::Event;
use crate::store;
use crate::unit::Unit;
use nerve_contracts::{
    ConversationEventType, DeliveryTarget, InputSource, InputSubmitParams, InputSubmitParamsSource,
    LlmRepresentation, QueuedInput, QueuedInputContent, SystemNotice,
};
use serde_json::json;
use std::collections::BTreeSet;

/// Where the queue is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Boundary {
    Turn { execution_id: Option<String> },
    ExecutionStart { execution_id: String },
}

/// What comes next at a boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    /// Deliver the inputs accepted before `before`, or all, then ask the model.
    Step { before: Option<u64> },
    /// Run the queued compaction, then decide again.
    Compact,
}

/// The one place that orders inputs and a queued compaction. `compaction` is its place in
/// the queue, `inputs` are the rows the boundary may take. `step_due`: inputs were delivered
/// that no step has answered yet, so nothing may come between.
pub(crate) fn next(compaction: Option<u64>, inputs: &[QueuedInput], step_due: bool) -> Next {
    match compaction {
        Some(place) if !step_due && !inputs.iter().any(|row| row.acceptance_sequence < place) => {
            Next::Compact
        }
        before => Next::Step { before },
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Submitted {
    Queued(Box<QueuedInput>),
    /// A retry of an input that already is in history.
    Delivered,
}

/// A notice from the harness to a conversation.
#[derive(Debug, Clone)]
pub struct Notice {
    pub conversation_id: String,
    pub input_id: String,
    pub content: SystemNotice,
    pub wake_when_idle: bool,
}

impl Unit<'_> {
    /// Sub-agents take work from their parent only.
    fn assert_accepts_source(&mut self, conversation_id: &str, source: InputSource) -> Result<()> {
        if source == InputSource::User
            && store::conversations::parent_id(self.db, conversation_id)?.is_some()
        {
            return Err(Error::conflict("Sub-agents do not accept user input"));
        }
        Ok(())
    }

    /// `input.submit`: queue, unpause for a user, publish and wake.
    pub fn submit_input(&mut self, input: InputSubmitParams) -> Result<Submitted> {
        let submitted = self.accept_input(input)?;
        self.announce_input(&submitted)?;
        Ok(submitted)
    }

    /// Accepts without telling anyone. The caller announces it once the rest of
    /// its job is written, so that no summary shows the two halves apart.
    pub(crate) fn accept_input(&mut self, input: InputSubmitParams) -> Result<Submitted> {
        let source = match input.source {
            InputSubmitParamsSource::User => InputSource::User,
            InputSubmitParamsSource::ParentConversation => InputSource::ParentConversation,
        };
        self.assert_accepts_source(&input.conversation_id, source)?;
        let row = QueuedInput {
            input_id: input.input_id,
            conversation_id: input.conversation_id,
            acceptance_sequence: 0,
            source,
            sender_conversation_id: input.sender_conversation_id,
            content: input.text.into(),
            delivery_target: input.delivery_target.unwrap_or(DeliveryTarget::NextTurn),
            target_execution_id: input.target_execution_id.flatten(),
            wake_when_idle: input.wake_when_idle.unwrap_or(true),
            accepted_at: self.engine.now(),
        };
        let user = row.source == InputSource::User;
        let Some(row) = self.accept(row)? else {
            return Ok(Submitted::Delivered);
        };
        if user && store::conversations::require(self.db, &row.conversation_id)?.paused {
            store::conversations::modify(self.db, &row.conversation_id, |conversation| {
                conversation.paused = false;
            })?;
        }
        Ok(Submitted::Queued(Box::new(row)))
    }

    pub(crate) fn announce_input(&mut self, submitted: &Submitted) -> Result<()> {
        if let Submitted::Queued(row) = submitted {
            self.queue_changed(&row.conversation_id)?;
            self.wake_for(row)?;
        }
        Ok(())
    }

    pub fn enqueue_notice(&mut self, notice: Notice) -> Result<()> {
        let row = QueuedInput {
            input_id: notice.input_id,
            conversation_id: notice.conversation_id,
            acceptance_sequence: 0,
            source: InputSource::System,
            sender_conversation_id: None,
            content: QueuedInputContent::Variant1(notice.content),
            delivery_target: DeliveryTarget::NextTurn,
            target_execution_id: None,
            wake_when_idle: notice.wake_when_idle,
            accepted_at: self.engine.now(),
        };
        if let Some(row) = self.accept(row)? {
            self.queue_changed(&row.conversation_id)?;
            self.wake_for(&row)?;
        }
        Ok(())
    }

    pub fn cancel_input(&mut self, input_id: &str) -> Result<()> {
        if let Some(row) = store::inputs::get(self.db, input_id)? {
            store::inputs::delete(self.db, input_id)?;
            self.queue_changed(&row.conversation_id)?;
        }
        Ok(())
    }

    /// The queued row, or `None` when the id is already in history. The same id with other
    /// content fails.
    fn accept(&mut self, input: QueuedInput) -> Result<Option<QueuedInput>> {
        let reused = || Error::conflict("Input ID reused with different content");
        if let Some(queued) = store::inputs::get(self.db, &input.input_id)? {
            let same = queued.conversation_id == input.conversation_id
                && queued.source == input.source
                && queued.sender_conversation_id == input.sender_conversation_id
                && queued.content == input.content
                && queued.delivery_target == input.delivery_target
                && queued.target_execution_id == input.target_execution_id
                && queued.wake_when_idle == input.wake_when_idle;
            return if same {
                Ok(Some(queued))
            } else {
                Err(reused())
            };
        }
        if let Some(event) = store::events::find_by_input_id(self.db, &input.input_id)? {
            let matches = event.conversation_id == input.conversation_id
                && match (&event.kind, &input.content) {
                    (ConversationEventType::UserMessage, QueuedInputContent::Variant0(text)) => {
                        event.text("originalText") == Some(text)
                            && event.payload.get("source")
                                == Some(&serde_json::to_value(input.source)?)
                            && event.text("senderConversationId")
                                == input.sender_conversation_id.as_deref()
                    }
                    (ConversationEventType::SystemEvent, content) => {
                        input.source == InputSource::System
                            && event.payload == serde_json::to_value(content)?
                    }
                    _ => false,
                };
            return if matches { Ok(None) } else { Err(reused()) };
        }
        store::inputs::insert(self.db, input).map(Some)
    }

    /// The queued rows that this boundary may take.
    fn eligible(
        &mut self,
        conversation_id: &str,
        boundary: &Boundary,
        before_sequence: Option<u64>,
    ) -> Result<Vec<QueuedInput>> {
        let queued = store::inputs::list(self.db, conversation_id)?;
        if queued.is_empty() {
            return Ok(queued);
        }
        let mut execution: Option<String> = None;
        let mut finished = BTreeSet::new();
        // Reading the history is slow, and only rows that name an execution depend on it.
        let history = if queued
            .iter()
            .all(|row| row.delivery_target == DeliveryTarget::NextTurn)
        {
            Vec::new()
        } else {
            store::events::since(self.db, conversation_id, 0)?
        };
        for event in history {
            match event.execution_state() {
                Some(("started", id)) => execution = Some(id.to_owned()),
                Some(("completed" | "failed" | "cancelled" | "interrupted", id)) => {
                    finished.insert(id.to_owned());
                    if execution.as_deref() == Some(id) {
                        execution = None;
                    }
                }
                _ => {}
            }
        }
        let start = matches!(boundary, Boundary::ExecutionStart { .. });
        match boundary {
            Boundary::Turn {
                execution_id: Some(id),
            } => execution = Some(id.clone()),
            Boundary::ExecutionStart { execution_id } => execution = Some(execution_id.clone()),
            Boundary::Turn { execution_id: None } => {}
        }
        Ok(queued
            .into_iter()
            .filter(|row| {
                before_sequence.is_none_or(|limit| row.acceptance_sequence < limit)
                    && match row.delivery_target {
                        DeliveryTarget::NextTurn => true,
                        DeliveryTarget::SpecificExecution => {
                            row.target_execution_id.is_some()
                                && row.target_execution_id == execution
                        }
                        DeliveryTarget::NextExecution => {
                            start
                                && row
                                    .target_execution_id
                                    .as_ref()
                                    .is_none_or(|target| finished.contains(target))
                        }
                    }
            })
            .collect())
    }

    /// Decides what comes next at `boundary`, and delivers the inputs of a step.
    pub(crate) fn take_next(
        &mut self,
        conversation_id: &str,
        boundary: &Boundary,
        step_due: bool,
    ) -> Result<Next> {
        let inputs = self.eligible(conversation_id, boundary, None)?;
        let next = next(
            self.engine.compaction_place(conversation_id),
            &inputs,
            step_due,
        );
        if let Next::Step { before } = next {
            self.deliver(conversation_id, boundary, before)?;
        }
        Ok(next)
    }

    /// Whether a queued compaction comes before any input that would start a run. A paused
    /// conversation takes no input, and held inputs start nothing.
    pub(crate) fn compaction_leads(&mut self, conversation_id: &str, paused: bool) -> Result<bool> {
        let place = self.engine.compaction_place(conversation_id);
        if place.is_none() {
            return Ok(false);
        }
        let mut inputs = Vec::new();
        if !paused {
            let start = Boundary::ExecutionStart {
                execution_id: String::new(),
            };
            inputs = self.eligible(conversation_id, &start, None)?;
            inputs.retain(|row| row.wake_when_idle);
        }
        Ok(next(place, &inputs, false) == Next::Compact)
    }

    /// Moves eligible rows into history. Never splits a tool exchange.
    pub fn deliver(
        &mut self,
        conversation_id: &str,
        boundary: &Boundary,
        before_sequence: Option<u64>,
    ) -> Result<()> {
        if store::tool_calls::count(self.db, conversation_id)? != 0 {
            return Ok(());
        }
        let mut delivered: Vec<Event> = Vec::new();
        for row in self.eligible(conversation_id, boundary, before_sequence)? {
            let event = match &row.content {
                QueuedInputContent::Variant0(text) if row.source != InputSource::System => self
                    .append_event(
                        conversation_id,
                        ConversationEventType::UserMessage,
                        LlmRepresentation::User,
                        None,
                        Some(row.input_id.clone()),
                        json!({
                            "text": text,
                            "originalText": text,
                            "acceptedAt": row.accepted_at,
                            "source": row.source,
                            "senderConversationId": row.sender_conversation_id,
                        }),
                    )?,
                content => self.append_event(
                    conversation_id,
                    ConversationEventType::SystemEvent,
                    LlmRepresentation::User,
                    None,
                    Some(row.input_id.clone()),
                    serde_json::to_value(content)?,
                )?,
            };
            if let QueuedInputContent::Variant1(SystemNotice::TaskResult { asset_ids, .. }) =
                &row.content
            {
                store::assets::link_to_event(self.db, conversation_id, asset_ids, &event.id)?;
            }
            store::inputs::delete(self.db, &row.input_id)?;
            delivered.push(event);
        }
        let any = !delivered.is_empty();
        for event in delivered {
            self.emit(Change::EventAppended {
                conversation_id: conversation_id.to_owned(),
                event,
            })?;
        }
        if any {
            self.queue_changed(conversation_id)?;
        }
        Ok(())
    }

    pub fn has_deliverable(&mut self, conversation_id: &str, boundary: &Boundary) -> Result<bool> {
        Ok(store::tool_calls::count(self.db, conversation_id)? == 0
            && !self.eligible(conversation_id, boundary, None)?.is_empty())
    }

    fn wake_for(&mut self, row: &QueuedInput) -> Result<()> {
        if row.wake_when_idle
            && !store::conversations::require(self.db, &row.conversation_id)?.paused
        {
            self.wake(&row.conversation_id)?;
        }
        Ok(())
    }

    fn queue_changed(&mut self, conversation_id: &str) -> Result<()> {
        let queue = store::inputs::list(self.db, conversation_id)?;
        self.publish(Change::QueueChanged {
            conversation_id: conversation_id.to_owned(),
            queue,
        });
        self.publish_summary(conversation_id);
        Ok(())
    }
}

impl Engine {
    /// A notice from outside the engine, such as the end of a launch.
    pub async fn deliver_notice(&self, notice: Notice) -> Result<()> {
        self.unit(move |unit| unit.enqueue_notice(notice)).await
    }

    pub async fn submit_input(&self, input: InputSubmitParams) -> Result<Submitted> {
        if self.is_creating(&input.conversation_id) {
            return Err(Error::conflict(
                "Conversation configuration is still being initialized",
            ));
        }
        self.unit(move |unit| unit.submit_input(input)).await
    }

    pub async fn cancel_input(&self, input_id: &str) -> Result<()> {
        let input_id = input_id.to_owned();
        self.unit(move |unit| unit.cancel_input(&input_id)).await
    }
}

#[cfg(test)]
#[path = "tests/inputs.rs"]
mod tests;
