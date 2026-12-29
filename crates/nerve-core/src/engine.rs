//! The engine handle: construction in three steps (`new`, `bind`, `start`), shared state and
//! output.

use crate::change::{Change, ChangeSink};
use crate::clock::{Clock, IdSource};
use crate::error::{Error, Result};
use crate::live::{Live, Reason};
use crate::ports::{
    CheckInSettingsSource, Configuration, CoreEffects, Delegation, GitRemotes, Models, Permissions,
    Processes, ProjectCleanup, TitleSettingsSource, ToolCatalog, ToolHost,
};
use nerve_contracts::LiveDelta;
use nerve_storage::db::Db;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use tokio_util::task::TaskTracker;

pub struct Options {
    pub db: Db,
    pub clock: Arc<dyn Clock>,
    pub ids: Arc<dyn IdSource>,
    /// The home's data directory, which holds `conversations/`.
    pub data_dir: PathBuf,
    /// File work runs on the calling task instead of a blocking thread (deterministic tests).
    pub inline_files: bool,
    pub limits: Limits,
}

/// How much runs at once; more waits in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Turns of conversations without a parent. Sub-agents are not counted.
    pub model_runs: usize,
    /// Host tools of one conversation.
    pub parallel_tools: usize,
}

use crate::conversations::TitleState;
use crate::warming::Warmer;

#[derive(Clone)]
pub struct Ports {
    pub configuration: Arc<dyn Configuration>,
    pub permissions: Arc<dyn Permissions>,
    pub delegation: Arc<dyn Delegation>,
    pub models: Arc<dyn Models>,
    pub catalog: Arc<dyn ToolCatalog>,
    pub host: Arc<dyn ToolHost>,
    pub processes: Arc<dyn Processes>,
    pub git_remotes: Arc<dyn GitRemotes>,
    pub project_cleanup: Arc<dyn ProjectCleanup>,
    pub effects: Arc<dyn CoreEffects>,
    pub titles: Arc<dyn TitleSettingsSource>,
    pub check_ins: Arc<dyn CheckInSettingsSource>,
    pub changes: Arc<dyn ChangeSink>,
}

struct Inner {
    /// One slot per turn in progress.
    model_runs: Arc<Semaphore>,
    options: Options,
    ports: OnceLock<Ports>,
    live: Mutex<Live>,
    titles: Mutex<TitleState>,
    warmer: Warmer,
    /// The output lock: the execution epoch per conversation. Held while sending.
    outbox: Mutex<HashMap<String, u64>>,
    /// Set when recovery is done; nothing is launched before.
    enabled: AtomicBool,
    closed: AtomicBool,
    runtime: OnceLock<Handle>,
    tasks: TaskTracker,
}

#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

impl Engine {
    pub fn new(options: Options) -> Engine {
        Engine {
            inner: Arc::new(Inner {
                model_runs: Arc::new(Semaphore::new(options.limits.model_runs.max(1))),
                options,
                ports: OnceLock::new(),
                live: Mutex::default(),
                titles: Mutex::default(),
                warmer: Warmer::default(),
                outbox: Mutex::default(),
                enabled: AtomicBool::new(false),
                closed: AtomicBool::new(false),
                runtime: OnceLock::new(),
                tasks: TaskTracker::new(),
            }),
        }
    }

    /// Tells a test whether the engine's state is still held by anything.
    #[cfg(test)]
    pub(crate) fn probe(&self) -> std::sync::Weak<dyn std::any::Any + Send + Sync> {
        let inner: Arc<dyn std::any::Any + Send + Sync> = self.inner.clone();
        Arc::downgrade(&inner)
    }

