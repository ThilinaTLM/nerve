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

fn port() -> Port {
    let fake = fixture();
    let project: Project = serde_json::from_value(json!({
        "id": "proj_one", "name": "one", "directory": fake.root.path(),
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
    }))
    .expect("project");
    let definitions = LaunchDefinitions::new(
        Arc::new(Catalog::default()),
        Arc::new(One(project.clone())),
        fake.notices.clone(),
    );
    let told = Arc::new(Told::default());
    let agent = LaunchAgent {
        definitions: Arc::new(definitions),
        project,
        runs: LaunchRuns::new(fake.service.clone(), told.clone(), Arc::new(Tail)),
        caller: LaunchCaller {
            conversation_id: "conv_1".to_owned(),
            origin: ToolCallOrigin::Model,
        },
        shell_path: Some("/bin/sh".to_owned()),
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
