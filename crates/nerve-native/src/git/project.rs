//! Bounded, ephemeral project reads. No N-API and no Git writes.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::project_status::{guard_external_filters, prepare_read_options, submodule_statuses};
use super::repository::head_upstream;
use super::{FileStatus, GitReadError};
use crate::core::admission::ActivePermit;
use crate::core::cancellation::CancellationToken;
use crate::core::error::{ErrorDetail, ErrorKind};

pub(crate) const MAX_REPOSITORIES: usize = 128;
const MAX_ENTRIES: usize = 100_000;
const MAX_STATUS: usize = 20_000;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_WALK: usize = 100_000;
const MAX_PATH: usize = 4096;
// Two calls, each with at most two repository workers. Admission is reserved
// before AsyncTask submission, not after occupying a libuv worker.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
pub(crate) fn admit() -> Result<ActivePermit<'static>, ErrorDetail> {
    ActivePermit::acquire(&ACTIVE, 2).ok_or_else(|| {
        ErrorDetail::new(
            ErrorKind::LimitExceeded,
            "native Git read capacity reached",
            true,
        )
    })
}
pub(crate) fn check(token: &CancellationToken) -> Result<(), GitReadError> {
    if token.is_cancelled() {
        Err(GitReadError::new(
            ErrorKind::Cancelled,
            "Git read cancelled",
        ))
    } else {
        Ok(())
    }
}
pub(crate) fn detail(error: GitReadError) -> ErrorDetail {
    ErrorDetail::new(error.kind, error.message, false)
}
fn text(path: &Path) -> Result<String, GitReadError> {
    let value = path.to_str().ok_or_else(|| {
        GitReadError::new(ErrorKind::Unsupported, "non-UTF-8 paths are unsupported")
    })?;
    if value.len() > MAX_PATH {
        return Err(limit("path length"));
    }
    Ok(value.to_owned())
}
pub(super) fn limit(what: &str) -> GitReadError {
    GitReadError::new(
        ErrorKind::LimitExceeded,
        format!("Git {what} limit exceeded"),
    )
}
pub(super) fn io(error: std::io::Error) -> GitReadError {
    GitReadError::new(ErrorKind::Io, error.to_string())
}

