use nerve_contracts::{CompletionItem, CompletionKind};

use super::*;
use crate::completions::context::CompletionContextReader;
use crate::completions::document::blank_item;
use crate::completions::is_unsafe_query;
use crate::completions::ranking::{rank_groups, usage_id};
use crate::completions::source_state::{public_state, remote_failure};
use crate::completions::usage::UsageStore;

fn item(kind: CompletionKind, label: &str, score: f64) -> CompletionItem {
    let mut item = blank_item(kind, label.to_owned());
    item.info = Some(label.to_owned());
    item.sort_score = Some(score);
    item
}

#[test]
fn intent_prefixes_and_unsafe_queries() {
    assert_eq!(
        parse_completion_intent("  @@PR:12 "),
        ("12".to_owned(), Some(&[CompletionKind::PullRequest][..]))
    );
    assert_eq!(parse_completion_intent("x:y"), ("x:y".to_owned(), None));
    for unsafe_query in ["/etc", "C:/x", "a/../b", "\\\\host"] {
        assert!(is_unsafe_query(unsafe_query), "{unsafe_query}");
    }
    assert!(!is_unsafe_query("src/..hidden"));
    assert_eq!(completion_document_id("file", "a\"b"), r#"["file","a\"b"]"#);
    assert!(completion_document_id("file", &"x".repeat(200)).contains("sha256"));
}

#[test]
fn ranking_boosts_context_and_caps_groups() {
    let candidates = vec![
        item(CompletionKind::File, "a", 10.0),
        item(CompletionKind::File, "b", 10.0),
        item(CompletionKind::File, "c", 10.0),
        item(CompletionKind::File, "edited", 1.0),
        item(CompletionKind::Tool, "tool", 1.0),
    ];
    let context = CompletionContext {
        edited_paths: vec!["edited".to_owned()],
        ..CompletionContext::default()
    };
    let (items, groups) = rank_groups(candidates, &context, &HashMap::new(), "q", false, 21);
    let labels: Vec<_> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["edited", "a", "b", "tool"]);
    assert_eq!(groups[0].more, 1);
    assert_eq!(items[0].sort_score, Some(1.0 + 1280.0 + 320.0));
}

#[test]
fn empty_queries_sort_by_usage_and_unavailable_items_come_last() {
    let mut blocked = item(CompletionKind::Skill, "blocked", 1.0);
    blocked.available = Some(false);
    let usage = HashMap::from([
        (usage_id("tool", "used"), 2.0),
        (usage_id("skill", "blocked"), 90.0),
    ]);
    let candidates = vec![
        blocked,
        item(CompletionKind::File, "file", 5000.0),
        item(CompletionKind::Tool, "used", 1.0),
    ];
    let (items, _) = rank_groups(
        candidates,
        &CompletionContext::default(),
        &usage,
        "",
        false,
        21,
    );
    let labels: Vec<_> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["used", "file", "blocked"]);
}

#[tokio::test]
async fn usage_is_persisted_decayed_and_tolerates_corruption() {
    let home = tempfile::tempdir().unwrap();
    let clock = Arc::new(AtomicU64::new(1000));
    let time = clock.clone();
    let now: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(move || time.load(Ordering::SeqCst));
    let store = UsageStore::new(home.path().to_owned(), now.clone());
    store.record("p", "../../id").await;
    let path = home.path().join("cache/completion-usage.json");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"{"version":1,"entries":[{"projectId":"p","id":"../../id","count":1,"lastUsed":1000}]}"#
    );
    clock.fetch_add(30 * 24 * 60 * 60 * 1000, Ordering::SeqCst);
    let reread = UsageStore::new(home.path().to_owned(), now.clone());
    assert!((reread.scores("p").await["../../id"] - 0.5).abs() < 1e-9);
    assert!(reread.scores("other").await.is_empty());
    std::fs::write(&path, "{broken").unwrap();
    let broken = UsageStore::new(home.path().to_owned(), now);
    assert!(broken.scores("p").await.is_empty());
}

