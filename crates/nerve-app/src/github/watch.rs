//! What this session asks the daemon to watch. Surfaces (the PR panel, PR
//! tabs, the Git panel) each declare their interest in a repository; the
//! daemon gets the merged demand. A port of the web's `pr-store-model.ts`
//! (`mergePrInterests`, `acceptSnapshot`).

use std::collections::BTreeMap;

/// One surface's demand for a repository's pull requests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Interest {
    /// Repository path in the project.
    pub repo: String,
    /// The surface is on screen.
    pub visible: bool,
    /// The PR list is shown.
    pub list: bool,
    /// The branch whose PR is shown (the Git panel's branch section).
    pub branch: Option<String>,
    /// PRs open in tabs.
    pub prs: Vec<u64>,
    /// The focused PR tab.
    pub active_pr: Option<u64>,
}

/// The merged demand of every interest in one repository.
pub fn merge_interests(interests: &[&Interest], window_visible: bool) -> Option<Interest> {
    let first = interests.first()?;
    let shown: Vec<&&Interest> = interests.iter().filter(|i| i.visible).collect();
    let mut prs: Vec<u64> = interests
        .iter()
        .flat_map(|i| i.prs.iter().copied())
        .collect();
    prs.sort_unstable();
    prs.dedup();
    Some(Interest {
        repo: first.repo.clone(),
        visible: window_visible && !shown.is_empty(),
        list: interests.iter().any(|i| i.list),
        branch: shown
            .iter()
            .find_map(|i| i.branch.clone())
            .or_else(|| interests.iter().find_map(|i| i.branch.clone())),
        prs,
        active_pr: shown.iter().find_map(|i| i.active_pr),
    })
}

/// What to send so the daemon's demand matches `wanted`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub clear: Vec<String>,
    pub sync: Vec<Interest>,
}

pub fn plan(wanted: &BTreeMap<String, Interest>, sent: &BTreeMap<String, Interest>) -> Plan {
    Plan {
        clear: sent
            .keys()
            .filter(|repo| !wanted.contains_key(*repo))
            .cloned()
            .collect(),
        sync: wanted
            .iter()
            .filter(|(repo, interest)| sent.get(*repo) != Some(interest))
            .map(|(_, interest)| interest.clone())
            .collect(),
    }
}

/// A snapshot replaces the held one unless the held one is newer.
pub fn accepts(held_revision: Option<u64>, incoming_revision: u64) -> bool {
    held_revision.is_none_or(|held| held <= incoming_revision)
}

#[cfg(test)]
#[path = "tests/watch.rs"]
mod tests;
