//! Public source health. Provider exception details are never shown.

use nerve_contracts::{
    CompletionGroup, CompletionSourceState, CompletionSourceStateAction,
    CompletionSourceStateStatus,
};

fn source_label(source: &str) -> &str {
    match source {
        "repositories" => "Repositories",
        "pull_requests" => "GitHub",
        "issues" => "Issues",
        "skills" => "Skills",
        "tools" => "Tools",
        "profiles" | "subagents" => "Agents",
        "launches" | "launch_definitions" => "Launches",
        other => other,
    }
}

fn source_groups(source: &str) -> Vec<CompletionGroup> {
    use CompletionGroup as Group;
    match source {
        "repositories" => vec![Group::Repositories],
        "pull_requests" => vec![Group::PullRequests],
        "issues" => vec![Group::Issues],
        "skills" => vec![Group::Skills],
        "tools" => vec![Group::Tools],
        "profiles" | "subagents" => vec![Group::Agents],
        "launches" | "launch_definitions" => vec![Group::Launches],
        _ => Vec::new(),
    }
}

pub(super) fn public_state(
    source: &str,
    status: CompletionSourceStateStatus,
    refreshing: bool,
    updated_at: Option<f64>,
    reason: Option<String>,
    action: Option<CompletionSourceStateAction>,
) -> CompletionSourceState {
    let label = source_label(source).to_owned();
    let unavailable = status == CompletionSourceStateStatus::Unavailable;
    let explain = (unavailable || status == CompletionSourceStateStatus::Stale)
        && (unavailable || reason.as_deref().is_some_and(|r| !r.is_empty()));
    let reason = explain
        .then(|| reason.unwrap_or_else(|| format!("{label} couldn’t be loaded. Try again.")));
    CompletionSourceState {
        source: source.to_owned(),
        groups: Some(source_groups(source)),
        label: Some(label),
        action: if explain { action } else { None },
        reason,
        status,
        refreshing: Some(refreshing),
        updated_at,
    }
}

/// Interprets owner error codes only; CLI output, URLs and credentials are never shown.
pub(super) fn remote_failure(
    code: Option<&str>,
    cached: bool,
) -> (String, Option<CompletionSourceStateAction>) {
    let open = Some(CompletionSourceStateAction::OpenPullRequests);
    let (reason, action) = match code {
        Some("GH_CLI_UNAVAILABLE") => ("GitHub CLI (gh) isn’t installed.", open),
        Some("GH_AUTH_REQUIRED") => ("GitHub CLI isn’t signed in.", open),
        Some("GH_NO_REMOTE") => ("This project has no Git remote.", None),
        Some("GH_NO_GITHUB_REMOTE") => ("This project has no GitHub remote.", None),
        Some("GH_RATE_LIMITED") => ("GitHub’s rate limit was reached. Try again later.", None),
        Some("GH_API_UNAVAILABLE") => ("GitHub is unreachable.", None),
        Some("GH_FORBIDDEN") => ("GitHub denied access. Check your token permissions.", None),
        Some("GH_NOT_FOUND") => (
            "The GitHub repository wasn’t found or isn’t accessible.",
            None,
        ),
        _ => ("GitHub data couldn’t be loaded.", None),
    };
    let reason = if cached {
        format!(
            "{} — showing cached results.",
            reason.strip_suffix('.').unwrap_or(reason)
        )
    } else {
        reason.to_owned()
    };
    (reason, action)
}
