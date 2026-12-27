//! The text and vision model hosts behind `ctx.models` of extensions: one direct model call
//! without tools, on the model of the request. Port of `core-host/{text,vision}-models.ts`
//! and `harness/src/models/image/explanation.ts`. The project's default model is read from
//! the agent configuration by the server's adapter.

use crate::images::ImagePreparer;
use crate::models::{Models, ResolvedModel};
use crate::ports::PortFuture;
use crate::sidecar::protocol::{StreamEvent, StreamOptions};
use nerve_compat::{base64, text};
use serde_json::{Map, Value, json};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

const EXPLANATION_PROMPT: &str = "Explain this image comprehensively for another model that cannot see it.
Be factual and precise. Include all visible text exactly, the layout and spatial relationships, objects and people, UI state, diagrams or charts, colors, and any details that may matter. Clearly distinguish direct observations from uncertain interpretations.";

/// `providers.json` as it is now; each call captures its own copy.
pub trait CurrentProviders: Send + Sync {
    fn providers(&self) -> PortFuture<'_, Value>;
}

/// An `ExtensionError`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct HostError {
    pub code: &'static str,
    pub message: String,
    pub fix: Option<&'static str>,
}

fn failed(code: &'static str, message: impl Into<String>) -> HostError {
    HostError {
        code,
        message: message.into(),
        fix: None,
    }
}

/// `{ provider, modelId, reasoningLevel? }` of the extension API.
#[derive(Debug, Clone)]
pub struct HostModel {
    pub provider: String,
    pub model_id: String,
    pub reasoning_level: Option<String>,
}

/// Live progress: `thinking` or `text`, and the delta.
pub type OnDelta<'a> = &'a (dyn Fn(&'static str, &str) + Send + Sync);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAnswer {
    pub text: String,
    /// `provider/modelId`.
    pub model: String,
}

pub struct TextRequest<'a> {
    pub model: HostModel,
    pub system: Option<String>,
    pub prompt: String,
    pub max_tokens: Option<u64>,
    pub on_delta: Option<OnDelta<'a>>,
    pub cancel: CancellationToken,
}

pub struct VisionRequest<'a> {
    pub model: HostModel,
    pub image: Vec<u8>,
    pub prompt: Option<String>,
    pub on_delta: Option<OnDelta<'a>>,
    pub cancel: CancellationToken,
}

pub struct ModelHosts {
    models: Models,
    providers: Arc<dyn CurrentProviders>,
    images: Arc<ImagePreparer>,
}

fn now_ms() -> u64 {
    crate::ids::now_ms()
}

/// The image type by content; only these are accepted.
pub fn image_mime_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if bytes.starts_with(b"GIF") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

/// The requested level when the model reasons and it is not `off`.
fn reasoning(model: &Value, requested: Option<&str>) -> Option<String> {
    let level = requested.filter(|level| LEVELS.contains(level) && *level != "off");
    level
        .filter(|_| model["reasoning"] == true)
        .map(str::to_owned)
}

fn options(resolved: &ResolvedModel) -> StreamOptions {
    let auth = resolved.auth.clone().unwrap_or_default();
    StreamOptions {
        api_key: auth.api_key,
        headers: auth.headers.map(|headers| {
            headers
                .into_iter()
                .map(|(name, value)| (name, Value::String(value)))
                .collect::<Map<String, Value>>()
        }),
        env: auth.env,
        ..StreamOptions::default()
    }
}

/// The text blocks of the final message.
fn answer_text(message: &Value) -> String {
    let blocks = message["content"].as_array().into_iter().flatten();
    let texts: Vec<&str> = blocks
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect();
    text::trim(&texts.join("\n")).to_owned()
}

impl ModelHosts {
    pub fn new(
        models: Models,
        providers: Arc<dyn CurrentProviders>,
        images: Arc<ImagePreparer>,
    ) -> ModelHosts {
        ModelHosts {
            models,
            providers,
            images,
        }
    }

    /// Errors of resolving are not told apart: the model is not usable.
    async fn resolve(&self, model: &HostModel) -> Option<ResolvedModel> {
        let config = self.providers.providers().await;
        let resolved = self
            .models
            .resolve(&model.provider, &model.model_id, &config, true);
        resolved.await.ok()
    }

    async fn resolve_vision(&self, model: &HostModel) -> Option<ResolvedModel> {
        self.resolve(model).await.filter(|resolved| {
            let input = resolved.model["input"].as_array();
            input.is_some_and(|input| input.iter().any(|kind| kind == "image"))
        })
    }

    pub async fn text_ready(&self, model: &HostModel) -> bool {
        self.resolve(model).await.is_some()
    }

