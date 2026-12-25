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
        authorizer: policy,
        live: Box::new(|_| {}),
        cancel: CancellationToken::new(),
    };
    executor().run(input).await.unwrap()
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
