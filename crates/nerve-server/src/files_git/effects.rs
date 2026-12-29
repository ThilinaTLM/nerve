//! What these services do to each other. Effects "now" happen in
//! the call that reports the cause; the others are queued.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use nerve_contracts::{ConversationReference, GitProjectReadError};
use nerve_git::lanes::GitCtx;
use nerve_workspace::files::search::PathIndexes;
use nerve_workspace::git::GitService;
use nerve_workspace::git::issue_sync::IssueSync;
use nerve_workspace::git::pr_sync::{PrSource, PrSyncService};
use nerve_workspace::git::read_notices::GitReadNotices;
use nerve_workspace::git::reporting::{Mutation, MutationListener};
use nerve_workspace::git::sync::{BranchChange, GitWorkspaceSync, SyncObserver};
use nerve_workspace::github::reference::{CreatedKind, created_reference};
use nerve_workspace::monitoring::MonitorObserver;
use tokio::sync::mpsc;

/// A git mutation succeeded: sync and pull requests look again.
pub(super) fn mutated(sync: GitWorkspaceSync, pr_sync: PrSyncService) -> MutationListener {
    Arc::new(move |signal| {
        let (project, repo) = (&signal.project_id, &signal.repo);
        if signal.mutation.is_project_wide() {
            sync.mark_project_dirty(project, true);
        } else {
            sync.mark_dirty(project, repo, true);
        }
        match (signal.mutation, signal.number, &signal.branch) {
            (Mutation::MergePr, Some(number), _) => {
                pr_sync.merged(project, repo, i64::try_from(number).unwrap_or(i64::MAX));
            }
            (Mutation::Push | Mutation::SyncBranch, _, Some(branch)) => {
                pr_sync.expect(project, repo, branch);
            }
            _ => pr_sync.signal(project, repo, None),
        }
    })
}

/// Workspace sync saw another branch, or a read failed.
pub(super) struct SyncEffects {
    pub pr_sync: PrSyncService,
    pub read_notices: GitReadNotices,
}

impl SyncObserver for SyncEffects {
    fn read_errors(&self, project_id: &str, errors: &[GitProjectReadError]) {
        self.read_notices.report(project_id, errors);
    }

    fn branch_changed(&self, change: BranchChange) {
        self.pr_sync.branch_changed(change);
    }
}

struct RepositoryNotice {
    project_id: String,
    repo: String,
    uncertain: bool,
    worktrees_changed: bool,
}

/// What a change of files means. Project files also update the path indexes.
pub(super) struct Monitored {
    git: GitService,
    pr_sync: PrSyncService,
    indexes: PathIndexes,
    /// In order, as reads are invalidated before the sync hears.
    notices: mpsc::UnboundedSender<RepositoryNotice>,
}

impl Monitored {
    pub(super) fn start(
        git: GitService,
        pr_sync: PrSyncService,
        sync: Arc<OnceLock<GitWorkspaceSync>>,
        indexes: PathIndexes,
    ) -> Self {
        let (notices, mut queued) = mpsc::unbounded_channel::<RepositoryNotice>();
        let reads = git.clone();
        tokio::spawn(async move {
            while let Some(notice) = queued.recv().await {
                // Only this repository: the project's other reads go on.
                reads
                    .invalidate_repo_reads(&notice.project_id, &notice.repo, notice.uncertain)
                    .await;
                if let Some(sync) = sync.get() {
                    sync.on_notice(
                        &notice.project_id,
                        &notice.repo,
                        notice.uncertain,
                        notice.worktrees_changed,
                    );
                }
            }
        });
        Self {
            git,
            pr_sync,
            indexes,
            notices,
        }
    }
}

impl MonitorObserver for Monitored {
    fn project_notice(&self, project_id: &str, uncertain: bool) {
        self.git.invalidate_project_reads(project_id, uncertain);
    }

    fn project_paths_changed(&self, project_id: &str, paths: Option<&[String]>) {
        self.indexes.changed(project_id, paths);
    }

    fn remote_refs_changed(&self, project_id: &str, repo: &str, branches: &[String]) {
        if branches.is_empty() {
            self.pr_sync.signal(project_id, repo, None);
        }
        for branch in branches {
            self.pr_sync.expect(project_id, repo, branch);
        }
    }

    fn repository_changed(&self, repository: &Path, uncertain: bool) {
        if !uncertain {
            self.git.invalidate_stable_metadata(repository);
        }
    }

    fn repository_notice(
        &self,
        project_id: &str,
        repo: &str,
        uncertain: bool,
        worktrees_changed: bool,
    ) {
        let _ = self.notices.send(RepositoryNotice {
            project_id: project_id.to_owned(),
            repo: repo.to_owned(),
            uncertain,
            worktrees_changed,
        });
    }
}

/// Pull requests and issues conversations report having created, each looked at once.
#[derive(Clone)]
pub struct CreatedReferences {
    queued: mpsc::UnboundedSender<(String, Vec<ConversationReference>)>,
}

impl CreatedReferences {
    pub(super) fn start(git: GitService, pr_sync: PrSyncService, issues: IssueSync) -> Self {
        let (queued, mut received) =
            mpsc::unbounded_channel::<(String, Vec<ConversationReference>)>();
        tokio::spawn(async move {
            let mut seen: HashSet<(String, String)> = HashSet::new();
            while let Some((project_id, references)) = received.recv().await {
                for reference in references {
                    let Some(created) = created_reference(&reference) else {
                        continue;
                    };
                    if !seen.insert((project_id.clone(), reference.resource_key.clone())) {
                        continue;
                    }
                    let ctx = GitCtx::default();
                    let Ok(found) = git.discover_repos(&ctx, &project_id, false).await else {
                        continue;
                    };
                    for repo in found.repos {
                        let key = git.remote_key(&project_id, &repo.relative_path).await;
                        if !key.is_some_and(|key| created.matches(&key)) {
                            continue;
                        }
                        let path = &repo.relative_path;
                        match created.kind {
                            CreatedKind::PullRequest => {
                                pr_sync.signal(&project_id, path, Some(created.number));
                            }
                            CreatedKind::Issue => issues.signal(&project_id, path),
                        }
                    }
                }
            }
        });
        Self { queued }
    }

    /// A conversation's references, as its summary has them now. Never blocks.
    pub fn observe(&self, project_id: &str, references: &[ConversationReference]) {
        if !references.is_empty() {
            let _ = self
                .queued
                .send((project_id.to_owned(), references.to_vec()));
        }
    }
}
