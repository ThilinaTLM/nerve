use nerve_contracts::{LaunchRuntime, LaunchVisibility};
use nerve_process::process::TcpListenerInfo;

use super::*;

mod agent;
#[cfg(unix)]
use crate::launches::NativeLaunchSystem;
use crate::launches::SpawnedLaunch;
use crate::ports::NoCounters;

#[derive(Default)]
struct Published(Mutex<Vec<(String, Value, bool)>>);

impl Published {
    fn all(&self) -> Vec<(String, Value, bool)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn kinds(&self) -> Vec<String> {
        self.all().into_iter().map(|(kind, ..)| kind).collect()
    }
}

impl Notices for Published {
    fn publish(&self, kind: &str, data: Value) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.push((kind.to_owned(), data, false));
    }

    fn publish_ephemeral(&self, kind: &str, data: Value) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.push((kind.to_owned(), data, true));
    }
}

type Output = mpsc::Sender<(LaunchLogEventStream, Vec<u8>)>;

/// A process the test ends by hand.
struct FakeProcess {
    signals: Mutex<Vec<String>>,
    output: Mutex<Option<Output>>,
    exit: watch::Sender<Option<ProcessExit>>,
    /// Exit as soon as it is signalled.
    obedient: AtomicBool,
}

impl FakeProcess {
    fn end(&self, code: Option<i32>) {
        self.exit.send_replace(Some(ProcessExit {
            exit_code: code,
            signal: None,
        }));
        self.output.lock().expect("output").take();
    }

    async fn print(&self, text: &str) {
        let sender = self.output.lock().expect("output").clone();
        let sender = sender.expect("running");
        sender
            .send((LaunchLogEventStream::Stdout, text.into()))
            .await
            .expect("send");
    }

    fn signals(&self) -> Vec<String> {
        self.signals.lock().expect("signals").clone()
    }
}

impl LaunchProcess for FakeProcess {
    fn terminate(&self, signal: &str) -> Result<(), String> {
        self.signals
            .lock()
            .expect("signals")
            .push(signal.to_owned());
        if self.obedient.load(Ordering::Acquire) {
            self.end(None);
        }
        Ok(())
    }
}

#[derive(Default)]
struct FakeSystem {
    spawned: Mutex<Vec<(SpawnRequest, Arc<FakeProcess>)>>,
    listeners: Mutex<Vec<TcpListenerInfo>>,
    delay: Duration,
}

fn runtime() -> LaunchRuntime {
    serde_json::from_value(json!({
        "version": 2, "platform": "linux", "childPid": 42, "detached": true,
        "shell": true, "containment": "process-group",
        "spawnedAt": "2026-01-01T00:00:00.000Z",
        "identity": { "kind": "linux", "startTimeTicks": 1 },
        "capabilities": { "identity": true, "processTree": true, "listeningPorts": true },
    }))
    .expect("runtime")
}

#[async_trait::async_trait]
impl LaunchSystem for FakeSystem {
    async fn spawn(&self, request: SpawnRequest) -> Result<SpawnedLaunch, ServiceError> {
        tokio::time::sleep(self.delay).await;
        if request.command == "broken" {
            return Err(ServiceError::internal("no shell"));
        }
        let (send, output) = mpsc::channel(8);
        let (exit, exited) = watch::channel(None);
        let process = Arc::new(FakeProcess {
            signals: Mutex::default(),
            output: Mutex::new(Some(send)),
            exit,
            obedient: AtomicBool::new(true),
        });
        let mut spawned = self.spawned.lock().expect("spawned");
        spawned.push((request, process.clone()));
        Ok(SpawnedLaunch {
            runtime: runtime(),
            process,
            output,
            exit: exited,
        })
    }

    fn is_alive(&self, _runtime: &LaunchRuntime) -> Result<bool, String> {
        Ok(true)
    }

    fn listeners(&self, _port: Option<u16>) -> Result<Vec<TcpListenerInfo>, String> {
        Ok(self.listeners.lock().expect("listeners").clone())
    }

    fn terminate_listener(&self, listener: &TcpListenerInfo, _signal: &str) -> Result<(), String> {
        let mut listeners = self.listeners.lock().expect("listeners");
        listeners.retain(|other| other.pid != listener.pid);
        Ok(())
    }
}

