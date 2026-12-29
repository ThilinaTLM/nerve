//! GitHub answers as contract values.

use nerve_contracts::{
    GithubChecksSummary, GithubIssue, GithubIssueGetResult, GithubIssuePull, GithubPr,
    GithubPrComment, GithubPrCommit, GithubPrCommitsGetResult, GithubPrConversation, GithubPrCore,
    GithubPrFile, GithubPrFileStatus, GithubPrLabel, GithubPrMergeMethod, GithubPrMergeSettings,
    GithubPrOverview, GithubPrReviewSummary, GithubPrReviewer,
};
use serde_json::Value;

use super::parsers::{CheckRunRaw, summarize_checks, summarize_rollup};
use super::raw::{
    Blob, CheckRuns, CombinedStatus, Comment, File, Issue, Label, Nodes, PullRequest, Repository,
};

const MAX_DOCUMENT_BYTES: u64 = 16 * 1024 * 1024;

pub fn allowed_merge_methods(repository: &Repository) -> Vec<GithubPrMergeMethod> {
    [
        (repository.merge_commit_allowed, GithubPrMergeMethod::Merge),
        (repository.squash_merge_allowed, GithubPrMergeMethod::Squash),
        (repository.rebase_merge_allowed, GithubPrMergeMethod::Rebase),
    ]
    .into_iter()
    .filter_map(|(allowed, method)| (allowed == Some(true)).then_some(method))
    .collect()
}

fn login(author: &Option<super::raw::Author>) -> Option<String> {
    author.as_ref().and_then(|author| author.login.clone())
}

fn head_repository(raw: &PullRequest) -> Option<String> {
    raw.head_repository
        .as_ref()
        .and_then(|head| head.name_with_owner.clone())
}

fn comment_count(raw: &PullRequest) -> u64 {
    raw.comment_count
        .as_ref()
        .and_then(|total| total.total_count)
        .unwrap_or(0)
}

pub fn pr_core(raw: &PullRequest) -> GithubPrCore {
    let head = raw.head_ref_oid.clone().unwrap_or_default();
    GithubPrCore {
        number: raw.number,
        title: raw.title.clone(),
        url: raw.url.clone(),
        state: raw.state.clone(),
        is_draft: raw.is_draft,
        head_ref_name: raw.head_ref_name.clone(),
        base_ref_name: raw.base_ref_name.clone(),
        head_sha: head.clone(),
        head_ref_oid: head,
        base_ref_oid: raw.base_ref_oid.clone().unwrap_or_default(),
        head_repository: Some(head_repository(raw)),
        updated_at: raw.updated_at.clone(),
        created_at: raw.created_at.clone(),
        author: login(&raw.author),
        comment_count: comment_count(raw),
        additions: raw.additions.unwrap_or(0),
        deletions: raw.deletions.unwrap_or(0),
        changed_files: raw.changed_files.unwrap_or(0),
    }
}

/// The node's id, its database id, or a place in the list.
fn node_id(id: Option<Value>, database_id: Option<Value>, fallback: String) -> String {
    match id.filter(|id| !id.is_null()).or(database_id) {
        Some(Value::String(id)) => id,
        Some(Value::Number(id)) => id.to_string(),
        _ => fallback,
    }
}

fn comments(raw: Option<Nodes<Comment>>, created: &str) -> Vec<GithubPrComment> {
    Nodes::list(raw)
        .enumerate()
        .map(|(index, comment)| GithubPrComment {
            id: node_id(comment.id, comment.database_id, format!("comment-{index}")),
            author: login(&comment.author),
            author_avatar_url: comment.author.and_then(|author| author.avatar_url),
            body: comment.body.unwrap_or_default(),
            created_at: comment.created_at.unwrap_or_else(|| created.to_string()),
            updated_at: comment.updated_at,
            url: comment.url,
        })
        .collect()
}

fn labels(raw: Option<Nodes<Label>>) -> Vec<GithubPrLabel> {
    Nodes::list(raw)
        .filter_map(|label| {
            let name = label.name.filter(|name| !name.is_empty())?;
            Some(GithubPrLabel {
                name,
                color: label.color,
            })
        })
        .collect()
}

