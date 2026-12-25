use super::*;

/// Pushes a commit that changes `file` to `origin`, from a second clone.
fn advance_origin(f: &Fixture, branch: &str, file: &str, content: &str) {
    let other = f.root.path().join("other");
    if !other.exists() {
        let origin = f.root.path().join("origin.git");
        git(
            f.root.path(),
            &["clone", "-q", &origin.to_string_lossy(), "other"],
        );
    }
    git(&other, &["switch", "-q", branch]);
    std::fs::write(other.join(file), content).expect("write");
    git(&other, &["add", "."]);
    git(&other, &["commit", "-qm", "remote"]);
    git(&other, &["push", "-q"]);
}

fn read(f: &Fixture, path: &str) -> String {
    std::fs::read_to_string(f.repo.join(path)).expect("read")
}

#[tokio::test]
async fn pulling_keeps_local_edits_and_lets_git_reject_an_overlap() {
    let f = Fixture::new();
    advance_origin(&f, "main", "b.txt", "remote\n");
    f.write("a.txt", "local\n");
    f.service.pull(&f.ctx, "p", ".").await.expect("pull");
    assert_eq!(read(&f, "a.txt"), "local\n");
    assert_eq!(read(&f, "b.txt"), "remote\n");

    advance_origin(&f, "main", "a.txt", "remote\n");
    let head = git(&f.repo, &["rev-parse", "HEAD"]);
    f.service
        .pull(&f.ctx, "p", ".")
        .await
        .expect_err("overlap");
    assert_eq!(read(&f, "a.txt"), "local\n");
    assert_eq!(git(&f.repo, &["rev-parse", "HEAD"]), head);
}

#[tokio::test]
async fn switching_to_a_named_base_pulls_it_and_keeps_compatible_edits() {
    let f = Fixture::new();
    git(&f.repo, &["switch", "-qc", "develop"]);
    git(&f.repo, &["push", "-qu", "origin", "develop"]);
    git(&f.repo, &["switch", "-qc", "topic"]);
    advance_origin(&f, "main", "m.txt", "m\n");
    let other = f.root.path().join("other");
    git(&other, &["fetch", "-q"]);
    advance_origin(&f, "develop", "d.txt", "d\n");
    f.write("a.txt", "local\n");
    let back = f
        .service
        .switch_base_and_pull(&f.ctx, "p", ".", Some("develop"))
        .await
        .expect("base");
    assert_eq!(back.repo.current_branch.as_deref(), Some("develop"));
    assert_eq!(read(&f, "d.txt"), "d\n");
    assert_eq!(read(&f, "a.txt"), "local\n");
}

#[tokio::test]
async fn only_merged_unprotected_branches_are_deleted_and_refusals_name_no_path() {
    let f = Fixture::new();
    let (s, ctx) = (&f.service, &f.ctx);
    git(&f.repo, &["switch", "-qc", "unmerged"]);
    f.write("a.txt", "branch\n");
    git(&f.repo, &["commit", "-qam", "work"]);
    git(&f.repo, &["switch", "-q", "main"]);
    s.delete_branch(ctx, "p", ".", "unmerged")
        .await
        .expect_err("unmerged");
    git(&f.repo, &["switch", "-q", "unmerged"]);
    let base = s.delete_branch(ctx, "p", ".", "main").await;
    assert_eq!(code(base), "GIT_BASE_BRANCH_DELETE");
    let remote = s.delete_branch(ctx, "p", ".", "origin/main").await;
    assert_eq!(code(remote), "GIT_REMOTE_BRANCH_DELETE_UNSUPPORTED");

    git(&f.repo, &["switch", "-q", "main"]);
    f.write("a.txt", "dirty\n");
    let refused = s
        .switch_branch(ctx, "p", ".", "unmerged")
        .await
        .expect_err("overwrite");
    let message = refused.into_service().message;
    assert!(!message.contains(&*f.repo.to_string_lossy()), "{message}");
    assert_eq!(read(&f, "a.txt"), "dirty\n");
}

#[tokio::test]
async fn applied_stashes_keep_their_index_state_and_stay() {
    let f = Fixture::new();
    let (s, ctx) = (&f.service, &f.ctx);
    f.write("a.txt", "staged\n");
    git(&f.repo, &["add", "a.txt"]);
    s.create_stash(ctx, "p", ".", GitChangeArea::Staged, &[])
        .await
        .expect("stash");
    let hash = git(&f.repo, &["rev-parse", "stash@{0}"]);
    let applied = s.apply_stash(ctx, "p", ".", 0, &hash).await.expect("apply");
    assert_eq!(applied.repo.stash_count, 1);
    assert_eq!(
        git(&f.repo, &["diff", "--cached", "--name-only"]),
        "a.txt"
    );
}

#[tokio::test]
async fn worktrees_check_out_existing_and_remote_only_branches() {
    let f = Fixture::new();
    let (s, ctx) = (&f.service, &f.ctx);
    git(&f.repo, &["branch", "local"]);
    let local = s
        .create_worktree(ctx, "p", ".", "local", None)
        .await
        .expect("local");
    assert_eq!(local.repo.current_branch.as_deref(), Some("local"));
    git(&f.repo, &["push", "-q", "origin", "main:shared"]);
    git(&f.repo, &["fetch", "-q"]);
    let tracked = s
        .create_worktree(ctx, "p", ".", "shared", None)
        .await
        .expect("remote only");
    assert!(tracked.repo.has_upstream);
    assert_eq!(git(&f.repo, &["branch", "--show-current"]), "main");
}

#[tokio::test]
async fn project_status_paths_are_relative_to_the_project() {
    let f = Fixture::new();
    f.write("a.txt", "changed\n");
    let status = f
        .service
        .project_file_status("p", false)
        .await
        .expect("status");
    let paths: Vec<_> = status.files.iter().map(|file| &file.path).collect();
    assert_eq!(paths, ["a.txt"]);

    // A folder of repositories instead of a repository.
    std::fs::remove_dir_all(f.repo.join(".git")).expect("remove");
    let nested = f.repo.join("api");
    std::fs::create_dir(&nested).expect("mkdir");
    git(&nested, &["init", "-q", "--initial-branch=main"]);
    std::fs::write(nested.join("n.txt"), "n").expect("write");
    let status = f
        .service
        .project_file_status("p", true)
        .await
        .expect("status");
    let files: Vec<_> = status
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.repo.as_str()))
        .collect();
    assert_eq!(files, [("api/n.txt", "api")]);
}