#[test]
fn context_is_bounded_project_relative_and_cached() {
    let history = Arc::new(History::default());
    history.events.lock().unwrap().insert(
        "c".to_owned(),
        vec![
            user_message("c", "see @file:src/a.ts, and @docs/ @pr:1 @../up @@b.ts"),
            user_message("other", "@skip"),
            json!({"conversationId": "c", "type": "tool_call_response", "payload": {
                "outcome": "completed", "toolName": "edit",
                "arguments": {"path": format!("{PROJECT}/src/b.ts")}}}),
            json!({"conversationId": "c", "type": "tool_call_response", "payload": {
                "outcome": "completed", "toolName": "bash",
                "arguments": {"command": "cat secret", "paths": ["/outside", "x"]}}}),
        ],
    );
    let reader = CompletionContextReader::new(history.clone());
    let context = reader.read(&scope(Some("c"))).unwrap();
    assert_eq!(context.referenced_paths, ["src/a.ts", "docs", "b.ts", "x"]);
    assert_eq!(context.edited_paths, ["src/b.ts"]);
    reader.read(&scope(Some("c"))).unwrap();
    assert_eq!(history.reads.load(Ordering::SeqCst), 1);
    assert!(reader.read(&scope(Some("foreign"))).is_err());
}

#[tokio::test]
async fn usage_is_cut_by_bytes_and_keeps_the_newest_selection() {
    let home = tempfile::tempdir().unwrap();
    let clock = Arc::new(AtomicU64::new(1000));
    let time = clock.clone();
    let now: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(move || time.load(Ordering::SeqCst));
    let store = UsageStore::new(home.path().to_owned(), now);
    for index in 0..200 {
        clock.fetch_add(1, Ordering::SeqCst);
        let id = format!("{index:03}{}", "é\"".repeat(1000));
        store.record("p", &id).await;
    }
    let path = home.path().join("cache/completion-usage.json");
    let written = std::fs::read_to_string(path).unwrap();
    assert!(written.len() <= 256 * 1024);
    let scores = store.scores("p").await;
    assert!(scores.len() < 200);
    assert!(scores.keys().any(|id| id.starts_with("199")));
    assert!(!scores.keys().any(|id| id.starts_with("000")));
}

#[tokio::test]
async fn an_unusable_home_never_fails_a_selection() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("not-a-folder");
    std::fs::write(&file, "x").unwrap();
    let now: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(|| 1);
    let store = UsageStore::new(file, now);
    store.record("p", "id").await;
    assert_eq!(store.scores("p").await["id"], 1.0);
}

#[test]
fn every_source_names_its_group_and_explains_only_what_failed() {
    use nerve_contracts::CompletionSourceStateStatus as Status;
    for source in [
        "files",
        "pull_requests",
        "issues",
        "skills",
        "tools",
        "profiles",
        "subagents",
        "launches",
        "launch_definitions",
    ] {
        let state = public_state(source, Status::Loading, true, None, None, None);
        assert_eq!(state.groups.unwrap().len(), 1, "{source}");
        assert!(state.reason.is_none());
    }
    let state = public_state("files", Status::Unavailable, false, None, None, None);
    assert_eq!(
        state.reason.as_deref(),
        Some("Files couldn’t be loaded. Try again.")
    );
    assert!(state.action.is_none());
    let state = public_state("issues", Status::Stale, false, None, None, None);
    assert!(state.reason.is_none());

    let (reason, action) = remote_failure(Some("GH_AUTH_REQUIRED"), false);
    assert_eq!(reason, "GitHub CLI isn’t signed in.");
    assert!(action.is_some());
    let (reason, action) = remote_failure(Some("GH_RATE_LIMITED"), true);
    assert_eq!(
        reason,
        "GitHub’s rate limit was reached. Try again later — showing cached results."
    );
    assert!(action.is_none());
    assert_eq!(
        remote_failure(Some("secret detail"), false).0,
        "GitHub data couldn’t be loaded."
    );
}