#[derive(Clone, Debug)]
pub struct Repository {
    pub relative_path: String,
    pub work_dir: String,
    pub git_dir: String,
    pub common_dir: String,
}
#[derive(Debug)]
pub struct Discovery {
    pub root: String,
    pub project_is_repo: bool,
    pub repositories: Vec<Repository>,
}
#[cfg(test)]
fn identity(root: &Path, path: &Path) -> Result<Repository, GitReadError> {
    // Match discover(): compare canonical worktrees with a canonical root, even
    // when the fixture's temporary directory has a symlinked ancestor (macOS).
    let root = root.canonicalize().map_err(io)?;
    identity_with_path_limit(&root, path, MAX_PATH)
}
fn identity_with_path_limit(
    root: &Path,
    path: &Path,
    path_limit: usize,
) -> Result<Repository, GitReadError> {
    let repo = gix::open(path).map_err(|e| GitReadError::from_gix("open repository", e))?;
    let work_dir = repo
        .workdir()
        .ok_or_else(|| GitReadError::new(ErrorKind::Unsupported, "bare repository"))?
        .canonicalize()
        .map_err(io)?;
    if !work_dir.starts_with(root) {
        return Err(GitReadError::new(
            ErrorKind::InvalidInput,
            "worktree outside project",
        ));
    }
    let relative = work_dir.strip_prefix(root).expect("contained");
    let identity = Repository {
        relative_path: if relative.as_os_str().is_empty() {
            ".".into()
        } else {
            text(relative)?.replace(std::path::MAIN_SEPARATOR, "/")
        },
        work_dir: text(&work_dir)?,
        git_dir: text(&repo.git_dir().canonicalize().map_err(io)?)?,
        common_dir: text(&repo.common_dir().canonicalize().map_err(io)?)?,
    };
    if [
        &identity.relative_path,
        &identity.work_dir,
        &identity.git_dir,
        &identity.common_dir,
    ]
    .iter()
    .any(|path| path.len() > path_limit)
    {
        return Err(limit("path length"));
    }
    Ok(identity)
}
fn skippable_identity(error: &GitReadError) -> bool {
    matches!(
        error.kind,
        ErrorKind::NotRepository | ErrorKind::NotFound | ErrorKind::Io | ErrorKind::Corrupt
    ) || (error.kind == ErrorKind::Unsupported && error.message == "bare repository")
}
pub(crate) fn discover(root: &str, token: &CancellationToken) -> Result<Discovery, GitReadError> {
    discover_with_path_limit(root, token, MAX_PATH)
}
fn discover_with_path_limit(
    root: &str,
    token: &CancellationToken,
    path_limit: usize,
) -> Result<Discovery, GitReadError> {
    check(token)?;
    if root.len() > MAX_PATH {
        return Err(limit("path length"));
    }
    let root = Path::new(root).canonicalize().map_err(io)?;
    let mut repositories = Vec::new();
    let root_identity = identity_with_path_limit(&root, &root, path_limit);
    check(token)?;
    let project_is_repo = match root_identity {
        Ok(repo) => {
            repositories.push(repo);
            true
        }
        Err(error) if skippable_identity(&error) => false,
        Err(error) => return Err(error),
    };
    if !project_is_repo {
        let mut pending = vec![(root.clone(), 0)];
        let mut visited = 0;
        while let Some((dir, depth)) = pending.pop() {
            check(token)?;
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(_) => continue,
            };
            for entry in entries {
                check(token)?;
                visited += 1;
                if visited > MAX_ENTRIES {
                    return Err(limit("discovery entries"));
                }
                let Ok(entry) = entry else { continue };
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if !kind.is_dir() || kind.is_symlink() {
                    continue;
                }
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with('.')
                    || ["node_modules", "dist", "build"].contains(&name.as_ref())
                {
                    continue;
                }
                let path = entry.path();
                // Canonical containment also catches a directory changed to a symlink after enumeration.
                let canonical = path.canonicalize().map_err(io)?;
                if !canonical.starts_with(&root) {
                    return Err(GitReadError::new(
                        ErrorKind::InvalidInput,
                        "discovery path escaped project",
                    ));
                }
                if path.join(".git").exists() {
                    match identity_with_path_limit(&root, &path, path_limit) {
                        Ok(repo) => {
                            repositories.push(repo);
                            if repositories.len() > MAX_REPOSITORIES {
                                return Err(limit("repository count"));
                            }
                        }
                        Err(error) if skippable_identity(&error) => {} // Inherited unreadable/corrupt-repository policy.
                        Err(error) => return Err(error),
                    }
                } else if depth < 2 {
                    pending.push((canonical, depth + 1));
                }
            }
        }
    }
    add_linked_worktrees(&root, &mut repositories, token, path_limit)?;
    repositories.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(Discovery {
        root: text(&root)?,
        project_is_repo,
        repositories,
    })
}
/// Checkout directories registered with a repository: its main working tree
/// (when not bare) and every linked worktree in `<common>/worktrees/*/gitdir`.
/// Missing (prunable) checkouts are dropped.
fn registered_checkouts(common_dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if common_dir.file_name().is_some_and(|name| name == ".git")
        && let Some(parent) = common_dir.parent()
    {
        found.push(parent.to_path_buf());
    }
    let Ok(entries) = std::fs::read_dir(common_dir.join("worktrees")) else {
        return found;
    };
    let mut linked = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        let Ok(content) = std::fs::read_to_string(dir.join("gitdir")) else {
            continue;
        };
        let marker = Path::new(content.trim_end());
        let marker = if marker.is_absolute() {
            marker.to_path_buf()
        } else {
            dir.join(marker)
        };
        if let Some(work_dir) = marker.parent() {
            linked.push(work_dir.to_path_buf());
        }
    }
    linked.sort();
    found.extend(linked);
    found
}
/// Adds every linked (and main) checkout of each discovered repository that is
/// inside the project, including dot-directories and any depth. Checkouts
/// outside the project are excluded. Linked worktrees count toward the limit.
fn add_linked_worktrees(
    root: &Path,
    repositories: &mut Vec<Repository>,
    token: &CancellationToken,
    path_limit: usize,
) -> Result<(), GitReadError> {
    let mut seen: std::collections::BTreeSet<String> =
        repositories.iter().map(|r| r.work_dir.clone()).collect();
    let mut groups: Vec<String> = Vec::new();
    for repo in repositories.iter() {
        if !groups.contains(&repo.common_dir) {
            groups.push(repo.common_dir.clone());
        }
    }
    for common_dir in groups {
        check(token)?;
        for checkout in registered_checkouts(Path::new(&common_dir)) {
            check(token)?;
            let Ok(canonical) = checkout.canonicalize() else {
                continue;
            };
            if !canonical.starts_with(root) {
                continue;
            }
            if seen.contains(&text(&canonical)?) {
                continue;
            }
            match identity_with_path_limit(root, &canonical, path_limit) {
                Ok(repo) if repo.common_dir == common_dir => {
                    seen.insert(repo.work_dir.clone());
                    repositories.push(repo);
                    if repositories.len() > MAX_REPOSITORIES {
                        return Err(limit("repository count"));
                    }
                }
                Ok(_) => {}
                Err(error) if skippable_identity(&error) => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(())
}

#[derive(Debug, Default)]
pub struct Counts {
    pub staged: u32,
    pub unstaged: u32,
    pub untracked: u32,
    pub ignored: u32,
    pub conflicted: u32,
}
#[derive(Debug)]
pub struct ProjectSnapshot {
    pub head_oid: Option<String>,
    pub branch: Option<String>,
    pub detached: bool,
    pub upstream: Option<String>,
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
    pub in_progress: Vec<String>,
    pub counts: Counts,
    pub files: Vec<FileStatus>,
}
#[derive(Debug)]
pub struct RepositoryResult {
    pub repository: Repository,
    pub snapshot: Result<ProjectSnapshot, ErrorDetail>,
}

pub(crate) fn snapshots(
    repositories: Vec<Repository>,
    ignored: bool,
    token: Arc<CancellationToken>,
) -> Result<Vec<RepositoryResult>, GitReadError> {
    if repositories.len() > MAX_REPOSITORIES {
        return Err(limit("repository count"));
    }
    for repo in &repositories {
        for path in [
            &repo.work_dir,
            &repo.git_dir,
            &repo.common_dir,
            &repo.relative_path,
        ] {
            if path.len() > MAX_PATH {
                return Err(limit("path length"));
            }
        }
    }
    check(&token)?;
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    // Output budget is shared across all workers; failures never return partial file lists.
    let bytes = AtomicUsize::new(0);
    let modules = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..repositories.len().min(2) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(repository) = repositories.get(i) else {
                        break;
                    };
                    let snapshot =
                        snapshot_with_modules(repository, ignored, &token, &bytes, &modules)
                            .map_err(detail);
                    results
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push((
                            i,
                            RepositoryResult {
                                repository: repository.clone(),
                                snapshot,
                            },
                        ));
                }
            });
        }
    });
    check(&token)?;
    let mut results = results
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    results.sort_by_key(|(i, _)| *i);
    Ok(results.into_iter().map(|(_, result)| result).collect())
}

