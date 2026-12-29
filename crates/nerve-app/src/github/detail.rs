//! What the pull request tabs show: the activity timeline, reviewers, commits
//! by day and file status marks. A port of the web's `pr-pane-helpers.ts`.

use chrono::{DateTime, Local, TimeZone};
use nerve_client::contracts::{
    GithubPrCommit, GithubPrConversation, GithubPrConversationCommentsItem as Comment,
    GithubPrConversationReviewsItem as Review, GithubPrCore, GithubPrFile,
    GithubPrFileDiffGetParams, GithubPrFileStatus, GithubPrOverview,
};

pub enum Entry<'a> {
    Comment(&'a Comment),
    Review(&'a Review),
}

impl Entry<'_> {
    pub fn at(&self) -> &str {
        match self {
            Entry::Comment(c) => &c.created_at,
            Entry::Review(r) => &r.submitted_at,
        }
    }

    pub fn id(&self) -> String {
        match self {
            Entry::Comment(c) => format!("comment:{}", c.id),
            Entry::Review(r) => format!("review:{}", r.id),
        }
    }

    pub fn author(&self) -> Option<&str> {
        match self {
            Entry::Comment(c) => c.author.as_deref(),
            Entry::Review(r) => r.author.as_deref(),
        }
    }

    pub fn body(&self) -> &str {
        match self {
            Entry::Comment(c) => &c.body,
            Entry::Review(r) => &r.body,
        }
    }

    pub fn url(&self) -> Option<&str> {
        match self {
            Entry::Comment(c) => c.url.as_deref(),
            Entry::Review(r) => r.url.as_deref(),
        }
    }
}

/// Comments and reviews, oldest first.
pub fn timeline(conversation: &GithubPrConversation) -> Vec<Entry<'_>> {
    let mut entries: Vec<Entry> = conversation
        .comments
        .iter()
        .map(Entry::Comment)
        .chain(conversation.reviews.iter().map(Entry::Review))
        .collect();
    entries.sort_by(|a, b| a.at().cmp(b.at()));
    entries
}

