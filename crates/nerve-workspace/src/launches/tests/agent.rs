//! The script port over the real definition service and fake processes.

use std::sync::{Mutex, PoisonError};

use nerve_contracts::{LaunchDefinitionFile, Project, ToolCallOrigin};
use nerve_extensions::runtime::ports::{LaunchSelector, LaunchesAgent};
use serde_json::{Map, Value, json};

use super::*;
use crate::launches::{
    DefinitionFiles, FileChange, FileProblem, LaunchAgent, LaunchCaller, LaunchDefinitions,
    LaunchRuns,
};
use crate::ports::{ConversationNotices, OutputFiles, OutputProjection, Projects, TaskNotice};

#[derive(Default)]
struct Catalog(Mutex<Option<LaunchDefinitionFile>>);

impl Catalog {
    fn current(&self) -> LaunchDefinitionFile {
        let file = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        file.clone()
            .unwrap_or_else(crate::launches::definitions::empty_file)
    }
}

#[async_trait::async_trait]
impl DefinitionFiles for Catalog {
    async fn load(&self, _: &str) -> Result<LaunchDefinitionFile, ServiceError> {
        Ok(self.current())
    }
    async fn transact(&self, _: &str, change: FileChange) -> Result<(), ServiceError> {
        let mut file = self.current();
        if change(&mut file)? {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
        }
        Ok(())
    }
    async fn problem(&self, _: &str) -> Result<Option<FileProblem>, ServiceError> {
        Ok(None)
    }
}

struct One(Project);

impl Projects for One {
    fn get(&self, id: &str) -> Option<Project> {
        (id == self.0.id).then(|| self.0.clone())
    }
    fn list(&self) -> Vec<Project> {
        vec![self.0.clone()]
    }
}

#[derive(Default)]
struct Told(Mutex<Vec<(String, TaskNotice)>>);

#[async_trait::async_trait]
impl ConversationNotices for Told {
    async fn enqueue_task_result(
        &self,
        conversation_id: &str,
        notice: TaskNotice,
    ) -> Result<(), ServiceError> {
        let mut told = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        told.push((conversation_id.to_owned(), notice));
        Ok(())
    }
}

struct Tail;

#[async_trait::async_trait]
impl OutputProjection for Tail {
    async fn project_output(
        &self,
        _: &OutputFiles,
        status: &str,
        _: Option<i64>,
    ) -> Result<String, ServiceError> {
        Ok(format!("output of a {status} run"))
    }
    async fn project_output_page(
        &self,
        _: &OutputFiles,
        _: &str,
        _: Option<u64>,
        _: Option<u64>,
    ) -> Result<String, ServiceError> {
        Ok("page".to_owned())
    }
}

struct Port {
    agent: LaunchAgent,
    told: Arc<Told>,
    fake: Fixture,
}

struct Broken;

#[async_trait::async_trait]
impl DefinitionFiles for Broken {
    async fn load(&self, _: &str) -> Result<LaunchDefinitionFile, ServiceError> {
        Ok(crate::launches::definitions::empty_file())
    }
    async fn transact(&self, _: &str, _: FileChange) -> Result<(), ServiceError> {
        Ok(())
    }
    async fn problem(&self, _: &str) -> Result<Option<FileProblem>, ServiceError> {
        Ok(Some(FileProblem {
            path: "definitions.json".to_owned(),
            reason: "bad JSON".to_owned(),
        }))
    }
}

fn port() -> Port {
    port_over(Arc::new(Catalog::default()))
}

fn port_over(files: Arc<dyn DefinitionFiles>) -> Port {
    let fake = fixture();
    let project: Project = serde_json::from_value(json!({
        "id": "proj_one", "name": "one", "directory": fake.root.path(),
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
    }))
    .expect("project");
    let definitions =
        LaunchDefinitions::new(files, Arc::new(One(project.clone())), fake.notices.clone());
    let told = Arc::new(Told::default());
    let agent = LaunchAgent {
        definitions: Arc::new(definitions),
        project,
        runs: LaunchRuns::new(fake.service.clone(), told.clone(), Arc::new(Tail)),
        caller: LaunchCaller {
            conversation_id: "conv_1".to_owned(),
            origin: ToolCallOrigin::Model,
        },
        // The processes are fake: any program that exists will do.
        shell_path: Some(
            std::env::current_exe()
                .expect("this test")
                .to_string_lossy()
                .into_owned(),
        ),
    };
    Port { agent, told, fake }
}

fn map(value: Value) -> Map<String, Value> {
    value.as_object().cloned().expect("object")
}

