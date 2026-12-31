//! Keeps a conversation's provider prompt cache alive across long pauses by replaying its
//! last request with a one-token cap. pi owns the policy, this module the timers. State is
//! in memory only.

use crate::change::Change;
use crate::delegation::running_commands;
use crate::engine::Engine;
use crate::error::Result;
use crate::ports::ModelRequest;
use crate::status::open_execution_of;
use crate::store;
use crate::store::events::NewEvent;
use nerve_compat::json::WholeNumber as _;
use nerve_contracts::{
    CacheWarmingMode, ConversationEventType, LlmRepresentation, ModelSelection, ToolCallState,
};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

const MAX_CONCURRENT: usize = 2;

pub(crate) struct Warmer {
    /// The pending or running refresh of each conversation.
    entries: Mutex<HashMap<String, CancellationToken>>,
    permits: Arc<Semaphore>,
}

impl Default for Warmer {
    fn default() -> Self {
        Warmer {
            entries: Mutex::default(),
            permits: Arc::new(Semaphore::new(MAX_CONCURRENT)),
        }
    }
}

impl Warmer {
    fn entries(&self) -> MutexGuard<'_, HashMap<String, CancellationToken>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Entry {
    conversation_id: String,
    selection: ModelSelection,
    request: ModelRequest,
    prompt_tokens: u64,
    /// When the real request was answered; bounds how long warming continues.
    requested_at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Streaming,
    Idle,
}

impl Engine {
    /// Drops the entry and aborts a refresh in flight, so it never overlaps a real request.
    pub(crate) fn cancel_warming(&self, conversation_id: &str) {
        if let Some(token) = self.warmer().entries().remove(conversation_id) {
            token.cancel();
        }
    }

    #[cfg(test)]
    pub(crate) fn is_warming(&self, conversation_id: &str) -> bool {
        self.warmer().entries().contains_key(conversation_id)
    }

    pub(crate) fn close_warming(&self) {
        for (_, token) in self.warmer().entries().drain() {
            token.cancel();
        }
    }

    /// Call after a successful real request; replaces any earlier entry.
    pub(crate) fn record_warming(
        &self,
        conversation_id: &str,
        mode: CacheWarmingMode,
        selection: &ModelSelection,
        request: &ModelRequest,
        message: &Value,
    ) {
        self.cancel_warming(conversation_id);
        if self.closed()
            || mode == CacheWarmingMode::Off
            || matches!(message["stopReason"].as_str(), Some("error" | "aborted"))
        {
            return;
        }
        let prompt_tokens = ["input", "cacheRead", "cacheWrite"]
            .iter()
            .filter_map(|key| message["usage"][*key].whole_u64())
            .sum();
        if prompt_tokens == 0 {
            return;
        }
        let entry = Entry {
            conversation_id: conversation_id.to_owned(),
            selection: selection.clone(),
            request: request.clone(),
            prompt_tokens,
            requested_at: Instant::now(),
        };
        let token = CancellationToken::new();
        self.warmer()
            .entries()
            .insert(entry.conversation_id.clone(), token.clone());
        let engine = self.clone();
        self.spawn_untracked(async move {
            tokio::select! {
                biased;
                () = token.cancelled() => {}
                result = engine.keep_warm(&entry, &token) => {
                    if let Err(error) = result {
                        tracing::debug!(
                            conversation_id = %entry.conversation_id,
                            %error,
                            "prompt cache warming stopped"
                        );
                    }
                    // A cancelled entry may already be replaced.
                    let mut entries = engine.warmer().entries();
                    if !token.is_cancelled() {
                        entries.remove(&entry.conversation_id);
                    }
                }
            }
        });
    }

