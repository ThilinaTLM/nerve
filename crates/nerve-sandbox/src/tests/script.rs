use super::*;
use async_trait::async_trait;

struct Host<F>(F);

#[async_trait]
impl<F> HostCalls for Host<F>
where
    F: Fn(&str, &str) -> Option<Result<String, String>> + Send + Sync + 'static,
{
    async fn call(&self, _: u32, method: String, args: String) -> Result<String, String> {
        tokio::time::sleep(Duration::from_millis(5)).await;
        match (self.0)(&method, &args) {
            Some(answer) => answer,
            None => std::future::pending().await,
        }
    }
}

fn request(code: &str, typescript: bool) -> ScriptRequest {
    ScriptRequest {
        code: code.into(),
        typescript,
        preludes: Vec::new(),
        limits: ScriptLimits::default(),
    }
}

async fn run(
    request: ScriptRequest,
    answer: impl Fn(&str, &str) -> Option<Result<String, String>> + Send + Sync + 'static,
) -> ScriptOutcome {
    run_script(request, Arc::new(Host(answer)), CancellationToken::new())
        .await
        .unwrap()
}

// One test, because scripts share the process-wide slots.
#[tokio::test(flavor = "multi_thread")]
async fn scripts_run_print_call_the_host_and_stop() {
    let code = r#"
      interface Issue { key: string; status: string }
      const issues: Issue[] = await host.call("jira.issues.search", { jql: "project = X" });
      const open = issues.filter((i) => i.status !== "Done").map((i) => i.key);
      console.log(open.join(","), { count: open.length });
    "#;
    let outcome = run(request(code, true), |method, args| {
        assert_eq!(method, "jira.issues.search");
        assert_eq!(args, r#"{"jql":"project = X"}"#);
        Some(Ok(
            r#"[{"key":"X-1","status":"Done"},{"key":"X-2","status":"To Do"}]"#.into(),
        ))
    })
    .await;
    assert_eq!(
        outcome.status,
        ScriptStatus::Completed,
        "{:?}",
        outcome.error
    );
    assert_eq!(outcome.output, "X-2 {\n  \"count\": 1\n}\n");
    assert_eq!(outcome.host_calls.len(), 1);

    let outcome = run(
        request(
            r#"try { await host.call("x", {}); } catch (e) { console.log(e.name, e.message); }"#,
            false,
        ),
        |_, _| Some(Err("denied: read-only mode".into())),
    )
    .await;
    assert_eq!(outcome.output, "HostError denied: read-only mode\n");
    assert!(!outcome.host_calls[0].ok);

    // Lone surrogates reach the host and the output as U+FFFD, as Node encodes them.
    let outcome = run(
        request(
            r#"console.log("a\ud800"); await host.call("x", "\udc00");"#,
            false,
        ),
        |_, args| {
            assert_eq!(args, "\"\\ufffd\"");
            Some(Ok("null".into()))
        },
    )
    .await;
    assert_eq!(outcome.output, "a\u{fffd}\n", "{:?}", outcome.error);

    let outcome = run(request("enum Color { Red }", true), |_, _| None).await;
    assert_eq!(outcome.status, ScriptStatus::Failed);
    assert!(outcome.error.unwrap().contains("enum"));

    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let outcome = run_script(
        request(r#"console.log("ran");"#, false),
        Arc::new(Host(|_: &str, _: &str| None)),
        cancelled,
    )
    .await
    .unwrap();
    assert_eq!(
        (outcome.status, outcome.output.as_str()),
        (ScriptStatus::Cancelled, "")
    );

    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let host = Host(move |_: &str, _: &str| {
        stop.cancel();
        None
    });
    let outcome = run_script(
        request(r#"await host.call("approval.wait", {});"#, false),
        Arc::new(host),
        cancel,
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, ScriptStatus::Cancelled);
}

/// Notes its argument before it first suspends.
#[derive(Default)]
struct Arrivals(std::sync::Mutex<Vec<String>>);

#[async_trait]
impl HostCalls for Arrivals {
    async fn call(&self, _: u32, _: String, args: String) -> Result<String, String> {
        self.0.lock().unwrap().push(args);
        tokio::time::sleep(Duration::from_millis(1)).await;
        Ok("null".into())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn calls_start_in_the_order_the_script_made_them() {
    let code = "const all = []; for (let i = 0; i < 100; i++) all.push(host.call('n', i)); await Promise.all(all);";
    let expected: Vec<String> = (0..100).map(|i| i.to_string()).collect();
    for _ in 0..20 {
        let host = Arc::new(Arrivals::default());
        // Other tests of this file hold script slots too.
        let outcome = loop {
            match run_script(request(code, false), host.clone(), CancellationToken::new()).await {
                Err(ScriptError::Busy) => tokio::time::sleep(Duration::from_millis(5)).await,
                outcome => break outcome.unwrap(),
            }
        };
        assert_eq!(
            outcome.status,
            ScriptStatus::Completed,
            "{:?}",
            outcome.error
        );
        assert_eq!(*host.0.lock().unwrap(), expected);
    }
}
