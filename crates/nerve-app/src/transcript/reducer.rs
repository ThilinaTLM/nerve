//! Events and live deltas → rows. Every method updates only the rows it
//! touches and records the matching [`RowChange`]s in `pending`.

use std::collections::HashSet;
use std::rc::Rc;

use nerve_client::contracts::{
    ConversationEvent, ConversationEventAssistantMessagePayload as AssistantPayload,
    ConversationEventAssistantMessagePayloadContentItem as Block,
    ConversationEventAssistantMessagePayloadStopReason as StopReason,
    ConversationEventToolCallResponsePayload as ResponsePayload,
    ConversationEventToolCallResponsePayloadOrigin as ResponseOrigin, LiveDelta, ToolCall,
    ToolCallState,
};
use serde_json::{Map, Value};

use super::rows::{
    LiveOutput, PreviewOverflow, Row, RowChange, RowKey, RowKind, ToolKey, ToolRow, ToolStatus,
    ToolSupervision,
};
use super::{
    Anchor, ContextTokens, Draft, Transcript, outcome_status, outcome_unknown, state_status,
};

/// A row before it has a version.
pub(super) type NewRow = (RowKey, RowKind);

/// The event's id and the event it follows.
pub(super) fn position(event: &ConversationEvent) -> (String, Option<String>) {
    let (id, previous, _, _) = meta(event);
    (id, previous)
}

/// Id, previous event id, turn id and creation time.
pub(super) fn meta(event: &ConversationEvent) -> (String, Option<String>, Option<String>, String) {
    match event {
        ConversationEvent::UserMessage {
            id,
            previous_event_id,
            turn_id,
            created_at,
            ..
        }
        | ConversationEvent::AssistantMessage {
            id,
            previous_event_id,
            turn_id,
            created_at,
            ..
        }
        | ConversationEvent::SystemEvent {
            id,
            previous_event_id,
            turn_id,
            created_at,
            ..
        }
        | ConversationEvent::Compaction {
            id,
            previous_event_id,
            turn_id,
            created_at,
            ..
        }
        | ConversationEvent::ToolCallResponse {
            id,
            previous_event_id,
            turn_id,
            created_at,
            ..
        } => (
            id.clone(),
            previous_event_id.clone(),
            turn_id.clone(),
            created_at.clone(),
        ),
    }
}

/// The cursor of the page after `page` (newest first), or `None` when it
/// reaches the start. Its length does not tell: the server also cuts pages by
/// size.
pub fn older_than(page: &[ConversationEvent]) -> Option<String> {
    let (id, previous) = position(page.last()?);
    previous.map(|_| id)
}

impl Transcript {
    /// Applies a stored event. `live` is false while loading history, when
    /// there are no drafts to replace.
    pub(super) fn ingest(&mut self, event: ConversationEvent, live: bool) {
        let (id, mut previous, turn, created_at) = meta(&event);
        while let Some(hidden) = previous.as_ref().and_then(|p| self.cache_warms.get(p)) {
            previous = hidden.clone();
        }
        if is_cache_warm(&event) {
            self.cache_warms.insert(id.clone(), previous.clone());
        }
        let anchor = Anchor {
            event_id: id.clone(),
            previous_event_id: previous,
        };
        self.track_event(&event);
        let rows = match &event {
            ConversationEvent::UserMessage {
                payload, input_id, ..
            } => self.user_rows(&id, input_id.as_deref(), &payload.original_text),
            ConversationEvent::AssistantMessage { payload, .. } => {
                if live && let Some(turn) = &turn {
                    // The stored message replaces the turn's drafts, tool calls
                    // included (their status then comes from tool states and
                    // responses).
                    self.drafts.retain(|(t, _), _| t != turn);
                    self.settled_turns.insert(turn.clone());
                }
                self.context = Some(ContextTokens {
                    tokens: (payload.usage.input
                        + payload.usage.cache_read
                        + payload.usage.cache_write) as u64,
                    provider: payload.provider.clone(),
                    model_id: payload.model.clone(),
                });
                let rows = self.assistant_rows(&id, turn.as_deref(), payload);
                if payload.stop_reason == StopReason::Error {
                    self.failure_rows(&id, turn.as_deref(), payload, rows)
                } else {
                    rows
                }
            }
            ConversationEvent::SystemEvent { .. } => self.system_rows(&id, &event),
            ConversationEvent::Compaction { payload, .. } => {
                self.context = None;
                self.compaction_rows(
                    &id,
                    &payload.summary,
                    payload.tokens_before,
                    payload.details.as_ref(),
                )
            }
            ConversationEvent::ToolCallResponse { payload, .. } => {
                self.anchors
                    .insert(RowKey::Tool(response_key(payload)), anchor);
                self.apply_response(&created_at, payload);
                return;
            }
        };
        for (key, _) in &rows {
            self.anchors.insert(key.clone(), anchor.clone());
        }
        self.append_stored(rows);
    }

