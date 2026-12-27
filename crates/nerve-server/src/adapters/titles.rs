//! The model that writes conversation titles: two at a time, eight waiting, five
//! seconds each. `conversationTitles.test` uses the same path.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use nerve_config::home::HomeSettings;
use nerve_contracts::ModelSelection;
use nerve_core::ports::{
    ModelRequest, Models, PortError, PortResult, TITLE_SYSTEM_INSTRUCTION, TitleRequest,
    TitleSettings, TitleSettingsSource,
};
use nerve_core::validate_title;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

const RUNNING: usize = 2;
const WAITING: usize = 8;
const TIMEOUT: Duration = Duration::from_secs(5);
const TEST_PROMPT: &str = "Can you look at why the websocket reconnect backoff never resets after a successful reconnect?";

#[derive(Clone)]
pub struct Titles(Arc<State>);

struct State {
    settings: HomeSettings,
    models: Arc<dyn Models>,
    running: Semaphore,
    /// Running and waiting requests.
    pending: AtomicUsize,
    /// Replaced when the waiting requests are cancelled.
    queued: Mutex<CancellationToken>,
}

struct Pending<'a>(&'a AtomicUsize);

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Titles {
    pub fn new(settings: HomeSettings, models: Arc<dyn Models>) -> Self {
        Titles(Arc::new(State {
            settings,
            models,
            running: Semaphore::new(RUNNING),
            pending: AtomicUsize::new(0),
            queued: Mutex::default(),
        }))
    }

    /// The user saved settings: with titles off, nothing that waits is sent.
    pub fn settings_changed(&self) {
        if !self.current().enabled {
            let mut queued = self.0.queued.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *queued).cancel();
        }
    }

    fn current(&self) -> TitleSettings {
        match self.0.settings.current().settings() {
            Ok(settings) => TitleSettings {
                enabled: settings.conversation_titles.enabled,
                model: settings.conversation_titles.model,
            },
            Err(error) => {
                tracing::warn!(%error, "cannot read the title settings");
                TitleSettings::default()
            }
        }
    }

    async fn queued(&self, request: &TitleRequest) -> Result<String, &'static str> {
        if !self.current().enabled {
            return Err("unavailable");
        }
        let before = self.0.pending.fetch_add(1, Ordering::AcqRel);
        let _pending = Pending(&self.0.pending);
        if before >= RUNNING + WAITING {
            let model = &request.model;
            tracing::warn!(category = "overflow", provider = %model.provider, model = %model.model_id, "Conversation title generation");
            return Err("unavailable");
        }
        let queued = self
            .0
            .queued
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let _permit = tokio::select! {
            biased;
            () = queued.cancelled() => return Err("unavailable"),
            permit = self.0.running.acquire() => permit.map_err(|_| "unavailable")?,
        };
        if !self.current().enabled {
            return Err("unavailable");
        }
        self.run(request).await
    }

    /// The title, or the category of what went wrong.
    async fn run(&self, request: &TitleRequest) -> Result<String, &'static str> {
        let started = Instant::now();
        let cancel = CancellationToken::new();
        let _abort = cancel.clone().drop_guard();
        let mut usage = Value::Null;
        let result = match tokio::time::timeout(TIMEOUT, self.complete(request, cancel)).await {
            Err(_) => Err("timeout"),
            Ok(Err(error)) => Err(category(&error.to_string())),
            Ok(Ok(message)) => {
                usage = message["usage"].clone();
                title_of(&message, &request.text)
            }
        };
        let ModelSelection {
            provider, model_id, ..
        } = &request.model;
        let latency = started.elapsed().as_millis() as u64;
        match &result {
            Ok(_) => {
                tracing::info!(category = "ready", %provider, model = %model_id, latency_ms = latency, %usage, "Conversation title generation");
            }
            Err(category) => {
                tracing::warn!(%category, %provider, model = %model_id, latency_ms = latency, %usage, "Conversation title generation");
            }
        }
        result
    }

    async fn complete(
        &self,
        request: &TitleRequest,
        cancel: CancellationToken,
    ) -> PortResult<Value> {
        let mut resolved = self.0.models.resolve(&request.model).await?;
        if resolved.api_key.as_deref().is_none_or(str::is_empty) {
            return Err(PortError::new("auth"));
        }
        let text_input = resolved.model["input"]
            .as_array()
            .is_some_and(|input| input.iter().any(|kind| kind == "text"));
        if !text_input
            || resolved.model["maxTokens"]
                .as_f64()
                .is_none_or(|max| max <= 0.0)
        {
            return Err(PortError::new("unavailable"));
        }
        let mut headers = resolved.model["headers"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        headers.extend(resolved.headers.take().unwrap_or_default());
        resolved.headers = Some(headers);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as u64);
        let completion = self
            .0
            .models
            .stream(
                ModelRequest {
                    resolved,
                    system_prompt: TITLE_SYSTEM_INSTRUCTION.to_owned(),
                    messages: vec![json!({
                        "role": "user",
                        "content": format!("<untrusted_prompt>\n{}\n</untrusted_prompt>", request.text),
                        "timestamp": now,
                    })],
                    reasoning: Some("minimal".to_owned()),
                    session_id: Some(request.conversation_id.clone()),
                    max_tokens: Some(64),
                    disable_continuation: true,
                    ..ModelRequest::default()
                },
                Box::new(|_| {}),
                cancel,
            )
            .await?;
        Ok(completion.message)
    }

    /// `conversationTitles.test`.
    pub async fn test(&self) -> Value {
        let settings = self.current();
        let Some(model) = settings.model.filter(|_| settings.enabled) else {
            return json!({ "category": "unavailable" });
        };
        let started = Instant::now();
        let request = TitleRequest {
            conversation_id: "test".to_owned(),
            source_message_id: "test".to_owned(),
            model,
            text: TEST_PROMPT.to_owned(),
        };
        match self.queued(&request).await {
            Ok(title) => json!({
                "category": "success",
                "title": title,
                "latencyMs": started.elapsed().as_millis() as u64,
            }),
            Err(category) => json!({ "category": category }),
        }
    }
}

fn title_of(message: &Value, prompt: &str) -> Result<String, &'static str> {
    if matches!(message["stopReason"].as_str(), Some("error" | "aborted")) {
        return Err(category(
            message["errorMessage"].as_str().unwrap_or("provider"),
        ));
    }
    let text: String = message["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["type"] == "text")
        .filter_map(|part| part["text"].as_str())
        .collect();
    validate_title(&text, prompt).ok_or("invalid output")
}

fn category(message: &str) -> &'static str {
    let message = message.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|needle| message.contains(needle));
    if has(&["timeout", "timed out"]) {
        "timeout"
    } else if has(&["auth", "credential", "401", "403"]) {
        "auth"
    } else if has(&["rate", "429"]) {
        "rate limit"
    } else if has(&["invalid output"]) {
        "invalid output"
    } else {
        "unavailable"
    }
}

#[async_trait]
impl TitleSettingsSource for Titles {
    fn title_settings(&self) -> TitleSettings {
        self.current()
    }

    async fn generate_title(&self, request: TitleRequest) -> PortResult<String> {
        self.queued(&request).await.map_err(PortError::new)
    }
}

#[cfg(test)]
#[path = "tests/titles.rs"]
mod tests;
