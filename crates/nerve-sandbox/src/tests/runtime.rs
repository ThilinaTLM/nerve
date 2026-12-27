use super::*;
use async_trait::async_trait;
use std::sync::atomic::{AtomicU32, Ordering};

const BUNDLE: &str = r#"
globalThis.add = ({ a, b }) => a + b;
globalThis.search = async ({ q }, inv) => (await host.call("web.search", { q }, inv)).hits;
globalThis.burst = async (_, inv) => { await Promise.all(Array.from({ length: 200 }, (_, i) => host.call("note", i, inv))); };
globalThis.fail = () => { throw new Error("[BAD_INPUT] nope"); };
globalThis.hold = (_, inv) => host.call("never", {}, inv);
globalThis.leak = () => { const a = []; while (true) a.push("x".repeat(1024) + a.length); };
"#;

#[derive(Default)]
struct Host {
    calls: AtomicU32,
    /// The arguments, noted before a call first suspends.
    noted: std::sync::Mutex<Vec<String>>,
}

#[async_trait]
impl HostCalls for Host {
    async fn call(&self, _: u32, method: String, args: String) -> Result<String, String> {
        if method == "note" {
            self.noted.lock().unwrap().push(args);
            tokio::time::sleep(Duration::from_millis(1)).await;
            return Ok("null".into());
        }
        self.calls.fetch_add(1, Ordering::Relaxed);
        if method == "never" {
            std::future::pending::<()>().await;
        }
        Ok(r#"{"hits":[1,2]}"#.into())
    }
}

async fn open(
    prelude: &str,
    memory_bytes: usize,
    host: Arc<Host>,
) -> Result<PersistentSandbox, InvocationError> {
    let options = PersistentOptions {
        preludes: vec![prelude.into()],
        modules: Default::default(),
        limits: SandboxLimits {
            memory_bytes,
            ..SandboxLimits::default()
        },
        host,
        uncounted_host_methods: Vec::new(),
    };
    PersistentSandbox::open(options, Arc::new(Semaphore::new(1))).await
}

#[tokio::test(flavor = "multi_thread")]
async fn serves_invocations_host_calls_and_errors() {
    let host = Arc::new(Host::default());
    let sandbox = open(BUNDLE, 64 << 20, host.clone()).await.unwrap();
    assert_eq!(
        sandbox
            .invoke("add", r#"{"a":1,"b":2}"#.into())
            .await
            .unwrap(),
        "3"
    );
    let (a, b) = tokio::join!(
        sandbox.invoke("search", r#"{"q":"x"}"#.into()),
        sandbox.invoke("search", r#"{"q":"y"}"#.into())
    );
    assert_eq!((a.unwrap(), b.unwrap()), ("[1,2]".into(), "[1,2]".into()));
    assert_eq!(host.calls.load(Ordering::Relaxed), 2);
    let failed = sandbox.invoke("fail", "null".into()).await.unwrap_err();
    assert_eq!(failed.message, "[BAD_INPUT] nope");
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_dispose_and_prelude_errors_fail() {
    let error = open("throw new Error('bad bundle')", 64 << 20, Arc::default())
        .await
        .err()
        .unwrap();
    assert!(error.message.contains("bad bundle"), "{error}");

    let sandbox = Arc::new(open(BUNDLE, 64 << 20, Arc::default()).await.unwrap());
    let held = sandbox.invoke("hold", "null".into());
    let (held, ()) = tokio::join!(held, async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        sandbox.cancel(None);
    });
    assert_eq!(held.unwrap_err().status, InvocationStatus::Cancelled);
    let pending = sandbox.invoke("hold", "null".into());
    let (pending, ()) = tokio::join!(pending, async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        sandbox.dispose();
    });
    assert_eq!(pending.unwrap_err().status, InvocationStatus::Disposed);
    let after = sandbox.invoke("add", "{}".into()).await.unwrap_err();
    assert!(after.message.contains("unusable"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_memory_limit_poisons_the_runtime() {
    let sandbox = open(BUNDLE, 16 << 20, Arc::default()).await.unwrap();
    let error = sandbox.invoke("leak", "null".into()).await.unwrap_err();
    assert_eq!(error.status, InvocationStatus::MemoryLimit);
    let after = sandbox
        .invoke("add", r#"{"a":1,"b":1}"#.into())
        .await
        .unwrap_err();
    assert!(after.message.contains("unusable"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn calls_start_in_the_order_an_invocation_made_them() {
    let expected: Vec<String> = (0..200).map(|i| i.to_string()).collect();
    let host = Arc::new(Host::default());
    let sandbox = open(BUNDLE, 64 << 20, host.clone()).await.unwrap();
    for _ in 0..20 {
        sandbox.invoke("burst", "null".into()).await.unwrap();
        assert_eq!(std::mem::take(&mut *host.noted.lock().unwrap()), expected);
    }
}