    /// Adds stored rows after the last stored one, ahead of the drafts.
    fn append_stored(&mut self, rows: Vec<NewRow>) {
        let added = rows.len();
        let added_keys: Vec<RowKey> = rows.iter().map(|(key, _)| key.clone()).collect();
        let mut tail = rows;
        // A tail row whose stored row arrives now (a delivered prompt, a
        // finished compaction) becomes that row, in place.
        tail.extend(
            self.tail_rows()
                .into_iter()
                .filter(|(key, _)| !added_keys.contains(key)),
        );
        self.reconcile_tail(self.stored_len, tail);
        self.stored_len += added;
    }

    /// Rebuilds the draft rows from the drafts and applies the difference.
    pub(super) fn reconcile_drafts(&mut self) {
        let tail = self.tail_rows();
        self.reconcile_tail(self.stored_len, tail);
    }

    /// Makes the rows from `from` on equal `tail`: rows with the same key in
    /// the same place are updated in place (keeping their measured height),
    /// and the rest is spliced.
    fn reconcile_tail(&mut self, from: usize, tail: Vec<NewRow>) {
        let old_len = self.rows.len();
        let mut common = 0;
        while common < tail.len()
            && from + common < old_len
            && self.rows[from + common].key == tail[common].0
        {
            common += 1;
        }
        let mut tail = tail.into_iter();
        for (offset, (key, kind)) in tail.by_ref().take(common).enumerate() {
            let ix = from + offset;
            if self.rows[ix].kind != kind {
                self.clock += 1;
                self.rows[ix] = Rc::new(Row {
                    key,
                    version: self.clock,
                    kind,
                });
                self.pending.push(RowChange::Updated(ix));
            }
        }
        let rest: Vec<NewRow> = tail.collect();
        let range = from + common..old_len;
        if range.is_empty() && rest.is_empty() {
            return;
        }
        for row in &self.rows[range.clone()] {
            self.index.remove(&row.key);
        }
        let count = rest.len();
        let new_rows = rest.into_iter().map(|(key, kind)| {
            self.clock += 1;
            Rc::new(Row {
                key,
                version: self.clock,
                kind,
            })
        });
        let new_rows: Vec<Rc<Row>> = new_rows.collect();
        self.rows.splice(range.clone(), new_rows);
        // Rows after the splice moved.
        for (ix, row) in self.rows.iter().enumerate().skip(range.start) {
            self.index.insert(row.key.clone(), ix);
        }
        self.pending.push(RowChange::Splice { range, count });
    }

    /// The rows for the live blocks.
    pub(super) fn draft_rows(&self) -> Vec<NewRow> {
        let mut out: Vec<NewRow> = Vec::new();
        let mut group: Option<(RowKey, String, Vec<String>)> = None;
        let flush = |group: &mut Option<(RowKey, String, Vec<String>)>, out: &mut Vec<NewRow>| {
            if let Some((key, _, parts)) = group.take() {
                out.push((
                    key,
                    RowKind::ThinkingGroup {
                        parts,
                        streaming: true,
                        redacted: false,
                    },
                ));
            }
        };
        for ((turn, index), draft) in &self.drafts {
            let key = RowKey::Block {
                turn_id: turn.clone(),
                index: *index as u32,
            };
            match draft {
                Draft::Text(text) if !text.is_empty() => {
                    flush(&mut group, &mut out);
                    out.push((
                        key,
                        RowKind::Text {
                            text: text.clone(),
                            streaming: true,
                        },
                    ));
                }
                Draft::Thinking(text) if !text.is_empty() => match &mut group {
                    Some((_, group_turn, parts)) if group_turn == turn => parts.push(text.clone()),
                    _ => {
                        flush(&mut group, &mut out);
                        group = Some((key, turn.clone(), vec![text.clone()]));
                    }
                },
                Draft::Tool {
                    provider_call_id,
                    name,
                    args,
                } => {
                    flush(&mut group, &mut out);
                    let tool_key = ToolKey::Provider(provider_call_id.clone());
                    let arguments =
                        serde_json::from_str::<Map<String, Value>>(args).unwrap_or_default();
                    let row = self.tool_row(tool_key.clone(), name, arguments, Some(args.clone()));
                    out.push((RowKey::Tool(tool_key), RowKind::Tool(Box::new(row))));
                }
                _ => {}
            }
        }
        flush(&mut group, &mut out);
        out
    }

