//! One compaction: capture, plan, summarize and append the checkpoint.

use super::{plan, policy, prompts, summary};
use crate::change::Change;
use crate::context::{
    ProjectionOptions, SUMMARY_PREFIX, SUMMARY_SUFFIX, clearing_policy, estimate_retained_tokens,
};
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::event::Event;
use crate::live::Cancel;
use crate::ports::{CompactionCapture, ModelRequest, ResolvedModel, StreamEvent};
use crate::store::{self, events::NewEvent};
use nerve_compat::text;
use nerve_contracts::{
    CompactionOperation, CompactionOperationReason as Reason, CompactionOperationStatus as Status,
    ConversationEventType, LlmRepresentation, ModelSelection, ThinkingLevel,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

const CANCELLED: &str = "Summarization aborted";
const NOTHING: &str = "Nothing to compact yet. Recent messages are kept as they are, and there is nothing older to summarize.";

/// What a compaction would do now.
struct Plan {
    capture: CompactionCapture,
    resolved: ResolvedModel,
    policy: policy::Policy,
    /// `None`: nothing is older than what stays verbatim.
    preparation: Option<plan::Preparation>,
}

async fn abortable<T>(cancel: &Cancel, work: impl Future<Output = T>) -> Result<T> {
    tokio::select! {
        biased;
        () = cancel.token.cancelled() => Err(Error::conflict(CANCELLED)),
        value = work => Ok(value),
    }
}

struct Summarizer<'a> {
    engine: &'a Engine,
    cancel: &'a Cancel,
    conversation_id: &'a str,
    operation_id: &'a str,
    resolved: ResolvedModel,
    reasoning: Option<String>,
    budget: summary::Budget,
}

impl Summarizer<'_> {
    /// The response's text and stop reason.
    async fn request(&self, prompt: &str, attempt: u8) -> Result<(String, Option<String>)> {
        let request = ModelRequest {
            resolved: self.resolved.clone(),
            system_prompt: prompts::SYSTEM_PROMPT.to_owned(),
            messages: vec![json!({
                "role": "user",
                "content": [{ "type": "text", "text": prompt }],
                "timestamp": self.engine.now_ms(),
            })],
            tools: Vec::new(),
            reasoning: self.reasoning.clone(),
            session_id: Some(self.conversation_id.to_owned()),
            max_tokens: Some(self.budget.completion_tokens),
            disable_continuation: true,
        };
        let accumulated = Arc::new(Mutex::new(String::new()));
        let engine = self.engine.clone();
        let conversation_id = self.conversation_id.to_owned();
        let operation_id = self.operation_id.to_owned();
        let sink = Box::new(move |event| {
            let StreamEvent::TextDelta { delta, .. } = event else {
                return;
            };
            let text = {
                let mut text = accumulated.lock().unwrap_or_else(PoisonError::into_inner);
                text.push_str(&delta);
                text.clone()
            };
            engine.compaction_progress(&conversation_id, &operation_id, attempt, &text);
        });
        let signal = self.cancel.token.child_token();
        let result = abortable(
            self.cancel,
            self.engine.ports().models.stream(request, sink, signal),
        )
        .await?;
        let message = result
            .map_err(|_| {
                Error::internal("Summary provider request failed; context was not changed.")
            })?
            .message;
        match message["stopReason"].as_str() {
            Some("aborted") => return Err(Error::conflict(CANCELLED)),
            Some("error") => {
                return Err(Error::internal(
                    "Summary provider request failed; retry compaction without changing the current context.",
                ));
            }
            _ => {}
        }
        let said: Vec<&str> = message["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect();
        Ok((
            text::trim(&said.join("\n")).to_owned(),
            message["stopReason"].as_str().map(str::to_owned),
        ))
    }

    /// One request and at most one repair.
    async fn summarize(&self, prompt: &str) -> Result<String> {
        let (mut draft, mut stop) = self.request(prompt, 1).await?;
        let mut defects = summary::defects(&draft, self.budget.ceiling, stop.as_deref());
        if !defects.is_empty() {
            let repair = summary::repair_prompt(prompt, &draft, &defects, self.budget);
            (draft, stop) = self.request(&repair, 2).await?;
            defects = summary::defects(&draft, self.budget.ceiling, stop.as_deref());
        }
        if !defects.is_empty() {
            return Err(Error::internal(format!(
                "Invalid compaction checkpoint: {}",
                defects.join("; ")
            )));
        }
        Ok(draft)
    }
}

impl Engine {
    /// Runs `operation`, or starts one for `reason`. Returns the model that summarized.
    pub(crate) async fn run_compaction(
        &self,
        conversation_id: &str,
        cancel: &Cancel,
        reason: Reason,
        execution_id: Option<String>,
        operation: Option<CompactionOperation>,
    ) -> Result<ModelSelection> {
        let operation = match operation {
            Some(operation) => operation,
            None => {
                let key = conversation_id.to_owned();
                let head = self
                    .read_db(move |db| Ok(store::conversations::require(db, &key)?.head_event_id))
                    .await?;
                self.start_compaction(conversation_id, reason, head, execution_id)?
            }
        };
        let result = self.compact_into(conversation_id, cancel, &operation).await;
        match &result {
            Ok(Some((_, summary))) => self.settle_compaction(
                conversation_id,
                &operation.id,
                Status::Completed,
                Some(summary),
            ),
            Ok(None) => self.settle_nothing_to_compact(conversation_id, &operation.id, NOTHING),
            Err(_) if cancel.is_cancelled() => {
                self.stopping_compaction(conversation_id, &operation.id);
                self.settle_compaction(conversation_id, &operation.id, Status::Cancelled, None);
            }
            Err(error) => self.settle_compaction(
                conversation_id,
                &operation.id,
                Status::Failed,
                Some(&error.message),
            ),
        }
        match result? {
            Some((model, _)) => Ok(model),
            None => Err(Error::conflict(NOTHING)),
        }
    }

