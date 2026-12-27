//! The panel's summary of every GitHub repository in the project: what to
//! list and which state to show. A port of the web's
//! `pullRequestsOverview` (`pr-panel-sources.svelte.ts`).

use nerve_client::contracts::GithubPr;
use nerve_client::contracts::{GithubPrSnapshot, GithubPrSnapshotStatus};

use super::filters::{CheckoutGroup, Source};

/// One repository group and what the model holds for it.
pub struct RepoInput<'a> {
    pub group: &'a CheckoutGroup,
    pub snapshot: Option<&'a GithubPrSnapshot>,
    /// GitHub's answer to the filters, in place of a cut-off cached list.
    pub found: Option<&'a [GithubPr]>,
    pub loading: bool,
    pub refreshing: bool,
    pub error: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Until a snapshot answered.
    Loading,
    Ready,
    /// `gh` is not installed.
    Unavailable,
    Unauthenticated,
}

pub struct Overview<'a> {
    /// GitHub repositories of the project, deduplicated by remote.
    pub repository_count: usize,
    pub sources: Vec<Source<'a>>,
    pub status: Status,
    pub viewer: Option<String>,
    pub loading: bool,
    pub refreshing: bool,
    pub notice: Option<String>,
}

fn notice(status: GithubPrSnapshotStatus, error: Option<&str>) -> Option<String> {
    match status {
        GithubPrSnapshotStatus::RateLimited => {
            Some("Pull request updates are paused by GitHub\u{2019}s rate limit.".into())
        }
        GithubPrSnapshotStatus::Unavailable => Some("Pull request updates are unavailable.".into()),
        _ => error.map(str::to_string).or_else(|| {
            (status == GithubPrSnapshotStatus::Error)
                .then(|| "Pull request updates are temporarily unavailable.".into())
        }),
    }
}

pub fn overview<'a>(inputs: &[RepoInput<'a>]) -> Overview<'a> {
    let mut sources = Vec::new();
    let mut any_snapshot = false;
    let mut unavailable = false;
    let mut unauthenticated = false;
    let mut loading = false;
    let mut refreshing = false;
    let mut message: Option<String> = None;
    let mut viewer: Option<String> = None;
    for input in inputs {
        loading |= input.loading;
        refreshing |= input.refreshing;
        let Some(snapshot) = input.snapshot else {
            if message.is_none() {
                message = input.error.map(str::to_string);
            }
            continue;
        };
        any_snapshot = true;
        if viewer.is_none() {
            viewer = snapshot.viewer.clone();
        }
        match snapshot.status {
            GithubPrSnapshotStatus::Unavailable => unavailable = true,
            GithubPrSnapshotStatus::Unauthenticated => unauthenticated = true,
            status => {
                if message.is_none() {
                    message = notice(status, input.error);
                }
            }
        }
        sources.push(Source {
            key: input.group.key.clone(),
            name: input.group.name.clone(),
            repository: input.group.repository.clone(),
            prs: input.found.unwrap_or(&snapshot.prs),
            viewer: snapshot.viewer.clone(),
            checked_out: &input.group.checked_out,
            truncated: snapshot.truncated,
        });
    }
    Overview {
        repository_count: inputs.len(),
        sources,
        status: if unavailable {
            Status::Unavailable
        } else if unauthenticated {
            Status::Unauthenticated
        } else if any_snapshot {
            Status::Ready
        } else {
            Status::Loading
        },
        viewer,
        loading,
        refreshing,
        notice: message,
    }
}

#[cfg(test)]
#[path = "tests/overview.rs"]
mod tests;
