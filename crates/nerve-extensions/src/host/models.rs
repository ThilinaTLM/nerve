//! `ctx.models`: the model services the manifest grants, only for models the user chose for
//! the extension. Port of `tools/src/extension-host/models.ts`.

use nerve_compat::json::WholeNumber as _;
use super::error::{ErrorCode, ExtensionError};
use super::ports::{Deltas, ExtensionModels, ImageRequest, Selection};
use super::{Context, wire};
use serde_json::{Map, Value, json};
use std::sync::Arc;

const MAX_MODEL_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_GENERATED_IMAGE_BYTES: usize = 32 * 1024 * 1024;

/// The media type and file extension of a PNG, JPEG, GIF or WebP image.
fn image_kind(data: &[u8]) -> Option<(&'static str, &'static str)> {
    let mime = nerve_media::image::image_info(data).ok()?.format.mime();
    [
        ("image/png", ".png"),
        ("image/jpeg", ".jpg"),
        ("image/webp", ".webp"),
        ("image/gif", ".gif"),
    ]
    .into_iter()
    .find(|(known, _)| *known == mime)
}

/// The name an image is stored under, with the extension of its format.
pub fn image_artifact_name(name: &str, extension: &str) -> String {
    let current = match name.rfind('.') {
        Some(dot) if dot > 0 => &name[dot..],
        _ => "",
    };
    let lower = current.to_lowercase();
    if lower == extension {
        return name.to_owned();
    }
    let stem = if [".png", ".jpg", ".jpeg", ".webp", ".gif"].contains(&lower.as_str()) {
        &name[..name.len() - current.len()]
    } else {
        name
    };
    format!("{stem}{extension}")
}

fn selection_of(value: &Value) -> Option<Selection> {
    let level = match value.get("reasoningLevel") {
        None => None,
        Some(level) => Some(level.as_str()?.to_owned()),
    };
    Some(Selection {
        provider: value["provider"].as_str()?.to_owned(),
        model_id: value["modelId"].as_str()?.to_owned(),
        reasoning_level: level,
    })
}

fn same_model(a: &Selection, b: &Selection) -> bool {
    a.provider == b.provider && a.model_id == b.model_id
}

pub(super) struct Services<'a> {
    context: &'a Context,
    models: Arc<dyn ExtensionModels>,
}

impl<'a> Services<'a> {
    /// The service `name` of `ctx.models`, when the backend has it and it is granted.
    pub(super) fn new(context: &'a Context, name: &str) -> Result<Self, ExtensionError> {
        let granted = &context.extension.permissions.models;
        let has = |kind: &str| granted.iter().any(|g| g == kind);
        let allowed = match name {
            "defaultModel" => has("text") || has("vision"),
            kind => has(kind),
        };
        match &context.ports.models {
            Some(models) if allowed => Ok(Self {
                context,
                models: models.clone(),
            }),
            _ => Err(ExtensionError::denied(format!(
                "models.{name} is not available to this extension."
            ))),
        }
    }

    /// `value`, when it is a model the user chose; `kind` is `model` or `imageModel`.
    async fn checked(&self, kind: &str, value: &Value) -> Result<Selection, ExtensionError> {
        let Some(selection) = selection_of(value) else {
            let mut error =
                ExtensionError::bad("model must be a model selection { provider, modelId }.");
            error.fix = Some(
                "Pass the value of one of your model settings (ctx.settings.get(<key>)).".into(),
            );
            return Err(error);
        };
        let settings = self.context.settings();
        let chosen = self
            .context
            .extension
            .settings
            .fields
            .iter()
            .filter(|(_, field)| {
                serde_json::to_value(field).is_ok_and(|field| field["type"] == kind)
            })
            .filter_map(|(key, _)| settings.get(key.as_str()).and_then(selection_of))
            .any(|candidate| same_model(&candidate, &selection));
        if chosen {
            return Ok(selection);
        }
        if kind == "model"
            && let Some(fallback) = self.models.default_model().await
            && selection_of(&fallback).is_some_and(|f| same_model(&f, &selection))
        {
            return Ok(selection);
        }
        let mut error = ExtensionError::denied(format!(
            "{}/{} is not a model the user chose for this extension.",
            selection.provider, selection.model_id
        ));
        error.fix = Some(
            if kind == "model" {
                "Pass the value of one of your `model` settings or of ctx.models.defaultModel()."
            } else {
                "Pass the value of one of your `imageModel` settings."
            }
            .into(),
        );
        Err(error)
    }

    fn deltas(&self, progress: &Value) -> Deltas {
        let section = |kind: &str| progress[kind].as_str().map(str::to_owned);
        let (thinking, text) = (section("thinking"), section("text"));
        let sink = self.context.progress.clone();
        Arc::new(move |kind, delta| {
            let section = if kind == "thinking" { &thinking } else { &text };
            if let Some(section) = section {
                sink(section, delta);
            }
        })
    }

