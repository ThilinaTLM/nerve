use std::collections::HashSet;

use serde_json::json;

use super::*;

fn pr(number: i64, title: &str, author: &str, branch: &str, updated: &str) -> GithubPr {
    serde_json::from_value(json!({
        "number": number, "title": title, "url": format!("https://github.com/o/r/pull/{number}"),
        "state": "OPEN", "isDraft": false, "headRefName": branch, "baseRefName": "main",
        "updatedAt": updated, "author": author, "commentCount": 0, "additions": 1,
        "deletions": 1, "headSha": "", "headRepository": null, "labels": [],
        "reviewRequested": false,
        "checks": {"status": "none", "total": 0, "passed": 0, "failed": 0, "pending": 0, "runs": []},
    }))
    .unwrap()
}

fn source<'a>(prs: &'a [GithubPr], out: &'a HashSet<String>) -> Source<'a> {
    Source {
        key: "o/r".into(),
        name: "r".into(),
        repository: ".".into(),
        prs,
        viewer: Some("Me".into()),
        checked_out: out,
        truncated: false,
    }
}

fn numbers(groups: &[Group]) -> Vec<i64> {
    groups
        .iter()
        .flat_map(|g| g.prs.iter().map(|(pr, _)| pr.number))
        .collect()
}

#[test]
fn search_matches_words_across_fields_and_number_prefixes() {
    let p = pr(
        123,
        "Fix the parser",
        "alice",
        "feat/x",
        "2026-01-01T00:00:00Z",
    );
    assert!(matches_search("", "repo", &p));
    assert!(matches_search("parser alice", "repo", &p));
    assert!(matches_search("#12", "repo", &p));
    assert!(matches_search("123", "repo", &p));
    assert!(matches_search("REPO feat", "repo", &p));
    assert!(!matches_search("#23", "repo", &p));
    assert!(!matches_search("parser bob", "repo", &p));
}

#[test]
fn groups_order_checked_out_first_then_by_updated() {
    let prs = [
        pr(1, "a", "x", "one", "2026-01-01T00:00:00Z"),
        pr(2, "b", "x", "two", "2026-01-03T00:00:00Z"),
        pr(3, "c", "x", "three", "2026-01-02T00:00:00Z"),
    ];
    let out: HashSet<String> = ["one".to_string()].into();
    let sources = [source(&prs, &out)];
    let filters = FilterConfig::default();
    let options = |quick| ListOptions {
        query: "",
        quick,
        filters: &filters,
    };
    assert_eq!(
        numbers(&group_by_repository(&sources, &options(Quick::All))),
        [1, 2, 3]
    );
    let ascending = FilterConfig {
        sort: Sort::UpdatedAsc,
        ..Default::default()
    };
    let groups = group_by_repository(
        &sources,
        &ListOptions {
            query: "",
            quick: Quick::All,
            filters: &ascending,
        },
    );
    assert_eq!(numbers(&groups), [1, 3, 2]);
}

#[test]
fn quick_filters_drafts_and_labels() {
    let mut prs = vec![
        pr(1, "a", "me", "b1", "2026-01-01T00:00:00Z"),
        pr(2, "b", "other", "b2", "2026-01-02T00:00:00Z"),
        pr(3, "c", "other", "b3", "2026-01-03T00:00:00Z"),
    ];
    prs[1].review_requested = true;
    prs[2].is_draft = true;
    prs[2].labels = vec!["Bug".into()];
    prs[0].state = "MERGED".into();
    let out = HashSet::new();
    let sources = [source(&prs, &out)];
    let none = FilterConfig::default();
    // Merged PRs are not listed; "mine" compares the viewer case-insensitively.
    assert_eq!(quick_counts(&sources, &none), [2, 0, 1]);
    prs[0].state = "OPEN".into();
    let sources = [source(&prs, &out)];
    assert_eq!(quick_counts(&sources, &none), [3, 1, 1]);
    let no_drafts = FilterConfig {
        drafts: Drafts::Exclude,
        ..Default::default()
    };
    assert_eq!(quick_counts(&sources, &no_drafts), [2, 1, 1]);
    let only = FilterConfig {
        drafts: Drafts::Only,
        ..Default::default()
    };
    assert_eq!(quick_counts(&sources, &only), [1, 0, 0]);
    let label = FilterConfig {
        labels: vec!["bug".into()],
        ..Default::default()
    };
    assert_eq!(quick_counts(&sources, &label), [1, 0, 0]);
    assert_eq!(available_labels(&sources), ["Bug"]);
}