fn named(name: &str) -> LaunchSelector {
    LaunchSelector {
        name: Some(name.to_owned()),
        run_id: None,
    }
}

#[tokio::test]
async fn edits_the_catalog_by_the_names_the_user_sees() {
    let port = port();
    let agent = &port.agent;
    agent
        .create_folder(map(json!({ "label": "Servers" })))
        .await
        .expect("folder");
    let created = agent
        .create(map(json!({
            "label": "Web", "command": "serve", "port": 3000, "runPolicy": "single",
            "folder": "Servers"
        })))
        .await
        .expect("definition");
    assert_eq!(created["name"], "Web");
    let updated = agent
        .update("Web", map(json!({ "port": null, "command": "serve -v" })))
        .await
        .expect("update");
    assert_eq!(updated["command"], "serve -v");
    assert!(updated.get("port").is_none());
    let listed = agent.list().await.expect("list");
    assert_eq!(
        listed["definitions"][0]["folder"],
        listed["folders"][0]["id"]
    );

    let missing = agent.remove("Wbe").await.unwrap_err();
    assert_eq!(
        missing.code,
        nerve_extensions::quick::HostErrorCode::BadRequest
    );
    assert_eq!(
        missing.message,
        "No launch is named \"Wbe\". Names: \"Web\"."
    );
    let folder = agent.remove("Servers").await.unwrap_err();
    assert!(folder.message.contains("is a folder"), "{}", folder.message);
    let invalid = agent
        .create(map(json!({ "command": "x", "runPolicy": "often" })))
        .await
        .unwrap_err();
    assert!(
        invalid
            .message
            .starts_with("Invalid launch definition: runPolicy:")
    );
    agent.remove("Web").await.expect("remove");
}

#[tokio::test]
async fn a_run_the_model_started_reports_its_own_exit_but_a_stopped_one_does_not() {
    let port = port();
    let agent = &port.agent;
    agent
        .create(map(
            json!({ "label": "Job", "command": "make", "runPolicy": "single" }),
        ))
        .await
        .expect("definition");
    let prepared = agent
        .prepare_start(named("Job"), false)
        .await
        .expect("prepare");
    assert_eq!(prepared.process, Some(("make".to_owned(), None)));
    let started = prepared.start.await.expect("start");
    assert_eq!(started["outcome"], "started");
    let id = started["runId"].as_str().expect("run id").to_owned();
    let logs = agent.logs(named("Job"), None, None).await.expect("logs");
    assert_eq!(logs["output"], "page");

    port.fake.process(0).end(Some(2));
    ended(&port.fake.service, &id).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while port.told.0.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("notice");
    {
        let told = port.told.0.lock().unwrap();
        assert_eq!(told[0].0, "conv_1");
        assert_eq!(
            told[0].1.text,
            format!(
                "Launch \"Job\" (run {id}, command \"make\") exited: failed\noutput of a failed run"
            )
        );
    }

    let again = agent
        .prepare_start(named("Job"), false)
        .await
        .expect("prepare");
    again.start.await.expect("start");
    let stop = agent.prepare_stop(named("Job")).await.expect("stop");
    assert!(stop.target.starts_with("launches:launch/launchdef_"));
    assert_eq!(stop.stop.await.expect("stopped")["stopped"], true);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(port.told.0.lock().unwrap().len(), 1);
}

fn run(id: &str) -> LaunchSelector {
    LaunchSelector {
        name: None,
        run_id: Some(id.to_owned()),
    }
}

async fn single(port: &Port, label: &str, command: &str) {
    let definition = json!({ "label": label, "command": command, "runPolicy": "single" });
    port.agent
        .create(map(definition))
        .await
        .expect("definition");
}

async fn start(port: &Port, name: &str, restart: bool) -> Value {
    let prepared = port.agent.prepare_start(named(name), restart).await;
    prepared.expect("prepare").start.await.expect("start")
}

async fn standalone(port: &Port, command: &str, name: &str) -> String {
    let launch = LaunchInput {
        project_id: Some("proj_one".to_owned()),
        display_name: Some(name.to_owned()),
        ..input(command)
    };
    port.fake.start(launch).await.id
}

#[tokio::test]
async fn an_unreadable_catalog_refuses_changes_with_the_fix() {
    let port = port_over(Arc::new(Broken));
    let refused = port
        .agent
        .create(map(json!({ "command": "x" })))
        .await
        .unwrap_err();
    assert!(
        refused.message.contains("changes are refused"),
        "{}",
        refused.message
    );
    let Err(unknown) = port.agent.prepare_start(named("Web"), false).await else {
        panic!("nothing is named Web");
    };
    assert!(
        unknown.message.contains("cannot be read"),
        "{}",
        unknown.message
    );
}