#[cfg(test)]
fn snapshot(
    identity: &Repository,
    ignored: bool,
    token: &CancellationToken,
    bytes: &AtomicUsize,
) -> Result<ProjectSnapshot, GitReadError> {
    snapshot_with_modules(identity, ignored, token, bytes, &AtomicUsize::new(0))
}
fn snapshot_with_modules(
    identity: &Repository,
    ignored: bool,
    token: &CancellationToken,
    bytes: &AtomicUsize,
    modules: &AtomicUsize,
) -> Result<ProjectSnapshot, GitReadError> {
    check(token)?;
    let mut repo =
        gix::open(&identity.work_dir).map_err(|e| GitReadError::from_gix("open repository", e))?;
    if repo
        .workdir()
        .map(|path| path.canonicalize())
        .transpose()
        .map_err(io)?
        .as_deref()
        .map(text)
        .transpose()?
        .as_deref()
        != Some(identity.work_dir.as_str())
        || text(&repo.git_dir().canonicalize().map_err(io)?)? != identity.git_dir
        || text(&repo.common_dir().canonicalize().map_err(io)?)? != identity.common_dir
    {
        return Err(GitReadError::new(
            ErrorKind::InvalidInput,
            "repository identity changed; rediscover project",
        ));
    }
    repo.object_cache_size_if_unset(4 * 1024 * 1024);
    let head = repo
        .head()
        .map_err(|e| GitReadError::from_gix("read HEAD", e))?;
    let head_oid = head.id().map(|id| id.to_string());
    let branch = head.referent_name().map(|n| n.shorten().to_string());
    let detached = branch.is_none() && head_oid.is_some();
    let upstream = head_upstream(&repo)?;
    let (ahead, behind) = match (head.id(), &upstream) {
        (Some(head), Some((_, tip))) => (
            Some(count_walk(&repo, head.detach(), *tip, token)?),
            Some(count_walk(&repo, *tip, head.detach(), token)?),
        ),
        _ => (None, None),
    };
    let upstream = upstream.map(|(name, _)| name);
    check(token)?;
    let files = status(&mut repo, ignored, token, bytes, modules, 0, false)?.files;
    let mut counts = Counts::default();
    for file in &files {
        if file.ignored {
            counts.ignored += 1;
        } else if file.untracked {
            counts.untracked += 1;
        } else {
            if file.index != " " {
                counts.staged += 1;
            }
            if file.worktree != " " {
                counts.unstaged += 1;
            }
            if file.index == "U" || file.worktree == "U" {
                counts.conflicted += 1;
            }
        }
    }
    let in_progress = read_in_progress(&repo, token)?;
    Ok(ProjectSnapshot {
        head_oid,
        branch,
        detached,
        upstream,
        ahead,
        behind,
        in_progress,
        counts,
        files,
    })
}
pub(super) fn read_in_progress(
    repo: &gix::Repository,
    token: &CancellationToken,
) -> Result<Vec<String>, GitReadError> {
    let mut in_progress = Vec::new();
    for (marker, kind) in [
        ("MERGE_HEAD", "merge"),
        ("rebase-merge", "rebase"),
        ("rebase-apply", "rebase"),
        ("CHERRY_PICK_HEAD", "cherry_pick"),
        ("REVERT_HEAD", "revert"),
        ("BISECT_LOG", "bisect"),
    ] {
        check(token)?;
        if repo.git_dir().join(marker).try_exists().map_err(io)?
            && !in_progress.contains(&kind.to_owned())
        {
            in_progress.push(kind.to_owned());
        }
    }
    Ok(in_progress)
}