struct Fixture {
    root: tempfile::TempDir,
    service: Launches,
    system: Arc<FakeSystem>,
    notices: Arc<Published>,
}

fn service_with(system: Arc<dyn LaunchSystem>) -> (tempfile::TempDir, Launches, Arc<Published>) {
    let root = tempfile::tempdir().expect("temp dir");
    let notices = Arc::new(Published::default());
    let service = Launches::new(LaunchesDependencies {
        system,
        notices: notices.clone(),
        counters: Arc::new(NoCounters),
        log_root: root.path().join("launches"),
    });
    (root, service, notices)
}

fn fixture_with(system: FakeSystem) -> Fixture {
    let system = Arc::new(system);
    let (root, service, notices) = service_with(system.clone());
    Fixture {
        root,
        service,
        system,
        notices,
    }
}

fn fixture() -> Fixture {
    fixture_with(FakeSystem::default())
}

fn input(command: &str) -> LaunchInput {
    LaunchInput {
        cwd: "/workspace".to_owned(),
        command: command.to_owned(),
        ..Default::default()
    }
}

impl Fixture {
    fn process(&self, index: usize) -> Arc<FakeProcess> {
        self.system.spawned.lock().expect("spawned")[index]
            .1
            .clone()
    }

    async fn start(&self, input: LaunchInput) -> LaunchRecord {
        self.service.start(input).await.expect("start")
    }
}

async fn until(service: &Launches, id: &str, done: impl Fn(&LaunchRecord) -> bool) -> LaunchRecord {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Some(record) = service.get(id)
                && done(&record)
            {
                return record;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("state not reached")
}

async fn ended(service: &Launches, id: &str) -> LaunchRecord {
    until(service, id, |record| is_terminal(record.status)).await
}

#[tokio::test]
async fn a_natural_exit_settles_after_the_output_is_stored() {
    let f = fixture();
    let started = f.start(input("run")).await;
    assert_eq!(started.status, LaunchStatus::Running);
    assert_eq!(started.visibility, LaunchVisibility::Background);
    f.process(0).print("last words").await;
    f.process(0).end(Some(0));
    let record = ended(&f.service, &started.id).await;
    assert_eq!(record.status, LaunchStatus::Completed);
    assert_eq!(record.exit_code, Some(Some(0)));
    assert_eq!(record.signal, Some(None));
    let logs = f.service.logs(&record.id, Default::default()).await;
    assert_eq!(logs.expect("logs").events[0].line, "last words");
    let kinds = f.notices.kinds();
    assert_eq!(
        kinds,
        [
            "launch.created",
            "launch.started",
            "launch.output",
            "launch.completed"
        ]
    );
}

#[tokio::test]
async fn a_failed_spawn_leaves_a_failed_launch() {
    let f = fixture();
    let error = f.service.start(input("broken")).await.expect_err("fails");
    assert_eq!(error.message, "no shell");
    let records = f.service.list(None, None);
    assert_eq!(records[0].status, LaunchStatus::Failed);
    assert_eq!(records[0].error.as_deref(), Some("no shell"));
    assert_eq!(f.notices.kinds(), ["launch.created", "launch.failed"]);
    assert!(f.service.start(input("  ")).await.is_err());
}

#[tokio::test]
async fn cancellation_is_terminal_only_after_exit_evidence() {
    let f = fixture();
    let id = f.start(input("run")).await.id;
    f.process(0).obedient.store(false, Ordering::Release);
    let soft = CancelOptions {
        timeout: Some(Duration::from_millis(10)),
        ..Default::default()
    };
    let stopping = f.service.cancel(&id, soft.clone()).await.expect("cancel");
    assert_eq!(stopping.status, LaunchStatus::Stopping);
    assert_eq!(f.process(0).signals(), ["SIGTERM", "SIGKILL"]);
    // A second soft cancel is ignored; a hard one is not.
    f.service.cancel(&id, soft).await.expect("again");
    assert_eq!(f.process(0).signals().len(), 2);
    f.process(0).obedient.store(true, Ordering::Release);
    let hard = CancelOptions {
        signal: Some(LaunchSignal::Sigkill),
        ..Default::default()
    };
    let cancelled = f.service.cancel(&id, hard).await.expect("hard");
    assert_eq!(cancelled.status, LaunchStatus::Cancelled);
    assert_eq!(f.process(0).signals()[2..], ["SIGKILL"]);
    // Repeated exit and cancellation change nothing.
    tokio::time::sleep(Duration::from_millis(20)).await;
    let again = f
        .service
        .cancel(&id, Default::default())
        .await
        .expect("after");
    assert_eq!(again, cancelled);
    let kinds = f.notices.kinds();
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| *kind == "launch.cancelled")
            .count(),
        1
    );
}

