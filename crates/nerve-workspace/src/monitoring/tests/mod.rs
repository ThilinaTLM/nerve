use std::sync::Mutex as StdMutex;

use async_trait::async_trait;

use super::*;

#[derive(Default)]
struct Fake {
    log: StdMutex<Vec<String>>,
    scopes: StdMutex<Vec<ScopeSpec>>,
    refuse_trees: bool,
    notices: StdMutex<Option<mpsc::UnboundedSender<ChangeNotice>>>,
    events: StdMutex<Vec<String>>,
}

impl Fake {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.log.lock().expect("log"))
    }
    fn last_paths(&self) -> Vec<PathBuf> {
        self.scopes
            .lock()
            .expect("scopes")
            .last()
            .expect("scope")
            .paths
            .clone()
    }
    fn event(&self, event: String) {
        self.events.lock().expect("events").push(event);
    }
}

fn label(id: &str) -> String {
    id.replace("[\"", "")
        .replace("\"]", "")
        .replace("\",\"", "/")
}

#[async_trait]
impl ChangeSource for Fake {
    async fn sync(&self, spec: ScopeSpec) -> Result<ScopeState, String> {
        let tree = matches!(spec.kind, ScopeKind::Tree { .. });
        if tree && self.refuse_trees {
            return Err("no trees".into());
        }
        let watched = if tree { 1234 } else { spec.paths.len() };
        self.log
            .lock()
            .expect("log")
            .push(format!("sync {}", label(&spec.id)));
        self.scopes.lock().expect("scopes").push(spec);
        Ok(ScopeState {
            generation: 0,
            watched_paths: watched,
            degraded: false,
        })
    }
    async fn request_refresh(&self, id: String) -> Result<u64, String> {
        self.log.lock().expect("log").push(format!("refresh {id}"));
        Ok(7)
    }
    async fn remove(&self, id: String) -> Result<(), String> {
        self.log
            .lock()
            .expect("log")
            .push(format!("remove {}", label(&id)));
        Ok(())
    }
    async fn diagnostics(&self) -> MonitorDiagnostics {
        MonitorDiagnostics::default()
    }
    async fn close(&self) {
        self.log.lock().expect("log").push("close".into());
    }
}

impl Notices for Fake {
    fn publish(&self, kind: &str, data: serde_json::Value) {
        self.event(format!("{kind} {data}"));
    }
    fn publish_ephemeral(&self, _: &str, _: serde_json::Value) {}
}

impl MonitorObserver for Fake {
    fn project_paths_changed(&self, project_id: &str, paths: Option<&[String]>) {
        self.event(format!("paths {project_id} {paths:?}"));
    }
    fn remote_refs_changed(&self, project_id: &str, repo: &str, branches: &[String]) {
        self.event(format!("refs {project_id} {repo} {branches:?}"));
    }
    fn repository_notice(&self, project_id: &str, repo: &str, uncertain: bool, worktrees: bool) {
        self.event(format!("repo {project_id} {repo} {uncertain} {worktrees}"));
    }
}

fn monitor(refuse_trees: bool) -> (WorkspaceMonitor, Arc<Fake>) {
    let fake = Arc::new(Fake {
        refuse_trees,
        ..Fake::default()
    });
    let source = fake.clone();
    let factory: SourceFactory = Box::new(move || {
        let (sender, receiver) = mpsc::unbounded_channel();
        *source.notices.lock().expect("notices") = Some(sender);
        Ok((source.clone() as Arc<dyn ChangeSource>, receiver))
    });
    let monitor = WorkspaceMonitor::new(factory, fake.clone(), fake.clone());
    (monitor, fake)
}

fn tree(names: &[&str]) -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().expect("temp dir");
    for name in names {
        std::fs::create_dir_all(temp.path().join(name)).expect("directory");
    }
    let root = nerve_compat::path::realpath(temp.path()).expect("canonical");
    (temp, root)
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

