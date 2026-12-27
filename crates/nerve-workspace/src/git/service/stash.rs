//! Stashes. A staged or unstaged stash leaves the other side alone.

use std::path::Path;

use nerve_contracts::{GitChangeArea, GitMutationResponse};
use nerve_git::lanes::GitCtx;

use super::{Error, GitService, map_git};

struct Listed {
    reference: String,
    hash: String,
}

fn parse_list(output: &str) -> Vec<Listed> {
    output
        .split('\n')
        .filter_map(|line| {
            let mut fields = line.split('\0');
            let reference = fields.next()?;
            let hash = fields.next().filter(|hash| !hash.is_empty())?;
            let index = reference.strip_prefix("stash@{")?.strip_suffix('}')?;
            (!index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit())).then(|| Listed {
                reference: reference.to_string(),
                hash: hash.to_string(),
            })
        })
        .collect()
}

fn create_args<'a>(area: GitChangeArea, paths: &[&'a str]) -> Vec<&'a str> {
    let mut args = match area {
        GitChangeArea::Staged => vec!["stash", "push", "--staged"],
        GitChangeArea::Unstaged => vec!["stash", "push", "--keep-index", "--include-untracked"],
    };
    let mut unique: Vec<&str> = Vec::new();
    for path in paths {
        if !unique.contains(path) {
            unique.push(path);
        }
    }
    if !unique.is_empty() {
        args.push("--");
        args.extend(unique);
    }
    args
}

fn changed() -> Error {
    Error::workflow(
        409,
        "GIT_STASH_CHANGED",
        "The stash list changed. Refresh and try again.",
    )
}

impl GitService {
    async fn stash_list(&self, ctx: &GitCtx, dir: &Path) -> Result<Vec<Listed>, Error> {
        let args = ["stash", "list", "--format=%gd%x00%H%x00%gs%x00%cr"];
        Ok(parse_list(&self.run_git(ctx, dir, &args).await?.stdout))
    }

    async fn unstaged_paths(
        &self,
        ctx: &GitCtx,
        dir: &Path,
        paths: &[&str],
    ) -> Result<Vec<String>, Error> {
        let mut args = vec!["diff", "--name-only"];
        if !paths.is_empty() {
            args.push("--");
            args.extend(paths);
        }
        let output = self.run_git(ctx, dir, &args).await?.stdout;
        let mut found: Vec<String> = Vec::new();
        for path in output.split('\n').map(nerve_compat::text::trim) {
            if !path.is_empty() && !found.iter().any(|seen| seen == path) {
                found.push(path.to_string());
            }
        }
        Ok(found)
    }

    /// Git cannot always remove staged hunks when the same path also has unstaged
    /// ones: those paths are stashed aside first and restored by hash.
    async fn create_area_stash(
        &self,
        ctx: &GitCtx,
        dir: &Path,
        area: GitChangeArea,
        paths: &[&str],
    ) -> Result<(), Error> {
        if area == GitChangeArea::Unstaged {
            self.run_git(ctx, dir, &create_args(area, paths)).await?;
            return Ok(());
        }
        let aside = self.unstaged_paths(ctx, dir, paths).await?;
        if aside.is_empty() {
            self.run_git(ctx, dir, &create_args(area, paths)).await?;
            return Ok(());
        }
        let aside: Vec<&str> = aside.iter().map(String::as_str).collect();
        let before = self.stash_list(ctx, dir).await?.into_iter().next();
        let mut args = vec![
            "stash",
            "push",
            "--keep-index",
            "--message",
            "Nerve temporary unstaged changes",
            "--",
        ];
        args.extend(&aside);
        self.run_git(ctx, dir, &args).await?;
        let temporary = self
            .stash_list(ctx, dir)
            .await?
            .into_iter()
            .next()
            .filter(|entry| before.is_none_or(|before| before.hash != entry.hash));
        let result = self.run_git(ctx, dir, &create_args(area, paths)).await;
        if let Some(temporary) = temporary {
            let entry = self
                .stash_list(ctx, dir)
                .await?
                .into_iter()
                .find(|entry| entry.hash == temporary.hash)
                .ok_or_else(|| {
                    Error::workflow(
                        409,
                        "GIT_STASH_CHANGED",
                        "The temporary stash changed before it could be restored.",
                    )
                })?;
            let source = format!("--source={}", temporary.hash);
            let mut args = vec!["restore", &source, "--worktree", "--"];
            args.extend(&aside);
            self.run_git(ctx, dir, &args).await?;
            let args = ["stash", "drop", &entry.reference];
            self.run_git(ctx, dir, &args).await?;
        }
        result.map(drop)
    }

    /// The reference of the stash at `index`, if it is still the expected one.
    async fn verify_stash(
        &self,
        ctx: &GitCtx,
        dir: &Path,
        index: u64,
        expected: &str,
    ) -> Result<String, Error> {
        let reference = format!("stash@{{{index}}}");
        let revision = format!("{reference}^{{commit}}");
        let actual = self
            .run_git(ctx, dir, &["rev-parse", "--verify", &revision])
            .await
            .map_err(|_| changed())?;
        if nerve_compat::text::trim(&actual.stdout) != expected {
            return Err(changed());
        }
        Ok(reference)
    }

    pub async fn create_stash(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        area: GitChangeArea,
        paths: &[String],
    ) -> Result<GitMutationResponse, Error> {
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                map_git(self.create_area_stash(&ctx, &dir, area, &paths).await)?;
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    pub async fn apply_stash(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        index: u64,
        expected_hash: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                let reference = self.verify_stash(&ctx, &dir, index, expected_hash).await?;
                // A stash without worktree changes restores the index too.
                let parent = format!("{reference}^2");
                let args = ["diff", "--name-only", parent.as_str(), reference.as_str()];
                let changes = map_git(self.run_git(&ctx, &dir, &args).await)?.stdout;
                let mut args = vec!["stash", "apply"];
                if nerve_compat::text::trim(&changes).is_empty() {
                    args.push("--index");
                }
                args.push(&reference);
                map_git(self.run_git(&ctx, &dir, &args).await)?;
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    pub async fn drop_stash(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        index: u64,
        expected_hash: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                let reference = self.verify_stash(&ctx, &dir, index, expected_hash).await?;
                let args = ["stash", "drop", reference.as_str()];
                map_git(self.run_git(&ctx, &dir, &args).await)?;
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }
}
