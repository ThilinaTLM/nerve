//! Read aloud: one reading at a time (a new one replaces the running one) on a local
//! model that loads on demand.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use async_trait::async_trait;
use nerve_contracts::{
    PackKind, SpeechEngineSelection, SpeechEngineState, SpeechSettings, SpeechStatusType,
    SpeechSynthesizeRequest,
};
use serde_json::json;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use super::on_demand::{Engine, Host, LoadError, OnDemand, Resolved, State};
use super::splitter::{SentenceSpan, split_sentence_spans};
use super::transcription::PackFiles;
use crate::ServiceError;
use crate::ports::Notices;

/// How long a new reading waits for the one it replaces to stop.
const TAKE_OVER_TIMEOUT: Duration = Duration::from_secs(5);

/// Where an installed speech model's files are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechFiles {
    pub pack_id: String,
    pub sample_rate: u32,
    pub voices: Vec<String>,
    pub default_voice: String,
    pub runtime_library: PathBuf,
    pub model: PathBuf,
    pub voices_dir: PathBuf,
}

impl Resolved for SpeechFiles {
    fn pack_id(&self) -> &str {
        &self.pack_id
    }
}

/// Text-to-speech models on this computer.
#[async_trait]
pub trait SpeechModels: Send + Sync {
    /// Whether this machine can run them.
    fn available(&self) -> bool;
    async fn load(
        &self,
        files: SpeechFiles,
        cancel: CancellationToken,
    ) -> Result<Box<dyn SpeechModel>, String>;
}

#[async_trait]
pub trait SpeechModel: Send + Sync {
    /// Mono PCM16 of one sentence and its sample rate.
    async fn synthesize(
        &self,
        text: String,
        voice: String,
        speed: f32,
        cancel: CancellationToken,
    ) -> Result<(u32, Vec<i16>), String>;
    async fn close(&self);
}

pub struct SpeechDependencies {
    pub settings: Arc<dyn Fn() -> SpeechSettings + Send + Sync>,
    pub packs: Arc<dyn PackFiles>,
    pub models: Arc<dyn SpeechModels>,
    pub notices: Arc<dyn Notices>,
    pub idle_unload: Duration,
}

/// One sentence of a reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechChunk {
    pub sample_rate: u32,
    pub samples: Vec<i16>,
    /// `[start, end)` of the request text this chunk speaks, in UTF-16 units.
    pub start: usize,
    pub end: usize,
}

struct LocalSpeech {
    model: Arc<dyn SpeechModel>,
    /// A stopped reading's sentence keeps running after its listener left, so calls
    /// take turns.
    calls: Arc<tokio::sync::Mutex<()>>,
}

#[async_trait]
impl Engine for LocalSpeech {
    async fn unload(&self) {
        let _turn = self.calls.lock().await;
        self.model.close().await;
    }
}

#[derive(Clone)]
struct Current {
    id: u64,
    cancel: CancellationToken,
    /// True once this reading and the ones it replaced have stopped.
    done: watch::Receiver<bool>,
}

#[derive(Default)]
struct Sessions {
    current: Option<Current>,
    last_id: u64,
}

struct Inner {
    dependencies: SpeechDependencies,
    sessions: Mutex<Sessions>,
    published: Mutex<Option<SpeechStatusType>>,
}

impl Inner {
    fn sessions(&self) -> MutexGuard<'_, Sessions> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Lifecycle {
    inner: Weak<Inner>,
    lifecycle: std::sync::OnceLock<Weak<OnDemand<LocalSpeech, SpeechFiles>>>,
}

#[async_trait]
impl Host<LocalSpeech, SpeechFiles> for Lifecycle {
    async fn load(
        &self,
        files: SpeechFiles,
        cancel: CancellationToken,
    ) -> Result<LocalSpeech, String> {
        let inner = self.inner.upgrade().ok_or("The server is stopping")?;
        let model = inner.dependencies.models.load(files, cancel).await?;
        Ok(LocalSpeech {
            model: Arc::from(model),
            calls: Arc::default(),
        })
    }

    fn is_active(&self) -> bool {
        self.inner
            .upgrade()
            .is_some_and(|inner| inner.sessions().current.is_some())
    }

    async fn stop_active(&self) {
        let done = self.inner.upgrade().and_then(|inner| {
            let sessions = inner.sessions();
            sessions.current.as_ref().map(|current| {
                current.cancel.cancel();
                current.done.clone()
            })
        });
        if let Some(mut done) = done {
            // An error means the reading is gone, which is also done.
            let _ = done.wait_for(|done| *done).await;
        }
    }

