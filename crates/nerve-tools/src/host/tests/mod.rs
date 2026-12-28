use nerve_compat::path::RealPath as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use nerve_contracts::ToolCallOrigin;
use nerve_core::ports::{BackgroundProcess, ProcessEnd, ProcessExit};
use nerve_process::shell::ShellLaunchContext;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::compat_js::CompatBundle;

struct Settings {
    auto_promotion: bool,
    /// How many readings are stale.
    stale: Arc<AtomicUsize>,
}

#[async_trait]
impl HostSettings for Settings {
    async fn capture(
        &self,
        _call: &HostCall,
        _args: &Map<String, Value>,
        _cwd: &str,
    ) -> PortResult<Capture> {
        let stale = self.stale.clone();
        Ok(Capture::Ready(Box::new(Captured {
            bash: BashSettings {
                shell_path: Some("/bin/sh".into()),
                auto_promotion: self.auto_promotion,
                promote_after_ms: 20,
                max_timeout_ms: 600_000,
            },
            python: None,
            quick_script_enabled: true,
            allow_private_network: false,
            target: Map::from_iter([("shellPath".to_owned(), "/bin/sh".into())]),
            is_current: Arc::new(move || {
                stale
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                    .is_err()
            }),
        })))
    }
}

/// A command that writes `out` and ends, or runs until cancelled.
struct Command {
    file: PathBuf,
    launch: ShellLaunchContext,
    ends: bool,
    stopped: CancellationToken,
}

#[async_trait]
impl BackgroundProcess for Command {
    fn process_ref(&self) -> &str {
        "process-1"
    }
    fn output_file(&self) -> &Path {
        &self.file
    }
    async fn wait(&self) -> PortResult<ProcessExit> {
        if !self.ends {
            self.stopped.cancelled().await;
        }
        Ok(ProcessExit {
            exit_code: Some(0),
            status: ProcessEnd::Completed,
        })
    }
    async fn cancel(&self) -> PortResult<()> {
        self.stopped.cancel();
        Ok(())
    }
}

#[async_trait]
impl ShellCommand for Command {
    fn launch(&self) -> &ShellLaunchContext {
        &self.launch
    }
    async fn await_readiness(
        &self,
        ready: &Ready,
        _cancel: &CancellationToken,
    ) -> PortResult<Readiness> {
        Ok(match ready {
            Ready::Url(url) => Readiness::Ready {
                url: Some(url.clone()),
            },
            Ready::Pattern(_) => Readiness::TimedOut,
        })
    }
}

#[derive(Default)]
struct Shell {
    ends: bool,
    started: Mutex<Vec<(String, Option<Duration>)>>,
    stopped: CancellationToken,
}

#[async_trait]
impl ShellHost for Shell {
    async fn start(&self, command: StartShell) -> PortResult<Arc<dyn ShellCommand>> {
        let file = command.artifact_dir.join("output.txt");
        std::fs::create_dir_all(&command.artifact_dir).unwrap();
        std::fs::write(&file, "out\n").unwrap();
        self.started
            .lock()
            .unwrap()
            .push((command.prepared.command().to_owned(), command.timeout));
        Ok(Arc::new(Command {
            file,
            launch: command.prepared.launch().clone(),
            ends: self.ends,
            stopped: self.stopped.clone(),
        }))
    }
}

struct Nothing;

#[async_trait]
impl ForeignTools for Nothing {
    async fn run(
        &self,
        definition: Arc<ToolDefinition>,
        _call: HostCall,
        _cwd: &Path,
        _approved_by_user: bool,
    ) -> PortResult<ToolOutcome> {
        Err(PortError::new(definition.name.clone()))
    }
}

struct Fixture {
    host: EngineHost,
    shell: Arc<Shell>,
    root: tempfile::TempDir,
}

