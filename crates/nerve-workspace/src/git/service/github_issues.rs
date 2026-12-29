//! Issues. Read only: agents change them with `gh`.

use nerve_compat::json::WholeNumber as _;
use nerve_contracts::{GithubIssue, GithubIssueGetResult};
use nerve_git::lanes::GitCtx;
use serde_json::{Value, json};

use super::GitService;
use super::github::{parse, repository_path};
use crate::git::Error;
use crate::github::api::{ApiFailure, Probe};
use crate::github::mappers;
use crate::github::queries::{ISSUE_FIELDS, ISSUE_TEXT_FIELDS};
use crate::github::raw::{Issue, Nodes};

const OPEN_LIMIT: u64 = 100;
const SEARCH_LIMIT: u32 = 30;

fn not_found(what: &str) -> Error {
    Error::workflow(404, "GH_NOT_FOUND", format!("{what} not found."))
}

#[derive(Clone, Debug, Default)]
pub struct IssueList {
    /// The most recently updated first.
    pub issues: Vec<GithubIssue>,
    pub viewer: String,
    /// There are more open issues than were read.
    pub truncated: bool,
    /// Issues are switched off.
    pub disabled: bool,
}

impl GitService {
    /// The most recently updated issues, if they changed. Closed ones too: an
    /// issue that closes moves to the front, but may be anywhere in the open list.
    pub async fn probe_issues(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        repo: &str,
        etag: Option<&str>,
    ) -> Result<Probe, ApiFailure> {
        let (_, repository) = self.prepare_pr(ctx, project_id, repo).await?;
        let path = format!(
            "{}/issues?state=all&sort=updated&direction=desc&per_page=30",
            repository_path(&repository)
        );
        self.github().probe(ctx, &path, etag).await
    }

    pub async fn open_issues(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        repo: &str,
    ) -> Result<IssueList, ApiFailure> {
        let (_, repository) = self.prepare_pr(ctx, project_id, repo).await?;
        let query = format!(
            "query OpenIssues($owner: String!, $repo: String!) {{
  viewer {{ login }}
  repository(owner: $owner, name: $repo) {{
    hasIssuesEnabled
    issues(states: OPEN, first: {OPEN_LIMIT}, orderBy: {{field: UPDATED_AT, direction: DESC}}) {{
      totalCount
      nodes {{ {ISSUE_FIELDS} }}
    }}
  }}
}}"
        );
        let variables = json!({ "owner": repository.owner, "repo": repository.repo });
        let mut data = self.github().graphql(ctx, &query, variables).await?;
        let viewer = data.pointer("/viewer/login").and_then(Value::as_str);
        let viewer = viewer.unwrap_or_default().to_string();
        let found = data
            .get_mut("repository")
            .filter(|found| found.is_object())
            .ok_or_else(|| not_found("GitHub repository"))?;
        let disabled = found["hasIssuesEnabled"] == false;
        let total = found["issues"]["totalCount"].whole_u64();
        let nodes: Option<Nodes<Issue>> = parse(found["issues"].take())?;
        Ok(IssueList {
            issues: Nodes::list(nodes).map(mappers::issue).collect(),
            viewer,
            truncated: total.is_some_and(|total| total > OPEN_LIMIT),
            disabled,
        })
    }

    /// Open issues that GitHub's search finds for `text`.
    pub async fn search_issues(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        repo: &str,
        text: &str,
    ) -> Result<Vec<GithubIssue>, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, repo).await?;
        let query = format!(
            "query SearchIssues($query: String!) {{
  search(query: $query, type: ISSUE, first: {SEARCH_LIMIT}) {{
    nodes {{ ... on Issue {{ {ISSUE_FIELDS} }} }}
  }}
}}"
        );
        // Every word is quoted, so that `repo:` in one does not search elsewhere.
        let text = text.replace(['"', '\\'], " ");
        let words: Vec<String> = text
            .split_whitespace()
            .map(|word| format!("\"{word}\""))
            .collect();
        let search = format!(
            "repo:{}/{} is:issue is:open sort:updated-desc {}",
            repository.owner,
            repository.repo,
            words.join(" ")
        );
        let variables = json!({ "query": search });
        let mut data = self.github().graphql(ctx, &query, variables).await?;
        let nodes: Option<Nodes<Issue>> = parse(data["search"].take())?;
        Ok(Nodes::list(nodes).map(mappers::issue).collect())
    }

    pub async fn issue(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        repo: &str,
        number: u64,
    ) -> Result<GithubIssueGetResult, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, repo).await?;
        let query = format!(
            "query Issue($owner: String!, $repo: String!, $number: Int!) {{
  repository(owner: $owner, name: $repo) {{
    issue(number: $number) {{ {ISSUE_FIELDS} {ISSUE_TEXT_FIELDS} }}
  }}
}}"
        );
        let variables = json!({
            "owner": repository.owner,
            "repo": repository.repo,
            "number": number,
        });
        let mut data = self.github().graphql(ctx, &query, variables).await?;
        let raw: Option<Issue> = parse(data["repository"]["issue"].take())?;
        let raw = raw.ok_or_else(|| not_found("Issue"))?;
        Ok(mappers::issue_detail(raw))
    }
}
