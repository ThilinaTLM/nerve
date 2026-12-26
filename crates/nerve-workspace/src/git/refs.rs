//! Branch lists and the base branch, from a metadata read.

use std::collections::HashSet;

use nerve_contracts::GitBranchSummary;
use nerve_git::git::Reference;

use super::read::Metadata;

const BASE_CANDIDATES: [&str; 3] = ["main", "master", "develop"];
const ORIGIN: &str = "refs/remotes/origin/";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefSnapshot {
    pub refs: HashSet<String>,
    pub origin_head: Option<String>,
    pub head_branch: Option<String>,
}

impl RefSnapshot {
    pub fn new(refs: &[Reference], head_branch: Option<&str>) -> Self {
        let mut snapshot = Self {
            head_branch: head_branch.map(str::to_string),
            ..Self::default()
        };
        for reference in refs {
            if !reference.name.starts_with("refs/heads/") && !reference.name.starts_with(ORIGIN) {
                continue;
            }
            snapshot.refs.insert(reference.name.clone());
            if reference.name == "refs/remotes/origin/HEAD"
                && let Some(target) = &reference.symbolic_target
            {
                snapshot.origin_head = Some(target.clone());
            }
        }
        snapshot
    }

    pub fn has_branch(&self, name: &str) -> bool {
        self.refs.contains(&format!("refs/heads/{name}"))
            || self.refs.contains(&format!("{ORIGIN}{name}"))
    }

    fn known_base(&self) -> Option<String> {
        let origin = self
            .origin_head
            .as_deref()
            .and_then(|head| head.strip_prefix(ORIGIN));
        if let Some(name) = origin.filter(|name| !name.is_empty()) {
            return Some(name.to_string());
        }
        BASE_CANDIDATES
            .into_iter()
            .find(|name| self.has_branch(name))
            .map(str::to_string)
    }

    pub fn base_branch(&self) -> String {
        self.known_base()
            .or_else(|| self.head_branch.clone())
            .unwrap_or_else(|| "main".to_string())
    }

    pub fn comparison_base_ref(&self, base: &str) -> String {
        let remote = format!("{ORIGIN}{base}");
        if self.refs.contains(&remote) || self.origin_head.as_deref() == Some(&remote) {
            return remote;
        }
        let local = format!("refs/heads/{base}");
        if self.refs.contains(&local) {
            local
        } else {
            base.to_string()
        }
    }
}

/// The current branch first, then local before remote, by name.
pub fn branches(metadata: &Metadata) -> Vec<GitBranchSummary> {
    let mut branches: Vec<GitBranchSummary> = metadata
        .refs
        .iter()
        .filter_map(|reference| {
            let (name, remote) = match reference.name.strip_prefix("refs/remotes/") {
                Some(name) => (name, true),
                None => (reference.name.strip_prefix("refs/heads/")?, false),
            };
            if remote && name.ends_with("/HEAD") {
                return None;
            }
            Some(GitBranchSummary {
                name: name.to_string(),
                current: !remote && metadata.branch.head.as_deref() == Some(name),
                remote,
                upstream: reference.upstream.clone(),
                updated_at: reference
                    .commit_timestamp_seconds
                    .and_then(|seconds| nerve_compat::date::to_iso_string(seconds * 1000)),
            })
        })
        .collect();
    branches.sort_by(|a, b| {
        b.current
            .cmp(&a.current)
            .then(a.remote.cmp(&b.remote))
            .then_with(|| nerve_compat::order::locale_compare(&a.name, &b.name))
    });
    branches
}