pub fn issue(raw: Issue) -> GithubIssue {
    let comment_count = raw.comment_count.and_then(|total| total.total_count);
    GithubIssue {
        number: raw.number,
        title: raw.title,
        url: raw.url,
        state: raw.state,
        state_reason: raw.state_reason,
        created_at: raw.created_at,
        updated_at: raw.updated_at,
        author: login(&raw.author),
        comment_count: comment_count.unwrap_or(0),
        labels: labels(raw.labels),
        assignees: Nodes::list(raw.assignees)
            .filter_map(|user| {
                Some(GithubPrReviewer {
                    login: user.login?,
                    avatar_url: user.avatar_url,
                })
            })
            .collect(),
        milestone: raw.milestone.and_then(|milestone| milestone.title),
        pulls: Nodes::list(raw.closed_by_pull_requests_references)
            .map(|pull| GithubIssuePull {
                number: pull.number.unsigned_abs(),
                title: pull.title,
                url: pull.url,
                state: pull.state,
                is_draft: pull.is_draft,
            })
            .collect(),
    }
}

pub fn issue_detail(mut raw: Issue) -> GithubIssueGetResult {
    let comments = comments(raw.comments.take(), &raw.created_at);
    let avatar = raw.author.as_mut().and_then(|a| a.avatar_url.take());
    GithubIssueGetResult {
        body: raw.body.take().unwrap_or_default(),
        author_avatar_url: avatar,
        comments,
        issue: issue(raw),
    }
}

pub fn pr_conversation(raw: PullRequest) -> GithubPrConversation {
    let created = raw.created_at;
    let updated = raw.updated_at;
    GithubPrConversation {
        body: raw.body.unwrap_or_default(),
        comments: comments(raw.comments, &created),
        reviews: Nodes::list(raw.reviews)
            .enumerate()
            .map(|(index, review)| GithubPrReviewSummary {
                id: node_id(review.id, review.database_id, format!("review-{index}")),
                author: login(&review.author),
                author_avatar_url: review.author.and_then(|author| author.avatar_url),
                state: review.state.unwrap_or_else(|| "COMMENTED".to_string()),
                body: review.body.unwrap_or_default(),
                submitted_at: review.submitted_at.unwrap_or_else(|| updated.clone()),
                url: review.url,
            })
            .collect(),
    }
}

pub fn pr_overview(
    raw: PullRequest,
    settings: &Repository,
    behind_by: Option<u64>,
) -> GithubPrOverview {
    GithubPrOverview {
        mergeable: raw.mergeable,
        merge_state_status: raw.merge_state_status,
        review_decision: raw.review_decision,
        viewer_can_merge_as_admin: raw.viewer_can_merge_as_admin.unwrap_or(false),
        behind_by,
        merged_at: raw.merged_at,
        merged_by: raw.merged_by.and_then(|by| by.login),
        merge_commit_oid: raw
            .merge_commit
            .and_then(|commit| commit.abbreviated_oid.or(commit.oid)),
        closed_at: raw.closed_at,
        labels: labels(raw.labels),
        review_requests: Nodes::list(raw.review_requests)
            .filter_map(|request| {
                let reviewer = request.requested_reviewer?;
                let login = reviewer.login.or(reviewer.slug).filter(|l| !l.is_empty())?;
                Some(GithubPrReviewer {
                    login,
                    avatar_url: reviewer.avatar_url,
                })
            })
            .collect(),
        merge_settings: GithubPrMergeSettings {
            allowed_methods: allowed_merge_methods(settings),
        },
    }
}

fn checks(raw: &mut PullRequest) -> GithubChecksSummary {
    let nodes = Nodes::list(raw.commits.take())
        .next()
        .and_then(|node| node.commit)
        .and_then(|commit| commit.status_check_rollup)
        .and_then(|rollup| rollup.contexts)
        .and_then(|contexts| contexts.nodes)
        .unwrap_or_default();
    summarize_rollup(&nodes)
}

/// One row of a pull request list.
pub fn pr_list_item(mut raw: PullRequest, viewer: Option<&str>) -> GithubPr {
    let checks = checks(&mut raw);
    let author = login(&raw.author);
    let head_repository = head_repository(&raw);
    let comment_count = comment_count(&raw);
    let viewer = viewer.filter(|viewer| !viewer.is_empty());
    let review_requested = viewer.is_some()
        && Nodes::list(raw.review_requests).any(|request| {
            request
                .requested_reviewer
                .is_some_and(|reviewer| reviewer.login.as_deref() == viewer)
        });
    GithubPr {
        number: raw.number,
        title: raw.title,
        url: raw.url,
        state: raw.state,
        is_draft: raw.is_draft,
        head_ref_name: raw.head_ref_name,
        base_ref_name: raw.base_ref_name,
        updated_at: raw.updated_at,
        author,
        comment_count,
        additions: raw.additions.unwrap_or(0),
        deletions: raw.deletions.unwrap_or(0),
        head_sha: raw.head_ref_oid.unwrap_or_default(),
        head_repository,
        labels: Nodes::list(raw.labels)
            .map(|label| label.name.unwrap_or_default())
            .collect(),
        review_requested,
        checks,
    }
}

