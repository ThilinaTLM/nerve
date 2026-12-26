//! The lifecycle of a local model engine: loaded when the first request needs it and
//! shared by concurrent ones, unloaded after an idle period, dropped when its pack,
//! setting or the machine's support goes away.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::watch;
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;

pub const ENGINE_IDLE_UNLOAD: Duration = Duration::from_secs(5 * 60);

/// The files of one pack's model, and what an engine of them is.
pub(super) trait Resolved: Clone + Send + Sync + 'static {
    fn pack_id(&self) -> &str;
}

#[async_trait]
pub(super) trait Engine: Send + Sync + 'static {
    async fn unload(&self);
}

/// What the owner of the lifecycle supplies.
#[async_trait]
pub(super) trait Host<E, R>: Send + Sync + 'static {
    async fn load(&self, resolved: R, cancel: CancellationToken) -> Result<E, String>;
    /// Whether work is running; the idle timer waits for it.
    fn is_active(&self) -> bool;
    /// Cancels the running work and resolves once it has stopped.
    async fn stop_active(&self);
    /// The state or failure changed.
    fn changed(&self);
    fn pack_requires(&self, pack_id: &str, required: &str) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    NotLoaded,
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, Debug)]
pub(super) enum LoadError {
    Cancelled,
    Failed(String),
}

type Loaded<E> = watch::Receiver<Option<Result<Arc<E>, LoadError>>>;

struct Loading<E> {
    pack_id: String,
    cancel: CancellationToken,
    generation: u64,
    result: Loaded<E>,
}

struct Inner<E> {
    engine: Option<(String, Arc<E>)>,
    state: State,
    failure: Option<String>,
    loading: Option<Loading<E>>,
    generation: u64,
    idle: Option<AbortHandle>,
}

impl<E> Inner<E> {
    fn held_pack(&self) -> Option<&str> {
        self.loading
            .as_ref()
            .map(|loading| loading.pack_id.as_str())
            .or_else(|| self.engine.as_ref().map(|(pack, _)| pack.as_str()))
    }
}

pub(super) struct OnDemand<E, R> {
    host: Arc<dyn Host<E, R>>,
    idle_after: Duration,
    inner: Mutex<Inner<E>>,
}

