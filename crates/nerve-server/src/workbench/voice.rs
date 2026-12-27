//! Packs, read aloud and dictation: how they are connected, their operations and the two
//! audio routes.

use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Multipart, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use futures::stream;
use nerve_contracts::operations::*;
use nerve_contracts::{PackInstallStatus, PackState, SpeechSynthesizeRequest};
use nerve_pi::credentials::{
    CredentialStore, ProviderCredentials, Transcription as SidecarRecording,
};
use nerve_protocol::ports::{OperationRegistry, Register};
use nerve_workspace::ServiceError;
use nerve_workspace::packs::{PackActivity, PackListener, Packs, PacksOptions};
use nerve_workspace::voice::clips::ClipFolder;
use nerve_workspace::voice::{
    ChatGpt, ChatGptRequest, ChatGptResponse, ClipRecorder, ENGINE_IDLE_UNLOAD, NativeModels,
    Speech, SpeechDependencies, SpeechSession, Transcription, TranscriptionDependencies,
};
use serde_json::{Value, json};
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use super::{Dependencies, failed, internal, shaped};
use crate::effects::VoiceReconcile;
use crate::http::error::json_response;

const CHATGPT_PROVIDER: &str = "openai-codex";
const SPEECH_STREAM_CONTENT_TYPE: &str = "application/vnd.nerve.speech-stream";
/// Room for the longest text a request may hold, with every character escaped in JSON.
const MAX_SPEECH_REQUEST_BYTES: usize = 256 * 1024;
const FRAME_HEADER: u8 = 1;
const FRAME_PCM: u8 = 2;
const FRAME_ERROR: u8 = 3;
const FRAME_END: u8 = 4;
const FRAME_MARK: u8 = 5;

#[derive(Clone)]
pub struct Voice {
    packs: Packs,
    speech: Arc<Speech>,
    transcription: Arc<Transcription>,
}

impl Voice {
    /// Automatic dictation follows the ChatGPT sign-in, so a change of providers can
    /// change what is in effect.
    pub(super) fn reconcile_on_sign_in(&self) -> Box<dyn Fn() + Send + Sync> {
        let (transcription, runtime) = (self.transcription.clone(), Handle::current());
        Box::new(move || {
            let transcription = transcription.clone();
            runtime.spawn(async move { transcription.reconcile().await });
        })
    }

    /// Speech and dictation settings take effect before the save replies.
    pub(super) fn reconcile_on_save(&self) -> VoiceReconcile {
        let (speech, transcription) = (self.speech.clone(), self.transcription.clone());
        Box::new(move |read_aloud, dictation| {
            let (speech, transcription) = (speech.clone(), transcription.clone());
            Box::pin(async move {
                if read_aloud {
                    speech.reconcile().await;
                }
                if dictation {
                    transcription.reconcile().await;
                }
            })
        })
    }

    pub(super) async fn scan(&self) {
        self.packs.scan().await;
    }

    pub(super) async fn shutdown(&self) {
        self.packs.dispose().await;
        self.speech.dispose().await;
        self.transcription.dispose().await;
    }
}

struct ChatGptSignIn {
    store: Arc<CredentialStore>,
    credentials: Arc<ProviderCredentials>,
}

#[async_trait]
impl ChatGpt for ChatGptSignIn {
    async fn connected(&self) -> bool {
        match self.store.read(CHATGPT_PROVIDER).await {
            Ok(credential) => credential.is_some_and(|credential| credential["type"] == "oauth"),
            Err(error) => {
                tracing::warn!(%error, "the ChatGPT sign-in cannot be read");
                false
            }
        }
    }

    async fn access_token(&self) -> Result<Option<String>, ServiceError> {
        let access = self
            .credentials
            .openai_codex(CancellationToken::new())
            .await;
        Ok(access.map_err(internal)?.map(|access| access.access_token))
    }

    async fn send(
        &self,
        request: ChatGptRequest,
        cancel: CancellationToken,
    ) -> Result<ChatGptResponse, ServiceError> {
        let recording = SidecarRecording {
            url: request.url.to_owned(),
            access_token: request.access_token,
            account_id: request.account_id,
            fields: request.fields,
            file_name: request.file_name,
            mime_type: request.mime_type.to_owned(),
            audio: request.audio,
        };
        let response = self.credentials.transcribe(recording, cancel).await;
        let response = response.map_err(internal)?;
        Ok(ChatGptResponse {
            status: response.status,
            status_text: response.status_text,
            body: response.body,
        })
    }
}

