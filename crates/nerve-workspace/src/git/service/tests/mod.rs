use std::process::Command;

use nerve_contracts::{GitChangeArea, GitFileDiffGetResult};

use super::*;

mod github;
mod reads;
mod workflows;

struct One(Project);

impl Projects for One {
    fn get(&self, id: &str) -> Option<Project> {
        (id == self.0.id).then(|| self.0.clone())
    }

    fn list(&self) -> Vec<Project> {
        vec![self.0.clone()]
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=a", "-c", "user.email=a@example.invalid"])
        .args(["-c", "commit.gpgSign=false", "-c", "core.hooksPath=none"])
        // Git for Windows turns this on.
        .args(["-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .expect("git");
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn configure(dir: &Path) {
    for (key, value) in [
        ("user.name", "a"),
        ("user.email", "a@example.invalid"),
        ("commit.gpgSign", "false"),
        ("core.hooksPath", "none"),
        ("core.autocrlf", "false"),
    ] {
        git(dir, &["config", key, value]);
    }
}

struct Fixture {
    root: tempfile::TempDir,
    repo: PathBuf,
    service: GitService,
    ctx: GitCtx,
}

impl Fixture {
    /// A project that is a repository, with a bare `origin` beside it.
    fn new() -> Self {
        let root = tempfile::tempdir().expect("temp");
        let origin = root.path().join("origin.git");
        std::fs::create_dir(&origin).expect("mkdir");
        git(&origin, &["init", "-q", "--bare", "--initial-branch=main"]);
        let repo = root.path().join("project");
        std::fs::create_dir(&repo).expect("mkdir");
        git(&repo, &["init", "-q", "--initial-branch=main"]);
        configure(&repo);
        std::fs::write(repo.join("a.txt"), "a\n").expect("write");
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "first"]);
        git(
            &repo,
            &["remote", "add", "origin", &origin.to_string_lossy()],
        );
        git(&repo, &["push", "-qu", "origin", "main"]);
        let project = Project {
            id: "p".to_string(),
            name: "Project".to_string(),
            directory: repo.to_string_lossy().into_owned(),
            created_at: String::new(),
            updated_at: String::new(),
        };
        let launch = ReaderLaunch {
            program: "false".to_string(),
            args: Vec::new(),
        };
        let service = GitService::new(
            Arc::new(One(project)),
            GitLanes::default(),
            launch,
            GitObservers::default(),
        );
        Self {
            repo: nerve_compat::path::realpath(&repo).expect("canonical"),
            root,
            service,
            ctx: GitCtx::default(),
        }
    }

    fn write(&self, path: &str, content: &str) {
        std::fs::write(self.repo.join(path), content).expect("write");
    }
}

fn code<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    result.expect_err("refused").into_service().code
}

#[tokio::test]
async fn summarizes_and_keeps_repository_paths_inside_the_project() {
    let f = Fixture::new();
    f.write("a.txt", "changed\n");
    f.write("new.txt", "n\n");
    let overview = f
        .service
        .overview(&f.ctx, "p", ".")
        .await
        .expect("overview");
    assert_eq!(overview.repo.name, "Project");
    assert_eq!(overview.base_branch, "main");
    assert!(overview.on_base_branch && overview.repo.dirty);
    assert_eq!((overview.unstaged_count, overview.untracked_count), (1, 1));
    assert_eq!(overview.repo.ahead, Some(0));
    let summary = f.service.repo_summary(&f.ctx, "p", ".").await;
    assert_eq!(summary.expect("summary").change_count, 2);
    let found = f.service.discover_repos(&f.ctx, "p", false).await;
    let found = found.expect("discovery");
    assert!(found.project_is_repo && found.stale.is_none());
    assert_eq!(found.repos[0].relative_path, ".");
    let status = f
        .service
        .project_file_status("p", true)
        .await
        .expect("status");
    let paths: Vec<_> = status.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["a.txt", "new.txt"]);
    for outside in ["..", "../origin.git", "/"] {
        let resolved = f.service.resolve_repo_dir("p", outside).await;
        assert_eq!(code(resolved), "GIT_REPO_OUT_OF_SCOPE");
    }
    f.service.close().await;
    assert!(f.service.overview(&f.ctx, "p", ".").await.is_err());
}