fn count_walk(
    repo: &gix::Repository,
    from: gix::ObjectId,
    hidden: gix::ObjectId,
    token: &CancellationToken,
) -> Result<u32, GitReadError> {
    let walk = repo
        .rev_walk([from])
        .with_hidden([hidden])
        .all()
        .map_err(|e| GitReadError::from_gix("walk revision", e))?;
    let mut count = 0;
    for item in walk {
        check(token)?;
        item.map_err(|e| GitReadError::from_gix("walk revision", e))?;
        count += 1;
        if count > MAX_WALK {
            return Err(limit("revision walk"));
        }
    }
    Ok(count as u32)
}

struct Collector<'a> {
    files: BTreeMap<String, FileStatus>,
    error: Option<GitReadError>,
    first_change: Option<gix::status::Item>,
    token: &'a CancellationToken,
    bytes: &'a AtomicUsize,
}
impl Collector<'_> {
    fn add(&mut self, item: gix::status::Item) {
        if matches!(
            &item,
            gix::status::Item::IndexWorktree(gix::status::index_worktree::Item::Modification {
                status: gix::status::plumbing::index_as_worktree::EntryStatus::NeedsUpdate(_),
                ..
            })
        ) {
            return;
        }
        if self.error.is_some() {
            return;
        }
        if self.first_change.is_none() {
            self.first_change = Some(item.clone());
        }
        if let Err(error) = check(self.token).and_then(|()| self.add_inner(item)) {
            self.error = Some(error);
        }
    }
    fn add_inner(&mut self, item: gix::status::Item) -> Result<(), GitReadError> {
        use gix::bstr::ByteSlice;
        let path = item
            .location()
            .to_str()
            .map_err(|_| GitReadError::new(ErrorKind::Unsupported, "non-UTF-8 status path"))?
            .to_owned();
        if path.len() > MAX_PATH {
            return Err(limit("path length"));
        }
        if !self.files.contains_key(&path) {
            if self.files.len() >= MAX_STATUS {
                return Err(limit("status entries"));
            }
            if self.bytes.fetch_add(path.len() + 128, Ordering::Relaxed) + path.len() + 128
                > MAX_BYTES
            {
                return Err(limit("batch result bytes"));
            }
        }
        apply_item(&mut self.files, path.clone(), item)?;
        if let Some(source) = self
            .files
            .get(&path)
            .and_then(|file| file.renamed_from.as_ref())
        {
            if source.len() > MAX_PATH {
                return Err(limit("rename source length"));
            }
            if self.bytes.fetch_add(source.len(), Ordering::Relaxed) + source.len() > MAX_BYTES {
                return Err(limit("batch result bytes"));
            }
        }
        Ok(())
    }
}