#[tokio::test]
async fn the_runtime_timeout_includes_the_startup_delay() {
    let f = fixture_with(FakeSystem {
        delay: Duration::from_millis(1_500),
        ..Default::default()
    });
    let mut request = input("run");
    request.timeout_ms = Some(1_600);
    let started = tokio::time::Instant::now();
    let id = f.start(request).await.id;
    let record = ended(&f.service, &id).await;
    assert!(started.elapsed() < Duration::from_millis(2_900));
    assert_eq!(record.status, LaunchStatus::TimedOut);
    assert_eq!(record.error.as_deref(), Some(RUNTIME_EXCEEDED));
    assert_eq!(f.process(0).signals(), ["SIGTERM"]);
}

#[tokio::test]
async fn readiness_marks_the_launch_without_controlling_it() {
    let f = fixture();
    let mut ready = input("run");
    ready.ready_pattern = Some("LISTENING on \\d+".to_owned());
    let id = f.start(ready).await.id;
    f.process(0).print("listening on 80\n").await;
    let record = until(&f.service, &id, |r| r.status == LaunchStatus::Ready).await;
    assert_eq!(record.readiness.matched.as_deref(), Some("listening on 80"));

    let mut slow = input("run");
    slow.ready_pattern = Some("never".to_owned());
    slow.ready_timeout_ms = Some(20);
    let id = f.start(slow).await.id;
    let record = until(&f.service, &id, |r| {
        r.readiness.outcome == LaunchReadinessOutcome::Timeout
    })
    .await;
    assert_eq!(record.status, LaunchStatus::Running);

    let mut broken = input("run");
    broken.ready_pattern = Some("(".to_owned());
    let id = f.start(broken).await.id;
    until(&f.service, &id, |r| {
        r.readiness.outcome == LaunchReadinessOutcome::Unavailable
    })
    .await;
    let failed = f.notices.all();
    let reasons = failed
        .iter()
        .filter(|(kind, ..)| kind == "launch.readiness_failed");
    assert_eq!(
        reasons
            .filter(|(_, data, _)| data["reason"].is_string())
            .count(),
        1
    );
}

#[tokio::test]
async fn large_output_is_framed_in_ephemeral_notices() {
    let f = fixture();
    let id = f.start(input("run")).await.id;
    let text = "é".repeat(10_000);
    f.process(0).print(&text).await;
    f.process(0).end(Some(1));
    assert_eq!(ended(&f.service, &id).await.status, LaunchStatus::Failed);
    let chunks: Vec<_> = f
        .notices
        .all()
        .into_iter()
        .filter(|(kind, ..)| kind == "launch.output")
        .map(|(_, data, ephemeral)| {
            assert!(ephemeral);
            data["text"].as_str().expect("text").to_owned()
        })
        .collect();
    assert!(
        chunks
            .iter()
            .all(|chunk| chunk.len() <= OUTPUT_NOTICE_BYTES)
    );
    assert_eq!(chunks.concat(), text);
}

#[tokio::test]
async fn delete_and_prune_remove_ended_launches_and_their_logs() {
    let f = fixture();
    let mut timed = input("run");
    timed.timeout_ms = Some(60_000);
    let id = f.start(timed).await.id;
    assert!(f.service.delete(&id).await.is_err());
    f.process(0).end(Some(0));
    ended(&f.service, &id).await;
    let bundle = f.root.path().join("launches").join(&id);
    assert!(bundle.exists());
    assert_eq!(
        f.service.prune().await.expect("prune"),
        std::slice::from_ref(&id)
    );
    assert!(!bundle.exists());
    assert!(f.service.get(&id).is_none());
    assert_eq!(
        f.notices.kinds().last().map(String::as_str),
        Some("launch.removed")
    );
}

