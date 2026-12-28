//! Owns the sidecar process: handshake, requests in both directions, ping, restart and
//! shutdown.

use super::frame::{self, Binary};
use super::protocol::{ErrorCode, Hello, PROTOCOL_VERSION, StreamEvent, WireError};
use nerve_compat::json::WholeNumber as _;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;

const MERGE_ABOVE: usize = 64;

pub type HostFuture<'a> = Pin<Box<dyn Future<Output = Result<Value, WireError>> + Send + 'a>>;

/// Answers what the sidecar asks: `cred.*`, `models.*` and `prompt`.
pub trait SidecarHost: Send + Sync + 'static {
    fn request(&self, method: String, params: Value, cancel: CancellationToken) -> HostFuture<'_>;
    /// The process ended: leases it holds must be released.
    fn exited(&self) {}
    /// How long the oldest credential lease has been held.
    fn lease_age(&self) -> Option<Duration> {
        None
    }
}

#[derive(Debug, Clone)]
pub struct Timeouts {
    /// How long a caller waits for the handshake.
    pub ready: Duration,
    pub ping_interval: Duration,
    pub ping_timeout: Duration,
    /// A hung sidecar that holds a lease younger than this is not killed yet.
    pub lease_grace: Duration,
    /// Waits before the second, third and later restarts; the first is at once.
    pub restart: [Duration; 3],
    /// A process that lived this long restarts at once again.
    pub stable: Duration,
    pub shutdown: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        let seconds = Duration::from_secs;
        Timeouts {
            ready: seconds(30),
            ping_interval: seconds(15),
            ping_timeout: seconds(30),
            lease_grace: seconds(20),
            restart: [seconds(1), seconds(5), seconds(30)],
            stable: seconds(60),
            shutdown: seconds(20),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SidecarConfig {
    /// `NERVE_NODE`, else `node` on `PATH`.
    pub node: PathBuf,
    /// `pi-sidecar/main.js` of the server package.
    pub script: PathBuf,
    /// Added to the inherited environment; see [`super::spawn_environment`].
    pub env: Vec<(String, String)>,
    /// Must equal the version the sidecar was built with.
    pub version: String,
    pub dev_bench: bool,
    pub test_providers: bool,
    pub oauth_refresh: bool,
    pub timeouts: Timeouts,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    /// Node is missing or too old, or the handshake failed. Not retryable.
    #[error(
        "The model runtime is unavailable: {0}. Install Node.js 24 or newer, or set NERVE_NODE to its path."
    )]
    Unavailable(String),
    /// The process ended during the request. Retryable.
    #[error("The model runtime stopped unexpectedly.")]
    RuntimeExited,
    #[error("{}", .0.message)]
    Remote(WireError),
    #[error("The request was cancelled.")]
    Cancelled,
    #[error("The model runtime sent an invalid message: {0}")]
    Protocol(String),
}

impl CallError {
    pub fn code(&self) -> Option<&'static str> {
        matches!(self, CallError::Unavailable(_)).then_some("MODEL_RUNTIME_UNAVAILABLE")
    }
}

/// Events of one request, merged when the consumer falls behind.
#[derive(Default)]
struct Events {
    queue: Mutex<(VecDeque<StreamEvent>, bool)>,
    notify: Notify,
}

impl Events {
    fn push(&self, event: StreamEvent) {
        let mut queue = self.queue.lock().unwrap();
        let waiting = queue.0.len();
        match queue.0.back_mut() {
            Some(last) if waiting > MERGE_ABOVE => {
                if let Err(event) = last.merge(event) {
                    queue.0.push_back(event);
                }
            }
            _ => queue.0.push_back(event),
        }
        drop(queue);
        self.notify.notify_one();
    }

    fn close(&self) {
        self.queue.lock().unwrap().1 = true;
        self.notify.notify_one();
    }
}

#[derive(Clone)]
pub struct EventStream(Arc<Events>, CancellationToken);

impl EventStream {
    /// The next event; `None` once the response has arrived or the request is cancelled.
    pub async fn next(&self) -> Option<StreamEvent> {
        loop {
            // A cancelled request ends at once; what is still queued is ignored.
            if self.1.is_cancelled() {
                return None;
            }
            {
                let mut queue = self.0.queue.lock().unwrap();
                if let Some(event) = queue.0.pop_front() {
                    return Some(event);
                }
                if queue.1 {
                    return None;
                }
            }
            tokio::select! {
                () = self.1.cancelled() => {}
                () = self.0.notify.notified() => {}
            }
        }
    }
}

