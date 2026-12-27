//! What to watch, what to keep and when to ask again. Pure: callers pass the clock.

use std::collections::{HashMap, HashSet};

use nerve_contracts::GithubPr;

/// One connection's interest in one repository path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrDemand {
    pub visible: bool,
    pub list: bool,
    pub prs: Vec<i64>,
    pub branch: Option<String>,
    pub active_pr: Option<i64>,
}

impl PrDemand {
    fn names(&self, number: i64) -> bool {
        self.prs.contains(&number) || self.active_pr == Some(number)
    }
}

#[derive(Debug, Default)]
pub struct WatchRegistry {
    owners: HashMap<String, HashMap<String, PrDemand>>,
}

impl WatchRegistry {
    pub fn sync(&mut self, owner: &str, key: &str, demand: PrDemand) {
        self.owners
            .entry(owner.to_string())
            .or_default()
            .insert(key.to_string(), demand);
    }

    pub fn get(&self, owner: &str, key: &str) -> Option<&PrDemand> {
        self.owners.get(owner)?.get(key)
    }

    /// Forgets one path of an owner, or the owner.
    pub fn clear(&mut self, owner: &str, key: Option<&str>) {
        match key {
            Some(key) => {
                if let Some(watches) = self.owners.get_mut(owner) {
                    watches.remove(key);
                    if watches.is_empty() {
                        self.owners.remove(owner);
                    }
                }
            }
            None => {
                self.owners.remove(owner);
            }
        }
    }

    pub fn demands(&self, key: &str) -> Vec<PrDemand> {
        self.owners
            .values()
            .filter_map(|watches| watches.get(key).cloned())
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.owners.is_empty()
    }
}

pub fn shown_prs<'a>(prs: &'a [GithubPr], demands: &[PrDemand]) -> Vec<&'a GithubPr> {
    prs.iter()
        .filter(|pr| {
            demands.iter().any(|demand| {
                demand.visible
                    && (demand.list
                        || demand.names(pr.number)
                        || demand.branch.as_deref() == Some(&pr.head_ref_name))
            })
        })
        .collect()
}

/// The explicit demands of a path plus its workspace-reported branch, which is
/// visible when the path is.
pub fn with_branch_demand(mut real: Vec<PrDemand>, branch: Option<&str>) -> Vec<PrDemand> {
    let Some(branch) = branch.filter(|branch| !branch.is_empty()) else {
        return real;
    };
    if real
        .iter()
        .any(|demand| demand.branch.as_deref() == Some(branch))
    {
        return real;
    }
    real.push(PrDemand {
        visible: real.iter().any(|demand| demand.visible),
        branch: Some(branch.to_string()),
        ..PrDemand::default()
    });
    real
}