impl<'index> gix::status::plumbing::index_as_worktree_with_renames::VisitEntry<'index>
    for Collector<'_>
{
    type ContentChange = ();
    type SubmoduleStatus = gix::submodule::Status;
    fn visit_entry(
        &mut self,
        entry: gix::status::plumbing::index_as_worktree_with_renames::Entry<
            'index,
            (),
            Self::SubmoduleStatus,
        >,
    ) {
        self.add(gix::status::Item::IndexWorktree(entry.into()));
        // Errors stop collection, not sibling repositories. Low-level work is
        // joined before return; external cancellation still interrupts its loops.
    }
}
pub(super) struct StatusOutput {
    pub(super) files: Vec<FileStatus>,
    pub(super) first_change: Option<gix::status::Item>,
}
pub(super) fn status(
    repo: &mut gix::Repository,
    ignored: bool,
    token: &CancellationToken,
    bytes: &AtomicUsize,
    modules: &AtomicUsize,
    depth: usize,
    ignore_untracked: bool,
) -> Result<StatusOutput, GitReadError> {
    check(token)?;
    if depth > 8 {
        return Err(limit("submodule depth"));
    }
    let external_filters = prepare_read_options(repo)?;
    let index = repo
        .index_or_empty()
        .map_err(|e| GitReadError::from_gix("read index", e))?;
    if index.entries().len() > MAX_ENTRIES {
        return Err(limit("index entries"));
    }
    guard_external_filters(repo, &index, &external_filters, token)?;
    // Compute children sequentially before parent producer threads are started.
    let submodules = submodule_statuses(repo, &index, token, bytes, modules, depth)?;
    let mut collector = Collector {
        files: BTreeMap::new(),
        error: None,
        first_change: None,
        token,
        bytes,
    };
    let tree = repo
        .head_tree_id_or_empty()
        .map_err(|e| GitReadError::from_gix("read HEAD tree", e))?;
    // The implicit tree/index pathspec matches only the process cwd prefix.
    // Project snapshots always cover the entire repository, like worktree status.
    let mut pathspec = repo
        .pathspec(
            false,
            None::<&str>,
            false,
            &index,
            gix::worktree::stack::state::attributes::Source::IdMapping,
        )
        .map_err(|e| GitReadError::from_gix("prepare repository-wide status pathspec", e))?;
    repo.tree_index_status(
        &tree,
        &index,
        Some(&mut pathspec),
        gix::status::tree_index::TrackRenames::AsConfigured,
        |change, _, _| {
            collector.add(gix::status::Item::TreeIndex(change.into_owned()));
            if collector.error.is_some() || token.is_cancelled() {
                Ok::<_, std::convert::Infallible>(std::ops::ControlFlow::Break(()))
            } else {
                Ok(std::ops::ControlFlow::Continue(()))
            }
        },
    )
    .map_err(|e| GitReadError::from_gix("tree index status", e))?;
    if let Some(error) = collector.error.take() {
        return Err(error);
    }
    check(token)?;
    let mut dirwalk = repo
        .dirwalk_options()
        .map_err(|e| GitReadError::from_gix("status options", e))?;
    if ignored {
        dirwalk.set_emit_ignored(Some(gix::dir::walk::EmissionMode::Matching));
    }
    let untracked = repo
        .config_snapshot()
        .string("status.showUntrackedFiles")
        .map(|v| v.to_string());
    if untracked.as_deref() == Some("all") {
        dirwalk.set_emit_untracked(gix::dir::walk::EmissionMode::Matching);
    }
    let interrupt = token.owned_flag();
    let result = repo.index_worktree_status(
        &index,
        Vec::<gix::bstr::BString>::new(),
        &mut collector,
        gix::status::plumbing::index_as_worktree::traits::FastEq,
        submodules,
        &mut gix::progress::Discard,
        &interrupt,
        gix::status::index_worktree::Options {
            sorting: None,
            dirwalk_options: if ignore_untracked || untracked.as_deref() == Some("no") {
                None
            } else {
                Some(dirwalk)
            },
            rewrites: None,
            thread_limit: Some(1),
        },
    );
    if let Some(error) = collector.error {
        return Err(error);
    }
    check(token)?;
    result.map_err(|e| GitReadError::from_gix("worktree status", e))?;
    // Detect newly selected external filters too. Their definitions were removed
    // from the in-memory read view, so an attributes race can never launch one.
    guard_external_filters(repo, &index, &external_filters, token)?;
    Ok(StatusOutput {
        files: collector.files.into_values().collect(),
        first_change: collector.first_change,
    })
}