type Reply = Result<Value, CallError>;

/// What an `auth.login` request sends, in order.
pub enum LoginEvent {
    /// pi's `AuthEvent`.
    Notify(Value),
    /// pi's `AuthPrompt`, waiting for the user. `cancel` fires when it stops waiting.
    Prompt {
        prompt: Value,
        reply: oneshot::Sender<Result<String, WireError>>,
        cancel: CancellationToken,
    },
}

struct Pending {
    reply: oneshot::Sender<Reply>,
    events: Option<Arc<Events>>,
    /// Set for `auth.login`, whose events are not stream events.
    login: Option<mpsc::UnboundedSender<LoginEvent>>,
}

impl Pending {
    fn finish(self, reply: Reply) {
        if let Some(events) = &self.events {
            events.close();
        }
        let _ = self.reply.send(reply);
    }
}

/// One running process.
struct Connection {
    writer: mpsc::UnboundedSender<Vec<u8>>,
    pending: Mutex<Option<HashMap<u64, Pending>>>,
    next_id: AtomicU64,
}

impl Connection {
    fn send(&self, frame: Value, binaries: &[Binary]) -> Result<(), CallError> {
        let bytes = frame::encode(frame, binaries)
            .map_err(|error| CallError::Protocol(error.to_string()))?;
        self.writer
            .send(bytes)
            .map_err(|_| CallError::RuntimeExited)
    }

    fn start(
        &self,
        method: &str,
        params: Value,
        binaries: &[Binary],
        events: Option<Arc<Events>>,
        login: Option<mpsc::UnboundedSender<LoginEvent>>,
    ) -> Result<(u64, oneshot::Receiver<Reply>), CallError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (reply, receiver) = oneshot::channel();
        match self.pending.lock().unwrap().as_mut() {
            Some(pending) => pending.insert(
                id,
                Pending {
                    reply,
                    events,
                    login,
                },
            ),
            None => return Err(CallError::RuntimeExited),
        };
        let mut frame = json!({ "k": "req", "id": id, "m": method, "p": null });
        frame["p"] = params;
        if let Err(error) = self.send(frame, binaries) {
            self.take(id);
            return Err(error);
        }
        Ok((id, receiver))
    }

    fn take(&self, id: u64) -> Option<Pending> {
        self.pending.lock().unwrap().as_mut()?.remove(&id)
    }

    /// The event channel of the login a `prompt` belongs to.
    fn login_of(&self, params: &Value) -> Option<mpsc::UnboundedSender<LoginEvent>> {
        let guard = self.pending.lock().unwrap();
        guard
            .as_ref()?
            .get(&params["login"].whole_u64()?)?
            .login
            .clone()
    }

    fn cancel(&self, id: u64) {
        let _ = self.send(json!({ "k": "cancel", "id": id }), &[]);
    }

    async fn call(&self, method: &str, params: Value) -> Reply {
        let (_, receiver) = self.start(method, params, &[], None, None)?;
        receiver.await.unwrap_or(Err(CallError::RuntimeExited))
    }

    fn close(&self) {
        for (_, pending) in self.pending.lock().unwrap().take().into_iter().flatten() {
            pending.finish(Err(CallError::RuntimeExited));
        }
    }
}

#[derive(Clone)]
enum State {
    /// Before the first handshake and between a crash and the next one.
    Starting,
    Ready(Arc<Connection>, Arc<Hello>),
    Unavailable(String),
    Closed,
}

struct Shared {
    state: watch::Sender<State>,
    stop: CancellationToken,
}

/// The handle to the sidecar. Cloning shares the process.
#[derive(Clone)]
pub struct Sidecar {
    shared: Arc<Shared>,
    ready: Duration,
}

/// Dropping it before the response sends `cancel`.
struct CancelGuard {
    connection: Arc<Connection>,
    id: u64,
    armed: bool,
}

impl Drop for CancelGuard {
    fn drop(&mut self) {
        if self.armed && self.connection.take(self.id).is_some() {
            self.connection.cancel(self.id);
        }
    }
}

/// A running request.
pub struct Call {
    receiver: oneshot::Receiver<Reply>,
    guard: CancelGuard,
    events: Option<Arc<Events>>,
    cancel: CancellationToken,
}

impl Call {
    pub fn events(&self) -> EventStream {
        let events = self.events.clone().unwrap_or_default();
        EventStream(events, self.cancel.clone())
    }