fn fixture(auto_promotion: bool, ends: bool) -> Fixture {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let bundle = CompatBundle::load(&assets).unwrap();
    let shell = Arc::new(Shell {
        ends,
        ..Shell::default()
    });
    let host = EngineHost::new(HostServices {
        catalog: Arc::new(Catalog::new().unwrap()),
        files: FileQueue::default(),
        libraries: PolicyHost::start(bundle.clone()).unwrap(),
        html: HtmlHost::new(bundle),
        guard: UrlGuard::default(),
        network: NetworkSettings::default(),
        settings: Arc::new(Settings {
            auto_promotion,
            stale: Arc::new(AtomicUsize::new(1)),
        }),
        shell: shell.clone(),
        foreign: Arc::new(Nothing),
        commands: CommandSlots::new(1),
    });
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("project")).unwrap();
    Fixture { host, shell, root }
}

fn call(fixture: &Fixture, tool: &str, args: Value) -> HostCall {
    let root = fixture.root.path().realpath().unwrap();
    let project = root.join("project").to_string_lossy().into_owned();
    HostCall {
        tool_call_id: "tool_1".into(),
        conversation_id: "conv_1".into(),
        origin: ToolCallOrigin::Model,
        tool_name: tool.into(),
        project_dir: project.clone(),
        args,
        cwd: project,
        cancel: CancellationToken::new(),
        progress: Arc::new(|_| {}),
        artifact_dir: root.join("files"),
        conversation_dir: root.clone(),
        capture_id: None,
    }
}

async fn refusal(fixture: &Fixture, args: Value) -> String {
    match fixture.host.prepare(call(fixture, "bash", args)).await {
        Err(error) => error.message,
        Ok(_) => panic!("accepted"),
    }
}

#[tokio::test]
async fn bash_is_refused_before_anything_starts() {
    let f = fixture(true, true);
    for (args, message) in [
        (
            json!({ "command": "ls", "timeout": 5 }),
            "Invalid bash arguments",
        ),
        (json!({ "command": 1 }), "Invalid bash arguments"),
        (json!({ "command": "  " }), "bash requires a command"),
        (
            json!({ "command": "ls", "ready": "x" }),
            "ready requires background:true",
        ),
        (
            json!({ "command": "ls", "cwd": ".." }),
            "cwd must resolve inside the project",
        ),
    ] {
        assert_eq!(refusal(&f, args.clone()).await, message, "{args}");
    }
    let bad = json!({ "command": "ls", "ready": "(", "background": true });
    assert!(
        refusal(&f, bad)
            .await
            .starts_with("Invalid regular expression: /(/")
    );
    // Without promotion a timeout is required.
    let timed = fixture(false, true);
    assert_eq!(
        refusal(&timed, json!({ "command": "ls" })).await,
        "Invalid bash arguments"
    );
    assert!(f.shell.started.lock().unwrap().is_empty());
}

async fn run(fixture: &Fixture, call: HostCall) -> (Value, PortResult<ToolOutcome>) {
    let Ok(Prepared::Ready {
        target, dispatch, ..
    }) = fixture.host.prepare(call).await
    else {
        panic!("not ready");
    };
    (target, dispatch.run(false).await)
}

fn result(outcome: PortResult<ToolOutcome>) -> (bool, Value) {
    match outcome.unwrap() {
        ToolOutcome::Completed { result } => (false, result),
        ToolOutcome::Backgrounded { result, .. } => (true, result),
    }
}

#[tokio::test]
async fn a_foreground_command_completes_and_binds_its_launch() {
    let f = fixture(false, true);
    let args = json!({ "command": "echo out", "timeout": 5 });
    let (target, outcome) = run(&f, call(&f, "bash", args)).await;
    assert_eq!(
        target.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["shellPath", "cwd", "processLaunch", "projectEnvironment"]
    );
    let (backgrounded, result) = result(outcome);
    assert!(!backgrounded);
    assert_eq!(result["content"], "out\nexit 0");
    assert_eq!(result["details"]["status"], "completed");
    assert_eq!(
        *f.shell.started.lock().unwrap(),
        [("echo out".to_owned(), Some(Duration::from_secs(5)))]
    );
}