    async fn plan_compaction(&self, conversation_id: &str) -> Result<Plan> {
        let ports = self.ports();
        loop {
            let capture = ports
                .configuration
                .capture_compaction(conversation_id)
                .await?;
            let resolved = ports.models.resolve(&capture.model).await?;
            let key = conversation_id.to_owned();
            let path = self
                .read_db(move |db| store::events::path(db, &key))
                .await?;
            let mut options = ProjectionOptions::default();
            self.load_projection(&path, &mut options).await?;
            if !(capture.is_current)() {
                continue;
            }
            options.clearing = clearing_policy(capture.tool_output_clearing);
            let window = resolved.model["contextWindow"].as_f64().unwrap_or(0.0);
            let policy = policy::derive(window, &capture.settings);
            let preparation = plan::prepare(&path, policy.keep_recent_tokens, &options)?;
            return Ok(Plan {
                capture,
                resolved,
                policy,
                preparation,
            });
        }
    }

    /// Whether a compaction would summarize anything now; `None` when that is unknown or
    /// takes long to find out.
    pub(crate) async fn compactable(&self, conversation_id: &str) -> Option<bool> {
        let engine = self.clone();
        let id = conversation_id.to_owned();
        // A task of its own: giving up on it must not cut off a renewal of credentials.
        let plan = tokio::spawn(async move { engine.plan_compaction(&id).await });
        let plan = tokio::time::timeout(Duration::from_secs(1), plan).await;
        Some(plan.ok()?.ok()?.ok()?.preparation.is_some())
    }

    /// `None` when there is nothing to summarize.
    async fn compact_into(
        &self,
        conversation_id: &str,
        cancel: &Cancel,
        operation: &CompactionOperation,
    ) -> Result<Option<(ModelSelection, String)>> {
        if cancel.is_cancelled() {
            return Err(Error::conflict(CANCELLED));
        }
        let Plan {
            capture,
            resolved,
            policy,
            preparation,
        } = abortable(cancel, self.plan_compaction(conversation_id)).await??;
        let Some(preparation) = preparation else {
            return Ok(None);
        };
        let budget = summary::budget(
            policy.summary_reserve_tokens,
            resolved.model["maxTokens"].as_f64(),
        )?;
        let reasoning = match capture.reasoning_level {
            ThinkingLevel::Off => None,
            level if resolved.model["reasoning"] == true => {
                serde_json::to_value(level)?.as_str().map(str::to_owned)
            }
            _ => None,
        };
        let summarizer = Summarizer {
            engine: self,
            cancel,
            conversation_id,
            operation_id: &operation.id,
            resolved,
            reasoning,
            budget,
        };
        let prompt = summary::prompt(
            &preparation.messages_to_summarize,
            preparation.previous_summary.as_deref(),
            budget,
        );
        let text = summarizer.summarize(&prompt).await?;
        // Conversation-only estimate, matching context usage until the next response.
        let checkpoint = json!({
            "role": "user",
            "content": [{ "type": "text", "text": format!("{SUMMARY_PREFIX}{text}{SUMMARY_SUFFIX}") }],
        });
        let tokens_after = preparation.retained_tokens + estimate_retained_tokens(&[checkpoint]);
        let mut details = json!({
            "reason": operation.reason,
            "tokensAfter": tokens_after,
            "compactedMessages": preparation.messages_to_summarize.len(),
        });
        // An unknown window has no threshold to compare against.
        if policy.context_window > 0 {
            details["policy"] = json!({
                "contextWindow": policy.context_window,
                "thresholdTokens": policy.threshold_tokens,
            });
        }
        details["retainedTokens"] = preparation.retained_tokens.into();
        details["retentionBudgetExceeded"] =
            (preparation.retained_tokens > policy.keep_recent_tokens).into();
        let payload = json!({
            "summary": text,
            "firstKeptEventId": preparation.first_kept_event_id,
            "tokensBefore": preparation.tokens_before,
            "details": details,
        });
        if cancel.is_cancelled() {
            return Err(Error::conflict(CANCELLED));
        }
        self.append_checkpoint(conversation_id, &operation.id, cancel, payload)
            .await?;
        Ok(Some((capture.model, text)))
    }

    async fn append_checkpoint(
        &self,
        conversation_id: &str,
        operation_id: &str,
        cancel: &Cancel,
        payload: Value,
    ) -> Result<Event> {
        let conversation_id = conversation_id.to_owned();
        let id = operation_id.to_owned();
        let cancel = cancel.clone();
        let now = self.now();
        self.unit(move |unit| {
            if cancel.is_cancelled() {
                return Err(Error::conflict(CANCELLED));
            }
            let event = store::events::append(
                unit.db,
                NewEvent {
                    id,
                    conversation_id: conversation_id.clone(),
                    previous_event_id: None,
                    kind: ConversationEventType::Compaction,
                    llm_representation: LlmRepresentation::User,
                    turn_id: None,
                    input_id: None,
                    payload,
                    created_at: now,
                },
            )?;
            unit.refresh(&conversation_id, true);
            unit.emit(Change::EventAppended {
                conversation_id,
                event: event.clone(),
            })?;
            Ok(event)
        })
        .await
    }
}
