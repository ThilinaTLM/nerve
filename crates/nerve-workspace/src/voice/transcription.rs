//! Dictation: resolves the model in effect (the setting, or Automatic), says whether
//! dictation is ready, and transcribes one clip at a time.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use nerve_compat::text;
use nerve_contracts::{
    AudioTranscriptionResponse, DictationNotReadyReason, DictationState, DictationStateVariant0,
    DictationStateVariant1, PackDefinition, PackInstallStatus, PackKind, TranscriptionEngineState,
    TranscriptionEngineStatus, TranscriptionModel, TranscriptionModelSelection,
    TranscriptionSettings, TranscriptionStatusResult,
};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use super::audio::{self, Audio};
use super::clips::DictationClip;
use super::on_demand::{Engine, Host, LoadError, OnDemand, Resolved, State};
use super::vocabulary::correct_vocabulary;
use crate::ServiceError;
use crate::ports::Notices;

const BEST_CHATGPT_MODEL: TranscriptionModel = TranscriptionModel::Gpt4oTranscribe;
const BEST_LOCAL_PACK: &str = "parakeet-tdt-0.6b-v3";
const FALLBACK_LOCAL_PACK: &str = "parakeet-tdt-110m-en";
const CHATGPT_URL: &str = "https://chatgpt.com/backend-api/transcribe";

/// The catalog packs and what of them is installed.
pub trait PackFiles: Send + Sync {
    fn catalog(&self) -> &[PackDefinition];
    fn status(&self, pack_id: &str) -> PackInstallStatus;
    fn directory(&self, pack_id: &str) -> Option<PathBuf>;
    /// The shared library of an installed runtime pack.
    fn runtime_library(&self, pack_id: &str) -> Option<PathBuf>;
}

/// Where an installed local model's files are.
#[derive(Clone, Debug)]
pub struct LocalFiles {
    pub pack_id: String,
    pub runtime_library: PathBuf,
    pub encoder: PathBuf,
    pub decoder_joint: PathBuf,
    pub preprocessor: PathBuf,
    pub vocab: PathBuf,
}

impl Resolved for LocalFiles {
    fn pack_id(&self) -> &str {
        &self.pack_id
    }
}

/// Speech-to-text models on this computer.
#[async_trait]
pub trait LocalModels: Send + Sync {
    /// Whether this machine can run them.
    fn available(&self) -> bool;
    async fn load(
        &self,
        files: LocalFiles,
        cancel: CancellationToken,
    ) -> Result<Box<dyn LocalModel>, String>;
}

#[async_trait]
pub trait LocalModel: Send + Sync {
    /// `samples` are 16 kHz mono PCM16.
    async fn transcribe(
        &self,
        samples: Vec<i16>,
        cancel: CancellationToken,
    ) -> Result<String, String>;
    async fn close(&self);
}

pub struct ChatGptRequest {
    pub url: &'static str,
    pub access_token: String,
    pub account_id: String,
    pub fields: Vec<(String, String)>,
    pub file_name: String,
    pub mime_type: &'static str,
    pub audio: Vec<u8>,
}

pub struct ChatGptResponse {
    pub status: u16,
    pub status_text: String,
    pub body: String,
}

/// The signed-in ChatGPT account, and the sidecar that can talk to it
/// (`chatgpt.transcribe`): ChatGPT refuses other HTTP clients.
#[async_trait]
pub trait ChatGpt: Send + Sync {
    /// Whether the `openai-codex` credential is an OAuth sign-in.
    async fn connected(&self) -> bool;
    /// The current access token, refreshed when needed.
    async fn access_token(&self) -> Result<Option<String>, ServiceError>;
    async fn send(
        &self,
        request: ChatGptRequest,
        cancel: CancellationToken,
    ) -> Result<ChatGptResponse, ServiceError>;
}

pub trait ClipRecorder: Send + Sync {
    fn record(&self, clip: DictationClip);
}

pub struct TranscriptionDependencies {
    pub settings: Arc<dyn Fn() -> TranscriptionSettings + Send + Sync>,
    pub packs: Arc<dyn PackFiles>,
    pub chatgpt: Arc<dyn ChatGpt>,
    pub local: Arc<dyn LocalModels>,
    pub notices: Arc<dyn Notices>,
    pub clips: Option<Arc<dyn ClipRecorder>>,
    pub idle_unload: Duration,
}