    pub async fn vision_ready(&self, model: &HostModel) -> bool {
        self.resolve_vision(model).await.is_some()
    }

    /// Streams to the end and returns the final message.
    async fn run(
        &self,
        model: &Value,
        context: Value,
        options: StreamOptions,
        on_delta: Option<OnDelta<'_>>,
        cancel: CancellationToken,
    ) -> Result<Value, HostError> {
        let server = |error: crate::sidecar::CallError| failed("SERVER_ERROR", error.to_string());
        let stream = self
            .models
            .stream(model, &context, &options, false, cancel)
            .await
            .map_err(server)?;
        let events = stream.events();
        while let Some(event) = events.next().await {
            let (kind, delta) = match event {
                StreamEvent::ThinkingDelta { delta, .. } => ("thinking", delta),
                StreamEvent::TextDelta { delta, .. } => ("text", delta),
                _ => continue,
            };
            if let Some(on_delta) = on_delta {
                on_delta(kind, &delta);
            }
        }
        Ok(stream.result().await.map_err(server)?.message)
    }

    pub async fn complete(&self, request: TextRequest<'_>) -> Result<HostAnswer, HostError> {
        let Some(resolved) = self.resolve(&request.model).await else {
            return Err(HostError {
                fix: Some(
                    "Ask the user to choose a model in the extension's settings (Settings \u{2192} Extensions).",
                ),
                ..failed("DENIED", "No usable text model is selected.")
            });
        };
        let mut context = json!({ "messages": [
            { "role": "user", "content": request.prompt, "timestamp": now_ms() },
        ] });
        if let Some(system) = request.system.filter(|system| !system.is_empty()) {
            context["systemPrompt"] = system.into();
        }
        let level = request.model.reasoning_level.as_deref();
        let options = StreamOptions {
            reasoning: reasoning(&resolved.model, level),
            max_tokens: request.max_tokens.filter(|max| *max > 0),
            ..options(&resolved)
        };
        let message = self
            .run(
                &resolved.model,
                context,
                options,
                request.on_delta,
                request.cancel,
            )
            .await?;
        if matches!(message["stopReason"].as_str(), Some("error" | "aborted")) {
            let error = message["errorMessage"].as_str();
            return Err(failed(
                "SERVER_ERROR",
                error.unwrap_or("The model call failed."),
            ));
        }
        let text = answer_text(&message);
        if text.is_empty() {
            return Err(failed("SERVER_ERROR", "The model returned no text."));
        }
        Ok(HostAnswer {
            text,
            model: format!("{}/{}", request.model.provider, request.model.model_id),
        })
    }

    pub async fn explain(&self, request: VisionRequest<'_>) -> Result<HostAnswer, HostError> {
        let Some(resolved) = self.resolve_vision(&request.model).await else {
            return Err(HostError {
                fix: Some(
                    "Ask the user to choose an image-capable model in the extension's settings (Settings \u{2192} Extensions).",
                ),
                ..failed("DENIED", "No usable image-capable model is selected.")
            });
        };
        let Some(mime_type) = image_mime_type(&request.image) else {
            return Err(failed(
                "BAD_REQUEST",
                "Unsupported image format: only JPEG, PNG, GIF and WebP are accepted, detected from the file's contents.",
            ));
        };
        let prompt = match request.prompt.as_deref().map(text::trim) {
            Some(focus) if !focus.is_empty() => {
                format!("{EXPLANATION_PROMPT}\n\nFocus on this request:\n{focus}")
            }
            _ => EXPLANATION_PROMPT.to_owned(),
        };
        let image = json!({
            "type": "image",
            "data": base64::encode(&request.image),
            "mimeType": mime_type,
        });
        let messages = vec![json!({
            "role": "user",
            "content": [{ "type": "text", "text": prompt }, image],
            "timestamp": now_ms(),
        })];
        let api = resolved.model["api"].as_str().unwrap_or_default();
        let model_id = resolved.model["id"].as_str().unwrap_or_default();
        let messages = self.images.prepare(messages, api, model_id).await;
        let level = request.model.reasoning_level.as_deref();
        let options = StreamOptions {
            reasoning: reasoning(&resolved.model, level),
            ..options(&resolved)
        };
        let context = json!({ "messages": messages });
        let message = self
            .run(
                &resolved.model,
                context,
                options,
                request.on_delta,
                request.cancel,
            )
            .await?;
        let text = answer_text(&message);
        if text.is_empty() {
            return Err(failed(
                "SERVER_ERROR",
                "The configured vision model returned no text explanation.",
            ));
        }
        Ok(HostAnswer {
            text,
            model: format!("{}/{}", request.model.provider, request.model.model_id),
        })
    }
}

#[cfg(test)]
#[path = "tests/hosts.rs"]
mod tests;