    /// The response. Cancel ends it here at once; the sidecar's late answer is dropped.
    pub async fn result(mut self) -> Reply {
        tokio::select! {
            biased;
            () = self.cancel.cancelled() => {
                if let Some(events) = &self.events {
                    events.close();
                }
                Err(CallError::Cancelled)
            }
            reply = &mut self.receiver => {
                self.guard.armed = false;
                reply.unwrap_or(Err(CallError::RuntimeExited))
            }
        }
    }
}

impl Sidecar {
    /// Starts the process and keeps it running until [`Sidecar::shutdown`].
    pub fn start(config: SidecarConfig, host: Arc<dyn SidecarHost>) -> Sidecar {
        let shared = Arc::new(Shared {
            state: watch::Sender::new(State::Starting),
            stop: CancellationToken::new(),
        });
        let ready = config.timeouts.ready;
        tokio::spawn(supervise(config, host, shared.clone()));
        Sidecar { shared, ready }
    }

    async fn connection(&self) -> Result<(Arc<Connection>, Arc<Hello>), CallError> {
        let mut state = self.shared.state.subscribe();
        let ready = state.wait_for(|state| !matches!(state, State::Starting));
        let state = tokio::time::timeout(self.ready, ready)
            .await
            .map_err(|_| CallError::Unavailable("it did not start in time".into()))?
            .map_err(|_| CallError::RuntimeExited)?
            .clone();
        match state {
            State::Ready(connection, hello) => Ok((connection, hello)),
            State::Unavailable(reason) => Err(CallError::Unavailable(reason)),
            State::Starting | State::Closed => Err(CallError::RuntimeExited),
        }
    }

    pub async fn hello(&self) -> Result<Arc<Hello>, CallError> {
        Ok(self.connection().await?.1)
    }

    /// Starts a request whose events are stream events.
    pub async fn stream(
        &self,
        method: &str,
        params: Value,
        cancel: CancellationToken,
    ) -> Result<Call, CallError> {
        self.begin(method, params, &[], Some(Arc::default()), None, cancel)
            .await
    }

    async fn begin(
        &self,
        method: &str,
        params: Value,
        binaries: &[Binary],
        events: Option<Arc<Events>>,
        login: Option<mpsc::UnboundedSender<LoginEvent>>,
        cancel: CancellationToken,
    ) -> Result<Call, CallError> {
        let (connection, _) = tokio::select! {
            () = cancel.cancelled() => return Err(CallError::Cancelled),
            connection = self.connection() => connection?,
        };
        let (id, receiver) = connection.start(method, params, binaries, events.clone(), login)?;
        Ok(Call {
            receiver,
            guard: CancelGuard {
                connection,
                id,
                armed: true,
            },
            events,
            cancel,
        })
    }

    pub async fn call(&self, method: &str, params: Value, cancel: CancellationToken) -> Reply {
        self.begin(method, params, &[], None, None, cancel)
            .await?
            .result()
            .await
    }

    pub async fn call_with_binaries(
        &self,
        method: &str,
        params: Value,
        binaries: &[Binary],
        cancel: CancellationToken,
    ) -> Reply {
        self.begin(method, params, binaries, None, None, cancel)
            .await?
            .result()
            .await
    }

    /// `auth.login`: its events and prompts go to `events`.
    pub async fn login(
        &self,
        params: Value,
        events: mpsc::UnboundedSender<LoginEvent>,
        cancel: CancellationToken,
    ) -> Reply {
        self.begin("auth.login", params, &[], None, Some(events), cancel)
            .await?
            .result()
            .await
    }

    /// Asks the sidecar to finish running refreshes and exit; kills it after the timeout.
    /// Returns when the process is gone.
    pub async fn shutdown(&self) {
        self.shared.stop.cancel();
        let mut state = self.shared.state.subscribe();
        let _ = state.wait_for(|state| matches!(state, State::Closed)).await;
    }
}

struct Process {
    child: Child,
    connection: Arc<Connection>,
    /// Ends once the output is read and every handler it started is done.
    reader: JoinHandle<()>,
}

