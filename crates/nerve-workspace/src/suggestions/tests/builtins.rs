use serde_json::{Value, json};

use super::super::evaluator::{Evaluated, evaluate};
use super::super::types::{Definition, GitContext, Situation};
use super::super::*;

const SHIP: [&str; 5] = [
    "commit-changes",
    "commit-on-feature-branch",
    "create-pull-request",
    "update-pull-request",
    "push-commits",
];

fn repo(changes: Value) -> Repo {
    let mut summary = json!({
        "relativePath": ".", "absDir": "/p", "name": "p", "worktreeGroup": "/p/.git",
        "primaryWorktree": true, "isRepo": true, "currentBranch": "feature/x",
        "detached": false, "ahead": 0, "behind": 0, "hasUpstream": true,
        "unpublishedCount": null, "stashCount": 0, "hasRemote": true,
        "hasGithubRemote": true, "baseBranch": "main", "onBaseBranch": false,
        "mergedToBase": false, "dirty": false, "changeCount": 0,
    });
    let mut pull_request = Some(None);
    for (name, value) in changes.as_object().into_iter().flatten() {
        if name == "pullRequest" {
            let checks = value.as_str().unwrap_or_default().to_owned();
            pull_request = Some(Some(SuggestionPullRequest {
                number: 7,
                url: "https://github.com/o/r/pull/7".to_owned(),
                is_draft: false,
                checks,
                checks_running: false,
                review_requested: false,
            }));
        } else {
            summary[name] = value.clone();
        }
    }
    Repo {
        summary: serde_json::from_value(summary).expect("repo"),
        pull_request,
    }
}

fn all_on() -> Vec<Definition> {
    let mut definitions = builtins::definitions();
    for definition in &mut definitions {
        definition.enabled = true;
    }
    definitions
}

fn run(repos: Vec<Repo>, github: bool, status: &str) -> Evaluated {
    let situation = Situation {
        project: SuggestionProject {
            id: "proj_t".to_owned(),
            name: "t".to_owned(),
            dir: "/p".to_owned(),
        },
        conversation: Some(SuggestionConversation {
            id: "conv_t".to_owned(),
            title: "t".to_owned(),
            permission_rule_set_id: "default".to_owned(),
            reasoning_level: "medium".to_owned(),
            status: status.to_owned(),
        }),
        git: GitContext {
            project_is_repo: true,
            repos,
            github: Some(Github {
                available: github,
                authenticated: github,
            }),
        },
    };
    evaluate(&situation, &all_on(), &|_| TrustState::NeedsReview)
}

fn offered(changes: Value) -> Vec<String> {
    let result = run(vec![repo(changes)], true, "idle");
    result.suggestions.into_iter().map(|s| s.name).collect()
}

fn ship(changes: Value, github: bool) -> Vec<String> {
    let result = run(vec![repo(changes)], github, "idle");
    let names = result.suggestions.into_iter().map(|s| s.name);
    names.filter(|name| SHIP.contains(&name.as_str())).collect()
}

#[test]
fn what_is_off_by_default_and_what_every_entry_declares() {
    let definitions = builtins::definitions();
    let off: Vec<&str> = definitions
        .iter()
        .filter(|d| !d.default_enabled)
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(
        off,
        [
            "review-changes",
            "cleanup-merged-branch",
            "continue-after-failure"
        ]
    );
    assert_eq!(definitions.len(), 10);
    for definition in definitions {
        let builtin = definition.builtin.expect("built in");
        assert!(!builtin.condition_summary().is_empty());
        let preview = builtin.preview();
        assert!(!preview.to_lowercase().contains("suggested"), "{preview}");
        assert!(
            !preview.contains("```") && !preview.contains('\n'),
            "{preview}"
        );
        assert!(preview.ends_with('.'), "{preview}");
        assert_eq!(definition.enabled, definition.default_enabled);
    }
}