#[tokio::test]
async fn restarts_keep_identity_but_not_an_environment() {
    let f = fixture();
    let mut request = input("original");
    request.project_id = Some("proj_copy".to_owned());
    request.definition_id = Some("launchdef_copied".to_owned());
    request.cwd = "/external".to_owned();
    let first = f.start(request).await;
    let second = f.service.restart(&first.id).await.expect("restart");
    assert_eq!(
        f.service.require(&first.id).expect("first").status,
        LaunchStatus::Cancelled
    );
    assert_eq!(second.project_id.as_deref(), Some("proj_copy"));
    assert_eq!(second.definition_id.as_deref(), Some("launchdef_copied"));
    assert_eq!(
        (second.cwd.as_str(), second.command.as_str()),
        ("/external", "original")
    );
    assert_eq!(second.restarted_from_launch_id.as_ref(), Some(&first.id));
    assert_eq!(second.restart_root_launch_id.as_ref(), Some(&first.id));
    assert_eq!(second.restart_generation, Some(1));

    f.service
        .associate_definition(&second.id, "launchdef_new")
        .expect("associate");
    for record in f.service.list(Some("proj_copy"), None) {
        assert_eq!(record.definition_id.as_deref(), Some("launchdef_new"));
    }

    let mut with_env = input("env");
    with_env.env = Some(BTreeMap::from([("TOKEN".to_owned(), "secret".to_owned())]));
    let record = f.start(with_env).await;
    let info = record.env_info.as_ref().expect("info");
    assert_eq!(
        (info.keys.as_slice(), info.persisted),
        (["TOKEN".to_owned()].as_slice(), false)
    );
    let error = f.service.restart(&record.id).await.expect_err("no env");
    assert_eq!(error.message, ENV_NOT_PERSISTED);
}

#[tokio::test]
async fn shutdown_kills_what_runs_and_rejects_new_starts() {
    let f = fixture();
    let id = f.start(input("run")).await.id;
    f.service.shutdown().await;
    assert_eq!(f.process(0).signals(), ["SIGKILL"]);
    assert_eq!(
        f.service.require(&id).expect("record").status,
        LaunchStatus::Cancelled
    );
    assert!(f.service.start(input("run")).await.is_err());
}

fn listener(pid: u32) -> TcpListenerInfo {
    TcpListenerInfo {
        protocol: "tcp",
        address: "127.0.0.1".to_owned(),
        port: 3000,
        pid,
        process_group_id: None,
        identity: format!("linux:{pid}"),
        process_name: Some("node".to_owned()),
    }
}

fn definition(project: &str) -> LaunchInput {
    LaunchInput {
        definition_id: Some("launchdef_dev".to_owned()),
        project_id: Some(project.to_owned()),
        ..input("run")
    }
}

#[tokio::test]
async fn a_definition_takes_over_a_port_only_with_approval() {
    let f = fixture();
    *f.system.listeners.lock().expect("listeners") = vec![listener(7)];
    let single = LaunchDefinitionRunPolicy::Single;
    let outcome = f
        .service
        .launch_definition(definition("proj_a"), single, Some(3000), None)
        .await
        .expect("launch");
    let LaunchOutcome::PortConflict(conflict) = outcome else {
        panic!("expected a conflict");
    };
    assert_eq!(conflict.port, 3000);
    assert!(f.service.list(None, None).is_empty());

    // Approving another process changes nothing.
    let other = vec![LaunchPortConflictListener {
        pid: 8,
        ..conflict.listeners[0].clone()
    }];
    let outcome = f
        .service
        .launch_definition(definition("proj_a"), single, Some(3000), Some(other))
        .await
        .expect("launch");
    assert!(matches!(outcome, LaunchOutcome::PortConflict(_)));

    let approved = Some(conflict.listeners);
    let outcome = f
        .service
        .launch_definition(definition("proj_a"), single, Some(3000), approved)
        .await
        .expect("launch");
    assert!(matches!(outcome, LaunchOutcome::Started(_)));
}