#[tokio::test]
async fn stages_diffs_discards_and_stashes_one_area() {
    let f = Fixture::new();
    let (s, ctx) = (&f.service, &f.ctx);
    f.write("a.txt", "staged\n");
    s.stage_file(ctx, "p", ".", "a.txt").await.expect("stage");
    f.write("a.txt", "staged\nunstaged\n");
    let diff = s
        .file_diff(ctx, "p", ".", "a.txt", GitChangeArea::Staged)
        .await;
    let GitFileDiffGetResult::Variant0(diff) = diff.expect("diff") else {
        panic!("text diff");
    };
    assert_eq!(
        (diff.original.as_str(), diff.modified.as_str()),
        ("a\n", "staged\n")
    );

    // Only the staged side goes into the stash; the worktree keeps its edit.
    let stashed = s.create_stash(ctx, "p", ".", GitChangeArea::Staged, &[]);
    assert_eq!(stashed.await.expect("stash").repo.stash_count, 1);
    assert_eq!(git(&f.repo, &["diff", "--cached", "--name-only"]), "");
    let text = std::fs::read_to_string(f.repo.join("a.txt")).expect("read");
    assert_eq!(text, "staged\nunstaged\n");

    let stale = s.drop_stash(ctx, "p", ".", 0, "0000000").await;
    assert_eq!(code(stale), "GIT_STASH_CHANGED");
    let hash = git(&f.repo, &["rev-parse", "stash@{0}"]);
    s.drop_stash(ctx, "p", ".", 0, &hash).await.expect("drop");

    f.write("new.txt", "n\n");
    for path in ["a.txt", "new.txt"] {
        s.discard_file(ctx, "p", ".", path).await.expect("discard");
    }
    assert_eq!(git(&f.repo, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn branches_and_worktrees_refuse_what_would_lose_work() {
    let f = Fixture::new();
    let (s, ctx) = (&f.service, &f.ctx);
    let bad = s.create_branch(ctx, "p", ".", "bad name").await;
    assert_eq!(code(bad), "GIT_INVALID_BRANCH_NAME");
    s.create_branch(ctx, "p", ".", "topic")
        .await
        .expect("create");
    let current = s.delete_branch(ctx, "p", ".", "topic").await;
    assert_eq!(code(current), "GIT_CURRENT_BRANCH_DELETE");
    s.switch_branch(ctx, "p", ".", "main")
        .await
        .expect("switch");
    let missing = s.delete_branch(ctx, "p", ".", "topic-none").await;
    assert_eq!(code(missing), "GIT_BRANCH_NOT_FOUND");
    s.delete_branch(ctx, "p", ".", "topic")
        .await
        .expect("delete");

    let created = s.create_worktree(ctx, "p", ".", "Feature/x", None).await;
    let created = created.expect("worktree").repo;
    assert_eq!(created.relative_path, ".worktrees/feature-x");
    assert!(!created.primary_worktree);
    assert_eq!(created.name, "project");
    // The folder is excluded from the primary's status.
    assert_eq!(git(&f.repo, &["status", "--porcelain"]), "");
    let again = s.create_worktree(ctx, "p", ".", "Feature/x", None).await;
    assert_eq!(code(again), "GIT_WORKTREE_EXISTS");
    let used = s.create_worktree(ctx, "p", ".", "Feature/x", Some("other"));
    assert_eq!(code(used.await), "GIT_BRANCH_CHECKED_OUT");
    let path = ".worktrees/feature-x";
    std::fs::write(f.repo.join(path).join("wip"), "w").expect("write");
    let dirty = s.remove_worktree(ctx, "p", path, false, true).await;
    assert_eq!(code(dirty), "GIT_WORKTREE_DIRTY");
    let removed = s.remove_worktree(ctx, "p", path, true, true).await;
    assert_eq!(removed.expect("remove").repo.relative_path, ".");
    assert_eq!(git(&f.repo, &["branch", "--list", "Feature/x"]), "");
    let primary = s.remove_worktree(ctx, "p", ".", true, false).await;
    assert_eq!(code(primary), "GIT_PRIMARY_WORKTREE");
}

#[tokio::test]
async fn pushes_fetches_and_syncs_with_the_remote() {
    let f = Fixture::new();
    let (s, ctx) = (&f.service, &f.ctx);
    let other = f.root.path().join("other");
    let origin = f.root.path().join("origin.git");
    let url = origin.to_string_lossy().into_owned();
    git(f.root.path(), &["clone", "-q", &url, "other"]);
    std::fs::write(other.join("b.txt"), "b\n").expect("write");
    git(&other, &["add", "."]);
    git(&other, &["commit", "-qm", "second"]);
    git(&other, &["push", "-q"]);

    let fetched = s.background_fetch(ctx, "p", ".").await.expect("fetch");
    assert_eq!(fetched, BackgroundFetch::Done { moved: true });
    let summary = s.repo_summary(ctx, "p", ".").await.expect("summary");
    assert_eq!(summary.behind, Some(1));
    f.write("c.txt", "c\n");
    git(&f.repo, &["add", "."]);
    git(&f.repo, &["commit", "-qm", "third"]);
    let diverged = s.pull(ctx, "p", ".").await.expect_err("diverged");
    assert_eq!(diverged.safe().category, "non-fast-forward");
    git(&f.repo, &["rebase", "-q", "origin/main"]);
    let synced = s.sync_branch(ctx, "p", ".").await.expect("sync").repo;
    assert_eq!((synced.ahead, synced.behind), (Some(0), Some(0)));

    s.create_branch(ctx, "p", ".", "topic")
        .await
        .expect("branch");
    assert_eq!(code(s.pull(ctx, "p", ".").await), "GIT_NO_UPSTREAM");
    let pushed = s.push(ctx, "p", ".").await.expect("push");
    assert!(pushed.repo.has_upstream);
    let back = s.switch_base_and_pull(ctx, "p", ".", None).await;
    let back = back.expect("base").repo;
    assert_eq!(back.current_branch.as_deref(), Some("main"));
    let bad = s.clone_repository(ctx, "p", "copy", " ").await;
    assert_eq!(code(bad), "GIT_INVALID_REMOTE");
    let cloned = s.clone_repository(ctx, "p", "copy", &url).await;
    assert_eq!(cloned.expect("clone").repo.relative_path, "copy");
}

/// Handlers spawn these.
#[tokio::test]
async fn operations_can_be_spawned() {
    fn send<T: Send>(_: &T) {}
    let f = Fixture::new();
    let (s, ctx) = (&f.service, &f.ctx);
    send(&s.overview(ctx, "p", "."));
    send(&s.repo_summary(ctx, "p", "."));
    send(&s.discover_repos(ctx, "p", false));
    send(&s.project_file_status("p", false));
    send(&s.create_branch(ctx, "p", ".", "x"));
    send(&s.switch_branch(ctx, "p", ".", "x"));
    send(&s.delete_branch(ctx, "p", ".", "x"));
    send(&s.create_worktree(ctx, "p", ".", "x", None));
    send(&s.remove_worktree(ctx, "p", ".", false, false));
    send(&s.stage_file(ctx, "p", ".", "x"));
    send(&s.discard_file(ctx, "p", ".", "x"));
    send(&s.create_stash(ctx, "p", ".", GitChangeArea::Staged, &[]));
    send(&s.apply_stash(ctx, "p", ".", 0, "x"));
    send(&s.sync_branch(ctx, "p", "."));
    send(&s.switch_base_and_pull(ctx, "p", ".", None));
    send(&s.push(ctx, "p", "."));
    send(&s.fetch(ctx, "p", "."));
    send(&s.background_fetch(ctx, "p", "."));
    send(&s.clone_repository(ctx, "p", "x", "y"));
    send(&s.file_diff(ctx, "p", ".", "x", GitChangeArea::Staged));
}
