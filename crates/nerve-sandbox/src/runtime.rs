//! The async face of a persistent runtime.

use crate::MAX_ACTIVE_RUNTIMES;
use crate::host::{self, HostCalls};
use crate::modules::ModuleSources;
use crate::persistent::{self, Command, Event, RuntimeLimits, Settlement, Shared};
use nerve_compat::json::replace_lone_surrogates;
use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

/// `host.call` and a silent `console`, evaluated before the caller's preludes.
const PERSISTENT_PRELUDE: &str = include_str!("../js/persistent.js");

const MAX_PRELUDE_BYTES: usize = 8 * 1024 * 1024;

static SLOTS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(MAX_ACTIVE_RUNTIMES)));

/// The process-wide slots of runtimes. A host with its own pool passes its own semaphore.
pub fn runtime_slots() -> Arc<Semaphore> {
    SLOTS.clone()
}

#[derive(Clone, Debug)]
pub struct SandboxLimits {
    /// For the runtime's whole lifetime.
    pub memory_bytes: usize,
    /// Per invocation, armed when it starts; idle time never counts. `None`: only cancellation.
    pub time_per_invocation: Option<Duration>,
    pub host_calls_per_invocation: u32,
    /// Largest accepted invocation result, in JSON bytes.
    pub max_result_bytes: usize,
    pub stack_bytes: usize,
}

impl Default for SandboxLimits {
    fn default() -> Self {
        Self {
            memory_bytes: 256 * 1024 * 1024,
            time_per_invocation: Some(Duration::from_secs(120)),
            host_calls_per_invocation: 200,
            max_result_bytes: 256 * 1024,
            stack_bytes: 1024 * 1024,
        }
    }
}

pub struct PersistentOptions {
    /// Classic scripts evaluated once, in order; they define the globals that `invoke` calls.
    pub preludes: Vec<String>,
    /// What `import()` in the preludes and the modules themselves can load.
    pub modules: ModuleSources,
    pub limits: SandboxLimits,
    pub host: Arc<dyn HostCalls>,
    /// Host methods that never count toward the host call budget.
    pub uncounted_host_methods: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvocationStatus {
    Failed,
    TimedOut,
    Cancelled,
    MemoryLimit,
    Disposed,
}

/// Why an invocation did not produce a value. For `Failed` the message is the thrown one.
#[derive(Clone, Debug, thiserror::Error)]
#[error("{message}")]
pub struct InvocationError {
    pub status: InvocationStatus,
    pub message: String,
}

fn error(status: InvocationStatus, message: impl Into<String>) -> InvocationError {
    InvocationError {
        status,
        message: message.into(),
    }
}

type Waiter = oneshot::Sender<Result<String, InvocationError>>;

#[derive(Default)]
struct Waiting {
    invocations: HashMap<u32, Waiter>,
    next: u32,
    closed: Option<String>,
}

impl Waiting {
    fn close(&mut self, reason: &str, status: InvocationStatus) {
        self.closed.get_or_insert_with(|| reason.to_string());
        for (_, waiter) in self.invocations.drain() {
            let _ = waiter.send(Err(error(status, reason)));
        }
    }
}

/// A runtime on its own thread. Invocations may run concurrently, interleaved on that thread.
/// Dropping the handle ends the runtime.
pub struct PersistentSandbox {
    commands: Sender<Command>,
    shared: Arc<Shared>,
    waiting: Arc<Mutex<Waiting>>,
}

impl PersistentSandbox {
    /// Takes a slot from `slots` or refuses, then evaluates the preludes.
    pub async fn open(
        options: PersistentOptions,
        slots: Arc<Semaphore>,
    ) -> Result<Self, InvocationError> {
        let slot = slots
            .try_acquire_owned()
            .map_err(|_| error(InvocationStatus::Failed, "Too many active sandbox runtimes"))?;
        Self::open_with(options, slot).await
    }