#[tokio::test]
async fn a_slow_command_moves_to_the_background_and_stop_cancels_it() {
    let f = fixture(true, false);
    let (_, outcome) = run(&f, call(&f, "bash", json!({ "command": "sleep 9" }))).await;
    let (backgrounded, result) = result(outcome);
    assert!(backgrounded);
    assert_eq!(result["content"], "out\nrunning");

    let f = fixture(false, false);
    let call = call(&f, "bash", json!({ "command": "sleep 9", "timeout": 60 }));
    let cancel = call.cancel.clone();
    let Ok(Prepared::Ready { dispatch, .. }) = f.host.prepare(call).await else {
        panic!("not ready");
    };
    let running = tokio::spawn(dispatch.run(false));
    tokio::time::sleep(Duration::from_millis(20)).await;
    cancel.cancel();
    let error = running.await.unwrap().err().unwrap();
    assert!(error.cancelled);
    assert!(f.shell.stopped.is_cancelled());
}

#[tokio::test]
async fn a_background_command_reports_readiness() {
    let f = fixture(true, false);
    let args = json!({ "command": "serve", "background": true, "ready": "http://localhost:1" });
    let (_, outcome) = run(&f, call(&f, "bash", args)).await;
    let (backgrounded, result) = result(outcome);
    assert!(backgrounded);
    assert_eq!(result["content"], "Ready: http://localhost:1");
}

#[tokio::test]
async fn other_local_tools_run_and_host_tools_do_not() {
    let f = fixture(true, true);
    let project = f.root.path().join("project");
    std::fs::write(project.join("a.txt"), "hello\n").unwrap();
    let (_, outcome) = run(&f, call(&f, "read", json!({ "path": "a.txt" }))).await;
    assert_eq!(result(outcome).1["content"], "hello");
    let refused = f.host.prepare(call(&f, "ask_user", json!({}))).await;
    assert_eq!(refused.err().unwrap().message, "Tool unavailable: ask_user");
    let python = f
        .host
        .prepare(call(&f, "python_exec", json!({ "code": "1" })));
    assert!(
        python
            .await
            .err()
            .unwrap()
            .message
            .starts_with("python_exec: no usable")
    );
    assert!(f.host.is_replay_safe("read"));
    assert!(!f.host.is_replay_safe("bash"));
}

#[tokio::test]
async fn commands_over_the_limit_wait_except_background_and_user_ones() {
    let f = fixture(false, false);
    let bash = |args: Value| call(&f, "bash", args);
    let started = || f.shell.started.lock().unwrap().len();
    // The caller decides when to wait for the call.
    #[allow(clippy::async_yields_async)]
    let start = async |call: HostCall| {
        let Ok(Prepared::Ready { dispatch, .. }) = f.host.prepare(call).await else {
            panic!("not ready");
        };
        let run = tokio::spawn(dispatch.run(false));
        tokio::time::sleep(Duration::from_millis(50)).await;
        run
    };
    let slow = json!({ "command": "sleep 9", "timeout": 60 });
    let first = bash(slow.clone());
    let stop_first = first.cancel.clone();
    let first = start(first).await;
    assert_eq!(started(), 1);

    let waiting = bash(slow.clone());
    let stop_waiting = waiting.cancel.clone();
    let waiting = start(waiting).await;
    let next = start(bash(slow.clone())).await;
    assert_eq!(started(), 1);
    stop_waiting.cancel();
    assert!(waiting.await.unwrap().err().unwrap().cancelled);

    let background = json!({ "command": "serve", "background": true, "timeout": 60 });
    start(bash(background)).await.await.unwrap().unwrap();
    let mut own = bash(slow);
    own.origin = ToolCallOrigin::User;
    let own = start(own).await;
    assert_eq!(started(), 3);

    stop_first.cancel();
    assert!(first.await.unwrap().is_err());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(started(), 4);
    next.abort();
    own.abort();
}