    fn changed(&self) {
        let lifecycle = self.lifecycle.get().and_then(Weak::upgrade);
        if let (Some(inner), Some(lifecycle)) = (self.inner.upgrade(), lifecycle) {
            Speech { lifecycle, inner }.publish();
        }
    }

    fn pack_requires(&self, pack_id: &str, required: &str) -> bool {
        self.inner.upgrade().is_some_and(|inner| {
            let catalog = inner.dependencies.packs.catalog();
            catalog
                .iter()
                .find(|pack| pack.id == pack_id)
                .is_some_and(|pack| pack.requires.iter().any(|id| id == required))
        })
    }
}

struct Unavailable {
    reason: String,
    pack_id: Option<String>,
}

/// The busy lock of one reading.
struct Lock {
    speech: Speech,
    id: u64,
    cancel: CancellationToken,
    /// A reading stopped before its chunks are read has nothing to wait for.
    streaming: AtomicBool,
    release: Mutex<Option<(watch::Sender<bool>, Option<Current>)>>,
}

impl Lock {
    fn close(&self) {
        let release = self
            .release
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some((done, previous)) = release else {
            return;
        };
        self.cancel.cancel();
        {
            let mut sessions = self.speech.inner.sessions();
            if sessions.current.as_ref().is_some_and(|c| c.id == self.id) {
                sessions.current = None;
            }
        }
        // Done once the predecessor is done too, so a superseded waiter never lets
        // its successor overlap the reading before it.
        match previous.filter(|previous| !*previous.done.borrow()) {
            Some(mut previous) => {
                tokio::spawn(async move {
                    let _ = previous.done.wait_for(|done| *done).await;
                    let _ = done.send(true);
                });
            }
            None => {
                let _ = done.send(true);
            }
        }
        self.speech.lifecycle.schedule_idle();
    }
}

/// A request dropped before it has its reading must not keep the lock.
impl Drop for Lock {
    fn drop(&mut self) {
        self.close();
    }
}

/// A started reading. Dropping it releases the busy lock.
pub struct SpeechSession {
    pub sample_rate: u32,
    lock: Arc<Lock>,
    engine: Arc<LocalSpeech>,
    sentences: VecDeque<SentenceSpan>,
    voice: String,
    speed: f32,
}

impl SpeechSession {
    /// The next sentence as it is synthesized; `None` once all are read. An error or
    /// the end releases the busy lock.
    pub async fn next(&mut self) -> Option<Result<SpeechChunk, ServiceError>> {
        self.lock.streaming.store(true, Ordering::SeqCst);
        let Some(sentence) = self.sentences.pop_front() else {
            self.lock.close();
            return None;
        };
        let result = self.synthesize(sentence).await;
        if result.is_err() {
            self.sentences.clear();
            self.lock.close();
        }
        Some(result)
    }

    async fn synthesize(&self, sentence: SentenceSpan) -> Result<SpeechChunk, ServiceError> {
        let cancel = self.lock.cancel.clone();
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let turn = self.engine.calls.clone().lock_owned().await;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let model = self.engine.model.clone();
        let (voice, speed, token) = (self.voice.clone(), self.speed, cancel.clone());
        // In its own task, so that the turn is kept until the model has stopped.
        let call = tokio::spawn(async move {
            let _turn = turn;
            model.synthesize(sentence.text, voice, speed, token).await
        });
        let result = call
            .await
            .map_err(|error| ServiceError::internal(error.to_string()))?;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let (sample_rate, samples) = result.map_err(ServiceError::internal)?;
        Ok(SpeechChunk {
            sample_rate,
            samples,
            start: sentence.start,
            end: sentence.end,
        })
    }

    pub fn close(&self) {
        self.lock.close();
    }
}

impl Drop for SpeechSession {
    fn drop(&mut self) {
        self.lock.close();
    }
}

fn cancelled() -> ServiceError {
    ServiceError::new(499, "CANCELLED", "Cancelled")
}

fn load_failure(message: &str) -> String {
    format!("The speech model could not be loaded: {message}")
}

#[derive(Clone)]
pub struct Speech {
    lifecycle: Arc<OnDemand<LocalSpeech, SpeechFiles>>,
    inner: Arc<Inner>,
}