    /// Refreshes until a reason to stop appears.
    async fn keep_warm(&self, entry: &Entry, token: &CancellationToken) -> Result<()> {
        let id = &entry.conversation_id;
        let models = &self.ports().models;
        let plan = models.warming_plan(&entry.request).await?;
        let (Some(ttl), Some(delay)) = (plan["ttlMs"].whole_u64(), plan["delayMs"].whole_u64())
        else {
            return Ok(());
        };
        if plan["replayable"] != true {
            return Ok(());
        }
        let mut cached_at = entry.requested_at;
        loop {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            let Ok(capture) = self.ports().configuration.capture_compaction(id).await else {
                return Ok(());
            };
            let mode = capture.cache_warming;
            let Some(phase) = self.warming_phase(id).await? else {
                return Ok(());
            };
            if mode == CacheWarmingMode::Off
                || (phase == Phase::Idle && mode != CacheWarmingMode::Idle)
            {
                return Ok(());
            }
            let limits = models.warming_limits();
            let (name, max_age) = match phase {
                Phase::Idle => ("idle", limits.max_idle_age_ms),
                Phase::Streaming => ("streaming", limits.max_age_ms),
            };
            if entry.requested_at.elapsed() >= Duration::from_millis(max_age) {
                return Ok(());
            }
            let decision = models
                .warming_evaluate(&entry.request.resolved.model, entry.prompt_tokens, name)
                .await?;
            if decision["action"] != "warm" {
                return Ok(());
            }
            let Ok(_permit) = self.warmer().permits.clone().acquire_owned().await else {
                return Ok(());
            };
            // Fresh credentials, unless the conversation changed its model.
            let current = self
                .ports()
                .configuration
                .capture_compaction(id)
                .await?
                .model;
            if current.provider != entry.selection.provider
                || current.model_id != entry.selection.model_id
            {
                return Ok(());
            }
            let resolved = models.resolve(&entry.selection).await?;
            // A refresh after the cache entry expired would only write it again.
            if cached_at.elapsed() >= Duration::from_millis(ttl) {
                return Ok(());
            }
            let mut request = entry.request.clone();
            request.resolved.api_key = resolved.api_key;
            request.resolved.headers = resolved.headers;
            request.resolved.env = resolved.env;
            let message = models.warm(request, token.child_token()).await?.message;
            if matches!(message["stopReason"].as_str(), Some("error" | "aborted")) {
                return Ok(());
            }
            // Its own task: the usage was billed, so a cancel must not lose it.
            let engine = self.clone();
            let conversation_id = id.clone();
            let persisted =
                tokio::spawn(async move { engine.persist_warming(conversation_id, message).await });
            if let Ok(result) = persisted.await {
                result?;
            }
            cached_at = Instant::now();
        }
    }

    /// Why the conversation may still be used soon, or `None` when it must not warm.
    async fn warming_phase(&self, id: &str) -> Result<Option<Phase>> {
        let id = id.to_owned();
        self.read_db(move |db| {
            let Some(conversation) = store::conversations::get(db, &id)? else {
                return Ok(None);
            };
            if conversation.paused {
                return Ok(None);
            }
            // A person may not answer before the entry expires, so these waits count as idle.
            let waiting = store::tool_calls::list(db, &id)?.iter().any(|call| {
                matches!(
                    call.state,
                    ToolCallState::AwaitingApproval | ToolCallState::AwaitingInput
                )
            });
            if waiting {
                return Ok(Some(Phase::Idle));
            }
            // Background commands and sub-agents wake the conversation when they finish.
            let mut ids = vec![id.clone()];
            ids.extend(store::conversations::descendant_ids(db, &id)?);
            for id in &ids {
                let latest = store::events::latest_execution(db, id)?;
                if open_execution_of(latest.as_ref()).is_some()
                    || !running_commands(db, id)?.is_empty()
                {
                    return Ok(Some(Phase::Streaming));
                }
            }
            // A finished sub-agent is only resumed by its lead, which rarely happens.
            Ok(conversation
                .parent_conversation_id
                .is_none()
                .then_some(Phase::Idle))
        })
        .await
    }

    async fn persist_warming(&self, conversation_id: String, message: Value) -> Result<()> {
        let mut payload = Map::new();
        payload.insert("subtype".into(), "cache_warm".into());
        for key in ["usage", "api", "provider", "model"] {
            if let Some(value) = message.get(key) {
                payload.insert(key.into(), value.clone());
            }
        }
        let id = self.new_id("evt");
        let now = self.now();
        self.unit(move |unit| {
            let event = store::events::append(
                unit.db,
                NewEvent {
                    id,
                    conversation_id: conversation_id.clone(),
                    previous_event_id: None,
                    kind: ConversationEventType::SystemEvent,
                    llm_representation: LlmRepresentation::None,
                    turn_id: None,
                    input_id: None,
                    payload: Value::Object(payload),
                    created_at: now,
                },
            )?;
            unit.emit(Change::EventAppended {
                conversation_id,
                event,
            })
        })
        .await
    }
}