    /// As `open`, with a slot the caller waited for.
    pub async fn open_with(
        options: PersistentOptions,
        slot: OwnedSemaphorePermit,
    ) -> Result<Self, InvocationError> {
        let failed = |message: &str| error(InvocationStatus::Failed, message);
        let PersistentOptions {
            preludes,
            modules,
            limits,
            host,
            uncounted_host_methods,
        } = options;
        if preludes.iter().map(String::len).sum::<usize>() > MAX_PRELUDE_BYTES {
            return Err(failed("Preludes exceed the size limit"));
        }
        if limits.time_per_invocation.is_some_and(|t| t.is_zero()) {
            return Err(failed("Invalid timeMsPerInvocation"));
        }
        if limits.memory_bytes < 1024 * 1024 {
            return Err(failed("Invalid memoryBytes"));
        }
        let timeout = limits.time_per_invocation;
        let limits = RuntimeLimits {
            memory_bytes: limits.memory_bytes,
            time_per_invocation: timeout.unwrap_or(Duration::MAX),
            host_calls_per_invocation: limits.host_calls_per_invocation,
            uncounted_host_methods,
            max_result_bytes: limits.max_result_bytes,
            stack_bytes: limits.stack_bytes,
        };
        let mut sources = vec![("nerve:base".to_string(), PERSISTENT_PRELUDE.to_string())];
        sources.extend(
            preludes
                .into_iter()
                .enumerate()
                .map(|(index, source)| (format!("prelude-{index}.js"), source)),
        );

        let (commands, receiver) = channel();
        let shared = Arc::new(Shared::default());
        let waiting = Arc::new(Mutex::new(Waiting {
            next: 1,
            ..Waiting::default()
        }));
        let (ready, booted) = oneshot::channel();
        let ready = Mutex::new(Some(ready));
        let handle = tokio::runtime::Handle::current();
        let replies = commands.clone();
        let thread_shared = shared.clone();
        let thread_waiting = waiting.clone();
        std::thread::Builder::new()
            .name("nerve-sandbox-runtime".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let _slot = slot;
                let sink = Box::new(move |event: Event| match event {
                    Event::Ready(result) => {
                        if let Some(ready) = ready.lock().unwrap().take() {
                            let _ = ready.send(result);
                        }
                    }
                    Event::HostCall {
                        invocation,
                        id,
                        method,
                        args,
                    } => {
                        let (host, replies) = (host.clone(), replies.clone());
                        host::begin(&handle, async move {
                            let args = replace_lone_surrogates(&args).into_owned();
                            let result = host.call(invocation, method, args).await;
                            let _ = replies.send(Command::Reply { id, result });
                        });
                    }
                    Event::Settled {
                        invocation,
                        settlement,
                    } => settle(&thread_waiting, timeout, invocation, settlement),
                    Event::Closed(reason) => {
                        let status = if reason.is_some() {
                            InvocationStatus::Failed
                        } else {
                            InvocationStatus::Disposed
                        };
                        thread_waiting
                            .lock()
                            .unwrap()
                            .close(reason.as_deref().unwrap_or("Sandbox closed"), status);
                    }
                });
                persistent::run(sources, modules, limits, receiver, thread_shared, sink);
            })
            .map_err(|e| failed(&format!("sandbox thread: {e}")))?;

        let sandbox = Self {
            commands,
            shared,
            waiting,
        };
        match booted.await {
            Ok(Ok(())) => Ok(sandbox),
            Ok(Err(message)) => Err(failed(&message)),
            Err(_) => Err(failed("Sandbox closed")),
        }
    }