    /// The rows for a stored assistant message.
    fn assistant_rows(
        &self,
        event_id: &str,
        turn: Option<&str>,
        payload: &AssistantPayload,
    ) -> Vec<NewRow> {
        let block_key = |index: usize| match turn {
            Some(turn_id) => RowKey::Block {
                turn_id: turn_id.to_string(),
                index: index as u32,
            },
            None => event_key(event_id, index as u32),
        };
        let mut out: Vec<NewRow> = Vec::new();
        let mut group: Option<(RowKey, Vec<String>, bool)> = None;
        fn flush(group: &mut Option<(RowKey, Vec<String>, bool)>, out: &mut Vec<NewRow>) {
            if let Some((key, parts, redacted)) = group.take()
                && !parts.is_empty()
            {
                out.push((
                    key,
                    RowKind::ThinkingGroup {
                        parts,
                        streaming: false,
                        redacted,
                    },
                ));
            }
        }
        for (index, block) in payload.content.iter().enumerate() {
            match block {
                Block::Text { text } if !text.trim().is_empty() => {
                    flush(&mut group, &mut out);
                    out.push((
                        block_key(index),
                        RowKind::Text {
                            text: text.clone(),
                            streaming: false,
                        },
                    ));
                }
                Block::Text { .. } => {}
                Block::Thinking { thinking, redacted } => {
                    let group = group.get_or_insert_with(|| (block_key(index), Vec::new(), false));
                    if redacted == &Some(true) {
                        group.2 = true;
                    } else if !thinking.trim().is_empty() {
                        group.1.push(thinking.clone());
                    }
                }
                Block::ToolCall {
                    id,
                    name,
                    arguments,
                    ..
                } => {
                    flush(&mut group, &mut out);
                    let key = ToolKey::Provider(id.clone());
                    if self.announced.as_ref().is_some_and(|a| !a.contains(&key)) {
                        continue;
                    }
                    let row = self.tool_row(key.clone(), name, arguments.clone(), None);
                    out.push((RowKey::Tool(key), RowKind::Tool(Box::new(row))));
                }
            }
        }
        flush(&mut group, &mut out);
        out
    }

    /// A call's row from what the daemon told us so far.
    fn tool_row(
        &self,
        key: ToolKey,
        name: &str,
        arguments: Map<String, Value>,
        partial_args: Option<String>,
    ) -> ToolRow {
        let data = self.tools.get(&key);
        let status = if partial_args.is_some() {
            ToolStatus::Drafting
        } else {
            data.and_then(|d| d.state.as_ref())
                .map(state_status)
                .unwrap_or(ToolStatus::Pending)
        };
        ToolRow {
            outcome_unknown: false,
            key,
            record_id: data.and_then(|d| d.record_id.clone()),
            name: name.to_string(),
            arguments,
            partial_args,
            status,
            args_preview: Value::Null,
            result_preview: Value::Null,
            overflow: None,
            live_output: data.map(|d| d.live.clone()).unwrap_or_default(),
            interaction: data.and_then(|d| d.interaction.clone()),
            supervising: data.is_some_and(|d| d.state == Some(ToolCallState::Supervising)),
            supervision: data.and_then(|d| d.supervision.clone()),
            started_at: data.and_then(|d| d.started_at.clone()),
            finished_at: None,
        }
    }

    /// Changes the tool row at `ix` in place.
    fn update_tool(&mut self, ix: usize, f: impl FnOnce(&mut ToolRow)) {
        self.clock += 1;
        let row = Rc::make_mut(&mut self.rows[ix]);
        let RowKind::Tool(tool) = &mut row.kind else {
            return;
        };
        f(tool);
        row.version = self.clock;
        self.pending.push(RowChange::Updated(ix));
    }

    fn tool_ix(&self, key: &ToolKey) -> Option<usize> {
        self.index.get(&RowKey::Tool(key.clone())).copied()
    }