fn spawn(config: &SidecarConfig, host: &Arc<dyn SidecarHost>) -> std::io::Result<Process> {
    let mut child = Command::new(&config.node)
        .arg(&config.script)
        .envs(config.env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let (Some(mut stdin), Some(mut stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(std::io::Error::other("the sidecar has no pipes"));
    };
    let (writer, mut frames) = mpsc::unbounded_channel::<Vec<u8>>();
    let connection = Arc::new(Connection {
        writer,
        pending: Mutex::new(Some(HashMap::new())),
        next_id: AtomicU64::new(1),
    });
    tokio::spawn(async move {
        while let Some(bytes) = frames.recv().await {
            if stdin.write_all(&bytes).await.is_err() || stdin.flush().await.is_err() {
                break;
            }
        }
    });
    let reader = connection.clone();
    let host = host.clone();
    let reading = tokio::spawn(async move {
        let mut running: HashMap<u64, CancellationToken> = HashMap::new();
        let mut handlers = JoinSet::new();
        let (done, mut finished) = mpsc::unbounded_channel::<u64>();
        loop {
            // The reader never waits for a consumer or a handler.
            let frame = frame::read(&mut stdout).await;
            while let Ok(id) = finished.try_recv() {
                running.remove(&id);
            }
            match frame {
                Ok(Some((frame, _))) => {
                    dispatch(&reader, &host, frame, &mut running, &done, &mut handlers);
                    while handlers.try_join_next().is_some() {}
                }
                Ok(None) => break,
                Err(error) => {
                    tracing::error!(component = "pi-sidecar", %error, "Invalid sidecar frame");
                    break;
                }
            }
        }
        for token in running.values() {
            token.cancel();
        }
        reader.close();
        while handlers.join_next().await.is_some() {}
    });
    tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            tracing::warn!(component = "pi-sidecar", "{line}");
        }
    });
    Ok(Process {
        child,
        connection,
        reader: reading,
    })
}

fn dispatch(
    connection: &Arc<Connection>,
    host: &Arc<dyn SidecarHost>,
    mut frame: Value,
    running: &mut HashMap<u64, CancellationToken>,
    done: &mpsc::UnboundedSender<u64>,
    handlers: &mut JoinSet<()>,
) {
    let Some(id) = frame["id"].whole_u64() else {
        return;
    };
    match frame["k"].as_str() {
        Some("res") => {
            let Some(pending) = connection.take(id) else {
                return;
            };
            let reply = if frame.get("err").is_some() {
                Err(serde_json::from_value::<WireError>(frame["err"].take())
                    .map(CallError::Remote)
                    .unwrap_or_else(|error| CallError::Protocol(error.to_string())))
            } else {
                Ok(frame["ok"].take())
            };
            pending.finish(reply);
        }
        Some("ev") => {
            let guard = connection.pending.lock().unwrap();
            let Some(pending) = guard.as_ref().and_then(|pending| pending.get(&id)) else {
                return;
            };
            if let Some(login) = &pending.login {
                let _ = login.send(LoginEvent::Notify(frame["e"]["notify"].take()));
            } else if let Some(events) = &pending.events {
                match serde_json::from_value(frame["e"].take()) {
                    Ok(event) => events.push(event),
                    Err(error) => {
                        tracing::warn!(component = "pi-sidecar", %error, "Unknown stream event");
                    }
                }
            }
        }
        Some("cancel") => {
            if let Some(token) = running.get(&id) {
                token.cancel();
            }
        }
        Some("req") => {
            let method = frame["m"].as_str().unwrap_or_default().to_owned();
            let params = frame["p"].take();
            let token = CancellationToken::new();
            running.insert(id, token.clone());
            let connection = connection.clone();
            let host = host.clone();
            let done = done.clone();
            let prompt = (method == "prompt").then(|| connection.login_of(&params));
            handlers.spawn(async move {
                let answer = match prompt {
                    Some(login) => ask(login, params, token).await,
                    None => host.request(method, params, token).await,
                };
                let response = match answer {
                    Ok(value) => json!({ "k": "res", "id": id, "ok": value }),
                    Err(error) => json!({ "k": "res", "id": id, "err": error }),
                };
                let _ = connection.send(response, &[]);
                let _ = done.send(id);
            });
        }
        _ => {}
    }
}

async fn ask(
    login: Option<mpsc::UnboundedSender<LoginEvent>>,
    mut params: Value,
    cancel: CancellationToken,
) -> Result<Value, WireError> {
    let cancelled = || WireError {
        code: ErrorCode::Cancelled,
        message: "Login prompt cancelled".into(),
    };
    let (reply, answer) = oneshot::channel();
    let event = LoginEvent::Prompt {
        prompt: params["prompt"].take(),
        reply,
        cancel: cancel.clone(),
    };
    login
        .ok_or_else(cancelled)?
        .send(event)
        .map_err(|_| cancelled())?;
    tokio::select! {
        () = cancel.cancelled() => Err(cancelled()),
        answer = answer => {
            let value = answer.map_err(|_| cancelled())??;
            Ok(json!({ "value": value }))
        }
    }
}