struct LocalEngine {
    model: Box<dyn LocalModel>,
    /// A cancelled clip keeps running after its request left, so calls take turns.
    calls: tokio::sync::Mutex<()>,
}

#[async_trait]
impl Engine for LocalEngine {
    async fn unload(&self) {
        let _turn = self.calls.lock().await;
        self.model.close().await;
    }
}

struct Running {
    cancel: CancellationToken,
    done: watch::Receiver<bool>,
}

struct Inner {
    dependencies: TranscriptionDependencies,
    running: Mutex<Option<Running>>,
    /// The last published status; publications keep their order.
    published: tokio::sync::Mutex<Option<TranscriptionStatusResult>>,
}

struct Lifecycle {
    inner: Weak<Inner>,
    lifecycle: std::sync::OnceLock<Weak<OnDemand<LocalEngine, LocalFiles>>>,
}

#[async_trait]
impl Host<LocalEngine, LocalFiles> for Lifecycle {
    async fn load(
        &self,
        files: LocalFiles,
        cancel: CancellationToken,
    ) -> Result<LocalEngine, String> {
        let inner = self.inner.upgrade().ok_or("The server is stopping")?;
        let model = inner.dependencies.local.load(files, cancel).await?;
        Ok(LocalEngine {
            model,
            calls: tokio::sync::Mutex::new(()),
        })
    }

    fn is_active(&self) -> bool {
        self.inner.upgrade().is_some_and(|inner| {
            inner
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_some()
        })
    }

    async fn stop_active(&self) {
        let done = self.inner.upgrade().and_then(|inner| {
            let running = inner.running.lock().unwrap_or_else(PoisonError::into_inner);
            running.as_ref().map(|running| {
                running.cancel.cancel();
                running.done.clone()
            })
        });
        if let Some(mut done) = done {
            // An error means the request is gone, which is also done.
            let _ = done.wait_for(|done| *done).await;
        }
    }

    fn changed(&self) {
        let lifecycle = self.lifecycle.get().and_then(Weak::upgrade);
        if let (Some(inner), Some(lifecycle)) = (self.inner.upgrade(), lifecycle) {
            let service = Transcription { lifecycle, inner };
            tokio::spawn(async move { service.publish().await });
        }
    }

    fn pack_requires(&self, pack_id: &str, required: &str) -> bool {
        self.inner.upgrade().is_some_and(|inner| {
            pack(&*inner.dependencies.packs, pack_id)
                .is_some_and(|pack| pack.requires.iter().any(|id| id == required))
        })
    }
}

#[derive(Clone)]
pub struct Transcription {
    lifecycle: Arc<OnDemand<LocalEngine, LocalFiles>>,
    inner: Arc<Inner>,
}

fn pack<'a>(packs: &'a dyn PackFiles, id: &str) -> Option<&'a PackDefinition> {
    packs.catalog().iter().find(|pack| pack.id == id)
}

/// The pack and the packs it needs.
fn plan(packs: &dyn PackFiles, id: &str) -> Vec<String> {
    let mut plan = vec![id.to_owned()];
    if let Some(pack) = pack(packs, id) {
        plan.extend(pack.requires.iter().cloned());
    }
    plan
}

fn reason_message(reason: DictationNotReadyReason) -> &'static str {
    match reason {
        DictationNotReadyReason::Off => {
            "Dictation is turned off. Turn it on in Settings › App › Dictation."
        }
        DictationNotReadyReason::ChatgptNotConnected => {
            "Connect ChatGPT in Settings › Providers to dictate with this model, or pick a model on this computer in Settings › App › Dictation."
        }
        DictationNotReadyReason::ModelNotInstalled => {
            "The dictation model is not downloaded. Download it in Settings › App › Dictation."
        }
        DictationNotReadyReason::ModelDownloading => "The dictation model is still downloading.",
        DictationNotReadyReason::UnsupportedPlatform => {
            "Local dictation is not supported on this computer. Pick a ChatGPT model in Settings › App › Dictation."
        }
    }
}

fn not_ready(reason: DictationNotReadyReason) -> ServiceError {
    ServiceError::new(409, "DICTATION_NOT_READY", reason_message(reason))
        .with_details(json!({ "reason": reason }))
}

fn cancelled() -> ServiceError {
    ServiceError::new(499, "CANCELLED", "Cancelled")
}

