use nerve_lab::prelude::app::ago;
use nerve_lab::prelude::app::contracts::GithubPr;
use serde_json::{Value, json};

pub fn pull_requests() -> Vec<GithubPr> {
    vec![
        pull_request(
            812,
            "Wrap long command output instead of cutting it",
            "mira-k",
            (148, 36),
            25,
            &[("Unit tests", "SUCCESS"), ("Clippy", "SUCCESS")],
        ),
        pull_request(
            809,
            "Resume interrupted storage upgrades without losing attachments or branches",
            "jonas-weber",
            (1204, 877),
            60 * 5,
            &[("Unit tests", "FAILURE"), ("Clippy", "SUCCESS")],
        ),
        pull_request(797, "Fix a typo in the guide", "sam", (1, 1), 60 * 50, &[]),
    ]
}

/// `checks` are names with GitHub's conclusion.
fn pull_request(
    number: i64,
    title: &str,
    author: &str,
    (additions, deletions): (u64, u64),
    minutes: i64,
    checks: &[(&str, &str)],
) -> GithubPr {
    let failed = checks.iter().filter(|check| check.1 == "FAILURE").count();
    let status = match (checks.len(), failed) {
        (0, _) => "none",
        (_, 0) => "passing",
        _ => "failing",
    };
    let runs: Vec<Value> = checks
        .iter()
        .map(|(name, conclusion)| {
            json!({ "name": name, "status": "COMPLETED", "conclusion": conclusion })
        })
        .collect();
    serde_json::from_value(json!({
        "number": number, "title": title, "author": author, "state": "OPEN",
        "url": format!("https://github.com/example/nerve/pull/{number}"),
        "isDraft": false, "headRefName": "feature", "baseRefName": "main",
        "updatedAt": ago(minutes), "additions": additions, "deletions": deletions,
        "checks": {
            "status": status, "total": checks.len(), "passed": checks.len() - failed,
            "failed": failed, "pending": 0, "runs": runs,
        },
    }))
    .expect("a pull request as the daemon sends it")
}