pub(super) fn apply_item(
    files: &mut BTreeMap<String, FileStatus>,
    path: String,
    item: gix::status::Item,
) -> Result<(), GitReadError> {
    let status = files.entry(path.clone()).or_insert_with(|| FileStatus {
        path,
        index: " ".into(),
        worktree: " ".into(),
        ..FileStatus::default()
    });
    match item {
        gix::status::Item::TreeIndex(change) => {
            use gix::diff::index::ChangeRef;
            status.index = match &change {
                ChangeRef::Addition { .. } => "A",
                ChangeRef::Deletion { .. } => "D",
                ChangeRef::Modification { .. } => "M",
                ChangeRef::Rewrite {
                    source_location,
                    copy,
                    ..
                } => {
                    status.renamed_from = Some(path_text(source_location)?);
                    if *copy { "C" } else { "R" }
                }
            }
            .into();
        }
        gix::status::Item::IndexWorktree(change) => {
            if let gix::status::index_worktree::Item::DirectoryContents { entry, .. } = &change {
                match entry.status {
                    gix::dir::entry::Status::Ignored(_) => {
                        status.index = "!".into();
                        status.worktree = "!".into();
                        status.ignored = true;
                        return Ok(());
                    }
                    gix::dir::entry::Status::Untracked => {
                        status.index = "?".into();
                        status.worktree = "?".into();
                        status.untracked = true;
                        return Ok(());
                    }
                    _ => {}
                }
            }
            if let gix::status::index_worktree::Item::Rewrite { source, copy, .. } = &change {
                status.renamed_from = Some(path_text(source.rela_path())?);
                status.worktree = if *copy { "C" } else { "R" }.into();
                return Ok(());
            }
            status.worktree = match change.summary() {
                Some(gix::status::index_worktree::iter::Summary::Removed) => "D",
                Some(gix::status::index_worktree::iter::Summary::Added) => "?",
                Some(gix::status::index_worktree::iter::Summary::Renamed) => "R",
                Some(gix::status::index_worktree::iter::Summary::Copied) => "C",
                Some(gix::status::index_worktree::iter::Summary::Conflict) => "U",
                Some(gix::status::index_worktree::iter::Summary::Modified)
                | Some(gix::status::index_worktree::iter::Summary::TypeChange)
                | Some(gix::status::index_worktree::iter::Summary::IntentToAdd) => "M",
                None => " ",
            }
            .into();
            status.untracked = status.worktree == "?";
            if status.untracked {
                status.index = "?".into();
            }
        }
    }
    Ok(())
}
pub(super) fn path_text(path: &gix::bstr::BStr) -> Result<String, GitReadError> {
    use gix::bstr::ByteSlice;
    path.to_str()
        .map(ToOwned::to_owned)
        .map_err(|_| GitReadError::new(ErrorKind::Unsupported, "non-UTF-8 status path"))
}

pub(crate) struct Operation {
    pub(crate) token: Arc<CancellationToken>,
    started: std::sync::atomic::AtomicBool,
    _permit: ActivePermit<'static>,
}
fn operations() -> &'static crate::core::registry::HandleRegistry<Operation> {
    static REGISTRY: std::sync::OnceLock<crate::core::registry::HandleRegistry<Operation>> =
        std::sync::OnceLock::new();
    REGISTRY.get_or_init(crate::core::registry::HandleRegistry::new)
}
pub(crate) fn create_operation() -> Result<u32, ErrorDetail> {
    let permit = admit()?;
    Ok(operations().insert(Arc::new(Operation {
        token: Arc::new(CancellationToken::default()),
        started: std::sync::atomic::AtomicBool::new(false),
        _permit: permit,
    })))
}
pub(crate) fn start_operation(id: u32) -> Result<Arc<Operation>, ErrorDetail> {
    let operation = operations()
        .get(id)
        .ok_or_else(|| ErrorDetail::new(ErrorKind::InvalidInput, "unknown Git operation", false))?;
    if operation.started.swap(true, Ordering::AcqRel) {
        return Err(ErrorDetail::new(
            ErrorKind::InvalidInput,
            "Git operation already started",
            false,
        ));
    }
    Ok(operation)
}
pub(crate) fn cancel_operation(id: u32) {
    if let Some(operation) = operations().get(id) {
        operation.token.cancel();
    }
}
pub(crate) fn close_operation(id: u32) {
    if let Some(operation) = operations().remove(id) {
        operation.token.cancel();
    }
}

#[cfg(test)]
#[path = "tests/project.rs"]
mod tests;