#[tokio::test]
async fn a_single_running_launch_is_reused_until_a_restart_takes_the_new_command() {
    let port = port();
    single(&port, "Web", "serve").await;
    let first = start(&port, "Web", false).await;
    let again = start(&port, "Web", false).await;
    assert_eq!(again["outcome"], "already_running");
    assert_eq!(again["runId"], first["runId"]);

    port.agent
        .update("Web", map(json!({ "command": "serve -v" })))
        .await
        .expect("update");
    let restarted = start(&port, "Web", true).await;
    assert_eq!(restarted["outcome"], "started");
    assert_ne!(restarted["runId"], first["runId"]);
    assert!(!port.fake.process(0).signals().is_empty());
    let spawned = port.fake.system.spawned.lock().expect("spawned");
    assert_eq!(spawned.len(), 2);
    assert!(spawned[1].0.command.ends_with("serve -v"));
}

#[tokio::test]
async fn a_run_id_belongs_to_its_launch_and_output_needs_a_run() {
    let port = port();
    single(&port, "Web", "serve").await;
    let Err(never) = port.agent.logs(named("Web"), None, None).await else {
        panic!("Web never ran");
    };
    assert!(
        never.message.contains("has not run yet"),
        "{}",
        never.message
    );
    let other = standalone(&port, "other", "Ad hoc").await;
    let mut selector = run(&other);
    selector.name = Some("Web".to_owned());
    let foreign = port.agent.logs(selector, None, None).await.unwrap_err();
    assert!(
        foreign.message.contains("not a run of \"Web\""),
        "{}",
        foreign.message
    );
    let missing = port
        .agent
        .logs(run("launch_missing"), None, None)
        .await
        .unwrap_err();
    assert!(
        missing.message.contains("no run \"launch_missing\""),
        "{}",
        missing.message
    );

    let id = standalone(&port, "count", "Count").await;
    port.fake.process(1).print("one\ntwo\n").await;
    port.fake.process(1).end(Some(0));
    ended(&port.fake.service, &id).await;
    let (read, text) = port.agent.read_output(&id).await.expect("output");
    // The combined log marks each block with its stream.
    assert_eq!(text, "[stdout]\none\ntwo\n");
    assert_eq!(read["name"], "Count");
}

#[tokio::test]
async fn runs_of_no_definition_sharing_a_name_need_a_run_id() {
    let port = port();
    let first = standalone(&port, "a", "Ad hoc").await;
    let second = standalone(&port, "b", "Ad hoc").await;
    let Err(several) = port.agent.prepare_stop(named("Ad hoc")).await else {
        panic!("two runs share the name");
    };
    assert!(several.message.contains(&first), "{}", several.message);
    assert!(several.message.contains(&second), "{}", several.message);
    let stop = port.agent.prepare_stop(run(&second)).await.expect("stop");
    assert_eq!(stop.target, format!("launches:run/{second}"));
}

#[tokio::test]
async fn a_shared_name_is_not_settled_and_a_label_like_an_id_still_names() {
    let port = port();
    single(&port, "Web", "one").await;
    single(&port, "Web", "two").await;
    standalone(&port, "other", "Web").await;
    let Err(shared) = port.agent.prepare_start(named("Web"), false).await else {
        panic!("two definitions are named Web");
    };
    assert!(
        shared.message.starts_with("2 entries are named \"Web\""),
        "{}",
        shared.message
    );

    single(&port, "launchdef_web", "three").await;
    let started = start(&port, "launchdef_web", false).await;
    assert_eq!(started["outcome"], "started");
}

#[tokio::test]
async fn without_a_usable_shell_nothing_starts() {
    let mut port = port();
    port.agent.shell_path = None;
    single(&port, "Web", "serve").await;
    let Err(refused) = port.agent.prepare_start(named("Web"), false).await else {
        panic!("there is no shell");
    };
    assert!(refused.message.starts_with("No usable shell is configured"));
    assert!(port.fake.system.spawned.lock().expect("spawned").is_empty());
}

#[tokio::test]
async fn a_definition_is_only_made_from_a_launch_of_its_own_project() {
    let port = port();
    let foreign = port
        .fake
        .start(LaunchInput {
            project_id: Some("proj_other".to_owned()),
            ..input("serve")
        })
        .await;
    let definitions = &port.agent.definitions;
    let revision = definitions
        .catalog("proj_one")
        .await
        .expect("catalog")
        .revision;
    let request = serde_json::from_value(json!({
        "command": "serve", "runPolicy": "single", "sourceLaunchId": foreign.id,
    }))
    .expect("request");
    definitions
        .create_from_launch(&port.fake.service, "proj_one", request, &revision)
        .await
        .expect_err("foreign source");
    let catalog = definitions.catalog("proj_one").await.expect("catalog");
    assert!(catalog.definitions.is_empty());
}

