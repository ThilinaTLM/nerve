//! One probe cycle of one remote: availability, the conditional list read, the
//! summaries that moved, then the checks still running.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use nerve_contracts::{GithubPr, GithubPrSyncStatus};
use nerve_git::cli::GitError;
use reqwest::header::HeaderMap;
use serde_json::{Value, json};
use url::Url;

use super::checks::{CheckRuns, CommitStatus, summarize_rest_checks};
use super::policy::{PrDemand, retain_prs};
use super::service::{Checks, Entry, Inner, State};
use crate::git::Error;
use crate::git::{PrAvailability, PrSummaries, PullProbeRow};
use crate::github::api::{ApiFailure, Probe};

/// The entry is gone, or the service closed.
struct Stop;

enum Failure {
    Stop,
    Api(ApiFailure),
}

impl From<Stop> for Failure {
    fn from(_: Stop) -> Self {
        Self::Stop
    }
}

impl From<ApiFailure> for Failure {
    fn from(failure: ApiFailure) -> Self {
        Self::Api(failure)
    }
}

/// The path a cycle reads through.
struct Representative {
    path: String,
    project_id: String,
    repo: String,
}

fn headers_of(probe: &Probe) -> &HeaderMap {
    match probe {
        Probe::NotModified { headers } | Probe::Changed { headers, .. } => headers,
    }
}

fn invalid(message: &str) -> ApiFailure {
    Error::workflow(502, "GH_API_FAILED", message).into()
}

fn parse<T: serde::de::DeserializeOwned>(body: Value) -> Result<T, ApiFailure> {
    serde_json::from_value(body).map_err(|_| invalid("Unexpected GitHub response."))
}

fn fingerprint(row: &PullProbeRow) -> String {
    json!([row.updated_at, row.state, row.head.sha]).to_string()
}

fn number_of(number: i64) -> u64 {
    number.unsigned_abs()
}

/// `prs` with those of `next` replacing the same numbers.
fn merge(prs: impl IntoIterator<Item = GithubPr>, next: Vec<GithubPr>) -> Vec<GithubPr> {
    let mut merged: Vec<GithubPr> = prs.into_iter().collect();
    let mut index: HashMap<i64, usize> = merged
        .iter()
        .enumerate()
        .map(|(at, pr)| (pr.number, at))
        .collect();
    for pr in next {
        match index.get(&pr.number) {
            Some(at) => merged[*at] = pr,
            None => {
                index.insert(pr.number, merged.len());
                merged.push(pr);
            }
        }
    }
    merged
}

fn entry<'a>(state: &'a mut State, key: &str, id: u64) -> Result<&'a mut Entry, Stop> {
    state
        .entries
        .get_mut(key)
        .filter(|entry| entry.id == id)
        .ok_or(Stop)
}

impl Inner {
    fn observe(&self, state: &mut State, key: &str, id: u64, probe: &Probe) -> Result<(), Stop> {
        let headers = headers_of(probe);
        let entry = entry(state, key, id)?;
        let interval: i64 = headers
            .get("x-poll-interval")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(0);
        entry.poll_interval_ms = entry.poll_interval_ms.max(interval.saturating_mul(1000));
        let host = entry.host.clone();
        self.budgets.with(&host, |budget| budget.observe(headers));
        Ok(())
    }

    /// The first path with demand, else the first path.
    fn representative(&self, key: &str, id: u64) -> Result<Representative, Stop> {
        let mut state = self.state();
        let paths = entry(&mut state, key, id)?.paths.clone();
        let path = paths
            .iter()
            .find(|path| !state.watches.demands(path).is_empty())
            .or_else(|| paths.first())
            .ok_or(Stop)?;
        let found = state.refs.get(path).ok_or(Stop)?;
        Ok(Representative {
            path: path.clone(),
            project_id: found.project_id.clone(),
            repo: found.repo.clone(),
        })
    }

    pub(super) async fn fetch(self: &Arc<Self>, key: &str, id: u64, force: bool) {
        let Err(Failure::Api(failure)) = self.cycle(key, id, force).await else {
            return;
        };
        let mut state = self.state();
        if self.cancel.is_cancelled() {
            return;
        }
        let Ok(found) = entry(&mut state, key, id) else {
            return;
        };
        let mut snapshot = found.snapshot.clone();
        let code = match &failure.error {
            Error::Git(GitError::Workflow(error)) => Some(error.code.to_string()),
            _ => None,
        };
        match code.as_deref() {
            Some(
                code @ ("GH_AUTH_REQUIRED"
                | "GH_CLI_UNAVAILABLE"
                | "GH_NO_GITHUB_REMOTE"
                | "GH_NO_REMOTE"),
            ) if failure.rate_limit.is_none() => {
                found.signal_at = None;
                snapshot.status = if code == "GH_AUTH_REQUIRED" {
                    GithubPrSyncStatus::Unauthenticated
                } else {
                    GithubPrSyncStatus::Unavailable
                };
                snapshot.retry_at = None;
            }
            _ => {
                let now = self.now();
                // A rate limit blocks every repository of the host.
                let retry_at = match &failure.rate_limit {
                    Some(headers) => {
                        snapshot.status = GithubPrSyncStatus::RateLimited;
                        let host = found.host.clone();
                        let until = self.budgets.with(&host, |b| b.limited(now, headers));
                        until.unwrap_or(now + 60_000)
                    }
                    None => {
                        snapshot.status = GithubPrSyncStatus::Error;
                        found.backoff_until = Some(now + 60_000);
                        now + 60_000
                    }
                };
                snapshot.retry_at = nerve_compat::date::to_iso_string(retry_at);
            }
        }
        self.publish(&mut state, key, snapshot);
    }