    fn tool_status_at(&self, ix: usize) -> Option<ToolStatus> {
        match &self.rows[ix].kind {
            RowKind::Tool(tool) => Some(tool.status),
            _ => None,
        }
    }

    /// A tool response settles its call's row, or creates it for a call that
    /// has no assistant message (a user-origin call).
    fn apply_response(&mut self, created_at: &str, payload: &ResponsePayload) {
        let key = response_key(payload);
        self.record_ids
            .insert(payload.tool_call_id.clone(), key.clone());
        self.pending_live.remove(&payload.tool_call_id);
        self.tools.remove(&key);
        let projection = &payload.user_projection;
        let settle = |tool: &mut ToolRow| {
            tool.record_id = Some(payload.tool_call_id.clone());
            tool.name = payload.tool_name.clone();
            tool.arguments = payload.arguments.clone();
            tool.partial_args = None;
            tool.status = outcome_status(payload.outcome);
            tool.outcome_unknown = outcome_unknown(payload.outcome);
            tool.args_preview = projection.args_preview.clone();
            tool.result_preview = projection.result_preview.clone();
            tool.overflow = projection
                .preview_overflow
                .as_ref()
                .map(|o| PreviewOverflow {
                    hidden: o.hidden,
                    noun: o.noun.clone(),
                    direction: o.direction.and_then(|d| {
                        serde_json::to_value(d)
                            .ok()
                            .and_then(|v| v.as_str().map(str::to_string))
                    }),
                });
            tool.live_output = LiveOutput::default();
            tool.interaction = None;
            tool.supervising = false;
            if let Some(supervision) = &payload.supervision {
                tool.supervision = serde_json::to_value(supervision)
                    .ok()
                    .and_then(|v| ToolSupervision::from_value(&v));
            }
            tool.started_at = payload.started_at.clone();
            tool.finished_at = Some(created_at.to_string());
        };
        match self.tool_ix(&key) {
            Some(ix) => self.update_tool(ix, settle),
            // A model call whose assistant message is not on this path (a
            // late result from another branch) has no place: the web shows
            // a card only where the call was made.
            None if payload.origin == ResponseOrigin::Model => {}
            None => {
                let mut row = self.tool_row(key.clone(), &payload.tool_name, Map::new(), None);
                settle(&mut row);
                self.append_stored(vec![(RowKey::Tool(key), RowKind::Tool(Box::new(row)))]);
            }
        }
    }

    pub(super) fn live(&mut self, delta: LiveDelta) {
        match delta {
            LiveDelta::AssistantReset { turn_id } => {
                self.drafts.retain(|(turn, _), _| *turn != turn_id);
                self.reconcile_drafts();
            }
            LiveDelta::AssistantText {
                content_index,
                delta,
                turn_id,
            } => {
                if self.settled_turns.contains(&turn_id) {
                    return;
                }
                match self
                    .drafts
                    .entry((turn_id, content_index))
                    .or_insert_with(|| Draft::Text(String::new()))
                {
                    Draft::Text(text) => text.push_str(&delta),
                    other => *other = Draft::Text(delta),
                }
                self.reconcile_drafts();
            }
            LiveDelta::AssistantThinking {
                content_index,
                delta,
                turn_id,
            } => {
                if self.settled_turns.contains(&turn_id) {
                    return;
                }
                match self
                    .drafts
                    .entry((turn_id, content_index))
                    .or_insert_with(|| Draft::Thinking(String::new()))
                {
                    Draft::Thinking(text) => text.push_str(&delta),
                    other => *other = Draft::Thinking(delta),
                }
                self.reconcile_drafts();
            }
            LiveDelta::ToolCallArguments {
                content_index,
                name,
                partial_args_text,
                provider_call_id,
                turn_id,
            } => {
                if self.settled_turns.contains(&turn_id) {
                    return;
                }
                self.drafts.insert(
                    (turn_id, content_index),
                    Draft::Tool {
                        provider_call_id,
                        name,
                        args: partial_args_text,
                    },
                );
                self.reconcile_drafts();
            }
            LiveDelta::ExecutionActivity { activity } => self.activity = Some(activity),
            LiveDelta::ToolProgress {
                tool_call_id,
                update,
            } => self.progress(tool_call_id, update.stream.as_deref(), &update.chunk),
        }
    }