/// The label and tone of a review state.
pub fn review_label(state: &str) -> Option<(&'static str, Tone)> {
    match state {
        "APPROVED" => Some(("Approved", Tone::Success)),
        "CHANGES_REQUESTED" => Some(("Requested changes", Tone::Warning)),
        "COMMENTED" => Some(("Reviewed", Tone::Muted)),
        "DISMISSED" => Some(("Dismissed review", Tone::Muted)),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Success,
    Warning,
    Muted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewerState {
    Approved,
    Changes,
    Commented,
    Requested,
}

impl ReviewerState {
    pub fn label(self) -> &'static str {
        match self {
            ReviewerState::Approved => "Approved",
            ReviewerState::Changes => "Changes",
            ReviewerState::Commented => "Commented",
            ReviewerState::Requested => "Pending",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reviewer {
    pub login: String,
    pub state: ReviewerState,
}

/// Latest submitted review per author, then reviewers still awaited.
pub fn reviewers(
    conversation: Option<&GithubPrConversation>,
    overview: Option<&GithubPrOverview>,
    author: Option<&str>,
) -> Vec<Reviewer> {
    let mut latest: Vec<Reviewer> = Vec::new();
    let mut reviews: Vec<&Review> =
        conversation.map_or_else(Vec::new, |c| c.reviews.iter().collect());
    reviews.sort_by(|a, b| a.submitted_at.cmp(&b.submitted_at));
    for review in reviews {
        let state = match review.state.as_str() {
            "APPROVED" => ReviewerState::Approved,
            "CHANGES_REQUESTED" => ReviewerState::Changes,
            "COMMENTED" => ReviewerState::Commented,
            _ => continue,
        };
        let Some(login) = review.author.as_deref() else {
            continue;
        };
        if Some(login) == author {
            continue;
        }
        let existing = latest.iter().position(|r| r.login == login);
        // A bare comment never overrides an approval or a change request.
        if state == ReviewerState::Commented && existing.is_some() {
            continue;
        }
        match existing {
            Some(ix) => latest[ix].state = state,
            None => latest.push(Reviewer {
                login: login.to_string(),
                state,
            }),
        }
    }
    if let Some(overview) = overview {
        for request in &overview.review_requests {
            if !latest.iter().any(|r| r.login == request.login) {
                latest.push(Reviewer {
                    login: request.login.clone(),
                    state: ReviewerState::Requested,
                });
            }
        }
    }
    latest
}

/// "Today", "Yesterday" or a calendar date in the viewer's time zone.
pub fn day_group(value: Option<&str>, now_ms: i64) -> String {
    let Some(then) = value.and_then(|v| DateTime::parse_from_rfc3339(v).ok()) else {
        return "Unknown date".into();
    };
    let day = |ms: i64| {
        Local
            .timestamp_millis_opt(ms)
            .single()
            .map(|t| t.date_naive())
    };
    let (Some(today), Some(date)) = (day(now_ms), day(then.timestamp_millis())) else {
        return "Unknown date".into();
    };
    match (today - date).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => date.format("%b %-d, %Y").to_string(),
    }
}

/// Commits grouped by consecutive day, keeping their order.
pub fn commits_by_day(
    commits: &[GithubPrCommit],
    now_ms: i64,
) -> Vec<(String, Vec<&GithubPrCommit>)> {
    let mut groups: Vec<(String, Vec<&GithubPrCommit>)> = Vec::new();
    for commit in commits {
        let day = day_group(commit.authored_date.as_deref(), now_ms);
        match groups.last_mut() {
            Some((last, list)) if *last == day => list.push(commit),
            _ => groups.push((day, vec![commit])),
        }
    }
    groups
}

/// A date and time in the viewer's time zone, for tooltips.
pub fn date_time(value: Option<&str>) -> String {
    value
        .and_then(|v| DateTime::parse_from_rfc3339(v).ok())
        .map(|t| {
            t.with_timezone(&Local)
                .format("%b %-d, %Y, %-I:%M %p")
                .to_string()
        })
        .unwrap_or_default()
}

/// "just now", "5m ago", … up to a month; older than that, a date.
pub fn relative_age(value: Option<&str>, now_ms: i64) -> String {
    use crate::relative_time::{RelativeStyle, relative_time_label};
    let compact = relative_time_label(value, RelativeStyle::Compact, now_ms);
    if compact.is_empty() {
        return compact;
    }
    if compact.ends_with("mo") || compact.ends_with('y') {
        return value
            .and_then(|v| DateTime::parse_from_rfc3339(v).ok())
            .map(|t| t.with_timezone(&Local).format("%b %-d, %Y").to_string())
            .unwrap_or_default();
    }
    relative_time_label(value, RelativeStyle::Long, now_ms)
}

pub fn file_status_letter(status: GithubPrFileStatus) -> &'static str {
    match status {
        GithubPrFileStatus::Added => "A",
        GithubPrFileStatus::Removed => "D",
        GithubPrFileStatus::Renamed => "R",
        GithubPrFileStatus::Copied => "C",
        _ => "M",
    }
}

pub fn file_status_title(status: GithubPrFileStatus) -> &'static str {
    match status {
        GithubPrFileStatus::Added => "Added",
        GithubPrFileStatus::Removed => "Removed",
        GithubPrFileStatus::Renamed => "Renamed",
        GithubPrFileStatus::Copied => "Copied",
        _ => "Modified",
    }
}

/// The request for one file's diff at the PR's current commits. Optional
/// fields are left out when unset: the contract does not accept `null`.
pub fn file_diff_params(
    project: &str,
    repo: &str,
    number: u64,
    core: &GithubPrCore,
    file: &GithubPrFile,
) -> Option<GithubPrFileDiffGetParams> {
    Some(GithubPrFileDiffGetParams {
        project_id: project.to_string(),
        repo: repo.to_string(),
        number,
        path: file.path.clone(),
        previous_path: file.previous_path.clone(),
        status: serde_json::from_value(serde_json::to_value(file.status).ok()?).ok()?,
        expected_base_ref_oid: core.base_ref_oid.clone(),
        expected_head_ref_oid: core.head_ref_oid.clone(),
        expected_head_repository: core.head_repository.clone().flatten(),
    })
}

/// `host/owner/repo#number` (lowercased) of a pull request or issue URL: how
/// conversations reference it.
pub fn resource_key(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let (host, path) = rest.split_once('/')?;
    let path = path.split(['?', '#']).next()?.trim_end_matches('/');
    let parts: Vec<&str> = path.split('/').collect();
    let [owner, repo, "pull" | "issues", number] = parts[..] else {
        return None;
    };
    if owner.is_empty()
        || repo.is_empty()
        || number.is_empty()
        || !number.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some(format!("{host}/{owner}/{repo}#{number}").to_lowercase())
}

#[cfg(test)]
#[path = "tests/detail.rs"]
mod tests;