/// What a change of a pack means for the rest.
struct Changed {
    notices: Arc<dyn nerve_workspace::ports::Notices>,
    activity: PackActivity,
    speech: Arc<Speech>,
    transcription: Arc<Transcription>,
    runtime: Handle,
}

#[async_trait]
impl PackListener for Changed {
    fn changed(&self, packs: &Packs, state: PackState) {
        self.notices
            .publish("packs.changed", json!({ "pack": &state }));
        self.activity.report(packs, &state);
        if matches!(
            state.status,
            PackInstallStatus::Installed | PackInstallStatus::NotInstalled
        ) {
            let speech = self.speech.clone();
            self.runtime.spawn(async move { speech.reconcile().await });
        }
        // Every status change can change readiness; an unchanged status is not republished.
        let transcription = self.transcription.clone();
        self.runtime
            .spawn(async move { transcription.reconcile().await });
    }

    async fn before_remove(&self, pack_id: &str) -> Result<(), ServiceError> {
        tokio::join!(
            self.speech.release_pack(pack_id),
            self.transcription.release_pack(pack_id)
        );
        Ok(())
    }
}

pub(super) fn start(
    registry: &mut dyn OperationRegistry,
    dependencies: &Dependencies<'_>,
) -> anyhow::Result<Voice> {
    let packs = Packs::new(PacksOptions::new(dependencies.home.join("packs")));
    // What a reading of the settings falls back to; it does not fail once loaded.
    let loaded = dependencies.settings.current().settings()?;
    let (settings, fallback) = (dependencies.settings.clone(), loaded.speech);
    let speech = Arc::new(Speech::new(SpeechDependencies {
        settings: Arc::new(move || {
            let settings = settings.current().settings();
            settings.map_or_else(|_| fallback.clone(), |settings| settings.speech)
        }),
        packs: Arc::new(packs.clone()),
        models: Arc::new(NativeModels),
        notices: dependencies.notices.clone(),
        idle_unload: ENGINE_IDLE_UNLOAD,
    }));
    // With NERVE_DICTATE_CLIPS=1 every dictation is kept for the benchmark.
    let clips = std::env::var("NERVE_DICTATE_CLIPS")
        .is_ok_and(|value| value == "1")
        .then(|| {
            Arc::new(ClipFolder {
                folder: dependencies.home.join("dictate-clips"),
                nerve_version: crate::lifecycle::VERSION.to_owned(),
            }) as Arc<dyn ClipRecorder>
        });
    let (settings, fallback) = (dependencies.settings.clone(), loaded.transcription);
    let transcription = Arc::new(Transcription::new(TranscriptionDependencies {
        settings: Arc::new(move || {
            let settings = settings.current().settings();
            settings.map_or_else(|_| fallback.clone(), |settings| settings.transcription)
        }),
        packs: Arc::new(packs.clone()),
        chatgpt: Arc::new(ChatGptSignIn {
            store: dependencies.credential_store.clone(),
            credentials: dependencies.credentials.clone(),
        }),
        local: Arc::new(NativeModels),
        notices: dependencies.notices.clone(),
        clips,
        idle_unload: ENGINE_IDLE_UNLOAD,
    }));
    packs.listen(Arc::new(Changed {
        notices: dependencies.notices.clone(),
        activity: PackActivity::new(dependencies.activities.clone()),
        speech: speech.clone(),
        transcription: transcription.clone(),
        runtime: Handle::current(),
    }));
    let voice = Voice {
        packs,
        speech,
        transcription,
    };
    register(registry, &voice)?;
    Ok(voice)
}

