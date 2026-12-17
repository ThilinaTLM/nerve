use super::*;
use std::process::Command;
static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "nerve-git-project-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn repo(&self, relative: &str) -> PathBuf {
        let path = self.0.join(relative);
        std::fs::create_dir_all(&path).unwrap();
        git(&path, &["init", "--initial-branch=main"]);
        git(&path, &["config", "user.name", "Synthetic"]);
        git(
            &path,
            &["config", "user.email", "synthetic@example.invalid"],
        );
        std::fs::write(path.join("tracked.txt"), "base\n").unwrap();
        std::fs::write(path.join(".gitignore"), "*.ignored\n").unwrap();
        git(&path, &["add", "."]);
        git(&path, &["commit", "-qm", "initial"]);
        path
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn git_output(path: &Path, args: &[&str]) -> std::process::Output {
    let isolation = Fixture::new();
    let empty = isolation.0.join("empty");
    std::fs::create_dir(&empty).unwrap();
    let config = isolation.0.join("config");
    std::fs::write(&config, "").unwrap();
    let mut command = Command::new("git");
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default());
    if let Some(system_root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", system_root);
    }
    command
        .args([
            "-c",
            &format!("core.hooksPath={}", empty.display()),
            "-c",
            &format!("core.attributesFile={}", config.display()),
            "-c",
            "commit.gpgSign=false",
            "-c",
            "tag.gpgSign=false",
            "-c",
            "credential.helper=",
        ])
        .args(args)
        .current_dir(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_SYSTEM", &config)
        .env("GIT_CONFIG_GLOBAL", &config)
        .env("GIT_TEMPLATE_DIR", &empty)
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap()
}
fn git(path: &Path, args: &[&str]) {
    let output = git_output(path, args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
#[test]
fn root_metadata_path_bound_is_not_downgraded_to_non_repository() {
    let fixture = Fixture::new();
    fixture.repo(".");
    let root = fixture.0.canonicalize().unwrap();
    let error = discover_with_path_limit(
        root.to_str().unwrap(),
        &CancellationToken::default(),
        root.to_str().unwrap().len() + 4,
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::LimitExceeded);
}
#[test]
fn discovery_preserves_depth_exclusions_and_root_short_circuit() {
    let fixture = Fixture::new();
    fixture.repo("a/b/c");
    fixture.repo("too/deep/for/discovery");
    fixture.repo("node_modules/hidden");
    fixture.repo(".hidden");
    let token = CancellationToken::default();
    let found = discover(fixture.0.to_str().unwrap(), &token).unwrap();
    assert!(!found.project_is_repo);
    assert_eq!(found.repositories.len(), 1);
    assert_eq!(found.repositories[0].relative_path, "a/b/c");
    fixture.repo(".");
    let found = discover(fixture.0.to_str().unwrap(), &token).unwrap();
    assert!(found.project_is_repo);
    assert_eq!(found.repositories.len(), 1);
    assert_eq!(found.repositories[0].relative_path, ".");
}
#[cfg(unix)]
#[test]
fn discovery_does_not_follow_directory_symlinks() {
    let fixture = Fixture::new();
    let outside = Fixture::new();
    outside.repo("outside");
    std::os::unix::fs::symlink(&outside.0, fixture.0.join("escape")).unwrap();
    assert!(
        discover(fixture.0.to_str().unwrap(), &CancellationToken::default())
            .unwrap()
            .repositories
            .is_empty()
    );
}
#[cfg(unix)]
#[test]
fn symlinked_project_root_uses_canonical_identity_without_relaxing_containment() {
    let fixture = Fixture::new();
    let repository = fixture.repo("real/repo");
    let outside = fixture.repo("real-sibling");
    let alias = fixture.0.join("alias");
    std::os::unix::fs::symlink(fixture.0.join("real"), &alias).unwrap();
    assert_ne!(alias, alias.canonicalize().unwrap());

    let descriptor = identity(&alias, &alias.join("repo")).unwrap();
    assert_eq!(descriptor.relative_path, "repo");
    assert_eq!(
        Path::new(&descriptor.work_dir),
        repository.canonicalize().unwrap()
    );
    let found = discover(alias.to_str().unwrap(), &CancellationToken::default()).unwrap();
    assert_eq!(Path::new(&found.root), alias.canonicalize().unwrap());
    assert_eq!(found.repositories.len(), 1);
    assert_eq!(found.repositories[0].work_dir, descriptor.work_dir);
    assert_eq!(found.repositories[0].git_dir, descriptor.git_dir);
    assert_eq!(found.repositories[0].common_dir, descriptor.common_dir);
    // A sibling sharing the textual prefix is still outside the project.
    assert_eq!(
        identity(&alias, &outside).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}
#[test]
fn linked_worktrees_have_distinct_git_dirs_and_shared_common_dir() {
    let fixture = Fixture::new();
    let main = fixture.repo("main");
    let linked = fixture.0.join("linked");
    git(
        &main,
        &["worktree", "add", "-b", "linked", linked.to_str().unwrap()],
    );
    let found = discover(fixture.0.to_str().unwrap(), &CancellationToken::default()).unwrap();
    assert_eq!(found.repositories.len(), 2);
    assert_ne!(found.repositories[0].git_dir, found.repositories[1].git_dir);
    assert_eq!(
        found.repositories[0].common_dir,
        found.repositories[1].common_dir
    );
    assert!(Path::new(&found.repositories[0].common_dir).is_absolute());
}
#[test]
fn linked_worktrees_inside_project_are_found_outside_are_excluded_without_duplicates() {
    let fixture = Fixture::new();
    let outside = Fixture::new();
    let main = fixture.repo("api");
    let inside = main.join(".worktrees/deep/er/feature");
    let visible = fixture.0.join("api-visible");
    let elsewhere = outside.0.join("elsewhere");
    for (branch, path) in [
        ("inside", &inside),
        ("visible", &visible),
        ("elsewhere", &elsewhere),
    ] {
        git(
            &main,
            &["worktree", "add", "-b", branch, path.to_str().unwrap()],
        );
    }
    let token = CancellationToken::default();
    let found = discover(fixture.0.to_str().unwrap(), &token).unwrap();
    let relative: Vec<_> = found
        .repositories
        .iter()
        .map(|r| r.relative_path.as_str())
        .collect();
    assert_eq!(
        relative,
        vec!["api", "api-visible", "api/.worktrees/deep/er/feature"]
    );
    // Starting from a linked worktree only: the main checkout is found too.
    let from_linked = discover(inside.to_str().unwrap(), &token).unwrap();
    assert!(from_linked.project_is_repo);
    assert_eq!(from_linked.repositories[0].relative_path, ".");
}
#[test]
fn linked_worktrees_count_toward_the_repository_limit() {
    let fixture = Fixture::new();
    let main = fixture.repo("api");
    for i in 0..MAX_REPOSITORIES {
        let path = fixture.0.join(format!("api/.worktrees/w{i}"));
        git(
            &main,
            &[
                "worktree",
                "add",
                "-b",
                &format!("b{i}"),
                path.to_str().unwrap(),
            ],
        );
    }
    let error = discover(fixture.0.to_str().unwrap(), &CancellationToken::default()).unwrap_err();
    assert_eq!(error.kind, ErrorKind::LimitExceeded);
}
#[test]
fn lightweight_status_matches_existing_snapshot_and_reports_progress() {
    let fixture = Fixture::new();
    let path = fixture.repo("repo");
    std::fs::write(path.join("tracked.txt"), "changed\n").unwrap();
    std::fs::write(path.join("new.txt"), "new\n").unwrap();
    std::fs::write(path.join("x.ignored"), "ignored\n").unwrap();
    git(&path, &["add", "tracked.txt"]);
    std::fs::write(path.join("tracked.txt"), "changed again\n").unwrap();
    let token = Arc::new(CancellationToken::default());
    let found = discover(fixture.0.to_str().unwrap(), &token).unwrap();
    let legacy = super::super::read_snapshot(
        path.to_str().unwrap(),
        super::super::SnapshotOptions {
            include_ignored: true,
            ..Default::default()
        },
        &crate::core::cancellation::CancellationToken::default(),
    )
    .unwrap();
    let results = snapshots(found.repositories, true, token).unwrap();
    let observed = results.into_iter().next().unwrap().snapshot.unwrap();
    let digest = |files: Vec<FileStatus>| {
        files
            .into_iter()
            .map(|f| {
                (
                    f.path,
                    f.index,
                    f.worktree,
                    f.untracked,
                    f.ignored,
                    f.renamed_from,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(digest(observed.files), digest(legacy.files));
    assert_eq!(observed.counts.staged, 1);
    assert_eq!(observed.counts.unstaged, 1);
    assert_eq!(observed.counts.untracked, 1);
    assert_eq!(observed.counts.ignored, 1);
    std::fs::write(path.join(".git/MERGE_HEAD"), "synthetic marker\n").unwrap();
    let descriptor = identity(&fixture.0, &path).unwrap();
    let snapshot = snapshot(
        &descriptor,
        true,
        &CancellationToken::default(),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert_eq!(snapshot.in_progress, vec!["merge"]);
}
#[test]
fn staged_status_includes_paths_outside_process_cwd() {
    const CHILD_REPO: &str = "NERVE_GIT_STAGED_CWD_TEST_REPO";
    if let Some(path) = std::env::var_os(CHILD_REPO) {
        let path = PathBuf::from(path);
        let descriptor = identity(&path, &path).unwrap();
        let index_before = std::fs::read(path.join(".git/index")).unwrap();
        let observed = snapshot(
            &descriptor,
            false,
            &CancellationToken::default(),
            &AtomicUsize::new(0),
        )
        .unwrap();
        assert_eq!(observed.counts.staged, 3);
        assert_eq!(observed.counts.unstaged, 0);
        assert_eq!(
            observed
                .files
                .iter()
                .map(|file| (
                    file.path.as_str(),
                    file.index.as_str(),
                    file.worktree.as_str()
                ))
                .collect::<Vec<_>>(),
            vec![
                ("nested/inside.txt", "A", " "),
                ("sibling.txt", "A", " "),
                ("tracked.txt", "M", " "),
            ]
        );
        let legacy = super::super::read_snapshot(
            path.to_str().unwrap(),
            super::super::SnapshotOptions::default(),
            &crate::core::cancellation::CancellationToken::default(),
        )
        .unwrap();
        let digest = |files: &[FileStatus]| {
            files
                .iter()
                .map(|file| (file.path.clone(), file.index.clone(), file.worktree.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(digest(&legacy.files), digest(&observed.files));
        assert_eq!(
            std::fs::read(path.join(".git/index")).unwrap(),
            index_before
        );

        // A staged file can become mixed and then staged-only again without
        // losing the repository-wide index changes between snapshots.
        let tracked = path.join("tracked.txt");
        let mut contents = std::fs::read_to_string(&tracked).unwrap();
        contents.push_str("changed again\n");
        std::fs::write(tracked, contents).unwrap();
        let read = || {
            snapshot(
                &descriptor,
                false,
                &CancellationToken::default(),
                &AtomicUsize::new(0),
            )
            .unwrap()
        };
        let mixed = read();
        assert_eq!((mixed.counts.staged, mixed.counts.unstaged), (3, 1));
        git(&path, &["add", "tracked.txt"]);
        let staged = read();
        assert_eq!((staged.counts.staged, staged.counts.unstaged), (3, 0));
        return;
    }
    let fixture = Fixture::new();
    let path = fixture.repo("repo");
    let nested = path.join("nested");
    std::fs::create_dir(&nested).unwrap();
    std::fs::write(path.join("tracked.txt"), "changed\n").unwrap();
    std::fs::write(path.join("sibling.txt"), "added\n").unwrap();
    std::fs::write(nested.join("inside.txt"), "added\n").unwrap();
    git(&path, &["add", "."]);
    // Isolate process cwd in a child so parallel unit tests are unaffected.
    for cwd in [&nested, &fixture.0, &path] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "git::project::tests::staged_status_includes_paths_outside_process_cwd",
                "--nocapture",
            ])
            .current_dir(cwd)
            .env(CHILD_REPO, &path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "cwd: {}\nstdout: {}\nstderr: {}",
            cwd.display(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("1 passed; 0 failed"),
            "child must execute the exact regression test, not match zero tests"
        );
    }
}
#[test]
fn repository_errors_are_independent_and_inputs_are_bounded() {
    let fixture = Fixture::new();
    let path = fixture.repo("good");
    let good = identity(&fixture.0, &path).unwrap();
    let mut bad = good.clone();
    bad.work_dir = fixture.0.join("missing").to_str().unwrap().into();
    let results = snapshots(
        vec![bad, good.clone()],
        false,
        Arc::new(CancellationToken::default()),
    )
    .unwrap();
    assert!(results[0].snapshot.is_err());
    assert!(results[1].snapshot.is_ok());
    assert_eq!(
        snapshots(
            vec![good; 129],
            false,
            Arc::new(CancellationToken::default())
        )
        .unwrap_err()
        .kind,
        ErrorKind::LimitExceeded
    );
}
#[test]
fn cancelled_reads_and_output_overflow_never_return_partial_success() {
    let fixture = Fixture::new();
    let path = fixture.repo("repo");
    let repository = identity(&fixture.0, &path).unwrap();
    let token = CancellationToken::default();
    let flag = token.owned_flag();
    token.cancel();
    assert!(flag.load(Ordering::Acquire));
    assert_eq!(
        discover(fixture.0.to_str().unwrap(), &token)
            .unwrap_err()
            .kind,
        ErrorKind::Cancelled
    );
    let bytes = AtomicUsize::new(MAX_BYTES);
    std::fs::write(path.join("new.txt"), "untracked\n").unwrap();
    assert_eq!(
        snapshot(&repository, false, &CancellationToken::default(), &bytes)
            .unwrap_err()
            .kind,
        ErrorKind::LimitExceeded
    );
}
#[test]
fn unused_filter_config_is_supported_but_selected_external_filters_fail_explicitly() {
    let fixture = Fixture::new();
    let path = fixture.repo("repo");
    let descriptor = identity(&fixture.0, &path).unwrap();
    git(
        &path,
        &["config", "filter.synthetic.clean", "must-not-execute"],
    );
    git(&path, &["config", "filter.synthetic.required", "true"]);
    assert!(
        snapshot(
            &descriptor,
            false,
            &CancellationToken::default(),
            &AtomicUsize::new(0)
        )
        .unwrap()
        .files
        .is_empty()
    );
    std::fs::write(
        path.join(".gitattributes"),
        "tracked.txt filter=synthetic\n",
    )
    .unwrap();
    let isolation = detail(
        snapshot(
            &descriptor,
            false,
            &CancellationToken::default(),
            &AtomicUsize::new(0),
        )
        .unwrap_err(),
    );
    assert_eq!(isolation.category, ErrorKind::IsolationRequired);
    assert_eq!(isolation.category.as_str(), "isolation_required");
    assert!(!isolation.retryable);
    // Config was edited only in-memory; no driver definitions were removed on disk.
    assert!(
        String::from_utf8(git_output(&path, &["config", "filter.synthetic.clean"]).stdout)
            .unwrap()
            .contains("must-not-execute")
    );
}
fn assert_status_parity(fixture: &Fixture, path: &Path) -> Vec<FileStatus> {
    let descriptor = identity(&fixture.0, path).unwrap();
    let observed = snapshot(
        &descriptor,
        false,
        &CancellationToken::default(),
        &AtomicUsize::new(0),
    )
    .unwrap();
    let legacy = super::super::read_snapshot(
        path.to_str().unwrap(),
        super::super::SnapshotOptions::default(),
        &crate::core::cancellation::CancellationToken::default(),
    )
    .unwrap();
    let digest = |files: &[FileStatus]| {
        files
            .iter()
            .map(|f| (&f.path, &f.index, &f.worktree, f.untracked, f.ignored))
            .map(|(p, i, w, u, g)| (p.clone(), i.clone(), w.clone(), u, g))
            .collect::<Vec<_>>()
    };
    assert_eq!(digest(&observed.files), digest(&legacy.files));
    observed.files
}
#[test]
fn staged_gitlinks_without_module_config_are_not_rejected() {
    let fixture = Fixture::new();
    let path = fixture.repo("repo");
    let oid = String::from_utf8(git_output(&path, &["rev-parse", "HEAD"]).stdout).unwrap();
    git(
        &path,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{},submodule", oid.trim()),
        ],
    );
    assert!(
        assert_status_parity(&fixture, &path)
            .iter()
            .any(|file| file.path == "submodule" && file.index == "A")
    );
}
#[test]
fn submodule_dirty_untracked_head_staging_ignore_and_uninitialized_parity() {
    let fixture = Fixture::new();
    let source = fixture.repo("source");
    let parent = fixture.repo("parent");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            source.to_str().unwrap(),
            "child",
        ],
    );
    git(&parent, &["commit", "-am", "add child"]);
    assert!(assert_status_parity(&fixture, &parent).is_empty());
    let child = parent.join("child");
    std::fs::write(child.join("tracked.txt"), "dirty\n").unwrap();
    assert!(
        assert_status_parity(&fixture, &parent)
            .iter()
            .any(|f| f.path == "child" && f.worktree == "M")
    );
    std::fs::write(child.join("tracked.txt"), "base\n").unwrap();
    std::fs::write(child.join("untracked.txt"), "new\n").unwrap();
    assert!(
        assert_status_parity(&fixture, &parent)
            .iter()
            .any(|f| f.path == "child" && f.worktree == "M")
    );
    git(&parent, &["config", "submodule.child.ignore", "untracked"]);
    assert!(assert_status_parity(&fixture, &parent).is_empty());
    git(
        &child,
        &[
            "-c",
            "user.name=Synthetic",
            "-c",
            "user.email=synthetic@example.invalid",
            "commit",
            "--allow-empty",
            "-qm",
            "ahead",
        ],
    );
    git(&parent, &["config", "submodule.child.ignore", "dirty"]);
    assert!(
        assert_status_parity(&fixture, &parent)
            .iter()
            .any(|f| f.path == "child" && f.worktree == "M")
    );
    git(&parent, &["add", "child"]);
    assert!(
        assert_status_parity(&fixture, &parent)
            .iter()
            .any(|f| f.path == "child" && f.index == "M" && f.worktree == " ")
    );
    git(&parent, &["config", "submodule.child.ignore", "all"]);
    assert_status_parity(&fixture, &parent);
    git(&parent, &["submodule", "deinit", "-f", "child"]);
    assert_status_parity(&fixture, &parent);
}
#[test]
fn nested_submodule_dirtiness_uses_same_joined_reader_and_explicit_budget() {
    let fixture = Fixture::new();
    let grand = fixture.repo("grand-source");
    let source = fixture.repo("source");
    git(
        &source,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            grand.to_str().unwrap(),
            "grand",
        ],
    );
    git(&source, &["commit", "-am", "nested"]);
    let parent = fixture.repo("parent");
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            source.to_str().unwrap(),
            "child",
        ],
    );
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "update",
            "--init",
            "--recursive",
        ],
    );
    git(&parent, &["commit", "-am", "child"]);
    assert!(assert_status_parity(&fixture, &parent).is_empty());
    std::fs::write(parent.join("child/grand/tracked.txt"), "nested dirty\n").unwrap();
    assert!(
        assert_status_parity(&fixture, &parent)
            .iter()
            .any(|f| f.path == "child" && f.worktree == "M")
    );
    let descriptor = identity(&fixture.0, &parent).unwrap();
    let error = snapshot_with_modules(
        &descriptor,
        false,
        &CancellationToken::default(),
        &AtomicUsize::new(0),
        &AtomicUsize::new(128),
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::LimitExceeded);
}
#[test]
fn detailed_and_project_snapshots_share_operation_state() {
    let fixture = Fixture::new();
    let path = fixture.repo("repo");
    let descriptor = identity(&fixture.0, &path).unwrap();
    for marker in [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "BISECT_LOG",
    ] {
        std::fs::write(path.join(".git").join(marker), "synthetic marker\n").unwrap();
    }
    for marker in ["rebase-merge", "rebase-apply"] {
        std::fs::create_dir(path.join(".git").join(marker)).unwrap();
    }
    let detailed = super::super::read_snapshot(
        path.to_str().unwrap(),
        super::super::SnapshotOptions::default(),
        &crate::core::cancellation::CancellationToken::default(),
    )
    .unwrap();
    let light = snapshot(
        &descriptor,
        false,
        &CancellationToken::default(),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert_eq!(
        detailed.in_progress,
        vec!["merge", "rebase", "cherry_pick", "revert", "bisect"]
    );
    assert_eq!(detailed.in_progress, light.in_progress);
}
#[test]
fn upstream_and_staged_rename_match_full_snapshot() {
    let fixture = Fixture::new();
    let path = fixture.repo("repo");
    git(&path, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(
        &path,
        &[
            "config",
            "remote.origin.url",
            fixture.0.join("local-remote.git").to_str().unwrap(),
        ],
    );
    git(
        &path,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/*:refs/remotes/origin/*",
        ],
    );
    git(&path, &["config", "branch.main.remote", "origin"]);
    git(&path, &["config", "branch.main.merge", "refs/heads/main"]);
    git(&path, &["mv", "tracked.txt", "renamed.txt"]);
    git(&path, &["commit", "-qm", "rename"]);
    std::fs::rename(path.join("renamed.txt"), path.join("again.txt")).unwrap();
    git(&path, &["add", "-A"]);
    let descriptor = identity(&fixture.0, &path).unwrap();
    let observed = snapshot(
        &descriptor,
        false,
        &CancellationToken::default(),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert_eq!(observed.branch.as_deref(), Some("main"));
    assert_eq!(observed.upstream.as_deref(), Some("origin/main"));
    assert_eq!(observed.ahead, Some(1));
    assert_eq!(observed.behind, Some(0));
    assert!(!observed.detached);
    assert!(observed.head_oid.is_some());
    assert_eq!(observed.files.len(), 1);
    assert_eq!(
        observed.files[0].renamed_from.as_deref(),
        Some("renamed.txt")
    );
    assert_eq!(observed.files[0].index, "R");
}
#[test]
fn admission_is_held_by_in_flight_operation_after_close() {
    let _lock = super::super::test_support::admission_lock();
    let a = create_operation().unwrap();
    let b = create_operation().unwrap();
    let in_flight = start_operation(a).unwrap();
    close_operation(a);
    assert!(in_flight.token.is_cancelled());
    assert!(create_operation().is_err());
    assert!(start_operation(a).is_err());
    drop(in_flight);
    let c = create_operation().unwrap();
    close_operation(b);
    close_operation(c);
}