    /// Calls the global function `name` as `name(JSON.parse(args), invocation)` and
    /// returns its result as JSON. `started` receives the invocation id before the
    /// function runs, for a host that attributes calls to invocations. Dropping the
    /// future cancels the invocation.
    pub async fn invoke_with(
        &self,
        name: &str,
        args: String,
        started: impl FnOnce(u32),
    ) -> Result<String, InvocationError> {
        let unusable = |reason: &str| {
            error(
                InvocationStatus::Failed,
                format!("Sandbox runtime is unusable: {reason}"),
            )
        };
        let (sender, receiver) = oneshot::channel();
        let invocation = {
            let mut waiting = self.waiting.lock().unwrap();
            if let Some(reason) = &waiting.closed {
                return Err(unusable(reason));
            }
            let invocation = waiting.next;
            waiting.next += 1;
            waiting.invocations.insert(invocation, sender);
            invocation
        };
        started(invocation);
        let command = Command::Invoke {
            invocation,
            function: name.to_string(),
            args,
        };
        if self.commands.send(command).is_err() {
            self.waiting.lock().unwrap().invocations.remove(&invocation);
            return Err(unusable("closed"));
        }
        let guard = CancelInvocation {
            sandbox: self,
            invocation: Some(invocation),
        };
        let result = receiver.await;
        guard.disarm();
        result.unwrap_or_else(|_| Err(unusable("closed")))
    }

    pub async fn invoke(&self, name: &str, args: String) -> Result<String, InvocationError> {
        self.invoke_with(name, args, |_| {}).await
    }

    /// Whether a later invocation would be refused.
    pub fn is_closed(&self) -> bool {
        self.waiting.lock().unwrap().closed.is_some()
    }

    /// Cancels one invocation, or all of them.
    pub fn cancel(&self, invocation: Option<u32>) {
        self.shared.cancel(invocation);
        let _ = self.commands.send(Command::Wake);
    }

    /// Ends the runtime; pending invocations fail as `Disposed`.
    pub fn dispose(&self) {
        let _ = self.commands.send(Command::Dispose);
        self.waiting
            .lock()
            .unwrap()
            .close("Sandbox disposed", InvocationStatus::Disposed);
    }
}

impl Drop for PersistentSandbox {
    fn drop(&mut self) {
        // A busy runtime stops through the interrupt handler first.
        self.shared.cancel(None);
        self.dispose();
    }
}

struct CancelInvocation<'a> {
    sandbox: &'a PersistentSandbox,
    invocation: Option<u32>,
}

impl CancelInvocation<'_> {
    fn disarm(mut self) {
        self.invocation = None;
    }
}

impl Drop for CancelInvocation<'_> {
    fn drop(&mut self) {
        if let Some(invocation) = self.invocation {
            self.sandbox.cancel(Some(invocation));
        }
    }
}

fn settle(
    waiting: &Mutex<Waiting>,
    timeout: Option<Duration>,
    invocation: u32,
    settlement: Settlement,
) {
    let mut waiting = waiting.lock().unwrap();
    // The runtime closes right after; refuse new invocations before its event arrives.
    if matches!(settlement, Settlement::MemoryLimit) {
        waiting.closed.get_or_insert("memory limit exceeded".into());
    }
    let Some(waiter) = waiting.invocations.remove(&invocation) else {
        return;
    };
    let result = match settlement {
        Settlement::Value(json) => Ok(replace_lone_surrogates(&json).into_owned()),
        Settlement::Failed(message) => Err(error(InvocationStatus::Failed, message)),
        Settlement::TimedOut => Err(error(
            InvocationStatus::TimedOut,
            format!(
                "Invocation exceeded {} ms",
                timeout.map_or(0, |t| t.as_millis())
            ),
        )),
        Settlement::Cancelled => Err(error(InvocationStatus::Cancelled, "Invocation cancelled")),
        Settlement::MemoryLimit => Err(error(
            InvocationStatus::MemoryLimit,
            "Sandbox exceeded its memory limit",
        )),
        Settlement::Disposed => Err(error(InvocationStatus::Disposed, "Sandbox disposed")),
    };
    let _ = waiter.send(result);
}

#[cfg(test)]
#[path = "tests/runtime.rs"]
mod tests;