fn register(registry: &mut dyn OperationRegistry, voice: &Voice) -> super::Registered {
    let held = voice.packs.clone();
    registry.handle::<PacksList, _, _>(move |_, _| {
        let packs = held.clone();
        async move { shaped(json!({ "packs": packs.list() })) }
    })?;
    let held = voice.packs.clone();
    registry.handle::<PacksInstall, _, _>(move |_, params| {
        let packs = held.clone();
        async move {
            let params = serde_json::to_value(params).unwrap_or_default();
            let pack = packs.install(params["id"].as_str().unwrap_or_default());
            shaped(json!({ "pack": pack.map_err(failed)? }))
        }
    })?;
    let held = voice.packs.clone();
    registry.handle::<PacksCancel, _, _>(move |_, params| {
        let packs = held.clone();
        async move {
            let params = serde_json::to_value(params).unwrap_or_default();
            let pack = packs.cancel(params["id"].as_str().unwrap_or_default());
            shaped(json!({ "pack": pack.map_err(failed)? }))
        }
    })?;
    let held = voice.packs.clone();
    registry.handle::<PacksRemove, _, _>(move |_, params| {
        let packs = held.clone();
        async move {
            let params = serde_json::to_value(params).unwrap_or_default();
            let pack = packs.remove(params["id"].as_str().unwrap_or_default());
            shaped(json!({ "pack": pack.await.map_err(failed)? }))
        }
    })?;
    let held = voice.speech.clone();
    registry.handle::<SpeechStatus, _, _>(move |_, _| {
        let speech = held.clone();
        async move { shaped(json!({ "status": speech.status() })) }
    })?;
    let held = voice.speech.clone();
    registry.handle::<SpeechUnload, _, _>(move |_, _| {
        let speech = held.clone();
        async move { shaped(json!({ "status": speech.unload().await })) }
    })?;
    let held = voice.transcription.clone();
    registry.handle::<TranscriptionStatus, _, _>(move |_, _| {
        let transcription = held.clone();
        async move { shaped(transcription.status().await) }
    })?;
    let held = voice.transcription.clone();
    registry.handle::<TranscriptionUnload, _, _>(move |_, _| {
        let transcription = held.clone();
        async move { shaped(transcription.unload().await) }
    })?;
    Ok(())
}

fn refusal(status: u16, code: &str, message: &str, retryable: Option<bool>) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut error = json!({ "code": code, "message": message });
    if let Some(retryable) = retryable {
        error["retryable"] = retryable.into();
    }
    json_response(status, &json!({ "error": error }))
}

fn refused(error: ServiceError) -> Response {
    refusal(error.status, &error.code, &error.message, error.retryable)
}

fn frame(kind: u8, payload: &[u8]) -> Bytes {
    let length = u32::try_from(payload.len()).unwrap_or(u32::MAX);
    let mut frame = Vec::with_capacity(5 + payload.len());
    frame.push(kind);
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(payload);
    frame.into()
}

enum Reading {
    Header(SpeechSession),
    Sentences(SpeechSession),
    Done,
}

/// What ends a started reading. The old server gave these failures no code of their own.
fn stream_error(error: &ServiceError) -> Value {
    let (code, message) = match error.code.as_ref() {
        "CANCELLED" => ("SPEECH_FAILED", "This operation was aborted"),
        "INTERNAL_ERROR" => ("SPEECH_FAILED", error.message.as_ref()),
        code => (code, error.message.as_ref()),
    };
    json!({ "code": code, "message": message })
}

/// The frames of one reading. Dropping the stream drops the session, which ends it.
async fn next_frames(reading: Reading) -> Option<(Result<Bytes, std::io::Error>, Reading)> {
    match reading {
        Reading::Header(session) => {
            let header = json!({
                "sampleRate": session.sample_rate,
                "channels": 1,
                "format": "s16le",
            });
            let header = frame(FRAME_HEADER, header.to_string().as_bytes());
            Some((Ok(header), Reading::Sentences(session)))
        }
        Reading::Sentences(mut session) => match session.next().await {
            None => Some((Ok(frame(FRAME_END, &[])), Reading::Done)),
            Some(Err(error)) => {
                let error = stream_error(&error);
                let error = frame(FRAME_ERROR, error.to_string().as_bytes());
                Some((Ok(error), Reading::Done))
            }
            Some(Ok(chunk)) => {
                let mut mark = Vec::with_capacity(8);
                for position in [chunk.start, chunk.end] {
                    let position = u32::try_from(position).unwrap_or(u32::MAX);
                    mark.extend_from_slice(&position.to_le_bytes());
                }
                let samples: Vec<u8> = chunk
                    .samples
                    .iter()
                    .flat_map(|sample| sample.to_le_bytes())
                    .collect();
                let mut frames = frame(FRAME_MARK, &mark).to_vec();
                frames.extend_from_slice(&frame(FRAME_PCM, &samples));
                Some((Ok(frames.into()), Reading::Sentences(session)))
            }
        },
        Reading::Done => None,
    }
}

