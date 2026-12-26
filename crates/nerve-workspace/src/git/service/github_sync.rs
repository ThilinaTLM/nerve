//! The reads of pull request synchronization: one query for the summaries and
//! conditional probes that cost nothing when nothing moved.

use nerve_compat::json::WholeNumber as _;
use nerve_contracts::GithubPr;
use nerve_git::lanes::GitCtx;
use serde::Deserialize;
use serde_json::{Value, json};

use super::GitService;
use super::github::{encode, parse};
use crate::git::Error;
use crate::github::api::{ApiFailure, Probe};
use crate::github::mappers::pr_list_item;
use crate::github::queries::{CHECK_FIELDS, CORE_FIELDS};
use crate::github::raw::{Nodes, PullRequest};

const OPEN_LIMIT: u64 = 100;

fn summary_fields() -> String {
    format!(
        "{CORE_FIELDS} {CHECK_FIELDS}
 labels(first: 100) {{ nodes {{ name color }} }}
 reviewRequests(first: 100) {{ nodes {{ requestedReviewer {{ ... on User {{ login }} }} }} }}"
    )
}

#[derive(Debug)]
pub struct PrSummaries {
    pub prs: Vec<GithubPr>,
    pub viewer: String,
    /// There are more open pull requests than were read.
    pub truncated: bool,
}

#[derive(Debug, Deserialize)]
pub struct ProbeHead {
    #[serde(rename = "ref")]
    pub ref_: String,
    pub sha: String,
}

#[derive(Debug, Deserialize)]
pub struct PullProbeRow {
    pub number: u64,
    pub updated_at: String,
    pub state: String,
    pub head: ProbeHead,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PrAvailability {
    Ready,
    /// No GitHub remote, or no `gh`.
    Unavailable,
    Unauthenticated,
}

impl GitService {
    /// Local remote and `gh`'s token only; never spends an API request.
    pub async fn pr_sync_availability(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        repo: &str,
    ) -> Result<(PrAvailability, Option<String>), Error> {
        let dir = self.resolve_repo_dir(project_id, repo).await?;
        let stable = self.stable_metadata(ctx, &dir).await?;
        let Some(repository) = &stable.remote_state.github_repository else {
            return Ok((PrAvailability::Unavailable, None));
        };
        let url = format!(
            "https://github.com/{}/{}",
            repository.owner, repository.repo
        );
        let status = match self.github().authenticate(&ctx.cancel).await {
            Ok(()) => PrAvailability::Ready,
            Err(failure) if failure.error.is_cancelled() => return Err(failure.error),
            Err(failure) => match failure.error {
                Error::Git(nerve_git::cli::GitError::Workflow(error))
                    if error.code == "GH_CLI_UNAVAILABLE" =>
                {
                    PrAvailability::Unavailable
                }
                _ => PrAvailability::Unauthenticated,
            },
        };
        Ok((status, Some(url)))
    }

    /// The pull requests `numbers`, or the open ones; plus the newest of each
    /// branch in `branches`.
    pub async fn fetch_pr_summaries(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        repo: &str,
        numbers: Option<&[u64]>,
        branches: &[String],
    ) -> Result<PrSummaries, ApiFailure> {
        let (_, repository) = self.prepare_pr(ctx, project_id, repo).await?;
        let summary = summary_fields();
        let fields = match numbers {
            Some(numbers) => numbers
                .iter()
                .map(|number| format!("pr{number}: pullRequest(number: {number}) {{ {summary} }}"))
                .collect::<Vec<_>>()
                .join("\n"),
            None => format!(
                "pullRequests(states: OPEN, first: 100, orderBy: {{field: UPDATED_AT, direction: DESC}}) {{ totalCount nodes {{ {summary} }} }}"
            ),
        };
        let branch_fields = branches
            .iter()
            .enumerate()
            .map(|(index, branch)| {
                let name = Value::from(branch.as_str());
                format!(
                    "branch{index}: pullRequests(headRefName: {name}, first: 1, orderBy: {{field: UPDATED_AT, direction: DESC}}) {{ nodes {{ {summary} }} }}"
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let query = format!(
            "query($owner: String!, $repo: String!) {{ viewer {{ login }} repository(owner: $owner, name: $repo) {{ {fields} {branch_fields} }} }}"
        );
        let variables = json!({ "owner": repository.owner, "repo": repository.repo });
        let mut data = self.github().graphql(ctx, &query, variables).await?;
        let viewer = data
            .pointer("/viewer/login")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut found = data
            .get_mut("repository")
            .map(Value::take)
            .filter(Value::is_object)
            .ok_or_else(|| Error::workflow(404, "GH_NOT_FOUND", "GitHub repository not found."))?;
        let mut field = |name: &str| found.get_mut(name).map(Value::take).unwrap_or_default();
        let mut raw: Vec<PullRequest> = Vec::new();
        let mut truncated = false;
        match numbers {
            Some(numbers) => {
                for number in numbers {
                    let pr: Option<PullRequest> = parse(field(&format!("pr{number}")))?;
                    raw.extend(pr);
                }
            }
            None => {
                let open = field("pullRequests");
                truncated = open
                    .get("totalCount")
                    .and_then(Value::whole_u64)
                    .is_some_and(|total| total > OPEN_LIMIT);
                let nodes: Option<Nodes<PullRequest>> = parse(open)?;
                raw.extend(Nodes::list(nodes));
            }
        }
        for index in 0..branches.len() {
            let nodes: Option<Nodes<PullRequest>> = parse(field(&format!("branch{index}")))?;
            raw.extend(Nodes::list(nodes));
        }
        Ok(PrSummaries {
            prs: raw
                .into_iter()
                .map(|pr| pr_list_item(pr, Some(&viewer)))
                .collect(),
            viewer,
            truncated,
        })
    }

    /// The 30 most recently updated pull requests, if they changed.
    pub async fn probe_pull_requests(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        repo: &str,
        etag: Option<&str>,
    ) -> Result<Probe, ApiFailure> {
        let (_, repository) = self.prepare_pr(ctx, project_id, repo).await?;
        let path = format!(
            "/repos/{}/{}/pulls?state=all&sort=updated&direction=desc&per_page=30",
            repository.owner, repository.repo
        );
        self.github().probe(ctx, &path, etag).await
    }

    /// The check runs and the combined status of a commit.
    pub async fn probe_pr_checks(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        repo: &str,
        sha: &str,
        etags: (Option<&str>, Option<&str>),
    ) -> Result<(Probe, Probe), ApiFailure> {
        let (_, repository) = self.prepare_pr(ctx, project_id, repo).await?;
        let path = format!(
            "/repos/{}/{}/commits/{}",
            repository.owner,
            repository.repo,
            encode(sha)
        );
        let runs = self
            .github()
            .probe(ctx, &format!("{path}/check-runs?per_page=100"), etags.0)
            .await?;
        let status = self
            .github()
            .probe(ctx, &format!("{path}/status"), etags.1)
            .await?;
        Ok((runs, status))
    }
}