    /// Appends live tool output to its call, or buffers it until the call's
    /// daemon id is mapped to a row.
    fn progress(&mut self, tool_call_id: String, stream: Option<&str>, chunk: &str) {
        let Some(key) = self.record_ids.get(&tool_call_id).cloned() else {
            self.pending_live
                .entry(tool_call_id)
                .or_default()
                .push(stream, chunk);
            return;
        };
        let ix = self.tool_ix(&key);
        if ix
            .and_then(|ix| self.tool_status_at(ix))
            .is_some_and(ToolStatus::is_settled)
        {
            return;
        }
        let data = self.tools.entry(key).or_default();
        data.live.push(stream, chunk);
        if let Some(ix) = ix {
            let live = data.live.clone();
            self.update_tool(ix, |tool| tool.live_output = live);
        }
    }

    pub(super) fn tool_state(&mut self, call: ToolCall) {
        let key = call_key(&call);
        let ix = self.tool_ix(&key);
        if ix
            .and_then(|ix| self.tool_status_at(ix))
            .is_some_and(ToolStatus::is_settled)
        {
            return;
        }
        self.record_ids.insert(call.id.clone(), key.clone());
        let data = self.tools.entry(key).or_default();
        data.record_id = Some(call.id.clone());
        data.state = Some(call.state);
        data.interaction = call.interaction.clone();
        data.supervision = call
            .supervision
            .as_ref()
            .and_then(|s| serde_json::to_value(s).ok())
            .and_then(|v| ToolSupervision::from_value(&v));
        // An open running call started when it last changed state.
        if call.state == ToolCallState::Running && data.started_at.is_none() {
            data.started_at = Some(call.updated_at.clone());
        }
        let started_at = data.started_at.clone();
        let supervision = data.supervision.clone();
        if let Some(buffered) = self.pending_live.remove(&call.id) {
            data.live = buffered;
        }
        if let Some(ix) = ix {
            let live = data.live.clone();
            self.update_tool(ix, |tool| {
                tool.record_id = Some(call.id.clone());
                tool.interaction = call.interaction.clone();
                tool.supervising = call.state == ToolCallState::Supervising;
                tool.supervision = supervision;
                if tool.started_at.is_none() {
                    tool.started_at = started_at;
                }
                tool.live_output = live;
                if tool.partial_args.is_none() {
                    tool.status = state_status(&call.state);
                }
            });
        }
    }

    pub(super) fn clear_tool_state(&mut self, tool_call_id: &str) {
        let Some(key) = self.record_ids.get(tool_call_id).cloned() else {
            return;
        };
        if let Some(data) = self.tools.get_mut(&key) {
            data.state = None;
            data.interaction = None;
        }
        let Some(ix) = self.tool_ix(&key) else {
            return;
        };
        if self
            .tool_status_at(ix)
            .is_some_and(|s| s.is_settled() || s == ToolStatus::Drafting)
        {
            return;
        }
        self.update_tool(ix, |tool| {
            tool.status = ToolStatus::Pending;
            tool.interaction = None;
        });
    }
}

/// A cache refresh: hidden, and skipped by anchors.
fn is_cache_warm(event: &ConversationEvent) -> bool {
    let ConversationEvent::SystemEvent { payload, .. } = event else {
        return false;
    };
    serde_json::to_value(payload)
        .is_ok_and(|p| p.get("subtype").and_then(Value::as_str) == Some("cache_warm"))
}

/// The row key of an open call.
pub(super) fn call_key(call: &ToolCall) -> ToolKey {
    match &call.provider_call_id {
        Some(provider) => ToolKey::Provider(provider.clone()),
        None => ToolKey::Record(call.id.clone()),
    }
}

/// The calls that have a stored response.
pub(super) fn announced_calls(history: &[ConversationEvent]) -> HashSet<ToolKey> {
    history
        .iter()
        .filter_map(|event| match event {
            ConversationEvent::ToolCallResponse { payload, .. } => Some(response_key(payload)),
            _ => None,
        })
        .collect()
}

/// The row key of a response's call.
fn response_key(payload: &ResponsePayload) -> ToolKey {
    match &payload.provider_call_id {
        Some(provider) => ToolKey::Provider(provider.clone()),
        None => ToolKey::Record(payload.tool_call_id.clone()),
    }
}

pub(super) fn event_key(event_id: &str, index: u32) -> RowKey {
    RowKey::Event {
        event_id: event_id.to_string(),
        index,
    }
}