/// The request fields of a ChatGPT model, after `file` and `duration_ms`.
fn request_fields(
    model: TranscriptionModel,
    settings: &TranscriptionSettings,
) -> Vec<(String, String)> {
    let mut fields = vec![("model".to_owned(), model.as_str().to_owned())];
    let mut add = |name: &str, value: String| fields.push((name.to_owned(), value));
    if model == TranscriptionModel::GptTranscribe {
        for language in &settings.languages {
            add("languages[]", language.clone());
        }
        for term in &settings.vocabulary {
            add("keywords[]", term.clone());
        }
        return fields;
    }
    let mut context = Vec::new();
    if !settings.languages.is_empty() {
        context.push(format!(
            "Expected languages: {}.",
            settings.languages.join(", ")
        ));
    }
    if !settings.vocabulary.is_empty() {
        context.push(format!(
            "Use these exact spellings when spoken: {}.",
            settings.vocabulary.join(", ")
        ));
    }
    if !context.is_empty() {
        add("prompt", context.join(" "));
    }
    fields
}

/// The ChatGPT account id inside an OAuth access token.
fn account_id(access_token: &str) -> Option<String> {
    let payload = access_token.split('.').nth(1)?.trim_end_matches('=');
    let claims = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    let claims: Value = serde_json::from_slice(&claims).ok()?;
    claims["https://api.openai.com/auth"]["chatgpt_account_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

struct Transcribed {
    text: String,
    /// Before vocabulary correction.
    raw: Option<String>,
}

fn empty(message: &str) -> ServiceError {
    ServiceError::new(502, "EMPTY_TRANSCRIPTION", message)
}

impl Transcription {
    pub fn new(dependencies: TranscriptionDependencies) -> Self {
        let idle = dependencies.idle_unload;
        let inner = Arc::new(Inner {
            dependencies,
            running: Mutex::default(),
            published: tokio::sync::Mutex::default(),
        });
        let host = Arc::new(Lifecycle {
            inner: Arc::downgrade(&inner),
            lifecycle: std::sync::OnceLock::new(),
        });
        let lifecycle = OnDemand::new(host.clone(), idle);
        let _ = host.lifecycle.set(Arc::downgrade(&lifecycle));
        Self { lifecycle, inner }
    }

    pub async fn status(&self) -> TranscriptionStatusResult {
        let connected = self.inner.dependencies.chatgpt.connected().await;
        let dictation = self.dictation_of(&(self.inner.dependencies.settings)(), connected);
        let model = match &dictation {
            DictationState::Variant0(ready) => &ready.model,
            DictationState::Variant1(not) => &not.model,
        };
        let mut engine = TranscriptionEngineStatus {
            state: TranscriptionEngineState::Idle,
            pack_id: None,
            reason: None,
        };
        if let TranscriptionModelSelection::Local { pack } = model {
            engine.pack_id = Some(pack.clone());
            let (state, failure) = self.lifecycle.state_for(pack);
            engine.state = match state {
                State::NotLoaded => TranscriptionEngineState::Idle,
                State::Loading => TranscriptionEngineState::Loading,
                State::Ready => TranscriptionEngineState::Ready,
                State::Failed => TranscriptionEngineState::Failed,
            };
            engine.reason = failure
                .map(|failure| format!("The dictation model could not be loaded: {failure}"));
        }
        TranscriptionStatusResult { dictation, engine }
    }

    pub async fn dictation(&self) -> DictationState {
        self.status().await.dictation
    }

    fn dictation_of(&self, settings: &TranscriptionSettings, connected: bool) -> DictationState {
        let packs = &*self.inner.dependencies.packs;
        let model = settings
            .model
            .clone()
            .unwrap_or_else(|| self.automatic(connected));
        let reason = if !settings.enabled {
            Some(DictationNotReadyReason::Off)
        } else {
            match &model {
                TranscriptionModelSelection::Chatgpt { .. } => {
                    (!connected).then_some(DictationNotReadyReason::ChatgptNotConnected)
                }
                // A saved id that is not a transcription model has nothing to install.
                TranscriptionModelSelection::Local { pack: id }
                    if pack(packs, id).is_none_or(|pack| pack.transcription.is_none()) =>
                {
                    Some(DictationNotReadyReason::ModelNotInstalled)
                }
                TranscriptionModelSelection::Local { pack: id } if !self.supported(id) => {
                    Some(DictationNotReadyReason::UnsupportedPlatform)
                }
                TranscriptionModelSelection::Local { pack: id } => {
                    let plan = plan(packs, id);
                    if plan
                        .iter()
                        .any(|id| packs.status(id) == PackInstallStatus::Downloading)
                    {
                        Some(DictationNotReadyReason::ModelDownloading)
                    } else {
                        (!plan
                            .iter()
                            .all(|id| packs.status(id) == PackInstallStatus::Installed))
                        .then_some(DictationNotReadyReason::ModelNotInstalled)
                    }
                }
            }
        };
        match reason {
            Some(reason) => DictationStateVariant1 {
                ready: Default::default(),
                reason,
                model,
            }
            .into(),
            None => DictationStateVariant0 {
                ready: Default::default(),
                model,
            }
            .into(),
        }
    }

    /// The best ChatGPT model when signed in, else the best installed local model, else
    /// the best local model offered here.
    fn automatic(&self, connected: bool) -> TranscriptionModelSelection {
        if connected {
            return TranscriptionModelSelection::Chatgpt {
                id: BEST_CHATGPT_MODEL,
            };
        }
        let packs = &*self.inner.dependencies.packs;
        let candidates: Vec<_> = [BEST_LOCAL_PACK, FALLBACK_LOCAL_PACK]
            .into_iter()
            .filter(|id| self.supported(id))
            .collect();
        let chosen = candidates
            .iter()
            .find(|id| packs.status(id) == PackInstallStatus::Installed)
            .or_else(|| candidates.first())
            .copied()
            .unwrap_or(FALLBACK_LOCAL_PACK);
        TranscriptionModelSelection::Local {
            pack: chosen.to_owned(),
        }
    }

    /// Whether the model and its runtime have a build for this machine.
    fn supported(&self, id: &str) -> bool {
        let dependencies = &self.inner.dependencies;
        let packs = &*dependencies.packs;
        dependencies.local.available()
            && pack(packs, id).is_some_and(|pack| pack.transcription.is_some())
            && plan(packs, id)
                .iter()
                .all(|id| packs.status(id) != PackInstallStatus::Unsupported)
    }

    fn local_files(&self, id: &str) -> Option<LocalFiles> {
        let packs = &*self.inner.dependencies.packs;
        let definition = pack(packs, id)?;
        let files = &definition.transcription.as_ref()?.files;
        let directory = packs.directory(id)?;
        let mut runtime = None;
        for required in &definition.requires {
            if pack(packs, required).is_some_and(|pack| pack.kind == PackKind::Runtime) {
                runtime = Some(packs.runtime_library(required)?);
            }
        }
        Some(LocalFiles {
            pack_id: id.to_owned(),
            runtime_library: runtime?,
            encoder: directory.join(&files.encoder),
            decoder_joint: directory.join(&files.decoder_joint),
            preprocessor: directory.join(&files.preprocessor),
            vocab: directory.join(&files.vocab),
        })
    }

    /// Transcribes one uploaded clip with the model in effect.
    pub async fn transcribe(
        &self,
        data: Vec<u8>,
        mime_type: &str,
        duration_ms: Option<f64>,
        cancel: CancellationToken,
    ) -> Result<AudioTranscriptionResponse, ServiceError> {
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let audio = audio::validate(data, mime_type, duration_ms)?;
        let settings = (self.inner.dependencies.settings)();
        if !settings.enabled {
            return Err(ServiceError::new(
                409,
                "DICTATION_DISABLED",
                reason_message(DictationNotReadyReason::Off),
            ));
        }
        let connected = self.inner.dependencies.chatgpt.connected().await;
        let model = match self.dictation_of(&settings, connected) {
            DictationState::Variant0(ready) => ready.model,
            DictationState::Variant1(not) => return Err(not_ready(not.reason)),
        };
        let id = match &model {
            TranscriptionModelSelection::Chatgpt { id } => {
                let result = tokio::select! {
                    result = self.chatgpt(*id, &audio, &settings, cancel.clone()) => result,
                    () = cancel.cancelled() => Err(cancelled()),
                };
                return self.settle(audio, &settings, &model, &cancel, result);
            }
            TranscriptionModelSelection::Local { pack } => pack,
        };
        let not_installed = || not_ready(DictationNotReadyReason::ModelNotInstalled);
        let files = self.local_files(id).ok_or_else(not_installed)?;
        // A child, so that unloading stops this clip without cancelling the caller.
        let stop = cancel.child_token();
        let (done, finished) = watch::channel(false);
        {
            let mut running = self
                .inner
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if running.is_some() {
                return Err(ServiceError::new(
                    429,
                    "DICTATION_BUSY",
                    "Another recording is being transcribed.",
                )
                .retryable());
            }
            *running = Some(Running {
                cancel: stop.clone(),
                done: finished,
            });
        }
        self.lifecycle.cancel_idle();
        // A task of its own: a caller that goes away must not leave the service busy.
        let service = self.clone();
        let lifecycle = self.lifecycle.clone();
        let guard = stop.clone().drop_guard();
        let task = tokio::spawn(async move {
            let result = match lifecycle.ensure_loaded(files, &stop).await {
                Ok(engine) => {
                    let result = service
                        .local(&engine, &audio, &settings, stop.clone())
                        .await;
                    service.settle(audio, &settings, &model, &stop, result)
                }
                Err(LoadError::Cancelled) => Err(cancelled()),
                Err(LoadError::Failed(message)) => Err(ServiceError::new(
                    503,
                    "DICTATION_ENGINE_FAILED",
                    format!(
                        "The dictation model could not be loaded: {message} Check the model in Settings › App › Dictation."
                    ),
                )),
            };
            service
                .inner
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            let _ = done.send(true);
            lifecycle.schedule_idle();
            result
        });
        let result = task.await;
        drop(guard);
        result.map_err(|error| ServiceError::internal(error.to_string()))?
    }

    async fn local(
        &self,
        engine: &LocalEngine,
        audio: &Audio,
        settings: &TranscriptionSettings,
        cancel: CancellationToken,
    ) -> Result<Transcribed, ServiceError> {
        if audio.extension != "wav" {
            return Err(ServiceError::new(
                400,
                "UNSUPPORTED_AUDIO_TYPE",
                "Local dictation needs a WAV recording.",
            ));
        }
        let samples = audio::parse_wav_pcm16(&audio.data)?;
        let raw = {
            let _turn = engine.calls.lock().await;
            if cancel.is_cancelled() {
                return Err(cancelled());
            }
            engine
                .model
                .transcribe(samples, cancel.clone())
                .await
                .map_err(|error| {
                    if cancel.is_cancelled() {
                        cancelled()
                    } else {
                        ServiceError::internal(error)
                    }
                })?
        };
        let text = correct_vocabulary(text::trim(&raw), &settings.vocabulary);
        if text.is_empty() {
            return Err(empty("No speech was recognized in the recording."));
        }
        Ok(Transcribed {
            text,
            raw: Some(raw),
        })
    }

    async fn chatgpt(
        &self,
        model: TranscriptionModel,
        audio: &Audio,
        settings: &TranscriptionSettings,
        cancel: CancellationToken,
    ) -> Result<Transcribed, ServiceError> {
        let chatgpt = &self.inner.dependencies.chatgpt;
        let not_configured = || {
            ServiceError::new(
                401,
                "CHATGPT_SUBSCRIPTION_AUTH_REQUIRED",
                "ChatGPT audio input is not configured. Connect the OpenAI Codex OAuth provider first.",
            )
        };
        if !chatgpt.connected().await {
            return Err(not_configured());
        }
        let token = chatgpt
            .access_token()
            .await?
            .filter(|token| !token.is_empty())
            .ok_or_else(not_configured)?;
        let account = account_id(&token).ok_or_else(|| {
            ServiceError::new(
                401,
                "CHATGPT_ACCOUNT_ID_MISSING",
                "Could not determine the ChatGPT account id from the stored OAuth access token. Reconnect OpenAI Codex auth.",
            )
        })?;
        let duration = nerve_compat::number::math_round(audio.duration_ms).max(1.0);
        let mut fields = vec![(
            "duration_ms".to_owned(),
            nerve_compat::number::to_js_string(duration),
        )];
        fields.extend(request_fields(model, settings));
        let response = chatgpt
            .send(
                ChatGptRequest {
                    url: CHATGPT_URL,
                    access_token: token,
                    account_id: account,
                    fields,
                    file_name: format!("whisper.{}", audio.extension),
                    mime_type: audio.mime_type,
                    audio: audio.data.clone(),
                },
                cancel,
            )
            .await?;
        let refused = match response.status {
            401 => Some((
                "CHATGPT_SUBSCRIPTION_AUTH_REJECTED",
                "ChatGPT rejected the stored OAuth token. Reconnect OpenAI Codex auth.",
            )),
            429 => Some((
                "TRANSCRIPTION_RATE_LIMITED",
                "ChatGPT transcription is rate limited. Try again shortly.",
            )),
            _ => None,
        };
        if let Some((code, message)) = refused {
            return Err(ServiceError::new(response.status, code, message));
        }
        if !(200..300).contains(&response.status) {
            let detail = if response.body.is_empty() {
                &response.status_text
            } else {
                &response.body
            };
            return Err(ServiceError::new(
                response.status,
                "TRANSCRIPTION_FAILED",
                format!(
                    "ChatGPT transcription failed ({}): {detail}",
                    response.status
                ),
            ));
        }
        let parsed: AudioTranscriptionResponse = serde_json::from_str(&response.body)
            .map_err(|error| ServiceError::internal(error.to_string()))?;
        let text = text::trim(&parsed.text).to_owned();
        if text.is_empty() {
            return Err(empty("ChatGPT returned an empty transcription."));
        }
        Ok(Transcribed { text, raw: None })
    }

    /// Hands the clip and its outcome to the recorder. Cancelled ones are not kept.
    fn settle(
        &self,
        audio: Audio,
        settings: &TranscriptionSettings,
        model: &TranscriptionModelSelection,
        cancel: &CancellationToken,
        result: Result<Transcribed, ServiceError>,
    ) -> Result<AudioTranscriptionResponse, ServiceError> {
        let response = result
            .as_ref()
            .map(|done| AudioTranscriptionResponse {
                text: done.text.clone(),
            })
            .map_err(Clone::clone);
        let dependencies = &self.inner.dependencies;
        let aborted = result.is_err() && cancel.is_cancelled();
        if let Some(clips) = dependencies.clips.as_ref().filter(|_| !aborted) {
            let (provider, id, pack_version) = match model {
                TranscriptionModelSelection::Chatgpt { id } => {
                    ("chatgpt", id.as_str().to_owned(), None)
                }
                TranscriptionModelSelection::Local { pack: id } => (
                    "local",
                    id.clone(),
                    pack(&*dependencies.packs, id).map(|pack| pack.version.clone()),
                ),
            };
            let error = result.as_ref().err().map(|error| {
                if error.code == "INTERNAL_ERROR" {
                    "ENGINE_ERROR".to_owned()
                } else {
                    error.code.clone()
                }
            });
            let done = result.ok();
            clips.record(DictationClip {
                created_at_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_millis() as i64),
                audio: audio.data,
                extension: audio.extension,
                duration_ms: audio.duration_ms,
                provider,
                model: id,
                pack_version,
                raw_text: done
                    .as_ref()
                    .map(|done| done.raw.clone().unwrap_or_else(|| done.text.clone())),
                text: done.map(|done| done.text),
                vocabulary_terms: settings.vocabulary.len(),
                languages: settings.languages.clone(),
                error,
            });
        }
        response
    }

    /// Publishes the status when it changed.
    async fn publish(&self) -> TranscriptionStatusResult {
        let mut published = self.inner.published.lock().await;
        let status = self.status().await;
        if published.as_ref() != Some(&status) {
            *published = Some(status.clone());
            self.inner
                .dependencies
                .notices
                .publish("transcription.changed", json!(status));
        }
        status
    }

    /// Drops the loaded local model, after a running clip has stopped.
    pub async fn unload(&self) -> TranscriptionStatusResult {
        self.lifecycle.unload().await;
        self.publish().await
    }

    /// Re-reads settings, packs and the sign-in: unloads a model no longer in effect.
    pub async fn reconcile(&self) {
        let status = self.status().await;
        let wanted = match &status.dictation {
            DictationState::Variant0(ready) => match &ready.model {
                TranscriptionModelSelection::Local { pack } => Some(pack.as_str()),
                TranscriptionModelSelection::Chatgpt { .. } => None,
            },
            DictationState::Variant1(_) => None,
        };
        self.lifecycle.reconcile(wanted).await;
        self.publish().await;
    }

    /// Unloads the engine when it runs from `pack_id`, before its files are deleted.
    pub async fn release_pack(&self, pack_id: &str) {
        self.lifecycle.release_pack(pack_id).await;
    }

    pub async fn dispose(&self) {
        self.lifecycle.unload().await;
    }
}

#[cfg(test)]
#[path = "tests/transcription.rs"]
mod tests;