#[test]
fn filter_config_normalizes_and_counts_active() {
    let f = FilterConfig {
        drafts: Drafts::Only,
        labels: vec![" a ".into(), "a".into(), "".into(), "b".into()],
        sort: Sort::UpdatedAsc,
    };
    assert_eq!(f.normalized().labels, ["a", "b"]);
    assert_eq!(f.active_count(), 4);
    assert_eq!(FilterConfig::default().active_count(), 0);
}

#[test]
fn preferences_read_what_is_valid() {
    let prefs: Preferences = serde_json::from_value(json!({
        "quick": "review", "filters": {"drafts": "only", "labels": ["x"]}
    }))
    .unwrap();
    assert_eq!(prefs.quick, Quick::Review);
    assert_eq!(prefs.filters.drafts, Drafts::Only);
    assert_eq!(prefs.filters.sort, Sort::UpdatedDesc);
    let round: Preferences = serde_json::from_value(serde_json::to_value(&prefs).unwrap()).unwrap();
    assert_eq!(round, prefs);
}

#[test]
fn repository_keys_come_from_urls() {
    assert_eq!(
        repository_key(Some("https://github.com/Acme/Widget.git")),
        Some(("acme/widget".into(), "Widget".into()))
    );
    assert_eq!(repository_key(Some("https://github.com/acme")), None);
    assert_eq!(repository_key(None), None);
}

#[test]
fn checkouts_of_one_remote_share_a_group() {
    let checkout = |path: &str, branch: Option<&str>, url: Option<&str>| Checkout {
        relative_path: path.into(),
        name: path.into(),
        current_branch: branch.map(Into::into),
        repository_url: url.map(Into::into),
    };
    let url = Some("https://github.com/o/r");
    let groups = group_checkouts(&[
        checkout("wt/deep/a", Some("feat"), url),
        checkout(".", Some("main"), url),
        checkout("other", None, None),
    ]);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].repository, ".");
    assert_eq!(groups[0].key, "o/r");
    assert!(groups[0].checked_out.contains("feat") && groups[0].checked_out.contains("main"));
    assert_eq!(groups[1].key, "path:other");
}

#[test]
fn a_branch_has_its_own_pull_request_not_a_forks() {
    let from = |number, author: &str, branch: &str, head: Option<&str>| {
        let mut pr = pr(number, "t", author, branch, "2026-01-01T00:00:00Z");
        pr.head_repository = head.map(Into::into);
        pr
    };
    let mut snapshot: GithubPrSnapshot = serde_json::from_value(json!({
        "projectId": "proj_a", "repo": ".", "revision": 1, "status": "fresh",
        "updatedAt": null, "truncated": false, "viewer": "Me", "prs": [],
        "repositoryUrl": "https://github.com/Org/app",
    }))
    .expect("snapshot");
    let found = |s: &GithubPrSnapshot, branch: &str, base: bool| {
        branch_pr(s, branch, base).map(|pr| pr.number)
    };

    snapshot.prs = vec![
        from(9, "other", "main", Some("other/app")),
        from(8, "gone", "main", None),
    ];
    assert_eq!(found(&snapshot, "main", true), None);
    snapshot.prs.push(from(3, "me", "main", Some("me/app")));
    assert_eq!(found(&snapshot, "main", true), Some(3));

    // Checked out to review it.
    snapshot.prs = vec![from(9, "other", "feat", Some("other/app"))];
    assert_eq!(found(&snapshot, "feat", false), Some(9));
    // The repository's own comes first, also when it is older.
    snapshot.prs.push(from(4, "other", "feat", Some("org/app")));
    assert_eq!(found(&snapshot, "feat", false), Some(4));
    snapshot.prs[1].state = "MERGED".into();
    assert_eq!(found(&snapshot, "feat", false), Some(9));
}