#[tokio::test]
async fn single_definitions_are_focused_per_project() {
    let f = fixture_with(FakeSystem {
        delay: Duration::from_millis(50),
        ..Default::default()
    });
    let single = LaunchDefinitionRunPolicy::Single;
    let start = |project: &str| {
        f.service
            .launch_definition(definition(project), single, None, None)
    };
    let (one, two, copy) = tokio::join!(start("proj_a"), start("proj_a"), start("proj_b"));
    assert!(matches!(one.expect("one"), LaunchOutcome::Started(_)));
    assert!(matches!(
        two.expect("two"),
        LaunchOutcome::FocusedExisting(_)
    ));
    assert!(matches!(copy.expect("copy"), LaunchOutcome::Started(_)));
    assert_eq!(f.service.list(None, None).len(), 2);
    let again = start("proj_a").await.expect("again");
    assert!(matches!(again, LaunchOutcome::FocusedExisting(_)));
}

#[tokio::test]
async fn startup_reconciliation_keeps_the_bundles_of_this_daemon() {
    let f = fixture();
    let orphan = f.root.path().join("launches/launch_orphan");
    std::fs::create_dir_all(&orphan).expect("orphan");
    let id = f.start(input("run")).await.id;
    f.service.reconcile_logs().await;
    assert!(!orphan.exists());
    assert!(f.root.path().join("launches").join(id).exists());
}

#[test]
fn resolves_working_directories_of_both_path_flavours() {
    let resolve = |input: &str, base: Option<&str>| {
        resolve_launch_working_directory(input, base).map_err(|error| error.message)
    };
    for (input, base, expected) in [
        ("/workspace/a/..", None, "/workspace"),
        (
            "apps/web/..",
            Some("/workspace/project"),
            "/workspace/project/apps",
        ),
        ("../shared", Some("/workspace/project"), "/workspace/shared"),
        ("C:\\workspace\\project\\..", None, "C:\\workspace"),
        (
            "apps\\web\\..",
            Some("C:\\workspace\\project"),
            "C:\\workspace\\project\\apps",
        ),
        (
            "\\\\server\\share\\project",
            None,
            "\\\\server\\share\\project",
        ),
    ] {
        assert_eq!(resolve(input, base).as_deref(), Ok(expected), "{input}");
    }
    let error = resolve("workspace/project", None).expect_err("relative");
    assert!(error.contains("absolute path"));
    let error = resolve("workspace/project", Some("relative/base")).expect_err("base");
    assert!(error.contains("base must be an absolute path"));
}

#[cfg(unix)]
#[tokio::test]
async fn runs_and_stops_real_processes() {
    let shell = Arc::new(|| Some("/bin/sh".to_owned()));
    let (root, service, _notices) = service_with(Arc::new(NativeLaunchSystem::new(shell)));
    let command = |command: &str| LaunchInput {
        cwd: root.path().to_string_lossy().into_owned(),
        ..input(command)
    };
    let done = service
        .start(command("printf 'out\\n'; printf 'err\\n' >&2; exit 3"))
        .await
        .expect("start");
    let done = ended(&service, &done.id).await;
    assert_eq!(done.status, LaunchStatus::Failed);
    assert_eq!(done.exit_code, Some(Some(3)));
    let logs = service
        .logs(&done.id, Default::default())
        .await
        .expect("logs");
    let mut lines: Vec<_> = logs
        .events
        .iter()
        .map(|event| event.line.as_str())
        .collect();
    lines.sort_unstable();
    assert_eq!(lines, ["err", "out"]);

    // A shell that left a server behind is still running until it is cancelled.
    let left = service
        .start(command("sleep 30 & echo started"))
        .await
        .expect("start");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        service.require(&left.id).expect("left").status,
        LaunchStatus::Running
    );
    let cancelled = service
        .cancel(&left.id, Default::default())
        .await
        .expect("cancel");
    assert_eq!(cancelled.status, LaunchStatus::Cancelled);

    let sleeping = service.start(command("sleep 30")).await.expect("start");
    let cancelled = service
        .cancel(&sleeping.id, Default::default())
        .await
        .expect("cancel");
    assert_eq!(cancelled.status, LaunchStatus::Cancelled);
    service.shutdown().await;
}
