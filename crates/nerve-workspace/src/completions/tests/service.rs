use nerve_contracts::{
    CompletionKind, CompletionSelectParams, CompletionSelectParamsAction,
    CompletionSourceStateStatus as Status,
};
use nerve_files::search::SearchField;
use tokio::sync::Notify;

use super::*;
use crate::completions::document::blank_item;

/// A source whose documents and behaviour the test changes.
#[derive(Default)]
struct Source {
    id: &'static str,
    conversation: bool,
    remote: bool,
    sensitive: bool,
    paths: Mutex<Vec<String>>,
    fail: Mutex<bool>,
    gate: Mutex<Option<Arc<Notify>>>,
    loads: AtomicUsize,
}

#[async_trait]
impl CompletionProvider for Source {
    fn id(&self) -> &'static str {
        self.id
    }
    fn scope(&self) -> ProviderScope {
        if self.conversation {
            ProviderScope::Conversation
        } else {
            ProviderScope::Project
        }
    }
    fn remote(&self) -> bool {
        self.remote
    }
    fn access_sensitive(&self) -> bool {
        self.sensitive
    }
    fn ttl_ms(&self) -> u64 {
        30_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        let paths = self.paths.lock().unwrap().clone();
        let fail = *self.fail.lock().unwrap();
        let gate = self.gate.lock().unwrap().clone();
        if let Some(gate) = gate {
            gate.notified().await;
        }
        if fail {
            return Err(ServiceError::internal("secret provider detail"));
        }
        let prefix = if self.conversation {
            scope.conversation_id.clone().unwrap_or_default()
        } else {
            String::new()
        };
        Ok(paths
            .into_iter()
            .map(|path| document(&scope.project_id, &format!("{prefix}{path}")))
            .collect::<Vec<_>>()
            .into())
    }
}

fn document(project_id: &str, path: &str) -> Document {
    let kind = CompletionKind::Repository;
    let id = completion_document_id(kind.as_str(), path);
    Document {
        version: id.clone(),
        id,
        kind,
        project_id: project_id.to_owned(),
        conversation_id: None,
        fields: vec![SearchField {
            key: "path".to_owned(),
            text: path.to_owned(),
        }],
        state_boost: 0.0,
        display_fields: vec![(0, 1)],
        detail_fields: Vec::new(),
        item: blank_item(kind, format!("@{path}")),
        set_enabled: None,
    }
}

fn source(id: &'static str, paths: &[&str]) -> Source {
    Source {
        id,
        paths: Mutex::new(paths.iter().map(|p| (*p).to_owned()).collect()),
        ..Source::default()
    }
}

fn labels(result: &nerve_contracts::CompletionSearchResult) -> Vec<String> {
    result.items.iter().map(|i| i.label.clone()).collect()
}