    async fn cycle(self: &Arc<Self>, key: &str, id: u64, force: bool) -> Result<(), Failure> {
        let at = self.representative(key, id)?;
        let (status, url) = self
            .source
            .availability(self.cancel.clone(), &at.project_id, &at.repo)
            .await?;
        let (policy, demands, due) = {
            let mut state = self.state();
            entry(&mut state, key, id)?;
            let remote = url.as_deref().and_then(|url| Url::parse(url).ok());
            let remote_key = match &remote {
                Some(url) => {
                    format!("{}{}", url.host_str().unwrap_or_default(), url.path()).to_lowercase()
                }
                None => format!("path:{}", at.path),
            };
            if remote_key != key {
                // The remote changed since the path was bound: go on with the new one.
                if let Some(found) = state.refs.get_mut(&at.path) {
                    found.resolved_at = self.now();
                }
                self.move_to(&mut state, &at.path, &remote_key);
                if let Some(next) = state.refs.get(&at.path).and_then(|f| f.entry.clone()) {
                    self.signal_entry(&mut state, &next);
                }
                return Ok(());
            }
            let mut snapshot = entry(&mut state, key, id)?.snapshot.clone();
            snapshot.repository_url = url;
            self.publish(&mut state, key, snapshot);
            if status != PrAvailability::Ready {
                let found = entry(&mut state, key, id)?;
                found.signal_at = None;
                let mut snapshot = found.snapshot.clone();
                snapshot.status = match status {
                    PrAvailability::Unauthenticated => GithubPrSyncStatus::Unauthenticated,
                    _ => GithubPrSyncStatus::Unavailable,
                };
                self.publish(&mut state, key, snapshot);
                return Ok(());
            }
            let policy = self.policy(&mut state, key).ok_or(Stop)?;
            let demands = Self::demands(&state, key);
            let now = self.now();
            let due = force
                || entry(&mut state, key, id)?.last_probe.is_none()
                || policy.repo_at.is_some_and(|repo_at| repo_at <= now);
            (policy, demands, due)
        };
        if due {
            self.read_repository(key, id, force, &at, &demands).await?;
        }
        let shas = self.unsettled(&self.state(), key);
        for sha in shas {
            let previous = entry(&mut self.state(), key, id)?.checks.get(&sha).cloned();
            if !force
                && previous
                    .as_ref()
                    .is_some_and(|p| self.now() - p.at < policy.checks_interval)
            {
                continue;
            }
            let previous = previous.unwrap_or_else(|| Checks {
                first_at: self.now(),
                ..Checks::default()
            });
            let etags = (previous.runs_tag.clone(), previous.status_tag.clone());
            let (runs, status) = self
                .source
                .probe_checks(self.cancel.clone(), &at.project_id, &at.repo, &sha, etags)
                .await?;
            let mut state = self.state();
            self.observe(&mut state, key, id, &runs)?;
            self.observe(&mut state, key, id, &status)?;
            let mut next = previous;
            if let Probe::Changed { etag, body, .. } = runs {
                next.runs = parse::<CheckRuns>(body)?.check_runs;
                next.runs_tag = etag;
            }
            if let Probe::Changed { etag, body, .. } = status {
                next.status = parse::<CommitStatus>(body)?;
                next.status_tag = etag;
            }
            next.at = self.now();
            let summary = summarize_rest_checks(&next.runs, &next.status);
            let found = entry(&mut state, key, id)?;
            found.checks.insert(sha.clone(), next);
            let mut snapshot = found.snapshot.clone();
            for pr in snapshot.prs.iter_mut().filter(|pr| pr.head_sha == sha) {
                pr.checks = summary.clone();
            }
            self.publish(&mut state, key, snapshot);
        }
        let mut state = self.state();
        let found = entry(&mut state, key, id)?;
        found.backoff_until = None;
        let (host, mut snapshot) = (found.host.clone(), found.snapshot.clone());
        let now = self.now();
        let low = self.budgets.with(&host, |budget| {
            budget.succeeded();
            budget.low(now)
        });
        snapshot.status = if low == Some(true) {
            GithubPrSyncStatus::RateLimited
        } else {
            GithubPrSyncStatus::Fresh
        };
        snapshot.retry_at = None;
        snapshot.updated_at = nerve_compat::date::to_iso_string(now);
        self.publish(&mut state, key, snapshot);
        Ok(())
    }

