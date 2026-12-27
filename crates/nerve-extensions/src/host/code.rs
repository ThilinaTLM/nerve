//! An extension's code in a persistent QuickJS runtime, one per extension per run. Port of
//! `tools/src/extension-host/sandbox-adapter.ts`.

use super::context::{CallName, Context};
use super::definition::Extension;
use super::error::ErrorCode;
use super::error::ExtensionError;
use crate::catalog::ErrorLog;
use async_trait::async_trait;
use nerve_sandbox::{
    HostCalls, InvocationStatus, PersistentOptions, PersistentSandbox, SandboxLimits, runtime_slots,
};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

const RUNTIME: &str = include_str!("../../assets/extension-runtime.js");

/// A runtime without session state is freed after this long without a call.
const IDLE_DISPOSE: Duration = Duration::from_secs(1);

/// Built-in extensions have their own runtimes and wait for one.
const BUILTIN_RUNTIMES: usize = 16;
static BUILTIN_SLOTS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(BUILTIN_RUNTIMES)));

/// Host calls that are fire-and-forget: they do not count against an invocation's budget.
const UNCOUNTED: [&str; 7] = [
    "progress",
    "report.created",
    "report.updated",
    "report.deleted",
    "report.note",
    "log.debug",
    "log.warn",
];

/// Host methods of the hooks that are not calls; `run` may call every method.
fn allowed(op: &str) -> Option<&'static [&'static str]> {
    const HOOK: &[&str] = &[
        "accounts.selected",
        "models.image.ready",
        "models.vision.ready",
        "models.text.ready",
        "models.defaultModel",
        "log.debug",
        "log.warn",
    ];
    match op {
        "availability" | "configuration" => Some(HOOK),
        "testAccount" => Some(&["accounts.selected", "http.request", "log.debug", "log.warn"]),
        _ => None,
    }
}

/// Hooks that get no `ctx`, so that they also run outside a run (the script scan).
fn pure(op: &str) -> bool {
    matches!(op, "parse" | "authorize" | "resource" | "present")
}

#[derive(Clone)]
struct Invocation {
    op: String,
    context: Option<Arc<Context>>,
    call: Option<CallName>,
}

#[derive(Default)]
struct Calls(Mutex<HashMap<String, Invocation>>);

#[async_trait]
impl HostCalls for Calls {
    async fn call(&self, _: u32, method: String, args: String) -> Result<String, String> {
        let mut parsed: Value = serde_json::from_str(&args).map_err(|e| e.to_string())?;
        let token = parsed["token"].as_str().unwrap_or_default();
        let invocation = self.0.lock().expect("invocations").get(token).cloned();
        let result = match invocation {
            None => Err(ExtensionError::denied("The call is no longer active.")),
            Some(invocation) => match invocation.context {
                None => Err(ExtensionError::denied(format!(
                    "ctx is not available in {}.",
                    invocation.op
                ))),
                Some(_)
                    if allowed(&invocation.op)
                        .is_some_and(|set| !set.contains(&method.as_str())) =>
                {
                    Err(ExtensionError::denied(format!(
                        "ctx.{method} is not available in this hook."
                    )))
                }
                Some(context) => {
                    let args = match parsed["args"].take() {
                        Value::Array(args) => args,
                        _ => Vec::new(),
                    };
                    context
                        .serve(&method, &args, invocation.call.as_ref())
                        .await
                }
            },
        };
        let reply = match result {
            Ok(value) => json!({ "ok": true, "value": value }),
            Err(error) => json!({ "ok": false, "error": error.to_wire() }),
        };
        Ok(reply.to_string())
    }
}

struct Open {
    sandbox: Arc<PersistentSandbox>,
    _slot: Option<OwnedSemaphorePermit>,
}

const MAX_ERROR_MESSAGE: usize = 600;

fn shortened(text: String) -> String {
    if nerve_compat::utf16::len(&text) <= MAX_ERROR_MESSAGE {
        return text;
    }
    let cut = nerve_compat::utf16::truncate(&text, MAX_ERROR_MESSAGE - 1);
    format!("{cut}… [cut at {MAX_ERROR_MESSAGE} characters]")
}

pub(crate) struct ExtensionCode {
    extension: Arc<Extension>,
    calls: Arc<Calls>,
    open: tokio::sync::Mutex<Option<Arc<Open>>>,
    next_token: AtomicU64,
    in_flight: AtomicUsize,
    uses: AtomicU64,
    /// It holds a namespace session, which must live as long as the run.
    stateful: AtomicBool,
    pub(crate) errors: OnceLock<Arc<ErrorLog>>,
}

impl ExtensionCode {
    pub(crate) fn new(extension: Arc<Extension>) -> Arc<Self> {
        Arc::new(Self {
            extension,
            calls: Arc::default(),
            open: tokio::sync::Mutex::default(),
            next_token: AtomicU64::new(0),
            in_flight: AtomicUsize::new(0),
            uses: AtomicU64::new(0),
            stateful: AtomicBool::new(false),
            errors: OnceLock::new(),
        })
    }

    fn failed(&self, message: &str) -> ExtensionError {
        ExtensionError::plain(format!("{}: {message}", self.extension.id))
    }

