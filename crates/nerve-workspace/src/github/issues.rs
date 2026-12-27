//! The open issues, which `gh` lists.

use nerve_compat::utf16;
use nerve_contracts::{GithubIssueSummary, GithubIssueSummaryState};
use serde_json::Value;

pub const LIST_ARGS: [&str; 8] = [
    "issue",
    "list",
    "--state",
    "open",
    "--limit",
    "100",
    "--json",
    "number,title,url,state,updatedAt,author",
];

const MAX_ISSUES: usize = 100;
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

fn issue(value: &Value) -> Option<GithubIssueSummary> {
    let number = value.get("number")?.as_f64()?;
    let text = |key: &str| value.get(key)?.as_str();
    let (title, url, updated_at) = (text("title")?, text("url")?, text("updatedAt")?);
    let state = match text("state")? {
        "OPEN" => GithubIssueSummaryState::Open,
        "CLOSED" => GithubIssueSummaryState::Closed,
        _ => return None,
    };
    let valid = number > 0.0
        && number.fract() == 0.0
        && number <= MAX_SAFE_INTEGER
        && url.starts_with("https://")
        && nerve_compat::date::parse(updated_at).is_some();
    valid.then(|| GithubIssueSummary {
        number: number as u64,
        title: utf16::slice(title, 0, Some(1000)),
        url: utf16::slice(url, 0, Some(2048)),
        state,
        updated_at: updated_at.to_string(),
        author: value
            .pointer("/author/login")
            .and_then(Value::as_str)
            .map(|login| utf16::slice(login, 0, Some(100))),
    })
}

/// One broken row fails the list.
pub fn parse_issues(text: &str) -> Option<Vec<GithubIssueSummary>> {
    let rows: Vec<Value> = serde_json::from_str(text).ok()?;
    rows.iter().take(MAX_ISSUES).map(issue).collect()
}

#[cfg(test)]
#[path = "tests/issues.rs"]
mod tests;
