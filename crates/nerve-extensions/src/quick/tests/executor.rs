use super::*;
use std::path::PathBuf;
use std::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Policy {
    seen: Mutex<Vec<NestedRequest>>,
    deny: bool,
}

#[async_trait::async_trait]
impl NestedAuthorizer for Policy {
    async fn authorize(&self, request: NestedRequest) -> Result<(), SdkError> {
        self.seen.lock().unwrap().push(request);
        if self.deny {
            Err(SdkError::denied("Denied by rule."))
        } else {
            Ok(())
        }
    }
}

/// `launches.list` answers, `launches.create` changes something, `launches.stop` hangs.
struct Launches(&'static str);

#[async_trait::async_trait]
impl Handler for Launches {
    async fn prepare(&self, args: Vec<Value>, env: &Arc<RunEnv>) -> Result<PreparedCall, SdkError> {
        parse_options(self.0, &args, Some("label"), &["label"])?;
        let env = env.clone();
        let name = self.0;
        let mut call = PreparedCall::unchecked(name, async move {
            match name {
                "launches.stop" => std::future::pending().await,
                "launches.create" => {
                    env.change(|c| c.created.push("launch web".into()));
                    Ok(Value::Null)
                }
                "launches.restart" => Err(SdkError::new(HostErrorCode::Unauthorized, "Sign in.")),
                _ => Ok(serde_json::json!([{ "label": "web" }])),
            }
        });
        if name != "launches.list" {
            call.checks.push(NestedCheck::Operation(OperationCheck {
                operation: name.into(),
                targets: vec!["launch:web".into()],
                risk: crate::script::MethodRisk::Write,
                summary: "web".into(),
            }));
        }
        Ok(call)
    }
}

fn executor() -> Executor {
    let handler = |name: &str| -> Option<Arc<dyn Handler>> {
        let name = [
            "launches.list",
            "launches.create",
            "launches.stop",
            "launches.restart",
        ]
        .into_iter()
        .find(|known| *known == name)?;
        Some(Arc::new(Launches(name)))
    };
    Executor {
        registry: Arc::new(Registry::new(handler, Vec::new(), BTreeMap::new()).unwrap()),
        libraries: libraries(),
    }
}

async fn run_with(code: &str, timeout: Option<f64>, policy: Arc<Policy>) -> ScriptResult {
    // Only so many scripts run at once in one process, and tests run in parallel.
    loop {
        let input = ScriptInput {
            arguments: ScriptArguments {
                code: code.into(),
                timeout_seconds: timeout,
            },
            host: RunHost {
                cwd: PathBuf::from("/work"),
                conversation_dir: None,
                availability: BTreeMap::new(),
                ports: Default::default(),
            },
            authorizer: policy.clone(),
            live: Box::new(|_| {}),
            cancel: CancellationToken::new(),
        };
        match executor().run(input).await {
            Ok(result) => return result,
            Err(error) if error.0.contains("already running") => {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            Err(error) => panic!("{}", error.0),
        }
    }
}

async fn run(code: &str) -> ScriptResult {
    run_with(code, None, Arc::default()).await
}

#[test]
fn arguments_are_checked() {
    let error = |args: Value| ScriptArguments::parse(&args).err().unwrap().0;
    assert_eq!(
        error(serde_json::json!({ "code": "  " })),
        "Tool argument 'code' must be a non-empty string."
    );
    assert_eq!(
        error(serde_json::json!({ "code": "x".repeat(100_001) })),
        "Tool argument 'code' is too long (100001 chars; max 100000)."
    );
}

// One test, because scripts share the process-wide slots.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_prints_calls_the_sdk_and_reports() {
    let result = run("const all = await launches.list();\nall.length").await;
    assert_eq!((result.content.as_str(), result.exit_code), ("1", 0));

    let result = run("await launches.list();\nconst x = 1;").await;
    assert_eq!(
        result.content,
        "ok, no output (the last statement is not an expression; return a value to print it)"
    );

    let policy = Arc::<Policy>::default();
    let result = run_with("await launches.create('web')", None, policy.clone()).await;
    assert_eq!(result.content, "null\nCreated: launch web");
    assert_eq!(policy.seen.lock().unwrap().len(), 1);

    let policy = Arc::new(Policy {
        deny: true,
        ..Policy::default()
    });
    let result = run_with("await launches.create('web')", None, policy).await;
    assert_eq!(result.exit_code, 1);
    assert!(
        result.content.contains("Denied by rule."),
        "{}",
        result.content
    );
    assert!(
        result.content.ends_with("1 denied · failed · exit 1"),
        "{}",
        result.content
    );
    assert_eq!(
        result.details.host_calls[0].error.as_deref(),
        Some("Denied by rule.")
    );

    // A wrong option teaches the declaration once.
    let result = run(
        "for (const n of [1, 2]) { try { await launches.list({ nope: n }) } catch (e) { console.log(e.code, e.message) } }",
    )
    .await;
    let lines: Vec<&str> = result.content.lines().collect();
    assert!(lines[0].starts_with("BAD_REQUEST launches.list has no option 'nope'; valid options: label. Declaration: launches.list("), "{}", lines[0]);
    assert_eq!(
        lines[1],
        "BAD_REQUEST launches.list has no option 'nope'; valid options: label."
    );

    let result = run("await launches.nope()").await;
    assert!(
        result
            .content
            .contains("launches.nope does not exist. Available: "),
        "{}",
        result.content
    );

    let result = run_with("await launches.stop('web')", Some(1.0), Arc::default()).await;
    assert_eq!(result.exit_code, 124);
    assert!(
        result
            .content
            .contains("Still running when the script ended: launches.stop (web), outcome unknown."),
        "{}",
        result.content
    );

    let result = run("try { await launches.restart('web') } catch {}\nawait sleep(60000)").await;
    assert_eq!(result.exit_code, 1);
    assert!(result.content.starts_with("Sign in."), "{}", result.content);

    let result = run("const a: number = ;").await;
    assert_eq!(result.exit_code, 1);
    assert!(
        result.content.contains("Expression expected"),
        "{}",
        result.content
    );
}

// The reference's `output.test.ts` and `sandbox-globals.test.ts`.

#[tokio::test]
async fn printed_values_share_one_compact_format() {
    let result = run(r#"console.log({ a: 1, b: { c: [1, 2] } }, "text", null, undefined, new Map([["k", 2]]), new Set([1]), new Date(0), new Error("x"), 5n)"#).await;
    assert_eq!(
        result.content,
        r#"{"a":1,"b":{"c":[1,2]}} text null undefined {"k":2} [1] 1970-01-01T00:00:00.000Z Error: x 5n"#
    );
    let rows = run(r#"[{ k: "A", n: 1 }, { k: "B", n: 2 }]"#).await;
    assert_eq!(rows.content, "k | n\nA | 1\nB | 2");
    // A backslash before a pipe stays one, and the pipe stays escaped.
    let piped = run(r#"[{ k: "a\\|b", n: "C:\\x" }]"#).await;
    assert_eq!(
        piped.content,
        r#"k | n
a\\\|b | C:\x"#
    );
    let mixed = run("[{ a: 1 }, { b: 2 }, { c: 3 }]").await;
    assert_eq!(mixed.content, r#"[{"a":1},{"b":2},{"c":3}]"#);
    let unawaited = run("console.log({ p: sleep(1) })").await;
    assert!(
        unawaited.content.contains("not awaited"),
        "{}",
        unawaited.content
    );
}

#[tokio::test]
async fn long_values_are_cut_with_a_note_and_a_string_result_is_not() {
    let result =
        run(r#"({ big: "x".repeat(2030), list: Array.from({ length: 105 }, (_, i) => i) })"#).await;
    assert!(
        result.content.contains("…[+30 chars]"),
        "{}",
        result.content
    );
    assert!(result.content.ends_with(r#","[+5 more of 105]"]}"#));
    let whole = run(r#""z".repeat(16384)"#).await;
    assert_eq!(whole.content.len(), 16384);
}

#[tokio::test]
async fn timers_and_web_globals_exist_and_intl_and_crypto_do_not() {
    let result = run(r#"
        const start = Date.now();
        await new Promise((resolve) => setTimeout(resolve, 300));
        console.log("waited", Date.now() - start >= 290);
        const cancelled = setTimeout(() => console.log("fired"), 30);
        clearTimeout(cancelled);
        for (let i = 0; i < 250; i++) await sleep(1);
        const url = new URL("../x?a=1&b=c d#h", "https://Example.com:443/p/q/r");
        url.searchParams.append("k", "v w");
        console.log(url.href, url.origin);
        console.log(new TextDecoder().decode(new TextEncoder().encode("héllo ✓")));
        console.log(typeof Intl, typeof crypto);
    "#)
    .await;
    assert_eq!(
        result.content.lines().take(4).collect::<Vec<_>>(),
        [
            "waited true",
            "https://example.com/p/x?a=1&b=c+d&k=v+w#h https://example.com",
            "héllo ✓",
            "undefined undefined",
        ]
    );
}