/// Heads whose checks need REST probes. Summaries already carry checks, so a
/// visible list costs nothing extra; only pending checks, and focused pull
/// requests whose new head may not have reported checks yet, are probed.
/// `first_probes` holds when each head was first probed.
pub fn unsettled_prs<'a>(
    now: i64,
    prs: &'a [GithubPr],
    demands: &[PrDemand],
    first_probes: impl Fn(&str) -> Option<i64>,
) -> Vec<&'a GithubPr> {
    let focused = |pr: &GithubPr| {
        demands.iter().any(|demand| {
            demand.visible
                && (demand.names(pr.number) || demand.branch.as_deref() == Some(&pr.head_ref_name))
        })
    };
    shown_prs(prs, demands)
        .into_iter()
        .filter(|pr| {
            if pr.head_sha.is_empty() {
                return false;
            }
            if pr.checks.pending > 0 {
                return true;
            }
            if pr.state != "OPEN" || !focused(pr) {
                return false;
            }
            first_probes(&pr.head_sha)
                .is_none_or(|first| pr.checks.total == 0 && now - first < 60_000)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Hot,
    Awaiting,
    Warm,
    Cold,
}

#[derive(Debug, Default)]
pub struct ProbeInput<'a> {
    pub now: i64,
    pub last_probe: Option<i64>,
    pub demands: &'a [PrDemand],
    pub prs: &'a [GithubPr],
    pub awaiting_since: Option<i64>,
    pub signal_at: Option<i64>,
    pub backoff_until: Option<i64>,
    pub poll_interval_ms: i64,
    /// Remaining requests and the limit, given when the budget is low.
    pub budget: Option<(u64, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbePolicy {
    pub tier: Tier,
    pub repo_at: Option<i64>,
    pub checks_interval: i64,
}

pub fn next_pr_probe(input: &ProbeInput<'_>) -> ProbePolicy {
    let pending = shown_prs(input.prs, input.demands)
        .iter()
        .any(|pr| pr.checks.pending > 0);
    let awaiting = input
        .awaiting_since
        .filter(|since| input.now - since < 600_000);
    let visible = input.demands.iter().any(|demand| demand.visible);
    let tier = if pending {
        Tier::Hot
    } else if awaiting.is_some() {
        Tier::Awaiting
    } else if visible {
        Tier::Warm
    } else {
        Tier::Cold
    };
    let stretch = match input.budget {
        Some((remaining, limit)) if limit > 0 && (remaining as f64 / limit as f64) < 0.2 => 4,
        _ => 1,
    };
    let base = match tier {
        Tier::Hot => 30_000,
        Tier::Awaiting if awaiting.is_some_and(|since| input.now - since < 60_000) => 10_000,
        Tier::Awaiting => 30_000,
        Tier::Warm | Tier::Cold => 60_000,
    };
    let interval = input.poll_interval_ms.max(base) * stretch;
    let mut repo_at =
        (tier != Tier::Cold).then(|| input.last_probe.map_or(input.now, |last| last + interval));
    if let Some(signal_at) = input.signal_at {
        repo_at = Some(repo_at.map_or(signal_at + 2_000, |at| at.min(signal_at + 2_000)));
    }
    let repo_at = repo_at.map(|at| at.max(input.backoff_until.unwrap_or(0)));
    ProbePolicy {
        tier,
        repo_at,
        checks_interval: input.poll_interval_ms.max(10_000) * stretch,
    }
}

/// The open pull requests (at most 100, watched ones first) and the closed ones
/// somebody watches.
pub fn retain_prs(prs: &[GithubPr], demands: &[PrDemand]) -> Vec<GithubPr> {
    let branch_latest: HashSet<i64> = demands
        .iter()
        .filter_map(|demand| demand.branch.as_deref().filter(|branch| !branch.is_empty()))
        .filter_map(|branch| {
            prs.iter()
                .filter(|pr| pr.head_ref_name == branch)
                .min_by(|a, b| b.updated_at.cmp(&a.updated_at))
                .map(|pr| pr.number)
        })
        .collect();
    let retained = |pr: &GithubPr| {
        branch_latest.contains(&pr.number) || demands.iter().any(|demand| demand.names(pr.number))
    };
    let mut kept: Vec<&GithubPr> = prs.iter().filter(|pr| pr.state == "OPEN").collect();
    kept.sort_by(|a, b| {
        retained(b)
            .cmp(&retained(a))
            .then_with(|| b.updated_at.cmp(&a.updated_at))
    });
    kept.truncate(100);
    kept.extend(prs.iter().filter(|pr| pr.state != "OPEN" && retained(pr)));
    kept.sort_by_key(|pr| std::cmp::Reverse(pr.number));
    kept.into_iter().cloned().collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrDiff {
    pub changed: Vec<u64>,
    pub removed: Vec<u64>,
    pub checks_changed: Vec<u64>,
}

pub fn diff_prs(before: &[GithubPr], after: &[GithubPr]) -> PrDiff {
    let previous: HashMap<i64, &GithubPr> = before.iter().map(|pr| (pr.number, pr)).collect();
    let current: HashSet<i64> = after.iter().map(|pr| pr.number).collect();
    let number = |pr: &GithubPr| pr.number.unsigned_abs();
    PrDiff {
        changed: after
            .iter()
            .filter(|pr| previous.get(&pr.number) != Some(pr))
            .map(number)
            .collect(),
        removed: before
            .iter()
            .filter(|pr| !current.contains(&pr.number))
            .map(number)
            .collect(),
        checks_changed: after
            .iter()
            .filter(|pr| previous.get(&pr.number).map(|old| &old.checks) != Some(&pr.checks))
            .map(number)
            .collect(),
    }
}