impl Speech {
    pub fn new(dependencies: SpeechDependencies) -> Self {
        let idle = dependencies.idle_unload;
        let inner = Arc::new(Inner {
            dependencies,
            sessions: Mutex::default(),
            published: Mutex::default(),
        });
        let host = Arc::new(Lifecycle {
            inner: Arc::downgrade(&inner),
            lifecycle: std::sync::OnceLock::new(),
        });
        let lifecycle = OnDemand::new(host.clone(), idle);
        let _ = host.lifecycle.set(Arc::downgrade(&lifecycle));
        Self { lifecycle, inner }
    }

    fn resolve(&self, settings: &SpeechSettings) -> Result<SpeechFiles, Unavailable> {
        let unavailable = |reason: &str, pack_id: Option<&str>| Unavailable {
            reason: reason.to_owned(),
            pack_id: pack_id.map(str::to_owned),
        };
        if !settings.enabled {
            return Err(unavailable("Read aloud is turned off.", None));
        }
        if !self.inner.dependencies.models.available() {
            return Err(unavailable(
                "Read aloud is not supported on this machine.",
                None,
            ));
        }
        let Some(SpeechEngineSelection::Local { pack: pack_id }) = &settings.engine else {
            return Err(unavailable("No speech model is selected.", None));
        };
        let id = Some(pack_id.as_str());
        let packs = &self.inner.dependencies.packs;
        let catalog = packs.catalog();
        let found = catalog
            .iter()
            .find(|pack| pack.id == *pack_id)
            .and_then(|pack| Some((pack, pack.speech.as_ref()?)));
        let Some((pack, speech)) = found else {
            let reason = format!("Unknown speech model: {pack_id}.");
            return Err(unavailable(&reason, id));
        };
        let Some(directory) = packs.directory(&pack.id) else {
            return Err(unavailable("The speech model is not downloaded.", id));
        };
        let mut runtime_library = None;
        for required in &pack.requires {
            let runtime = catalog
                .iter()
                .any(|other| other.id == *required && other.kind == PackKind::Runtime);
            if !runtime {
                continue;
            }
            runtime_library = packs.runtime_library(required);
            if runtime_library.is_none() {
                return Err(unavailable("The speech runtime is not downloaded.", id));
            }
        }
        let Some(runtime_library) = runtime_library else {
            return Err(unavailable("The speech model has no runtime.", id));
        };
        Ok(SpeechFiles {
            pack_id: pack_id.clone(),
            sample_rate: speech.sample_rate as u32,
            voices: speech.voices.iter().map(|voice| voice.id.clone()).collect(),
            default_voice: speech.default_voice.clone(),
            runtime_library,
            model: directory.join(&speech.model),
            voices_dir: directory.join(&speech.voices_dir),
        })
    }

    pub fn status(&self) -> SpeechStatusType {
        match self.resolve(&(self.inner.dependencies.settings)()) {
            Err(Unavailable { reason, pack_id }) => SpeechStatusType {
                state: SpeechEngineState::Unavailable,
                pack_id,
                reason: Some(reason),
            },
            Ok(files) => {
                let (state, failure) = self.lifecycle.state_for(&files.pack_id);
                SpeechStatusType {
                    state: match state {
                        State::NotLoaded => SpeechEngineState::NotLoaded,
                        State::Loading => SpeechEngineState::Loading,
                        State::Ready => SpeechEngineState::Ready,
                        State::Failed => SpeechEngineState::Failed,
                    },
                    pack_id: Some(files.pack_id),
                    reason: failure.map(|failure| load_failure(&failure)),
                }
            }
        }
    }