    async fn runtime(&self) -> Result<Arc<Open>, ExtensionError> {
        let mut open = self.open.lock().await;
        if let Some(open) = open.as_ref().filter(|open| !open.sandbox.is_closed()) {
            return Ok(open.clone());
        }
        let mut limits = SandboxLimits::default();
        let mut slot = None;
        let slots = if self.extension.builtin() {
            limits.memory_bytes = 1024 * 1024 * 1024;
            limits.time_per_invocation = None;
            let waited = BUILTIN_SLOTS.clone().acquire_owned().await;
            slot = waited.ok();
            Arc::new(Semaphore::new(1))
        } else {
            runtime_slots()
        };
        let options = PersistentOptions {
            preludes: vec![RUNTIME.to_owned(), self.extension.bundle.to_string()],
            modules: Default::default(),
            limits,
            host: self.calls.clone(),
            uncounted_host_methods: UNCOUNTED.map(str::to_owned).into(),
        };
        let sandbox = PersistentSandbox::open(options, slots)
            .await
            .map_err(|error| self.failed(&error.message))?;
        let opened = Arc::new(Open {
            sandbox: Arc::new(sandbox),
            _slot: slot,
        });
        *open = Some(opened.clone());
        Ok(opened)
    }

    fn register(&self, token: String, invocation: Invocation) {
        let mut invocations = self.calls.0.lock().expect("invocations");
        invocations.insert(token, invocation);
    }

    /// Runs one operation; `payload` holds what the operation reads besides `ctx`.
    /// Failures of installed extensions are recorded for `extensions.status`.
    pub(crate) async fn invoke(
        self: &Arc<Self>,
        op: &str,
        payload: Map<String, Value>,
        context: Option<&Arc<Context>>,
        call: Option<CallName>,
    ) -> Result<Value, ExtensionError> {
        let result = self.invoke_unrecorded(op, payload, context, call).await;
        if let Err(error) = &result
            && !self.extension.builtin()
            && let Some(log) = self.errors.get()
        {
            let code = error.code.map_or("Error", ErrorCode::as_str);
            log.record(&self.extension.id, op, code, &error.message);
        }
        result
    }

    async fn invoke_unrecorded(
        self: &Arc<Self>,
        op: &str,
        mut payload: Map<String, Value>,
        context: Option<&Arc<Context>>,
        call: Option<CallName>,
    ) -> Result<Value, ExtensionError> {
        let context = context.filter(|_| !pure(op));
        let mut settings = Map::new();
        let mut models = json!({
            "image": false, "vision": false, "text": false, "defaultModel": false,
        });
        if let Some(context) = context.filter(|_| op != "testAccount") {
            let values = context.settings();
            for (key, _) in self.extension.settings.fields.iter() {
                let key = key.to_string();
                if let Some(value) = values.get(&key) {
                    settings.insert(key, value.clone());
                }
            }
            if context.ports.models.is_some() {
                let granted = &self.extension.permissions.models;
                let has = |kind: &str| granted.iter().any(|g| g == kind);
                models = json!({
                    "image": has("image"),
                    "vision": has("vision"),
                    "text": has("text"),
                    "defaultModel": has("text") || has("vision"),
                });
            }
        }
        let token = (self.next_token.fetch_add(1, Ordering::Relaxed) + 1).to_string();
        payload.insert("op".into(), op.into());
        payload.insert("token".into(), token.clone().into());
        payload.insert("builtin".into(), self.extension.builtin().into());
        payload.insert("settings".into(), settings.into());
        payload.insert("models".into(), models);
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        self.uses.fetch_add(1, Ordering::SeqCst);
        let _finished = Finished {
            code: self.clone(),
            token: token.clone(),
        };
        let invocation = Invocation {
            op: op.to_owned(),
            context: context.cloned(),
            call,
        };
        self.register(token, invocation);
        let open = self.runtime().await?;
        let payload = Value::Object(payload).to_string();
        let run = open.sandbox.invoke("__nerveExtensionInvoke", payload);
        let reply = match context {
            // Dropping the invocation cancels it.
            Some(context) => tokio::select! {
                biased;
                () = context.env.cancel.cancelled() => {
                    return Err(ExtensionError::plain("This operation was aborted"));
                }
                reply = run => reply,
            },
            None => run.await,
        };
        let reply = reply.map_err(|error| match error.status {
            InvocationStatus::Cancelled => ExtensionError::plain(error.message),
            _ => self.failed(&error.message),
        })?;
        let mut reply: Value =
            serde_json::from_str(&reply).map_err(|e| self.failed(&e.to_string()))?;
        if reply["stateful"] == true {
            self.stateful.store(true, Ordering::SeqCst);
        }
        if reply["ok"] != true {
            let mut error = ExtensionError::from_wire(&reply["error"], "Extension code failed.");
            // What an installed extension says reaches the model only up to a limit.
            if !self.extension.builtin() {
                error.message = shortened(error.message);
                error.fix = error.fix.map(shortened);
            }
            return Err(error);
        }
        Ok(reply["value"].take())
    }

    /// Ends the runtime and with it the run's sessions.
    pub(crate) async fn dispose(&self) {
        if let Some(open) = self.open.lock().await.take() {
            open.sandbox.dispose();
        }
    }
}

/// Unregisters an invocation and frees the runtime when it stays unused.
struct Finished {
    code: Arc<ExtensionCode>,
    token: String,
}

impl Drop for Finished {
    fn drop(&mut self) {
        let code = self.code.clone();
        code.calls
            .0
            .lock()
            .expect("invocations")
            .remove(&self.token);
        if code.in_flight.fetch_sub(1, Ordering::SeqCst) != 1 {
            return;
        }
        let used = code.uses.load(Ordering::SeqCst);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                tokio::time::sleep(IDLE_DISPOSE).await;
                if code.uses.load(Ordering::SeqCst) == used && !code.stateful.load(Ordering::SeqCst)
                {
                    code.dispose().await;
                }
            });
        }
    }
}
