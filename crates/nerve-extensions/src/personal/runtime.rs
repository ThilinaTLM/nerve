//! One extension's code in a runtime of its own.

use super::{ENTRY, Panel};
use async_trait::async_trait;
use nerve_sandbox::{
    HostCalls, InvocationError, InvocationStatus, ModuleSources, PersistentOptions,
    PersistentSandbox, SandboxLimits,
};
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::sync::Semaphore;

const RUNTIME: &str = include_str!("../../js/personal/runtime.js");
/// Runtimes at once, over every project; each has a thread.
pub(super) const MAX_RUNTIMES: usize = 32;
const MEMORY: usize = 128 * 1024 * 1024;
const MAX_TREE: usize = 4 * 1024 * 1024;
const START: Duration = Duration::from_secs(10);

static SLOTS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(MAX_RUNTIMES + 4)));

/// The running code. Stops when dropped.
pub(super) struct Runtime {
    sandbox: Arc<PersistentSandbox>,
    pub panels: Vec<Panel>,
}

impl Runtime {
    pub async fn start(modules: ModuleSources, host: Arc<dyn HostCalls>) -> Result<Self, String> {
        let options = PersistentOptions {
            preludes: vec![RUNTIME.to_owned()],
            modules,
            limits: SandboxLimits {
                memory_bytes: MEMORY,
                // Every call here has its own limit; `__main` has none.
                time_per_invocation: None,
                host_calls_per_invocation: u32::MAX,
                max_result_bytes: MAX_TREE,
                ..SandboxLimits::default()
            },
            host,
            uncounted_host_methods: Vec::new(),
        };
        let sandbox = PersistentSandbox::open(options, SLOTS.clone())
            .await
            .map_err(|error| error.message)?;
        let mut runtime = Self {
            sandbox: Arc::new(sandbox),
            panels: Vec::new(),
        };
        let main = runtime.sandbox.clone();
        let (entered, ready) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let running = main.invoke_with("__main", "null".into(), |_| {
                let _ = entered.send(());
            });
            let _ = running.await;
        });
        let _ = ready.await;
        let panels = runtime
            .call("__start", json!({ "entry": ENTRY }), START)
            .await?;
        runtime.panels = serde_json::from_value(panels).map_err(|e| e.to_string())?;
        Ok(runtime)
    }

    /// Calls one of the runtime's functions. Code that does not come back in time leaves the
    /// runtime unusable, so it is stopped.
    pub async fn call(
        &self,
        function: &str,
        args: Value,
        limit: Duration,
    ) -> Result<Value, String> {
        let reply = self.sandbox.invoke(function, args.to_string());
        match tokio::time::timeout(limit, reply).await {
            Ok(Ok(reply)) => serde_json::from_str(&reply).map_err(|e| e.to_string()),
            Ok(Err(InvocationError { status, message })) => Err(match status {
                InvocationStatus::MemoryLimit => format!(
                    "The extension used more than {} MB of memory.",
                    MEMORY / (1024 * 1024)
                ),
                _ => message,
            }),
            Err(_) => {
                self.stop();
                Err(format!(
                    "The extension did not answer within {} seconds, so it was stopped. Look for a loop that does not end.",
                    limit.as_secs()
                ))
            }
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.sandbox.is_closed()
    }

    fn stop(&self) {
        // Busy code stops through its interrupt first.
        self.sandbox.cancel(None);
        self.sandbox.dispose();
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What the extension registers, from a runtime that reaches nothing.
pub(super) async fn describe(modules: ModuleSources) -> Result<Vec<Panel>, String> {
    struct NoHost;
    #[async_trait]
    impl HostCalls for NoHost {
        async fn call(&self, _: u32, method: String, _: String) -> Result<String, String> {
            if method == "log" || method == "panel.changed" {
                return Ok("null".into());
            }
            Err("index.ts may only register things while it loads. Call nerve.model and the like from render or a handler.".into())
        }
    }
    let runtime = Runtime::start(modules, Arc::new(NoHost)).await?;
    Ok(runtime.panels.clone())
}