pub fn pr_commits(raw: PullRequest) -> GithubPrCommitsGetResult {
    GithubPrCommitsGetResult {
        commits: Nodes::list(raw.commits)
            .filter_map(|node| node.commit)
            .map(|commit| GithubPrCommit {
                abbrev: nerve_compat::utf16::slice(&commit.oid, 0, Some(7)),
                oid: commit.oid,
                message_headline: commit.message_headline.unwrap_or_default(),
                authored_date: commit.authored_date,
                author_name: Nodes::list(commit.authors).next().and_then(|a| a.name),
                author_login: commit
                    .author
                    .and_then(|author| author.user)
                    .and_then(|user| user.login),
                additions: commit.additions,
                deletions: commit.deletions,
            })
            .collect(),
    }
}

fn file_status(status: Option<&str>) -> GithubPrFileStatus {
    match status {
        Some("added") => GithubPrFileStatus::Added,
        Some("copied") => GithubPrFileStatus::Copied,
        Some("modified") => GithubPrFileStatus::Modified,
        Some("removed") => GithubPrFileStatus::Removed,
        Some("renamed") => GithubPrFileStatus::Renamed,
        Some("unchanged") => GithubPrFileStatus::Unchanged,
        _ => GithubPrFileStatus::Changed,
    }
}

pub fn pr_files(files: Vec<File>, limit: usize) -> Vec<GithubPrFile> {
    files
        .into_iter()
        .take(limit)
        .filter_map(|file| {
            Some(GithubPrFile {
                path: file.filename.filter(|name| !name.is_empty())?,
                previous_path: file.previous_filename,
                status: file_status(file.status.as_deref()),
                additions: file.additions.unwrap_or(0),
                deletions: file.deletions.unwrap_or(0),
                changes: file.changes.unwrap_or(0),
            })
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Document {
    Text(String),
    Binary,
    TooLarge,
    Missing,
}

pub fn document(blob: Option<Blob>, required: bool) -> Document {
    if !required {
        return Document::Text(String::new());
    }
    let Some(blob) = blob else {
        return Document::Missing;
    };
    if blob.is_truncated == Some(true)
        || blob.byte_size.is_some_and(|size| size > MAX_DOCUMENT_BYTES)
    {
        return Document::TooLarge;
    }
    match blob.text {
        Some(text) if blob.is_binary != Some(true) && !text.contains('\0') => Document::Text(text),
        _ => Document::Binary,
    }
}

pub fn rest_checks(runs: CheckRuns, status: CombinedStatus) -> GithubChecksSummary {
    let failed = [
        "failure",
        "timed_out",
        "cancelled",
        "action_required",
        "startup_failure",
    ];
    let runs = runs.check_runs.into_iter().map(|run| {
        let actions = run.app.as_ref().is_some_and(|app| {
            app.slug.as_deref() == Some("github-actions")
                || app.name.as_deref() == Some("GitHub Actions")
        });
        let conclusion = run.conclusion.as_deref().unwrap_or("");
        let summary = failed
            .contains(&conclusion)
            .then(|| run.output.and_then(|output| output.title))
            .flatten();
        let outcome = if run.status == "completed" {
            run.conclusion
        } else {
            Some(run.status)
        };
        CheckRunRaw {
            name: run.name,
            state: outcome.unwrap_or_else(|| "pending".to_string()),
            link: run.html_url,
            // Every Actions run reports the same app; only other apps add signal.
            workflow: if actions {
                None
            } else {
                run.app.and_then(|app| app.name)
            },
            summary,
            required: None,
            started_at: run.started_at,
            completed_at: run.completed_at,
        }
    });
    let statuses = status.statuses.into_iter().map(|item| CheckRunRaw {
        name: item.context,
        state: item.state,
        link: item.target_url,
        ..CheckRunRaw::default()
    });
    summarize_checks(runs.chain(statuses).collect())
}

#[cfg(test)]
#[path = "tests/mappers.rs"]
mod tests;
