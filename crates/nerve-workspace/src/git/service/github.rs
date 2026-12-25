//! Pull requests and issues. Reads go to the API with `gh`'s token; checkout and
//! merge run in the repository lane.

use nerve_compat::json::WholeNumber as _;
use std::path::{Path, PathBuf};

use nerve_contracts::{
    GithubIssueListResponse, GithubPrCheckoutResponse, GithubPrChecksGetResult,
    GithubPrCommitsGetResult, GithubPrConversation, GithubPrCore, GithubPrFileDiff,
    GithubPrFileDiffGetParams, GithubPrFileDiffUnavailableReason, GithubPrFileStatus,
    GithubPrFilesGetResult, GithubPrInitialGetResult, GithubPrListFilters, GithubPrListResponse,
    GithubPrMergeMethod, GithubPrMergeResult, GithubPrOverview, GithubStatusResponse,
};
use nerve_git::cli::{CommandOptions, Program};
use nerve_git::lanes::GitCtx;
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{GitService, map_git, other};
use crate::git::Error;
use crate::github::api::GithubApi;
use crate::github::issues::{LIST_ARGS, parse_issues};
use crate::github::mappers::{self, Document};
use crate::github::parsers::{GithubRepositoryRef, no_checks_summary, parse_github_repository_url};
use crate::github::queries::{
    COMMITS_FIELDS, CONVERSATION_FIELDS, CORE_FIELDS, OVERVIEW_FIELDS, PR_FILE_DIFF_QUERY,
    REPOSITORY_SETTINGS_FIELDS, pr_list_query, pr_search, repository_query,
};
use crate::github::raw::{Blob, CheckRuns, CombinedStatus, File, Nodes, PullRequest, Repository};

const MAX_PR_FILES: usize = 300;
const FILES_PER_PAGE: usize = 100;

/// `encodeURIComponent`.
pub(super) fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

pub(super) fn repository_path(repository: &GithubRepositoryRef) -> String {
    format!(
        "/repos/{}/{}",
        encode(&repository.owner),
        encode(&repository.repo)
    )
}

pub(super) fn parse<T: DeserializeOwned>(value: Value) -> Result<T, Error> {
    serde_json::from_value(value)
        .map_err(|_| Error::workflow(503, "GH_API_UNAVAILABLE", "Could not reach the GitHub API."))
}

fn not_found(message: &str) -> Error {
    Error::workflow(404, "GH_NOT_FOUND", message)
}

fn take<T: DeserializeOwned + Default>(data: &mut Value, key: &str) -> Result<T, Error> {
    let value = data.get_mut(key).map(Value::take).unwrap_or_default();
    Ok(parse::<Option<T>>(value)?.unwrap_or_default())
}

fn repository_of(mut data: Value) -> Result<Repository, Error> {
    let value = data.get_mut("repository").map(Value::take);
    parse::<Option<Repository>>(value.unwrap_or_default())?
        .ok_or_else(|| not_found("GitHub repository not found."))
}

fn owner_and_repo(name_with_owner: Option<&str>) -> Option<(&str, &str)> {
    let mut parts = name_with_owner?.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(repo), None) if !owner.is_empty() && !repo.is_empty() => {
            Some((owner, repo))
        }
        _ => None,
    }
}

/// The remote of `owner/repo`, `origin` first.
fn remote_of<'a>(
    remotes: &'a [nerve_git::git::Remote],
    owner: &str,
    repo: &str,
) -> Option<&'a str> {
    let matches: Vec<&str> = remotes
        .iter()
        .filter(|remote| {
            let url = remote.fetch_url.as_ref().or(remote.push_url.as_ref());
            url.and_then(|url| parse_github_repository_url(url))
                .is_some_and(|parsed| {
                    parsed.owner.to_lowercase() == owner.to_lowercase()
                        && parsed.repo.to_lowercase() == repo.to_lowercase()
                })
        })
        .map(|remote| remote.name.as_str())
        .collect();
    matches
        .iter()
        .find(|name| **name == "origin")
        .or_else(|| matches.first())
        .copied()
}