    /// Reads the pull requests that moved; all open ones when the set changed.
    async fn read_repository(
        self: &Arc<Self>,
        key: &str,
        id: u64,
        force: bool,
        at: &Representative,
        demands: &[PrDemand],
    ) -> Result<(), Failure> {
        let mut branches: Vec<String> = Vec::new();
        for branch in demands.iter().filter_map(|demand| demand.branch.as_ref()) {
            if !branch.is_empty() && !branches.contains(branch) {
                branches.push(branch.clone());
            }
        }
        let (requested, etag) = {
            let mut state = self.state();
            let found = entry(&mut state, key, id)?;
            found.signal_at = None;
            let etag = found.etag.clone().filter(|_| !force);
            (std::mem::take(&mut found.requested), etag)
        };
        let probe = self
            .source
            .probe_pulls(self.cancel.clone(), &at.project_id, &at.repo, etag)
            .await?;
        let (tag, rows) = {
            let mut state = self.state();
            self.observe(&mut state, key, id, &probe)?;
            match probe {
                Probe::NotModified { .. } => (None, None),
                Probe::Changed { etag, body, .. } => {
                    (Some(etag), Some(parse::<Vec<PullProbeRow>>(body)?))
                }
            }
        };
        let (branch_requests, changed, reconcile, known) = {
            let mut state = self.state();
            let found = entry(&mut state, key, id)?;
            let branch_requests = std::mem::take(&mut found.branch_requests);
            let changed: Vec<&PullProbeRow> = rows
                .iter()
                .flatten()
                .filter(|row| {
                    found.fingerprints.get(&(row.number as i64)) != Some(&fingerprint(row))
                })
                .collect();
            let reconcile = found.snapshot.updated_at.is_none()
                || force
                || changed.iter().any(|row| {
                    let open = found
                        .snapshot
                        .prs
                        .iter()
                        .find(|pr| pr.number == row.number as i64)
                        .map(|pr| pr.state == "OPEN");
                    if row.state == "open" {
                        open != Some(true)
                    } else {
                        open == Some(true)
                    }
                });
            let changed: Vec<u64> = changed.iter().map(|row| row.number).collect();
            let known: Vec<i64> = found.snapshot.prs.iter().map(|pr| pr.number).collect();
            (branch_requests, changed, reconcile, known)
        };
        let summaries = |numbers: Option<Vec<u64>>, branches: Vec<String>| {
            self.source.summaries(
                self.cancel.clone(),
                &at.project_id,
                &at.repo,
                numbers,
                branches,
            )
        };
        let mut seen = HashSet::new();
        if reconcile {
            let full = summaries(None, branches).await?;
            let listed: HashSet<i64> = full.prs.iter().map(|pr| pr.number).collect();
            let watched: Vec<u64> = requested
                .into_iter()
                .chain(demands.iter().flat_map(|d| d.prs.iter().copied()))
                .chain(known.into_iter().filter(|n| !listed.contains(n)))
                .map(number_of)
                .filter(|number| seen.insert(*number))
                .collect();
            let extra = if watched.is_empty() {
                Vec::new()
            } else {
                summaries(Some(watched), Vec::new()).await?.prs
            };
            let PrSummaries {
                prs,
                viewer,
                truncated,
            } = full;
            let prs = merge(merge(Vec::new(), prs), extra);
            let mut state = self.state();
            let mut snapshot = entry(&mut state, key, id)?.snapshot.clone();
            snapshot.viewer = Some(viewer);
            snapshot.truncated = truncated;
            snapshot.prs = retain_prs(&prs, demands);
            self.publish(&mut state, key, snapshot);
        } else {
            let numbers: Vec<u64> = requested
                .into_iter()
                .map(number_of)
                .chain(changed)
                .filter(|number| seen.insert(*number))
                .collect();
            if !numbers.is_empty() || !branch_requests.is_empty() {
                let batch = summaries(Some(numbers), branch_requests).await?;
                let mut state = self.state();
                let mut snapshot = entry(&mut state, key, id)?.snapshot.clone();
                let prs = merge(std::mem::take(&mut snapshot.prs), batch.prs);
                snapshot.viewer = Some(batch.viewer);
                snapshot.prs = retain_prs(&prs, demands);
                self.publish(&mut state, key, snapshot);
            }
        }
        let mut state = self.state();
        let now = self.now();
        let found = entry(&mut state, key, id)?;
        if let (Some(tag), Some(rows)) = (tag, rows) {
            found.etag = tag;
            found.fingerprints = rows
                .iter()
                .map(|row| (row.number as i64, fingerprint(row)))
                .collect();
        }
        found.last_probe = Some(now);
        Ok(())
    }
}