#[test]
fn commit_and_ship_chips_exclude_each_other() {
    assert_eq!(
        ship(json!({ "dirty": true, "changeCount": 2 }), true),
        ["commit-changes", "create-pull-request"]
    );
    let open = json!({ "dirty": true, "changeCount": 2, "pullRequest": "passing", "ahead": 1 });
    assert_eq!(ship(open, true), ["commit-changes", "update-pull-request"]);
    let on_base = json!({
        "dirty": true, "onBaseBranch": true, "currentBranch": "main", "mergedToBase": true,
    });
    assert_eq!(
        ship(on_base, true),
        ["commit-on-feature-branch", "create-pull-request"]
    );
    let local = json!({ "dirty": true, "onBaseBranch": true, "hasRemote": false });
    assert_eq!(ship(local, true), ["commit-changes"]);
    assert_eq!(
        ship(json!({ "pullRequest": "passing", "ahead": 2 }), true),
        ["update-pull-request"]
    );
    assert!(ship(json!({ "pullRequest": "passing" }), true).is_empty());
    assert_eq!(ship(json!({}), true), ["create-pull-request"]);
    assert!(ship(json!({}), false).is_empty());
    assert_eq!(ship(json!({ "ahead": 3 }), false), ["push-commits"]);
    let base = json!({
        "ahead": 3, "onBaseBranch": true, "currentBranch": "main", "mergedToBase": true,
    });
    assert_eq!(ship(base, true), ["push-commits"]);
}

#[test]
fn failing_checks_pull_review_cleanup_and_continue() {
    let has = |changes: Value, name: &str| offered(changes).iter().any(|n| n == name);
    assert!(has(
        json!({ "pullRequest": "failing" }),
        "fix-failing-checks"
    ));
    assert!(!has(
        json!({ "pullRequest": "passing" }),
        "fix-failing-checks"
    ));
    assert!(has(json!({ "behind": 2 }), "pull-upstream"));
    assert!(!has(json!({}), "pull-upstream"));
    assert!(has(json!({ "dirty": true }), "review-changes"));
    assert!(!has(json!({ "mergedToBase": true }), "review-changes"));
    assert_eq!(
        offered(json!({ "mergedToBase": true })),
        ["cleanup-merged-branch"]
    );
    let merged = json!({ "mergedToBase": true, "pullRequest": "passing" });
    assert!(!has(merged, "cleanup-merged-branch"));
    let failed = run(vec![repo(json!({}))], true, "failed");
    assert!(
        failed
            .suggestions
            .iter()
            .any(|s| s.name == "continue-after-failure")
    );
    assert!(!has(json!({}), "continue-after-failure"));
}

fn busy(path: &str) -> Value {
    json!({
        "relativePath": path, "name": path, "dirty": true, "changeCount": 3, "ahead": 2,
        "pullRequest": "failing",
    })
}

#[test]
fn labels_carry_counts_and_prompts_name_the_repositories() {
    let wire = |result: Evaluated| -> Vec<Value> {
        let suggestions = result.suggestions.into_iter();
        suggestions.map(|s| json!(s)).collect()
    };
    let named = |all: &[Value], name: &str| {
        let found = all.iter().find(|s| s["name"] == name);
        found.expect("offered").clone()
    };
    let one = json!({ "dirty": true, "changeCount": 4, "pullRequest": "passing", "ahead": 1 });
    let all = wire(run(vec![repo(one)], true, "idle"));
    assert_eq!(named(&all, "commit-changes")["label"], "Commit 4 changes");
    let update = named(&all, "update-pull-request");
    assert_eq!(update["label"], "Update PR #7");
    assert_eq!(update["prompt"], "Update PR #7 with the latest changes.");

    let all = wire(run(vec![repo(busy("."))], true, "idle"));
    assert_eq!(
        named(&all, "update-pull-request")["context"],
        "feature/x (base main) · 3 uncommitted changes · 2 unpushed commits · PR #7, checks failing"
    );
    let all = wire(run(vec![repo(busy("api"))], true, "idle"));
    assert_eq!(
        named(&all, "update-pull-request")["prompt"],
        "Update PR #7 with the latest changes. Do this in `api`."
    );
    let both = vec![repo(busy("api")), repo(busy("web"))];
    let all = wire(run(both, true, "idle"));
    assert_eq!(
        named(&all, "commit-changes")["prompt"],
        "Commit the changes locally. Do this in `api` and `web`."
    );
}

/// The bytes the reference's `serializePromptSuggestionMarkdown` returns for this request.
#[test]
fn a_new_file_is_written_as_the_old_server_wrote_it() {
    let request = serde_json::from_value(serde_json::json!({
        "scope": "user", "name": "made", "label": "Mädé: \"q\"", "prompt": "One.\n\nTwo.",
    }))
    .expect("request");
    assert_eq!(
        crate::suggestions::document::serialize_new(&request),
        "---\nschemaVersion: 2\nname: made\nlabel: 'Mädé: \"q\"'\norder: 100\n---\n\nOne.\n\nTwo.\n"
    );
}
