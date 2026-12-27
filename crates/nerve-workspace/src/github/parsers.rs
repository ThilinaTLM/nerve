//! Remote URLs and check states.

use nerve_compat::text::trim;
use nerve_contracts::{GithubCheckRun, GithubChecksSummary, GithubChecksSummaryStatus};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GithubRepositoryRef {
    pub owner: String,
    pub repo: String,
    pub remote_url: String,
}

fn is_github_host(hostname: &str) -> bool {
    let lower = hostname.to_ascii_lowercase();
    let host = lower.strip_suffix('.').unwrap_or(&lower);
    host == "github.com" || host == "ssh.github.com"
}

fn has_whitespace(value: &str) -> bool {
    value.contains([' ', '\t', '\r', '\n'])
}

pub fn parse_github_repository_url(remote_url: &str) -> Option<GithubRepositoryRef> {
    let trimmed = trim(remote_url);
    let (hostname, pathname) = match url::Url::parse(trimmed) {
        Ok(url) => (
            url.host_str().unwrap_or("").to_string(),
            url.path().to_string(),
        ),
        Err(_) => {
            // The scp-like form `user@host:owner/repo`.
            let (authority, path) = trimmed.split_once(':')?;
            if authority.is_empty() || authority.contains('/') || has_whitespace(authority) {
                return None;
            }
            let host = authority.rsplit('@').next().unwrap_or(authority);
            (host.to_string(), path.to_string())
        }
    };
    if !is_github_host(&hostname) {
        return None;
    }
    let path = pathname.trim_start_matches('/');
    let path = path
        .strip_suffix(".git/")
        .or_else(|| path.strip_suffix(".git"))
        .unwrap_or(path);
    let parts: Vec<&str> = path.split('/').collect();
    match parts[..] {
        [owner, repo] if parts.iter().all(|p| !p.is_empty() && !has_whitespace(p)) => {
            Some(GithubRepositoryRef {
                owner: owner.to_string(),
                repo: repo.to_string(),
                remote_url: trimmed.to_string(),
            })
        }
        _ => None,
    }
}

/// `name url (fetch|push)` lines, as `git remote -v` prints them.
fn remote_entry(line: &str) -> Option<(&str, &str, bool)> {
    let line = trim(line);
    let at = line.find([' ', '\t', '\r', '\n']).filter(|&at| at > 0)?;
    let value = trim(&line[at..]);
    let (url, fetch) = value
        .strip_suffix(" (fetch)")
        .map(|url| (url, true))
        .or_else(|| value.strip_suffix(" (push)").map(|url| (url, false)))?;
    (!url.is_empty()).then(|| (&line[..at], trim(url), fetch))
}

/// The GitHub repository of the remote lines: `origin` before others, fetch
/// before push.
pub fn parse_github_repository_remote(stdout: &str) -> Option<GithubRepositoryRef> {
    let entries: Vec<(&str, bool, GithubRepositoryRef)> = stdout
        .split('\n')
        .filter_map(remote_entry)
        .filter_map(|(name, url, fetch)| Some((name, fetch, parse_github_repository_url(url)?)))
        .collect();
    entries
        .iter()
        .find(|(name, fetch, _)| *name == "origin" && *fetch)
        .or_else(|| entries.iter().find(|(_, fetch, _)| *fetch))
        .or_else(|| entries.iter().find(|(name, ..)| *name == "origin"))
        .or_else(|| entries.first())
        .map(|(.., repository)| repository.clone())
}

#[derive(Clone, Debug, Default)]
pub struct CheckRunRaw {
    pub name: String,
    pub state: String,
    pub link: Option<String>,
    pub workflow: Option<String>,
    pub summary: Option<String>,
    pub required: Option<bool>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
}

pub fn no_checks_summary() -> GithubChecksSummary {
    summarize_checks(Vec::new())
}

/// The `statusCheckRollup` contexts of a GraphQL answer: check runs and commit
/// statuses.
pub fn summarize_rollup(nodes: &[serde_json::Value]) -> GithubChecksSummary {
    let text = |value: &serde_json::Value, key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let upper = |value: &serde_json::Value, key: &str| {
        text(value, key).map(|text| nerve_compat::text::to_upper_case(&text))
    };
    let runs = nodes
        .iter()
        .filter(|check| check.is_object())
        .filter_map(|check| {
            let name = text(check, "name").or_else(|| text(check, "context"))?;
            let status = upper(check, "status");
            let conclusion = upper(check, "conclusion");
            let finished = status.as_deref().is_none_or(|status| status == "COMPLETED");
            let outcome = if finished { conclusion } else { status.clone() };
            Some(CheckRunRaw {
                name,
                state: upper(check, "state")
                    .or(outcome)
                    .or(status)
                    .unwrap_or_else(|| "PENDING".to_string()),
                link: text(check, "detailsUrl")
                    .or_else(|| text(check, "targetUrl"))
                    .or_else(|| text(check, "link")),
                workflow: check
                    .pointer("/checkSuite/app/name")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string),
                started_at: text(check, "startedAt"),
                completed_at: text(check, "completedAt"),
                ..CheckRunRaw::default()
            })
        })
        .collect();
    summarize_checks(runs)
}

pub fn summarize_checks(runs: Vec<CheckRunRaw>) -> GithubChecksSummary {
    let (mut passed, mut failed, mut pending) = (0, 0, 0);
    let runs: Vec<GithubCheckRun> = runs
        .into_iter()
        .map(|run| {
            let state = nerve_compat::text::to_upper_case(&run.state);
            match state.as_str() {
                "SUCCESS" | "NEUTRAL" | "SKIPPED" => passed += 1,
                "FAILURE" | "ERROR" | "CANCELLED" | "TIMED_OUT" | "ACTION_REQUIRED"
                | "STARTUP_FAILURE" => failed += 1,
                _ => pending += 1,
            }
            let state = nerve_compat::text::to_lower_case(&state);
            GithubCheckRun {
                name: run.name,
                status: state.clone(),
                conclusion: Some(state),
                url: run.link,
                workflow: run.workflow,
                summary: run.summary,
                required: run.required,
                started_at: run.started_at,
                completed_at: run.completed_at,
            }
        })
        .collect();
    let status = if runs.is_empty() {
        GithubChecksSummaryStatus::None
    } else if failed > 0 {
        GithubChecksSummaryStatus::Failing
    } else if pending > 0 {
        GithubChecksSummaryStatus::Pending
    } else {
        GithubChecksSummaryStatus::Passing
    };
    GithubChecksSummary {
        status,
        total: runs.len() as u64,
        passed,
        failed,
        pending,
        runs,
    }
}

#[cfg(test)]
#[path = "tests/parsers.rs"]
mod tests;