    pub(super) async fn ready(&self, kind: &str, request: &Value) -> bool {
        let model = &request["model"];
        if model.is_null() {
            return false;
        }
        let field = if kind == "image" {
            "imageModel"
        } else {
            "model"
        };
        let Ok(selection) = self.checked(field, model).await else {
            return false;
        };
        match kind {
            "image" => self.models.image_ready(&selection).await,
            "vision" => self.models.vision_ready(&selection).await,
            _ => self.models.text_ready(&selection).await,
        }
    }

    pub(super) async fn default_model(&self) -> Result<Value, ExtensionError> {
        self.models.default_model().await.ok_or_else(|| {
            let mut error = ExtensionError::denied("Nerve has no default model.");
            error.fix = Some("Ask the user to choose a default model in Nerve's settings.".into());
            error
        })
    }

    pub(super) async fn explain(&self, request: &Value) -> Result<Value, ExtensionError> {
        let model = self.checked("model", &request["model"]).await?;
        if !request["image"].is_string() {
            return Err(ExtensionError::bad(
                "image must be a file handle (artifact:<name> or a workspace path).",
            ));
        }
        let image = self
            .context
            .read_handle(&request["image"], MAX_MODEL_IMAGE_BYTES)
            .await?;
        let prompt = request["prompt"].as_str().map(str::to_owned);
        let deltas = self.deltas(&request["progress"]);
        self.models
            .explain_image(model, image, prompt, deltas, &self.context.env.cancel)
            .await
    }

    pub(super) async fn complete(&self, request: &Value) -> Result<Value, ExtensionError> {
        let model = self.checked("model", &request["model"]).await?;
        let system = request["system"].as_str().map(str::to_owned);
        let prompt = request["prompt"].as_str().unwrap_or_default().to_owned();
        let deltas = self.deltas(&request["progress"]);
        let cancel = &self.context.env.cancel;
        let max = request["maxTokens"].whole_u64();
        self.models
            .complete_text(model, system, prompt, max, deltas, cancel)
            .await
    }

    pub(super) async fn generate(&self, request: &Value) -> Result<Value, ExtensionError> {
        let model = self.checked("imageModel", &request["model"]).await?;
        let mut inputs = Vec::new();
        for handle in request["inputs"].as_array().into_iter().flatten() {
            let data = self
                .context
                .read_handle(handle, MAX_MODEL_IMAGE_BYTES)
                .await?;
            let Some((mime, _)) = image_kind(&data) else {
                return Err(ExtensionError::bad(format!(
                    "inputs: {} is not a PNG, JPEG, GIF or WebP image.",
                    handle.as_str().unwrap_or_default()
                )));
            };
            inputs.push((data, mime));
        }
        let option = |name: &str| request[name].as_str().map(str::to_owned);
        let input = ImageRequest {
            model,
            prompt: request["prompt"].as_str().unwrap_or_default().to_owned(),
            inputs,
            size: option("size"),
            quality: option("quality"),
            background: option("background"),
        };
        let response = self
            .models
            .generate_image(input, &self.context.env.cancel)
            .await?;
        let failed = |message: String| ExtensionError::new(ErrorCode::ServerError, message);
        if response.images.is_empty() {
            return Err(failed("The image backend returned no images.".into()));
        }
        let artifact = &request["artifact"];
        let mut images = Vec::new();
        for (index, image) in response.images.into_iter().enumerate() {
            let size = image.data.len();
            if size == 0 || size > MAX_GENERATED_IMAGE_BYTES {
                return Err(failed(format!(
                    "The image backend returned an invalid size ({size} bytes)."
                )));
            }
            let Some((mime, extension)) = image_kind(&image.data) else {
                return Err(failed(
                    "The image backend returned an unsupported image format.".into(),
                ));
            };
            let name = match artifact["name"].as_str().filter(|_| index == 0) {
                Some(name) => {
                    let name = name.strip_prefix("artifact:").unwrap_or(name);
                    image_artifact_name(name, extension)
                }
                None => {
                    let base = artifact["baseName"].as_str().unwrap_or("image");
                    self.context.fresh_name(base, extension).await?
                }
            };
            let reference = self
                .context
                .write_artifact(&name, &image.data, Some(mime))
                .await?;
            let mut entry = Map::new();
            entry.insert("artifact".into(), reference);
            if let Some(prompt) = image.revised_prompt {
                entry.insert("revisedPrompt".into(), prompt.into());
            }
            images.push(Value::Object(entry));
        }
        Ok(json!({ "model": response.model, "images": images }))
    }
}

/// The bytes of an `artifacts.read` answer.
pub(super) fn file(bytes: &[u8], media_type: &str, name: &str) -> Value {
    json!({ "bytes": wire::bytes(bytes), "mediaType": media_type, "name": name })
}