fn foreign_listener(port: u16) -> nerve_process::process::TcpListenerInfo {
    nerve_process::process::TcpListenerInfo {
        protocol: "tcp",
        address: "127.0.0.1".to_owned(),
        port,
        pid: 42,
        process_group_id: None,
        identity: "foreign".to_owned(),
        process_name: Some("node".to_owned()),
    }
}

async fn served(port: &Port) {
    let definition = json!({
        "label": "Web", "command": "serve", "port": 3000, "runPolicy": "single",
    });
    port.agent
        .create(map(definition))
        .await
        .expect("definition");
}

#[tokio::test]
async fn a_port_held_by_others_starts_nothing() {
    let port = port();
    served(&port).await;
    *port.fake.system.listeners.lock().expect("listeners") = vec![foreign_listener(3000)];
    let prepared = port.agent.prepare_start(named("Web"), false).await;
    let refused = prepared.expect("prepare").start.await.unwrap_err();
    assert!(
        refused
            .message
            .contains("port 3000 is in use by PID 42 (node). Do not stop foreign processes"),
        "{}",
        refused.message
    );
    assert!(port.fake.system.spawned.lock().expect("spawned").is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_configured_port_is_awaited_for_a_bounded_time() {
    let port = port();
    served(&port).await;
    let before = tokio::time::Instant::now();
    let started = start(&port, "Web", false).await;
    assert_eq!(started["listening"], false);
    assert!(before.elapsed() <= Duration::from_secs(31));
}

/// Loses the source launch while its definition is being written; with `intervene`,
/// someone else changes the catalog before the undo.
struct Racing {
    files: Catalog,
    launches: Launches,
    source: String,
    intervene: bool,
    writes: std::sync::atomic::AtomicUsize,
}

#[async_trait::async_trait]
impl DefinitionFiles for Racing {
    async fn load(&self, id: &str) -> Result<LaunchDefinitionFile, ServiceError> {
        self.files.load(id).await
    }
    async fn transact(&self, id: &str, change: FileChange) -> Result<(), ServiceError> {
        let write = self
            .writes
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if write == 0 {
            self.launches.delete(&self.source).await?;
        } else if write == 1 && self.intervene {
            let other: FileChange = Box::new(|file| {
                let mut other = file.definitions[0].clone();
                other.id = "launchdef_other".to_owned();
                other.order = 1;
                file.definitions.push(other);
                Ok(true)
            });
            self.files.transact(id, other).await?;
        }
        self.files.transact(id, change).await
    }
    async fn problem(&self, id: &str) -> Result<Option<FileProblem>, ServiceError> {
        self.files.problem(id).await
    }
}

/// The definitions left when the source vanishes during `create_from_launch`.
async fn left_after_a_lost_source(intervene: bool) -> usize {
    let fake = fixture();
    let source = fake
        .start(LaunchInput {
            project_id: Some("proj_one".to_owned()),
            ..input("serve")
        })
        .await
        .id;
    fake.process(0).end(Some(0));
    ended(&fake.service, &source).await;
    let project: Project = serde_json::from_value(json!({
        "id": "proj_one", "name": "one", "directory": fake.root.path(),
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
    }))
    .expect("project");
    let definitions = LaunchDefinitions::new(
        Arc::new(Racing {
            files: Catalog::default(),
            launches: fake.service.clone(),
            source: source.clone(),
            intervene,
            writes: Default::default(),
        }),
        Arc::new(One(project)),
        fake.notices.clone(),
    );
    let revision = definitions
        .catalog("proj_one")
        .await
        .expect("catalog")
        .revision;
    let request = serde_json::from_value(json!({
        "command": "serve", "runPolicy": "single", "sourceLaunchId": source,
    }))
    .expect("request");
    definitions
        .create_from_launch(&fake.service, "proj_one", request, &revision)
        .await
        .expect_err("the source is gone");
    let catalog = definitions.catalog("proj_one").await.expect("catalog");
    catalog.definitions.len()
}

#[tokio::test]
async fn a_definition_that_cannot_be_linked_is_removed_again() {
    assert_eq!(left_after_a_lost_source(false).await, 0);
}

#[tokio::test]
async fn the_undo_never_overwrites_a_later_catalog_change() {
    assert_eq!(left_after_a_lost_source(true).await, 2);
}