async fn handshake(config: &SidecarConfig, connection: &Connection) -> Result<Hello, String> {
    let params = json!({
        "protocol": PROTOCOL_VERSION,
        "version": config.version,
        "devBench": config.dev_bench,
        "testProviders": config.test_providers,
        "oauthRefresh": config.oauth_refresh,
    });
    let reply = tokio::time::timeout(config.timeouts.ready, connection.call("hello", params))
        .await
        .map_err(|_| "it did not answer".to_owned())?
        .map_err(|error| match error {
            CallError::RuntimeExited => "it exited during the handshake".to_owned(),
            other => other.to_string(),
        })?;
    let hello: Hello = serde_json::from_value(reply).map_err(|error| error.to_string())?;
    if hello.protocol != PROTOCOL_VERSION || hello.version != config.version {
        return Err(format!(
            "it is version {} of protocol {}, the server is version {}",
            hello.version, hello.protocol, config.version
        ));
    }
    Ok(hello)
}

/// Returns when the process ends or a ping goes unanswered.
async fn watch_process(config: &SidecarConfig, host: &dyn SidecarHost, process: &mut Process) {
    let timeouts = &config.timeouts;
    loop {
        tokio::select! {
            _ = process.child.wait() => return,
            () = tokio::time::sleep(timeouts.ping_interval) => {}
        }
        let ping = process.connection.call("ping", json!({}));
        tokio::pin!(ping);
        let mut wait = timeouts.ping_timeout;
        loop {
            tokio::select! {
                _ = process.child.wait() => return,
                reply = &mut ping => match reply {
                    Ok(_) => break,
                    Err(_) => return,
                },
                () = tokio::time::sleep(wait) => {}
            }
            // Killing a sidecar that is refreshing a token can lose the new one.
            match host.lease_age() {
                Some(age) if age < timeouts.lease_grace => wait = timeouts.lease_grace - age,
                _ => {
                    tracing::error!(component = "pi-sidecar", "The sidecar does not answer");
                    return;
                }
            }
        }
    }
}

async fn stop_process(timeout: Duration, process: &mut Process) {
    let exit = async {
        let _ = process.connection.call("shutdown", json!({})).await;
        let _ = process.child.wait().await;
    };
    let _ = tokio::time::timeout(timeout, exit).await;
}

async fn supervise(config: SidecarConfig, host: Arc<dyn SidecarHost>, shared: Arc<Shared>) {
    let mut failures = 0usize;
    while !shared.stop.is_cancelled() {
        if failures > 0 {
            let delay = if failures == 1 {
                Duration::ZERO
            } else {
                config.timeouts.restart[(failures - 2).min(2)]
            };
            tokio::select! {
                () = shared.stop.cancelled() => break,
                () = tokio::time::sleep(delay) => {}
            }
        }
        let started = tokio::time::Instant::now();
        let outcome = match spawn(&config, &host) {
            Err(error) => Err(format!(
                "{} could not be started ({error})",
                config.node.display()
            )),
            Ok(mut process) => {
                let hello = tokio::select! {
                    () = shared.stop.cancelled() => Err(String::new()),
                    hello = handshake(&config, &process.connection) => hello,
                };
                let outcome = match hello {
                    Ok(hello) => {
                        let connection = process.connection.clone();
                        shared
                            .state
                            .send_replace(State::Ready(connection, Arc::new(hello)));
                        tokio::select! {
                            () = shared.stop.cancelled() => {
                                stop_process(config.timeouts.shutdown, &mut process).await;
                            }
                            () = watch_process(&config, host.as_ref(), &mut process) => {}
                        }
                        Ok(())
                    }
                    Err(reason) => Err(reason),
                };
                let _ = process.child.kill().await;
                process.connection.close();
                // No handler may take a lease after `exited` released them all.
                let _ = (&mut process.reader).await;
                host.exited();
                outcome
            }
        };
        if shared.stop.is_cancelled() {
            break;
        }
        if outcome.is_ok() && started.elapsed() >= config.timeouts.stable {
            failures = 0;
        }
        failures += 1;
        match outcome {
            Ok(()) => shared.state.send_replace(State::Starting),
            Err(reason) => {
                tracing::error!(component = "pi-sidecar", "{reason}");
                shared.state.send_replace(State::Unavailable(reason))
            }
        };
    }
    shared.state.send_replace(State::Closed);
}

#[cfg(test)]
#[path = "tests/supervisor.rs"]
mod tests;