impl<E: Engine, R: Resolved> OnDemand<E, R> {
    pub(super) fn new(host: Arc<dyn Host<E, R>>, idle_after: Duration) -> Arc<Self> {
        Arc::new(Self {
            host,
            idle_after,
            inner: Mutex::new(Inner {
                engine: None,
                state: State::NotLoaded,
                failure: None,
                loading: None,
                generation: 0,
                idle: None,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner<E>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The state for `pack_id`: not loaded when another pack's engine is held.
    pub(super) fn state_for(&self, pack_id: &str) -> (State, Option<String>) {
        let inner = self.lock();
        if inner.held_pack().is_some_and(|held| held != pack_id) {
            return (State::NotLoaded, None);
        }
        let failure = inner
            .failure
            .clone()
            .filter(|_| inner.state == State::Failed);
        (inner.state, failure)
    }

    /// Call when work starts: the model stays loaded while it runs.
    pub(super) fn cancel_idle(&self) {
        if let Some(idle) = self.lock().idle.take() {
            idle.abort();
        }
    }

    /// Call when work ends: the model unloads after the idle period.
    pub(super) fn schedule_idle(self: &Arc<Self>) {
        if self.host.is_active() {
            return;
        }
        let mut inner = self.lock();
        if inner.engine.is_none() || inner.state != State::Ready {
            return;
        }
        if let Some(idle) = inner.idle.take() {
            idle.abort();
        }
        let this = self.clone();
        let task = tokio::spawn(async move {
            tokio::time::sleep(this.idle_after).await;
            // Detached, so that `cancel_idle` cannot stop an unload halfway.
            tokio::spawn(async move { this.unload().await });
        });
        inner.idle = Some(task.abort_handle());
    }

    /// The loaded engine for `resolved`. A cancelled request only stops waiting.
    pub(super) async fn ensure_loaded(
        self: &Arc<Self>,
        resolved: R,
        cancel: &CancellationToken,
    ) -> Result<Arc<E>, LoadError> {
        if cancel.is_cancelled() {
            return Err(LoadError::Cancelled);
        }
        let mut result = {
            let mut inner = self.lock();
            let pack_id = resolved.pack_id().to_owned();
            if let Some((held, engine)) = &inner.engine
                && *held == pack_id
                && inner.state == State::Ready
            {
                return Ok(engine.clone());
            }
            match &inner.loading {
                Some(loading) if loading.pack_id == pack_id => loading.result.clone(),
                _ => self.start_load(&mut inner, resolved, pack_id),
            }
        };
        tokio::select! {
            () = cancel.cancelled() => Err(LoadError::Cancelled),
            value = result.wait_for(Option::is_some) => value
                .ok()
                .and_then(|value| value.clone())
                .unwrap_or(Err(LoadError::Cancelled)),
        }
    }

    fn start_load(
        self: &Arc<Self>,
        inner: &mut Inner<E>,
        resolved: R,
        pack_id: String,
    ) -> Loaded<E> {
        // Only one load may change state: a load for another pack is abandoned.
        if let Some(loading) = &inner.loading {
            loading.cancel.cancel();
        }
        let cancel = CancellationToken::new();
        let (report, result) = watch::channel(None);
        inner.generation += 1;
        inner.loading = Some(Loading {
            pack_id: pack_id.clone(),
            cancel: cancel.clone(),
            generation: inner.generation,
            result: result.clone(),
        });
        let old = inner.engine.take();
        inner.state = State::Loading;
        inner.failure = None;
        let this = self.clone();
        let generation = inner.generation;
        tokio::spawn(async move {
            if let Some((_, old)) = old {
                old.unload().await;
            }
            this.host.changed();
            let loaded = this.host.load(resolved, cancel.clone()).await;
            let (outcome, abandoned) = {
                let mut inner = this.lock();
                let current = inner
                    .loading
                    .as_ref()
                    .is_some_and(|loading| loading.generation == generation);
                if current {
                    inner.loading = None;
                }
                match loaded {
                    loaded if cancel.is_cancelled() || !current => {
                        // A load for another pack has taken over the state.
                        if current {
                            inner.state = State::NotLoaded;
                        }
                        (Err(LoadError::Cancelled), loaded.ok())
                    }
                    Ok(engine) => {
                        let engine = Arc::new(engine);
                        inner.engine = Some((pack_id, engine.clone()));
                        inner.state = State::Ready;
                        (Ok(engine), None)
                    }
                    Err(message) => {
                        inner.state = State::Failed;
                        inner.failure = Some(message.clone());
                        tracing::warn!("A local model could not be loaded: {message}");
                        (Err(LoadError::Failed(message)), None)
                    }
                }
            };
            if let Some(abandoned) = abandoned {
                abandoned.unload().await;
            }
            this.host.changed();
            let _ = report.send(Some(outcome));
            this.schedule_idle();
        });
        result
    }

    /// Drops the loaded model, after the running work has stopped.
    pub(super) async fn unload(&self) {
        self.cancel_idle();
        let loading = self.lock().loading.as_ref().map(|loading| {
            loading.cancel.cancel();
            loading.result.clone()
        });
        if let Some(mut loading) = loading {
            let _ = loading.wait_for(Option::is_some).await;
        }
        self.host.stop_active().await;
        let loaded = {
            let mut inner = self.lock();
            inner.state = State::NotLoaded;
            inner.failure = None;
            inner.engine.take()
        };
        if let Some((_, engine)) = loaded {
            engine.unload().await;
        }
        self.host.changed();
    }

    /// Unloads an engine that is not of `wanted` and forgets a failure nothing can
    /// retry. `wanted` is `None` when the engine is off or unavailable.
    pub(super) async fn reconcile(&self, wanted: Option<&str>) {
        let stale = {
            let mut inner = self.lock();
            let stale = inner.held_pack().is_some_and(|held| Some(held) != wanted);
            if !stale && wanted.is_none() && inner.state == State::Failed {
                inner.state = State::NotLoaded;
                inner.failure = None;
            }
            stale
        };
        if stale {
            self.unload().await;
        } else {
            self.host.changed();
        }
    }

    /// Unloads the engine when it runs from `pack_id`, before its files are deleted.
    pub(super) async fn release_pack(&self, pack_id: &str) {
        let held = self.lock().held_pack().map(str::to_owned);
        if held.is_some_and(|held| held == pack_id || self.host.pack_requires(&held, pack_id)) {
            self.unload().await;
        }
    }
}