async fn eventually(mut done: impl FnMut() -> bool) {
    for _ in 0..1000 {
        if done() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    panic!("condition not reached");
}

#[tokio::test]
async fn overlays_swap_between_conversations_and_project_sources_are_indexed_once() {
    let tools = Arc::new(source("tools", &["shared.rs"]));
    let overlay = Arc::new(Source {
        conversation: true,
        ..source("skills", &["-note.rs"])
    });
    let f = fixture(vec![tools.clone(), overlay]);
    let a = f.service.search(params("rs", Some("a"))).await.unwrap();
    assert_eq!(labels(&a).len(), 2);
    assert!(labels(&a).contains(&"@a-note.rs".to_owned()));
    let b = f.service.search(params("rs", Some("b"))).await.unwrap();
    assert!(labels(&b).contains(&"@b-note.rs".to_owned()));
    assert!(!labels(&b).contains(&"@a-note.rs".to_owned()));
    assert_eq!(tools.loads.load(Ordering::SeqCst), 1);
    // A third conversation evicts the least recently used one.
    let c = f.service.search(params("note", Some("c"))).await.unwrap();
    assert_eq!(labels(&c), ["@c-note.rs"]);
}

#[tokio::test]
async fn matches_are_projected_onto_labels_and_select_records_usage() {
    let f = fixture(vec![Arc::new(source("tools", &["é🎈/main.rs"]))]);
    let result = f.service.search(params("main", None)).await.unwrap();
    let item = &result.items[0];
    // `@` shifts by one; the emoji is two UTF-16 units.
    assert_eq!(item.match_ranges.as_deref(), Some(&[(5, 9)][..]));
    assert_eq!(result.sources[0].status, Status::Fresh);
    let mut request = CompletionSelectParams {
        project_id: "p".to_owned(),
        conversation_id: None,
        document_id: item.document_id.clone().unwrap(),
        expected_version: "old".to_owned(),
        action: CompletionSelectParamsAction::Select,
    };
    let error = f.service.select(request.clone()).await.unwrap_err();
    assert_eq!(
        (error.status, error.code.as_str()),
        (409, "COMPLETION_VERSION_MISMATCH")
    );
    request.expected_version = item.version.clone().unwrap();
    f.service.select(request.clone()).await.unwrap();
    let usage = std::fs::read_to_string(f.home.path().join("cache/completion-usage.json"));
    assert!(usage.unwrap().contains("é🎈/main.rs"));
    request.action = CompletionSelectParamsAction::Disable;
    assert!(f.service.select(request).await.is_err());
}

#[tokio::test]
async fn remote_sources_never_block_and_announce_their_arrival() {
    let gate = Arc::new(Notify::new());
    let remote = Arc::new(Source {
        remote: true,
        gate: Mutex::new(Some(gate.clone())),
        ..source("pull_requests", &["pr.rs"])
    });
    let f = fixture(vec![remote]);
    let first = f.service.search(params("pr", None)).await.unwrap();
    assert!(first.items.is_empty());
    assert_eq!(first.sources[0].status, Status::Loading);
    gate.notify_one();
    eventually(|| !f.changes.0.lock().unwrap().is_empty()).await;
    assert_eq!(f.changes.0.lock().unwrap()[0]["projectId"], "p");
    let second = f.service.search(params("pr", None)).await.unwrap();
    assert_eq!(labels(&second), ["@pr.rs"]);
}

#[tokio::test]
async fn revoked_access_fails_closed_even_when_the_reload_fails() {
    let skills = Arc::new(Source {
        conversation: true,
        sensitive: true,
        ..source("skills", &["skill"])
    });
    let f = fixture(vec![skills.clone()]);
    let before = f.service.search(params("skill", None)).await.unwrap();
    assert_eq!(before.items.len(), 1);
    *skills.fail.lock().unwrap() = true;
    f.service
        .invalidate(Cause::SettingsChanged { project_id: None });
    let after = f.service.search(params("skill", None)).await.unwrap();
    assert!(after.items.is_empty());
    let state = &after.sources[0];
    assert_eq!(state.status, Status::Unavailable);
    assert_eq!(
        state.reason.as_deref(),
        Some("Skills couldn’t be loaded. Try again.")
    );
}

#[tokio::test]
async fn a_hard_invalidation_supersedes_the_running_load() {
    let gate = Arc::new(Notify::new());
    let tools = Arc::new(source("tools", &["old.rs"]));
    *tools.gate.lock().unwrap() = Some(gate.clone());
    let f = fixture(vec![tools.clone()]);
    let service = f.service.clone();
    let search = tokio::spawn(async move { service.search(params("rs", None)).await });
    eventually(|| tools.loads.load(Ordering::SeqCst) == 1).await;
    *tools.paths.lock().unwrap() = vec!["new.rs".to_owned()];
    f.service.invalidate(Cause::FilesChanged {
        project_id: Some("p".to_owned()),
        uncertain: false,
    });
    *tools.gate.lock().unwrap() = None;
    gate.notify_one();
    assert_eq!(labels(&search.await.unwrap().unwrap()), ["@new.rs"]);
}

#[tokio::test]
async fn uncertain_polls_keep_the_data_and_coalesce_one_follow_up() {
    let gate = Arc::new(Notify::new());
    let tools = Arc::new(source("tools", &["a.rs"]));
    let f = fixture(vec![tools.clone()]);
    f.service.search(params("rs", None)).await.unwrap();
    *tools.gate.lock().unwrap() = Some(gate.clone());
    f.clock.fetch_add(200_000, Ordering::SeqCst);
    let poll = || {
        f.service.invalidate(Cause::FilesChanged {
            project_id: None,
            uncertain: true,
        });
    };
    let stale = f.service.search(params("rs", None)).await.unwrap();
    assert_eq!(stale.sources[0].status, Status::Stale);
    assert_eq!(labels(&stale), ["@a.rs"]);
    poll();
    poll();
    // Nobody waits, so the finished load starts no follow-up.
    gate.notify_one();
    eventually(|| !f.changes.0.lock().unwrap().is_empty()).await;
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert_eq!(tools.loads.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn disposed_projects_and_a_closed_service() {
    let tools = Arc::new(source("tools", &["a.rs"]));
    let f = fixture(vec![tools.clone()]);
    f.service.search(params("a", None)).await.unwrap();
    f.service.dispose_project("p").await;
    f.service.search(params("a", None)).await.unwrap();
    assert_eq!(tools.loads.load(Ordering::SeqCst), 2);
    // Unsafe queries and unknown projects never reach a source.
    assert!(
        f.service
            .search(params("../x", None))
            .await
            .unwrap()
            .sources
            .is_empty()
    );
    assert!(
        f.service
            .search(params("a", Some("foreign")))
            .await
            .is_err()
    );
    let mut unknown = params("a", None);
    unknown.project_id = "missing".to_owned();
    assert!(f.service.search(unknown).await.is_err());
    f.service.close().await;
    assert!(f.service.search(params("a", None)).await.is_err());
}

#[tokio::test]
async fn a_failed_load_names_no_detail_and_the_next_query_recovers() {
    let tools = Arc::new(source("tools", &["main.rs"]));
    *tools.fail.lock().unwrap() = true;
    let f = fixture(vec![tools.clone()]);
    let failed = f.service.search(params("main", None)).await.unwrap();
    assert!(failed.items.is_empty());
    let state = &failed.sources[0];
    assert_eq!(state.status, Status::Unavailable);
    assert!(
        !state
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("secret")
    );

    *tools.fail.lock().unwrap() = false;
    f.clock.fetch_add(31_000, Ordering::SeqCst);
    for _ in 0..1000 {
        let found = f.service.search(params("main", None)).await.unwrap();
        if !found.items.is_empty() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    panic!("the source did not recover");
}
