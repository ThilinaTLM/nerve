mod policy;
mod service;

use nerve_contracts::{GithubChecksSummary, GithubPr};
use serde_json::json;

use super::PrDemand;

fn pr(number: i64, state: &str, head: &str) -> GithubPr {
    serde_json::from_value(json!({
        "number": number,
        "title": "PR",
        "url": format!("https://github.com/a/b/pull/{number}"),
        "state": state,
        "isDraft": false,
        "headRefName": head,
        "baseRefName": "main",
        "updatedAt": "2026-11-01T00:00:00Z",
        "author": null,
        "commentCount": 0,
        "additions": 0,
        "deletions": 0,
        "headSha": "",
        "headRepository": null,
        "labels": [],
        "reviewRequested": false,
        "checks": no_checks(),
    }))
    .expect("a pull request")
}

fn no_checks() -> GithubChecksSummary {
    crate::github::parsers::no_checks_summary()
}

fn demand(prs: &[i64]) -> PrDemand {
    PrDemand {
        visible: true,
        prs: prs.to_vec(),
        ..PrDemand::default()
    }
}