    /// Runs `work` every `period` while the engine exists, without keeping it alive.
    pub(crate) fn every<S: Send + 'static, F: Future<Output = S> + Send>(
        &self,
        period: Duration,
        mut state: S,
        work: impl Fn(Engine, S) -> F + Send + 'static,
    ) {
        let weak = Arc::downgrade(&self.inner);
        self.spawn_untracked(async move {
            loop {
                tokio::time::sleep(period).await;
                let Some(inner) = weak.upgrade() else { return };
                let engine = Engine { inner };
                if engine.closed() {
                    return;
                }
                state = work(engine, state).await;
            }
        });
    }

    /// Gives the engine its neighbours, once, on the runtime it will run on.
    pub fn bind(&self, ports: Ports) {
        let _ = self.inner.runtime.set(Handle::current());
        assert!(
            self.inner.ports.set(ports).is_ok(),
            "the engine is already bound"
        );
    }

    pub(crate) fn ports(&self) -> &Ports {
        self.inner.ports.get().expect("the engine is not bound")
    }

    pub(crate) fn db(&self) -> &Db {
        &self.inner.options.db
    }

    pub(crate) fn data_dir(&self) -> &Path {
        &self.inner.options.data_dir
    }

    pub(crate) fn model_runs(&self) -> Arc<Semaphore> {
        self.inner.model_runs.clone()
    }

    /// The slots for the host tools of a conversation.
    pub(crate) fn tool_slots(&self, conversation_id: &str) -> Arc<Semaphore> {
        let mut live = self.live();
        if let Some(slots) = live.tool_slots.get(conversation_id).and_then(Weak::upgrade) {
            return slots;
        }
        live.tool_slots.retain(|_, slots| slots.strong_count() > 0);
        let slots = Arc::new(Semaphore::new(
            self.inner.options.limits.parallel_tools.max(1),
        ));
        live.tool_slots
            .insert(conversation_id.to_owned(), Arc::downgrade(&slots));
        slots
    }

    pub(crate) fn now(&self) -> String {
        self.inner.options.clock.now()
    }

    pub(crate) fn now_ms(&self) -> i64 {
        self.inner.options.clock.now_ms()
    }

    pub(crate) fn new_id(&self, prefix: &str) -> String {
        self.inner.options.ids.create(prefix)
    }

    pub(crate) fn live(&self) -> MutexGuard<'_, Live> {
        self.inner
            .live
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn titles(&self) -> MutexGuard<'_, TitleState> {
        self.inner
            .titles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn warmer(&self) -> &Warmer {
        &self.inner.warmer
    }

    pub(crate) fn enabled(&self) -> bool {
        self.inner.enabled.load(Ordering::Acquire)
    }

    pub(crate) fn set_enabled(&self, enabled: bool) {
        self.inner.enabled.store(enabled, Ordering::Release);
    }

    pub(crate) fn closed(&self) -> bool {
        self.inner.closed.load(Ordering::Acquire)
    }

    /// Spawns a tracked task, also from the database thread.
    pub(crate) fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        if let Some(runtime) = self.inner.runtime.get() {
            self.inner.tasks.spawn_on(task, runtime);
        }
    }

    pub(crate) fn spawn_untracked(&self, task: impl Future<Output = ()> + Send + 'static) {
        if let Some(runtime) = self.inner.runtime.get() {
            runtime.spawn(task);
        }
    }

    pub(crate) async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T> + Send + 'static,
    ) -> Result<T> {
        if self.inner.options.inline_files {
            return work();
        }
        tokio::task::spawn_blocking(work)
            .await
            .map_err(|error| Error::internal(error.to_string()))?
    }

    fn outbox(&self) -> MutexGuard<'_, HashMap<String, u64>> {
        self.inner
            .outbox
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends the changes of a committed job, in order.
    pub(crate) fn publish_committed(&self, changes: Vec<Change>, ended: &BTreeSet<String>) {
        if changes.is_empty() && ended.is_empty() {
            return;
        }
        let mut epochs = self.outbox();
        for id in ended {
            *epochs.entry(id.clone()).or_default() += 1;
        }
        if let Some(ports) = self.inner.ports.get() {
            for change in changes {
                ports.changes.send(change);
            }
        }
    }

    /// The epoch that live output of the current execution is sent with.
    pub(crate) fn live_epoch(&self, conversation_id: &str) -> u64 {
        self.outbox()
            .get(conversation_id)
            .copied()
            .unwrap_or_default()
    }

    /// Sends live output unless the execution it belongs to has ended.
    pub(crate) fn send_live(&self, conversation_id: &str, epoch: u64, delta: LiveDelta) {
        let epochs = self.outbox();
        if epochs.get(conversation_id).copied().unwrap_or_default() == epoch {
            self.ports().changes.send(Change::Live {
                conversation_id: conversation_id.to_owned(),
                delta,
            });
        }
    }

    /// Raises the activity of a conversation that cannot be read.
    pub fn report_failure(&self, conversation_id: &str, operation: &str, error: &Error) {
        tracing::warn!(conversation_id, operation, %error, "conversation read failed");
        self.ports()
            .effects
            .conversation_unreadable(conversation_id, operation, &error.message);
    }

    /// Stops all work without writing, so that recovery continues it at the next start.
    /// The server closes the database afterwards. A tool that ignores its cancellation is
    /// not waited for: whatever it returns later is discarded.
    pub async fn close(&self) -> Result<()> {
        if self.inner.closed.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        self.set_enabled(false);
        self.close_warming();
        let done = {
            let live = self.live();
            for slot in live.slots.values() {
                slot.cancel.cancel(Reason::Shutdown);
            }
            for worker in live.workers.values() {
                worker.cancel.cancel(Reason::Shutdown);
            }
            // Payloads being written are finished; no response is committed any more.
            live.slots
                .values()
                .map(|slot| slot.done.clone())
                .chain(live.settlements.values().cloned())
                .collect::<Vec<_>>()
        };
        for mut done in done {
            let _ = done.changed().await;
        }
        self.cancel_all_commands().await?;
        self.inner.tasks.close();
        self.inner.tasks.wait().await;
        Ok(())
    }
}
