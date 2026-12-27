//! Linked worktrees under `.worktrees/` of the primary checkout.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use nerve_contracts::GitMutationResponse;
use nerve_git::cli::{GitError, GitWorkflowError};
use nerve_git::lanes::GitCtx;

use super::branches::invalid_branch_name;
use super::summary::repository_name;
use super::{Error, GitService, blocking, map_git, other};
use crate::git::{
    WORKTREES_DIRECTORY, is_valid_worktree_id, paths, relative_inside, worktree_id_from_branch,
};

struct Group {
    common_dir: PathBuf,
    /// The primary checkout; `None` for bare repositories.
    primary_dir: Option<PathBuf>,
    primary_relative_path: String,
    repo_name: String,
    multi_repo: bool,
}

/// The OS's own spelling of an existing path.
fn canonical(path: &Path) -> Result<PathBuf, Error> {
    nerve_compat::path::realpath(path).map_err(other)
}

/// Keeps `.worktrees/` out of the primary's status without touching tracked
/// files.
fn ensure_excluded(primary: &Path, common_dir: &Path, worktrees: &Path) -> Result<(), Error> {
    let Some(relative) = relative_inside(&canonical(primary)?, &canonical(worktrees)?) else {
        return Ok(());
    };
    let pattern = format!("/{relative}/");
    let file = common_dir.join("info").join("exclude");
    let current = match std::fs::read(&file) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(other(error)),
    };
    if current
        .split('\n')
        .any(|line| nerve_compat::text::trim(line) == pattern)
    {
        return Ok(());
    }
    std::fs::create_dir_all(common_dir.join("info")).map_err(other)?;
    let prefix = if current.is_empty() || current.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)
        .and_then(|mut file| file.write_all(format!("{prefix}{pattern}\n").as_bytes()))
        .map_err(other)
}

/// A command failure whose stderr matches becomes its own refusal.
fn refuse(error: Error, needles: &[&str], code: &str, message: String) -> Error {
    match error {
        Error::Git(GitError::Command(command)) => {
            let stderr = command.stderr.to_ascii_lowercase();
            let (code, message) = if needles.iter().any(|needle| stderr.contains(needle)) {
                (code, message)
            } else {
                ("GIT_COMMAND_FAILED", command.to_string())
            };
            GitError::Workflow(GitWorkflowError::new(409, code, message).caused_by(*command)).into()
        }
        error => error,
    }
}

impl GitService {
    async fn worktree_group(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        repo_dir: &Path,
    ) -> Result<Group, Error> {
        let common_dir = self.identity(repo_dir).await?.common_dir;
        let project = self.project(project_id)?.directory;
        let root = blocking(move || canonical(Path::new(&project))).await?;
        let discovery = self.reads().discover_project(ctx, &root).await?;
        let key = paths::key(&common_dir);
        let groups: HashSet<Option<String>> = discovery
            .repositories
            .iter()
            .map(|repo| paths::key(Path::new(&repo.common_dir)))
            .chain([key.clone()])
            .collect();
        let primary = discovery.repositories.iter().find(|repo| {
            paths::key(Path::new(&repo.common_dir)) == key
                && paths::same(Path::new(&repo.git_dir), Path::new(&repo.common_dir))
        });
        let primary_dir = primary
            .map(|repo| PathBuf::from(&repo.work_dir))
            .or_else(|| {
                (common_dir.file_name() == Some(".git".as_ref()))
                    .then(|| common_dir.parent().map(Path::to_path_buf))
                    .flatten()
            });
        let primary_relative_path = match (primary, &primary_dir) {
            (Some(repo), _) => repo.relative_path.clone(),
            (None, Some(dir)) => {
                relative_inside(&root, &canonical(dir)?).unwrap_or_else(|| ".".to_string())
            }
            (None, None) => ".".to_string(),
        };
        let repo_name = match primary {
            Some(repo) => self.repo_name(project_id, &repo.relative_path)?,
            None => repository_name(&common_dir),
        };
        Ok(Group {
            common_dir,
            primary_dir,
            primary_relative_path,
            repo_name,
            multi_repo: groups.len() > 1,
        })
    }