async fn synthesize(
    State(speech): State<Arc<Speech>>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    match body {
        Ok(body) => speak(&speech, &body).await,
        Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            refusal(413, "TOO_LARGE", "The speech request is too large.", None)
        }
        Err(error) => refusal(400, "INVALID_REQUEST", &error.body_text(), None),
    }
}

/// The answer to one reading request.
async fn speak(speech: &Speech, body: &[u8]) -> Response {
    let value = serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
    let parsed = nerve_contracts::normalize::<SpeechSynthesizeRequest>(&value).map_err(|issues| {
        let message = issues.0.first().map(|issue| issue.message.clone());
        message.unwrap_or_else(|| "Invalid speech request.".to_owned())
    });
    let request = parsed.and_then(|value| {
        serde_json::from_value::<SpeechSynthesizeRequest>(value).map_err(|error| error.to_string())
    });
    let request = match request {
        Ok(request) => request,
        Err(message) => return refusal(400, "INVALID_REQUEST", &message, None),
    };
    match speech.open(request, &CancellationToken::new()).await {
        Ok(session) => {
            let frames = stream::unfold(Reading::Header(session), next_frames);
            let headers = [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static(SPEECH_STREAM_CONTENT_TYPE),
                ),
                (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            ];
            (headers, Body::from_stream(frames)).into_response()
        }
        Err(error) => refused(error),
    }
}

async fn transcribe(State(voice): State<Voice>, mut form: Multipart) -> Response {
    let mut file = None;
    let mut duration = None;
    loop {
        let field = match form.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(error) => return refusal(500, "INTERNAL_ERROR", &error.body_text(), None),
        };
        match field.name() {
            Some("file") if file.is_none() && field.file_name().is_some() => {
                let mime = field.content_type().unwrap_or_default().to_owned();
                match field.bytes().await {
                    Ok(data) => file = Some((data.to_vec(), mime)),
                    Err(error) => {
                        return refusal(500, "INTERNAL_ERROR", &error.body_text(), None);
                    }
                }
            }
            Some("durationMs") if duration.is_none() => duration = field.text().await.ok(),
            _ => {}
        }
    }
    let Some((data, mime_type)) = file else {
        return refusal(400, "AUDIO_FILE_REQUIRED", "Audio file is required.", None);
    };
    let duration = duration.filter(|value| !nerve_compat::text::trim(value).is_empty());
    let duration_ms = match duration {
        None => None,
        Some(value) => match nerve_compat::text::trim(&value).parse::<f64>() {
            Ok(parsed) if parsed.is_finite() && parsed > 0.0 => Some(parsed),
            _ => {
                let message = "durationMs must be a positive number of milliseconds.";
                return refusal(400, "INVALID_DURATION", message, None);
            }
        },
    };
    let transcribed = voice
        .transcription
        .transcribe(data, &mime_type, duration_ms, CancellationToken::new())
        .await;
    match transcribed {
        Ok(response) => json_response(StatusCode::OK, &json!(response)),
        Err(error) => refused(error),
    }
}

fn speech_router(speech: Arc<Speech>) -> Router {
    Router::new()
        .route("/api/speech/synthesize", post(synthesize))
        .layer(DefaultBodyLimit::max(MAX_SPEECH_REQUEST_BYTES))
        .with_state(speech)
}

pub(super) fn router(voice: &Voice) -> Router {
    Router::new()
        .route("/api/transcription/audio", post(transcribe))
        // The service bounds the audio itself.
        .layer(DefaultBodyLimit::disable())
        .with_state(voice.clone())
        .merge(speech_router(voice.speech.clone()))
}

#[cfg(test)]
#[path = "tests/voice.rs"]
mod tests;