impl GitService {
    pub(super) fn github(&self) -> &GithubApi {
        &self.inner.github
    }

    /// The repository directory and its GitHub repository.
    pub(super) async fn prepare_pr(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<(PathBuf, GithubRepositoryRef), Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.ensure_github_remote(ctx, &dir).await?;
        let stable = self.stable_metadata(ctx, &dir).await?;
        let repository = stable
            .remote_state
            .github_repository
            .clone()
            .ok_or_else(|| {
                Error::workflow(
                    409,
                    "GH_NO_GITHUB_REMOTE",
                    "This repository does not have a GitHub remote configured.",
                )
            })?;
        Ok((dir, repository))
    }

    pub async fn github_status(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GithubStatusResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        let remote_state = self.stable_metadata(ctx, &dir).await?.remote_state.clone();
        let status = |available, authenticated, login, reason: Option<String>| {
            Ok(GithubStatusResponse {
                available,
                authenticated,
                login,
                reason,
            })
        };
        if !remote_state.has_remote {
            let reason = "No remote repository configured.".to_string();
            return status(false, false, None, Some(reason));
        }
        if remote_state.github_repository.is_none() {
            let reason = "Remote repository is not GitHub.".to_string();
            return status(false, false, None, Some(reason));
        }
        match self.github().get(ctx, "/user").await {
            Ok(user) => {
                let login = user
                    .get("login")
                    .and_then(Value::as_str)
                    .map(nerve_compat::text::trim)
                    .filter(|login| !login.is_empty())
                    .map(str::to_string);
                status(true, login.is_some(), login, None)
            }
            Err(failure) => {
                if let Error::Git(nerve_git::cli::GitError::Workflow(error)) = &failure.error {
                    let message = Some(error.message.clone());
                    match error.code.as_str() {
                        "GH_CLI_UNAVAILABLE" => return status(false, false, None, message),
                        "GH_AUTH_REQUIRED" => return status(true, false, None, message),
                        _ => {}
                    }
                }
                let reason = "GitHub authentication check failed.".to_string();
                status(true, false, None, Some(reason))
            }
        }
    }