    pub async fn create_worktree(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        branch: &str,
        id: Option<&str>,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                if !self.reads().validate_branch_name(&ctx, branch).await? {
                    return Err(invalid_branch_name(branch, "git"));
                }
                let group = self.worktree_group(&ctx, project_id, &dir).await?;
                let id = id.map_or_else(
                    || worktree_id_from_branch(branch, &group.repo_name, group.multi_repo),
                    str::to_string,
                );
                if !is_valid_worktree_id(&id) {
                    return Err(Error::workflow(
                        400,
                        "GIT_INVALID_WORKTREE_ID",
                        format!("'{id}' is not a valid worktree id."),
                    ));
                }
                let target_path = format!("{WORKTREES_DIRECTORY}/{id}");
                let target = self.resolve_repo_dir(project_id, &target_path).await?;
                if target.exists() {
                    return Err(Error::workflow(
                        409,
                        "GIT_WORKTREE_EXISTS",
                        format!("A folder named '{id}' already exists in {WORKTREES_DIRECTORY}."),
                    ));
                }
                let cwd = group.primary_dir.clone().unwrap_or_else(|| dir.clone());
                let branches = self
                    .list_branches(&ctx, project_id, relative_path)
                    .await?
                    .branches;
                let has = |remote: bool, name: &str| {
                    branches
                        .iter()
                        .any(|b| b.remote == remote && b.name == name)
                };
                let target_text = target.to_string_lossy().into_owned();
                let remote_branch = format!("origin/{branch}");
                let start;
                let args: Vec<&str> = if has(false, branch) {
                    vec!["worktree", "add", "--", &target_text, branch]
                } else if has(true, &remote_branch) {
                    vec![
                        "worktree",
                        "add",
                        "--track",
                        "-b",
                        branch,
                        "--",
                        &target_text,
                        &remote_branch,
                    ]
                } else {
                    let base = self.detect_base_branch(&ctx, &cwd).await?;
                    let remote_base = format!("origin/{base}");
                    start = if has(true, &remote_base) {
                        remote_base
                    } else {
                        base
                    };
                    vec!["worktree", "add", "-b", branch, "--", &target_text, &start]
                };
                if let Err(error) = self.run_git(&ctx, &cwd, &args).await {
                    return Err(refuse(
                        error,
                        &["already checked out at", "already used by worktree at"],
                        "GIT_BRANCH_CHECKED_OUT",
                        format!("Branch '{branch}' is already checked out in another worktree."),
                    ));
                }
                if let (Some(primary), Some(worktrees)) = (&group.primary_dir, target.parent()) {
                    ensure_excluded(primary, &group.common_dir, worktrees)?;
                }
                self.invalidate_stable_metadata(&cwd);
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, &target_path, &target).await
            })
            .await
    }

    pub async fn remove_worktree(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        force: bool,
        delete_branch: bool,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                let identity = self.identity(&dir).await?;
                if paths::same(&identity.git_dir, &identity.common_dir) {
                    return Err(Error::workflow(
                        409,
                        "GIT_PRIMARY_WORKTREE",
                        "The primary worktree cannot be removed.",
                    ));
                }
                let group = self.worktree_group(&ctx, project_id, &dir).await?;
                let Some(cwd) = group.primary_dir else {
                    return Err(Error::workflow(
                        409,
                        "GIT_COMMAND_FAILED",
                        "The primary worktree of this repository could not be located.",
                    ));
                };
                let current = self
                    .run_git(&ctx, &dir, &["branch", "--show-current"])
                    .await;
                let branch = current.map_or_else(
                    |_| String::new(),
                    |output| nerve_compat::text::trim(&output.stdout).to_string(),
                );
                let target = dir.to_string_lossy();
                let mut args = vec!["worktree", "remove"];
                if force {
                    args.push("--force");
                }
                args.extend(["--", &target]);
                if let Err(error) = self.run_git(&ctx, &cwd, &args).await {
                    return Err(refuse(
                        error,
                        &["contains modified or untracked files", "use --force"],
                        "GIT_WORKTREE_DIRTY",
                        "The worktree has uncommitted changes.".to_string(),
                    ));
                }
                if delete_branch
                    && !branch.is_empty()
                    && branch != self.detect_base_branch(&ctx, &cwd).await?
                {
                    let args = ["branch", "-D", "--", branch.as_str()];
                    map_git(self.run_git(&ctx, &cwd, &args).await)?;
                }
                self.invalidate_stable_metadata(&cwd);
                self.mutated(&ctx, project_id, &group.primary_relative_path, &cwd)
                    .await
            })
            .await
    }
}
