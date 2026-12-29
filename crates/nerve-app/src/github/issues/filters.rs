//! The Issues panel's list rules: search, quick filters, the filter menu,
//! grouping by repository and the remembered preferences.

use std::collections::{BTreeMap, HashSet};

use nerve_client::contracts::{GithubIssue, GithubIssueSnapshot, GithubPrSyncStatus};
use serde::{Deserialize, Serialize};

use crate::github::filters::{CheckoutGroup, Sort};
use crate::github::overview::Status;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quick {
    #[default]
    All,
    Assigned,
    Created,
}

/// Remembered per project: the quick filter and the filter menu.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub quick: Quick,
    /// An issue must have all of them.
    pub labels: Vec<String>,
    pub sort: Sort,
}

impl Preferences {
    /// How many menu settings differ from the defaults.
    pub fn active_count(&self) -> usize {
        self.labels.len() + usize::from(self.sort != Sort::default())
    }
}

/// One GitHub repository of the project and what is known of its issues.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub group: &'a CheckoutGroup,
    pub snapshot: Option<&'a GithubIssueSnapshot>,
    /// What GitHub's search found for the query beyond a cut-off list.
    pub found: &'a [GithubIssue],
    pub error: Option<&'a str>,
}

/// A repository's matching issues.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub repository: String,
    /// More issues are open than these, and no search looked for them.
    pub truncated: bool,
    pub issues: Vec<GithubIssue>,
}

/// The panel's list and state, worked out when something changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Overview {
    pub status: Status,
    pub groups: Vec<Group>,
    pub counts: [usize; 3],
    /// Any issue is open, whatever the filters.
    pub has_open: bool,
    /// Labels of the open issues, sorted.
    pub labels: Vec<String>,
    pub viewer: Option<String>,
    /// Why the lists may be old.
    pub notice: Option<String>,
    /// No list was ever read, for the reason in `notice`.
    pub failed: bool,
}

/// Case-insensitive: every word must be in the title, a label, the author, the
/// repository, or start the number (with or without `#`).
fn matches_search(query: &str, repository: &str, issue: &GithubIssue) -> bool {
    let author = issue.author.as_deref().unwrap_or_default();
    let labels = issue.labels.iter().map(|label| label.name.as_str());
    let fields: Vec<String> = [repository, &issue.title, author]
        .into_iter()
        .chain(labels)
        .map(str::to_lowercase)
        .collect();
    let number = issue.number.to_string();
    query.to_lowercase().split_whitespace().all(|word| {
        let digits = word.strip_prefix('#').unwrap_or(word);
        fields.iter().any(|field| field.contains(word))
            || (!digits.is_empty() && number.starts_with(digits))
    })
}

fn passes(issue: &GithubIssue, viewer: Option<&str>, quick: Quick, labels: &[String]) -> bool {
    let is_viewer = |login: &str| viewer.is_some_and(|v| v.eq_ignore_ascii_case(login));
    let has = |label: &String| {
        let mut names = issue.labels.iter();
        names.any(|found| found.name.eq_ignore_ascii_case(label))
    };
    issue.state == "OPEN"
        && match quick {
            Quick::All => true,
            Quick::Assigned => issue.assignees.iter().any(|a| is_viewer(&a.login)),
            Quick::Created => issue.author.as_deref().is_some_and(is_viewer),
        }
        && labels.iter().all(has)
}

/// The snapshot answers what is open; before the first read it does not.
fn answered(snapshot: &GithubIssueSnapshot) -> bool {
    snapshot.updated_at.is_some() || snapshot.status != GithubPrSyncStatus::Stale
}

fn notice(source: &Source) -> Option<String> {
    let text = match source.snapshot.map(|snapshot| snapshot.status) {
        Some(GithubPrSyncStatus::RateLimited) => {
            "Issue updates are paused by GitHub\u{2019}s rate limit."
        }
        Some(GithubPrSyncStatus::Error) => "Issue updates are temporarily unavailable.",
        _ => source.error?,
    };
    Some(text.to_string())
}

/// Filters and orders the issues per repository. Repositories sort by name;
/// those without matches are left out.
pub fn overview(sources: &[Source], preferences: &Preferences, query: &str) -> Overview {
    let statuses: Vec<GithubPrSyncStatus> = sources
        .iter()
        .filter_map(|source| source.snapshot.filter(|s| answered(s)))
        .map(|snapshot| snapshot.status)
        .collect();
    let any = |status| statuses.contains(&status);
    let status = if any(GithubPrSyncStatus::Unavailable) {
        Status::Unavailable
    } else if any(GithubPrSyncStatus::Unauthenticated) {
        Status::Unauthenticated
    } else if statuses.is_empty() && !sources.iter().any(|source| source.error.is_some()) {
        Status::Loading
    } else {
        Status::Ready
    };
    let mut counts = [0; 3];
    let mut has_open = false;
    let mut labels = BTreeMap::new();
    let mut groups = Vec::new();
    for source in sources {
        let Some(snapshot) = source.snapshot else {
            continue;
        };
        let viewer = snapshot.viewer.as_deref();
        for issue in &snapshot.issues {
            has_open = true;
            for label in &issue.labels {
                let name = label.name.clone();
                labels.entry(name.to_lowercase()).or_insert(name);
            }
            let quick = [Quick::All, Quick::Assigned, Quick::Created];
            for (count, quick) in counts.iter_mut().zip(quick) {
                *count += usize::from(passes(issue, viewer, quick, &preferences.labels));
            }
        }
        let listed = snapshot
            .issues
            .iter()
            .filter(|issue| matches_search(query, &source.group.name, issue));
        let known: HashSet<u64> = snapshot.issues.iter().map(|issue| issue.number).collect();
        // GitHub also searches the text, so its answers match by definition.
        let found = source
            .found
            .iter()
            .filter(|issue| !known.contains(&issue.number));
        let mut issues: Vec<GithubIssue> = listed
            .chain(found)
            .filter(|issue| passes(issue, viewer, preferences.quick, &preferences.labels))
            .cloned()
            .collect();
        issues.sort_by(|a, b| {
            let order = b.updated_at.cmp(&a.updated_at);
            let order = match preferences.sort {
                Sort::UpdatedDesc => order,
                Sort::UpdatedAsc => order.reverse(),
            };
            order.then_with(|| b.number.cmp(&a.number))
        });
        if !issues.is_empty() {
            groups.push(Group {
                name: source.group.name.clone(),
                repository: source.group.repository.clone(),
                truncated: snapshot.truncated && query.is_empty(),
                issues,
            });
        }
    }
    groups.sort_by_key(|group| (group.name.to_lowercase(), group.repository.clone()));
    let read = |source: &Source| source.snapshot.is_some_and(|s| s.updated_at.is_some());
    Overview {
        status,
        groups,
        counts,
        has_open,
        labels: labels.into_values().collect(),
        viewer: sources
            .iter()
            .find_map(|source| source.snapshot?.viewer.clone()),
        notice: sources.iter().find_map(notice),
        failed: status == Status::Ready && !sources.iter().any(read),
    }
}

#[cfg(test)]
#[path = "tests/filters.rs"]
mod tests;