#[tokio::test]
async fn project_demand_is_united_and_removed_with_the_last_owner() {
    let (_temp, root) = tree(&["a", "b"]);
    let (monitor, fake) = monitor(true);
    let synced = monitor
        .sync_project("one", "p", &root, &strings(&["a", "missing", "./a/"]))
        .await
        .expect("sync");
    assert!(synced.active);
    assert_eq!(synced.watched_directory_count, 2);
    monitor
        .sync_project("two", "p", &root, &strings(&["b"]))
        .await
        .expect("sync");
    assert_eq!(
        fake.last_paths(),
        [root.clone(), root.join("a"), root.join("b")]
    );
    assert!(
        monitor
            .sync_project("two", "p", &root, &strings(&["a/../../x"]))
            .await
            .is_err()
    );
    fake.take();
    monitor.clear_project("one", "p").await.expect("clear");
    assert_eq!(fake.take(), ["sync project:p"]);
    assert_eq!(fake.last_paths(), [root.clone(), root.join("b")]);
    monitor.clear_project("two", "p").await.expect("clear");
    assert_eq!(fake.take(), ["remove project:p"]);
    let refreshed = monitor.request_project_refresh("p").await.expect("refresh");
    assert!(!refreshed.active);
    assert!(fake.take().is_empty());
    monitor.close().await;
    assert_eq!(fake.take(), ["close"]);
    assert!(monitor.request_project_refresh("p").await.is_err());
}

#[tokio::test]
async fn repositories_are_replaced_per_project_and_reference_counted() {
    let (_temp, root) = tree(&["a", "b"]);
    let (monitor, fake) = monitor(false);
    let repos = vec![
        ("a".to_owned(), root.join("a")),
        ("gone".to_owned(), root.join("gone")),
    ];
    let degraded = monitor
        .set_repositories("one", "p", repos.clone())
        .await
        .expect("set");
    assert_eq!(degraded, HashMap::from([("a".to_owned(), false)]));
    monitor
        .set_repositories("two", "p", repos)
        .await
        .expect("set");
    fake.take();
    monitor.release_owner("one").await.expect("release");
    assert_eq!(fake.take(), ["sync git:p/a"]);
    monitor
        .set_repositories("two", "p", vec![("b".to_owned(), root.join("b"))])
        .await
        .expect("set");
    assert_eq!(fake.take(), ["remove git:p/a", "sync git:p/b"]);
    monitor.clear_repositories("two", "p").await.expect("clear");
    assert_eq!(fake.take(), ["remove git:p/b"]);
}

#[tokio::test]
async fn notices_publish_hints_and_feed_changed_paths() {
    let (_temp, root) = tree(&["a"]);
    let (monitor, fake) = monitor(false);
    let synced = monitor
        .sync_project("one", "p", &root, &[])
        .await
        .expect("sync");
    assert_eq!(synced.watched_directory_count, 1234);
    monitor
        .set_repositories("one", "p", vec![("a".to_owned(), root.join("a"))])
        .await
        .expect("set");
    let sender = fake.notices.lock().expect("notices").clone().expect("open");
    let send = |scope: String, cause: &str, paths: &[PathBuf], full: bool| {
        sender
            .send(ChangeNotice {
                scope_id: scope,
                generation: 1,
                causes: vec![cause.to_owned()],
                paths: paths
                    .iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect(),
                full_refresh_required: full,
            })
            .expect("send");
    };
    let project = project_scope("p");
    send(
        project.clone(),
        "filesystem",
        &[root.join("src/a.ts")],
        false,
    );
    send(project.clone(), "poll", &[], true);
    send(project, "overflow", &[], true);
    let repo = repository_scope("p", "a");
    send(
        repo.clone(),
        "filesystem",
        &[root.join("a/.git/refs/remotes/origin/main")],
        false,
    );
    send(repo, "poll_error", &[], true);
    for _ in 0..500 {
        if fake.events.lock().expect("events").len() >= 8 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    let events = fake.events.lock().expect("events").clone();
    let expected = [
        "paths p Some([\"src/a.ts\"])",
        "filesystem.project.changed {\"directories\":[\"src\"],\"fullRefreshRequired\":false,\"generation\":1,\"projectId\":\"p\"}",
        "filesystem.project.changed {\"directories\":[],\"fullRefreshRequired\":true,\"generation\":1,\"projectId\":\"p\",\"refreshCause\":\"uncertain_poll\"}",
        "paths p None",
        "filesystem.project.changed {\"directories\":[],\"fullRefreshRequired\":true,\"generation\":1,\"projectId\":\"p\"}",
        "refs p a [\"main\"]",
        "repo p a false false",
        "repo p a true false",
    ];
    assert_eq!(events.len(), expected.len(), "{events:#?}");
    for (event, expected) in events.iter().zip(expected) {
        // The order of keys in JSON text depends on serde_json's features.
        match (event.split_once(' '), expected.split_once(' ')) {
            (Some(("filesystem.project.changed", got)), Some((_, want))) => assert_eq!(
                serde_json::from_str::<serde_json::Value>(got).expect("json"),
                serde_json::from_str::<serde_json::Value>(want).expect("json")
            ),
            _ => assert_eq!(event, expected),
        }
    }
}