    pub async fn list_open_prs(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        filters: &GithubPrListFilters,
    ) -> Result<GithubPrListResponse, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, relative_path).await?;
        let search = format!(
            "repo:{}/{} {}",
            repository.owner,
            repository.repo,
            pr_search(filters)
        );
        let mut data = self
            .github()
            .graphql(ctx, &pr_list_query(), json!({ "query": search }))
            .await?;
        let viewer = data
            .pointer("/viewer/login")
            .and_then(Value::as_str)
            .map(str::to_string);
        let found: Nodes<PullRequest> = take(&mut data, "search")?;
        Ok(GithubPrListResponse {
            prs: Nodes::list(Some(found))
                .map(|raw| mappers::pr_list_item(raw, viewer.as_deref()))
                .collect(),
        })
    }

    async fn load_pr(
        &self,
        ctx: &GitCtx,
        repository: &GithubRepositoryRef,
        number: u64,
        fields: &str,
        include_settings: bool,
    ) -> Result<(PullRequest, Repository), Error> {
        let variables = json!({
            "owner": repository.owner,
            "repo": repository.repo,
            "number": number,
        });
        let query = repository_query(fields, include_settings);
        let data = self.github().graphql(ctx, &query, variables).await?;
        let mut settings = repository_of(data)?;
        let raw = settings
            .pull_request
            .take()
            .ok_or_else(|| not_found("Pull request not found."))?;
        Ok((raw, settings))
    }

    /// Unknown when the comparison fails.
    async fn behind_by(
        &self,
        ctx: &GitCtx,
        repository: &GithubRepositoryRef,
        raw: &PullRequest,
    ) -> Option<u64> {
        let base = raw.base_ref_oid.as_deref().filter(|oid| !oid.is_empty())?;
        let head = raw.head_ref_oid.as_deref().filter(|oid| !oid.is_empty())?;
        let path = format!(
            "{}/compare/{}...{}",
            repository_path(repository),
            encode(base),
            encode(head)
        );
        let result = self.github().get(ctx, &path).await.ok()?;
        result.get("behind_by")?.whole_u64()
    }

    pub async fn pr_initial(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        number: u64,
    ) -> Result<GithubPrInitialGetResult, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, relative_path).await?;
        let fields = format!("{CORE_FIELDS}{CONVERSATION_FIELDS}{OVERVIEW_FIELDS}");
        let (raw, settings) = self
            .load_pr(ctx, &repository, number, &fields, true)
            .await?;
        let divergence = self.behind_by(ctx, &repository, &raw).await;
        let core = mappers::pr_core(&raw);
        let mut overview_raw = raw;
        let conversation = PullRequest {
            body: overview_raw.body.take(),
            created_at: overview_raw.created_at.clone(),
            updated_at: overview_raw.updated_at.clone(),
            comments: overview_raw.comments.take(),
            reviews: overview_raw.reviews.take(),
            ..PullRequest::default()
        };
        Ok(GithubPrInitialGetResult {
            core,
            conversation: mappers::pr_conversation(conversation),
            overview: mappers::pr_overview(overview_raw, &settings, divergence),
        })
    }

    pub async fn pr_core(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        number: u64,
    ) -> Result<GithubPrCore, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, relative_path).await?;
        let (raw, _) = self
            .load_pr(ctx, &repository, number, CORE_FIELDS, false)
            .await?;
        Ok(mappers::pr_core(&raw))
    }

    pub async fn pr_conversation(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        number: u64,
    ) -> Result<GithubPrConversation, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, relative_path).await?;
        let (raw, _) = self
            .load_pr(ctx, &repository, number, CONVERSATION_FIELDS, false)
            .await?;
        Ok(mappers::pr_conversation(raw))
    }

    pub async fn pr_overview(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        number: u64,
    ) -> Result<GithubPrOverview, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, relative_path).await?;
        let (raw, settings) = self
            .load_pr(ctx, &repository, number, OVERVIEW_FIELDS, true)
            .await?;
        let divergence = self.behind_by(ctx, &repository, &raw).await;
        Ok(mappers::pr_overview(raw, &settings, divergence))
    }

    pub async fn pr_commits(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        number: u64,
    ) -> Result<GithubPrCommitsGetResult, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, relative_path).await?;
        let (raw, _) = self
            .load_pr(ctx, &repository, number, COMMITS_FIELDS, false)
            .await?;
        Ok(mappers::pr_commits(raw))
    }

    pub async fn pr_checks(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        number: u64,
    ) -> Result<GithubPrChecksGetResult, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, relative_path).await?;
        let (raw, _) = self
            .load_pr(ctx, &repository, number, "headRefOid", false)
            .await?;
        let Some(head) = raw.head_ref_oid.filter(|oid| !oid.is_empty()) else {
            return Ok(GithubPrChecksGetResult {
                checks: no_checks_summary(),
            });
        };
        let path = format!(
            "/repos/{}/{}/commits/{}",
            repository.owner,
            repository.repo,
            encode(&head)
        );
        let runs = self
            .github()
            .get(ctx, &format!("{path}/check-runs?per_page=100"))
            .await?;
        let status = self.github().get(ctx, &format!("{path}/status")).await?;
        Ok(GithubPrChecksGetResult {
            checks: mappers::rest_checks(
                parse::<CheckRuns>(runs)?,
                parse::<CombinedStatus>(status)?,
            ),
        })
    }

    pub async fn pr_files(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        number: u64,
    ) -> Result<GithubPrFilesGetResult, Error> {
        let (_, repository) = self.prepare_pr(ctx, project_id, relative_path).await?;
        let root = format!("{}/pulls/{number}", repository_path(&repository));
        let pages = async {
            let mut files: Vec<File> = Vec::new();
            for page in 1..=MAX_PR_FILES / FILES_PER_PAGE {
                let path = format!("{root}/files?per_page={FILES_PER_PAGE}&page={page}");
                let found: Vec<File> = parse(self.github().get(ctx, &path).await?)?;
                let count = found.len();
                files.extend(found);
                if count < FILES_PER_PAGE {
                    break;
                }
            }
            Ok::<_, Error>(files)
        };
        let detail = async { Ok::<_, Error>(self.github().get(ctx, &root).await?) };
        let (detail, files) = tokio::join!(detail, pages);
        let (files, detail) = (files?, detail?);
        let total_count = detail
            .get("changed_files")
            .and_then(Value::whole_u64)
            .unwrap_or(files.len() as u64);
        let files = mappers::pr_files(files, MAX_PR_FILES);
        Ok(GithubPrFilesGetResult {
            total_count,
            truncated: total_count > files.len() as u64,
            files,
        })
    }

    pub async fn pr_file_diff(
        &self,
        ctx: &GitCtx,
        input: &GithubPrFileDiffGetParams,
    ) -> Result<GithubPrFileDiff, Error> {
        let (_, repository) = self.prepare_pr(ctx, &input.project_id, &input.repo).await?;
        let path = input.path.clone();
        let previous_path = input.previous_path.clone().filter(|p| !p.is_empty());
        let base_ref_oid = input.expected_base_ref_oid.clone();
        let head_ref_oid = input.expected_head_ref_oid.clone();
        macro_rules! unavailable {
            ($reason:expr) => {
                Ok(GithubPrFileDiff::Unavailable {
                    path,
                    previous_path,
                    base_ref_oid,
                    head_ref_oid,
                    reason: $reason,
                })
            };
        }
        let needs_original = input.status != GithubPrFileStatus::Added;
        let needs_modified = input.status != GithubPrFileStatus::Removed;
        let expected_head = input.expected_head_repository.as_deref();
        let head = owner_and_repo(expected_head);
        if needs_modified && head.is_none() {
            return unavailable!(GithubPrFileDiffUnavailableReason::RepositoryUnavailable);
        }
        let (head_owner, head_repo) =
            head.unwrap_or((repository.owner.as_str(), repository.repo.as_str()));
        let variables = json!({
            "owner": repository.owner,
            "repo": repository.repo,
            "number": input.number,
            "headOwner": head_owner,
            "headRepo": head_repo,
            "originalExpression": format!(
                "{base_ref_oid}:{}",
                input.previous_path.as_ref().unwrap_or(&path)
            ),
            "modifiedExpression": format!("{head_ref_oid}:{path}"),
            "loadOriginal": needs_original,
            "loadModified": needs_modified,
        });
        let mut data = self
            .github()
            .graphql(ctx, PR_FILE_DIFF_QUERY, variables)
            .await?;
        let mut repository_data: Value = take(&mut data, "repository")?;
        let pull: Option<PullRequest> = parse(
            repository_data
                .get_mut("pullRequest")
                .map(Value::take)
                .unwrap_or_default(),
        )?;
        let Some(pull) = pull.map(|pull| {
            (
                pull.base_ref_oid,
                pull.head_ref_oid,
                pull.head_repository.and_then(|head| head.name_with_owner),
            )
        }) else {
            return unavailable!(GithubPrFileDiffUnavailableReason::RepositoryUnavailable);
        };
        if pull.0.as_deref() != Some(&base_ref_oid) || pull.1.as_deref() != Some(&head_ref_oid) {
            return Err(Error::workflow(
                409,
                "GH_PR_UPDATED",
                "The pull request changed. Refresh it before loading this file.",
            ));
        }
        if needs_modified && pull.2.as_deref() != expected_head {
            return Err(Error::workflow(
                409,
                "GH_PR_UPDATED",
                "The pull request source changed. Refresh it before loading this file.",
            ));
        }
        let head_data = data.get_mut("headRepository").map(Value::take);
        let head_data = head_data.filter(|value| !value.is_null());
        if needs_modified && head_data.is_none() {
            return unavailable!(GithubPrFileDiffUnavailableReason::RepositoryUnavailable);
        }
        let original: Option<Blob> = parse(
            repository_data
                .get_mut("original")
                .map(Value::take)
                .unwrap_or_default(),
        )?;
        let modified: Option<Blob> = parse(
            head_data
                .and_then(|mut value| value.get_mut("modified").map(Value::take))
                .unwrap_or_default(),
        )?;
        let original = mappers::document(original, needs_original);
        let modified = mappers::document(modified, needs_modified);
        if original == Document::Binary || modified == Document::Binary {
            return Ok(GithubPrFileDiff::Binary {
                path,
                previous_path,
                base_ref_oid,
                head_ref_oid,
            });
        }
        match (original, modified) {
            (Document::Text(original), Document::Text(modified)) => Ok(GithubPrFileDiff::Text {
                path,
                previous_path,
                base_ref_oid,
                head_ref_oid,
                original,
                modified,
            }),
            (Document::Text(_), other) | (other, _) => {
                unavailable!(if other == Document::TooLarge {
                    GithubPrFileDiffUnavailableReason::ContentTooLarge
                } else {
                    GithubPrFileDiffUnavailableReason::ContentUnavailable
                })
            }
        }
    }

    pub async fn merge_pr(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        number: u64,
        method: GithubPrMergeMethod,
        expected_head_oid: &str,
    ) -> Result<GithubPrMergeResult, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, true, async |ctx| {
                let (dir, repository) = self.prepare_pr(&ctx, project_id, relative_path).await?;
                let query = format!(
                    "query MergeSettings($owner: String!, $repo: String!) {{
      repository(owner: $owner, name: $repo) {{ {REPOSITORY_SETTINGS_FIELDS} }}
    }}"
                );
                let variables = json!({ "owner": repository.owner, "repo": repository.repo });
                let data = self.github().graphql(&ctx, &query, variables).await?;
                let settings = repository_of(data)?;
                if !mappers::allowed_merge_methods(&settings).contains(&method) {
                    return Err(Error::workflow(
                        409,
                        "GH_PR_MERGE_METHOD_DISABLED",
                        format!(
                            "The repository does not allow the {} merge method.",
                            method.as_str()
                        ),
                    ));
                }
                let path = format!("{}/pulls/{number}/merge", repository_path(&repository));
                let body = json!({ "merge_method": method, "sha": expected_head_oid });
                let result = self
                    .github()
                    .rest(&ctx, &path, Method::PUT, Some(body))
                    .await?;
                if result.get("merged").and_then(Value::as_bool) != Some(true) {
                    return Err(Error::workflow(
                        409,
                        "GH_CONFLICT",
                        "GitHub could not merge the pull request.",
                    ));
                }
                self.invalidate_stable_metadata(&dir);
                Ok(GithubPrMergeResult {
                    number,
                    merged: true,
                    url: format!(
                        "https://github.com/{}/{}/pull/{number}",
                        repository.owner, repository.repo
                    ),
                })
            })
            .await
    }

    async fn switch(&self, ctx: &GitCtx, dir: &Path, args: &[&str]) -> Result<(), Error> {
        map_git(self.run_git(ctx, dir, args).await).map(drop)
    }

    pub async fn checkout_pr(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        number: u64,
    ) -> Result<GithubPrCheckoutResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, true, async |ctx| {
                let (dir, repository) =
                    self.prepare_pr(&ctx, project_id, relative_path).await?;
                let initial = self.reads().snapshot(&ctx, &dir, false).await?;
                if !initial.files.is_empty() {
                    return Err(Error::workflow(
                        409,
                        "GIT_DIRTY_WORKTREE",
                        "Working tree has uncommitted changes. Commit or stash them before checking out a PR.",
                    ));
                }
                let fields = "headRefName headRefOid headRepository { nameWithOwner }";
                let (raw, _) = self
                    .load_pr(&ctx, &repository, number, fields, false)
                    .await?;
                let branch = raw.head_ref_name;
                let oid = raw.head_ref_oid.filter(|oid| !oid.is_empty());
                let Some(oid) = oid.filter(|_| !branch.is_empty()) else {
                    return Err(Error::workflow(
                        409,
                        "GH_PR_SOURCE_UNAVAILABLE",
                        "The pull request source revision is unavailable.",
                    ));
                };
                let remotes = &initial.metadata.remotes;
                let Some(remote) = remote_of(remotes, &repository.owner, &repository.repo) else {
                    return Err(Error::workflow(
                        409,
                        "GH_NO_GITHUB_REMOTE",
                        "No local remote matches this GitHub repository.",
                    ));
                };
                let pull_ref = format!("refs/remotes/{remote}/pull/{number}");
                let refspec = format!("+refs/pull/{number}/head:{pull_ref}");
                self.switch(&ctx, &dir, &["fetch", "--no-tags", remote, &refspec])
                    .await?;
                let fetched = self.reads().resolve_revision(&ctx, &dir, &pull_ref).await?;
                if fetched != oid {
                    return Err(Error::workflow(
                        409,
                        "GH_PR_HEAD_CHANGED",
                        "The pull request head changed while it was being fetched. Try again.",
                    ));
                }
                let refreshed = self
                    .reads()
                    .metadata(&ctx, &dir, Default::default())
                    .await?;
                let target_of = |name: &str| {
                    refreshed
                        .refs
                        .iter()
                        .find(|reference| reference.name == name)
                        .and_then(|reference| reference.target.clone())
                };
                let local = target_of(&format!("refs/heads/{branch}"));
                let head = raw
                    .head_repository
                    .and_then(|head| head.name_with_owner);
                let mut head = head.as_deref().unwrap_or_default().split('/');
                let canonical_remote = match (head.next(), head.next()) {
                    (Some(owner), Some(repo)) if !owner.is_empty() && !repo.is_empty() => {
                        remote_of(&refreshed.remotes, owner, repo)
                    }
                    _ => Some(remote),
                };
                let canonical =
                    format!("refs/remotes/{}/{branch}", canonical_remote.unwrap_or(remote));
                let checkout = if target_of(&canonical).as_deref() == Some(&fetched) {
                    canonical
                } else {
                    pull_ref
                };
                match local {
                    None => {
                        self.switch(&ctx, &dir, &["switch", "-c", &branch, &checkout])
                            .await?;
                    }
                    Some(local) if local == fetched => {
                        self.switch(&ctx, &dir, &["switch", &branch]).await?;
                    }
                    Some(local) => {
                        let behind = self
                            .reads()
                            .is_ancestor(&ctx, &dir, &local, &fetched)
                            .await?;
                        if !behind {
                            return Err(Error::workflow(
                                409,
                                "GIT_BRANCH_DIVERGED",
                                format!(
                                    "Local branch '{branch}' has diverged from the pull request head."
                                ),
                            ));
                        }
                        self.switch(&ctx, &dir, &["switch", &branch]).await?;
                        self.switch(&ctx, &dir, &["merge", "--ff-only", &checkout])
                            .await?;
                    }
                }
                self.invalidate_stable_metadata(&dir);
                let name = self.repo_name(project_id, relative_path)?;
                Ok(GithubPrCheckoutResponse {
                    repo: self
                        .summarize_repo(&ctx, &dir, relative_path, &name, None)
                        .await?,
                    number: i64::try_from(number).map_err(other)?,
                })
            })
            .await
    }

    /// The open issues from a cache that loads behind the read.
    pub async fn list_issues(
        &self,
        project_id: &str,
        relative_path: &str,
        refresh: bool,
    ) -> Result<GithubIssueListResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        let key = (project_id.to_string(), dir.to_string_lossy().into_owned());
        let this = self.clone();
        let load = async move |cancel| {
            let ctx = GitCtx::new(cancel);
            this.lanes()
                .in_lane(&ctx, &dir, true, async |ctx| {
                    let options = CommandOptions {
                        network: true,
                        ..CommandOptions::default()
                    };
                    let output = this
                        .run(&ctx, Program::Gh, &dir, &LIST_ARGS, options)
                        .await?;
                    parse_issues(&output.stdout).ok_or_else(|| other("Invalid issue list"))
                })
                .await
        };
        let snapshot = self.inner.issues.read(key, load, refresh)?;
        Ok(GithubIssueListResponse {
            status: snapshot.status,
            refreshing: snapshot.refreshing,
            updated_at: snapshot.updated_at,
            issues: snapshot.value.unwrap_or_default(),
        })
    }
}