    /// Validates the request, loads the model if needed and takes the busy lock.
    /// `request_cancel` also stops the reading later.
    pub async fn open(
        &self,
        request: SpeechSynthesizeRequest,
        request_cancel: &CancellationToken,
    ) -> Result<SpeechSession, ServiceError> {
        let settings = (self.inner.dependencies.settings)();
        if !settings.enabled {
            return Err(ServiceError::new(
                409,
                "SPEECH_DISABLED",
                "Read aloud is turned off. Turn it on in Settings › App › Read aloud.",
            ));
        }
        let files = self
            .resolve(&settings)
            .map_err(|u| ServiceError::new(409, "SPEECH_UNAVAILABLE", u.reason))?;
        if request_cancel.is_cancelled() {
            return Err(cancelled());
        }
        // Claim the lock before the first await, so that concurrent opens queue behind
        // each other: the newest wins, and each waits for its predecessor.
        let cancel = request_cancel.child_token();
        let (report, done) = watch::channel(false);
        let (id, previous) = {
            let mut sessions = self.inner.sessions();
            sessions.last_id += 1;
            let id = sessions.last_id;
            let current = Current {
                id,
                cancel: cancel.clone(),
                done,
            };
            (id, sessions.current.replace(current))
        };
        self.lifecycle.cancel_idle();
        if let Some(previous) = &previous {
            previous.cancel.cancel();
        }
        let lock = Arc::new(Lock {
            speech: self.clone(),
            id,
            cancel: cancel.clone(),
            streaming: AtomicBool::new(false),
            release: Mutex::new(Some((report, previous.clone()))),
        });
        let watched = Arc::downgrade(&lock);
        let token = cancel.clone();
        tokio::spawn(async move {
            token.cancelled().await;
            if let Some(lock) = watched.upgrade()
                && !lock.streaming.load(Ordering::SeqCst)
            {
                lock.close();
            }
        });
        let started = self
            .start(files, previous, id, &cancel, request_cancel)
            .await;
        match started {
            Ok((files, engine)) => {
                let wanted = request.voice.or(settings.voice);
                let voice = wanted
                    .filter(|voice| files.voices.contains(voice))
                    .unwrap_or(files.default_voice);
                Ok(SpeechSession {
                    sample_rate: files.sample_rate,
                    lock,
                    engine,
                    sentences: split_sentence_spans(&request.text).into(),
                    voice,
                    speed: request.speed.unwrap_or(settings.speed) as f32,
                })
            }
            Err(error) => {
                lock.close();
                Err(error)
            }
        }
    }

    async fn start(
        &self,
        files: SpeechFiles,
        previous: Option<Current>,
        id: u64,
        cancel: &CancellationToken,
        request_cancel: &CancellationToken,
    ) -> Result<(SpeechFiles, Arc<LocalSpeech>), ServiceError> {
        if let Some(mut previous) = previous {
            let stopped = tokio::select! {
                biased;
                result = previous.done.wait_for(|done| *done) => { let _ = result; true }
                () = tokio::time::sleep(TAKE_OVER_TIMEOUT) => false,
                () = cancel.cancelled() => false,
            };
            if request_cancel.is_cancelled() {
                return Err(cancelled());
            }
            if !stopped {
                // The replaced reading is still running: it stays the one to wait for.
                let mut sessions = self.inner.sessions();
                if sessions.current.as_ref().is_some_and(|c| c.id == id) {
                    sessions.current = Some(previous);
                }
                let message = if cancel.is_cancelled() {
                    "A newer reading replaced this one."
                } else {
                    "Another reading is in progress."
                };
                return Err(ServiceError::new(429, "SPEECH_BUSY", message));
            }
        }
        let engine = self
            .lifecycle
            .ensure_loaded(files.clone(), cancel)
            .await
            .map_err(|error| match error {
                LoadError::Cancelled => cancelled(),
                LoadError::Failed(message) => ServiceError::new(
                    503,
                    "SPEECH_UNAVAILABLE",
                    format!(
                        "{} Check the model in Settings › App › Read aloud.",
                        load_failure(&message)
                    ),
                ),
            })?;
        // Replaced while the model was being checked: cancelled, not a session.
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        Ok((files, engine))
    }

    /// Publishes the status when it changed.
    fn publish(&self) -> SpeechStatusType {
        let mut published = self
            .inner
            .published
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let status = self.status();
        if published.as_ref() != Some(&status) {
            *published = Some(status.clone());
            self.inner
                .dependencies
                .notices
                .publish("speech.changed", json!({ "status": status }));
        }
        status
    }

    /// Drops the loaded model, after a running reading has stopped.
    pub async fn unload(&self) -> SpeechStatusType {
        self.lifecycle.unload().await;
        self.publish()
    }

    /// Re-reads settings and packs: unloads when read aloud is off or the model pack
    /// changed or went away.
    pub async fn reconcile(&self) {
        let files = self.resolve(&(self.inner.dependencies.settings)()).ok();
        self.lifecycle
            .reconcile(files.as_ref().map(|files| files.pack_id.as_str()))
            .await;
    }

    /// Unloads a model that runs from `pack_id`, before its files are deleted.
    pub async fn release_pack(&self, pack_id: &str) {
        self.lifecycle.release_pack(pack_id).await;
    }

    pub async fn dispose(&self) {
        self.unload().await;
    }
}

#[cfg(test)]
#[path = "tests/speech.rs"]
mod tests;
