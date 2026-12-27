use super::*;

async fn diff(f: &Fixture, path: &str, area: GitChangeArea) -> serde_json::Value {
    let diff = f
        .service
        .file_diff(&f.ctx, "p", ".", path, area)
        .await
        .expect("diff");
    serde_json::to_value::<GitFileDiffGetResult>(diff).expect("json")
}

async fn summary(f: &Fixture) -> serde_json::Value {
    let summary = f
        .service
        .repo_summary(&f.ctx, "p", ".")
        .await
        .expect("summary");
    serde_json::to_value(summary).expect("json")
}

#[tokio::test]
async fn diffs_hold_both_whole_documents() {
    let f = Fixture::new();
    f.write("a.txt", "staged\n");
    git(&f.repo, &["add", "a.txt"]);
    let staged = diff(&f, "a.txt", GitChangeArea::Staged).await;
    assert_eq!(
        (&staged["original"], &staged["modified"]),
        (&"a\n".into(), &"staged\n".into())
    );
    f.write("a.txt", "working\n");
    let unstaged = diff(&f, "a.txt", GitChangeArea::Unstaged).await;
    assert_eq!(unstaged["original"], "staged\n");
    assert_eq!(unstaged["modified"], "working\n");

    f.write("added.ts", "added\n");
    git(&f.repo, &["add", "added.ts"]);
    let added = diff(&f, "added.ts", GitChangeArea::Staged).await;
    assert_eq!(added["original"], "");
    assert_eq!(added["modified"], "added\n");
    git(&f.repo, &["rm", "-qf", "a.txt"]);
    let deleted = diff(&f, "a.txt", GitChangeArea::Staged).await;
    assert_eq!(deleted["original"], "a\n");
    assert_eq!(deleted["modified"], "");

    std::fs::write(f.repo.join("binary.dat"), [0, 1, 2]).expect("write");
    git(&f.repo, &["add", "binary.dat"]);
    let binary = diff(&f, "binary.dat", GitChangeArea::Staged).await;
    assert_eq!(binary["binary"], true);
    let outside = f
        .service
        .file_diff(&f.ctx, "p", ".", "../outside.ts", GitChangeArea::Unstaged)
        .await;
    outside.expect_err("outside");
}

#[tokio::test]
async fn a_summary_is_the_overviews_and_counts_changes() {
    let f = Fixture::new();
    f.write("a.txt", "changed");
    f.write("b.txt", "new");
    let summary = summary(&f).await;
    let overview = f
        .service
        .overview(&f.ctx, "p", ".")
        .await
        .expect("overview");
    let overview = serde_json::to_value(overview).expect("json");
    assert_eq!(summary, overview["repo"]);
    assert_eq!(summary["changeCount"], 2);
    assert_eq!(summary["currentBranch"], "main");
}

#[tokio::test]
async fn a_branch_is_merged_only_with_commits_of_its_own_in_the_base() {
    let f = Fixture::new();
    git(&f.repo, &["switch", "-qc", "feature"]);
    assert_eq!(summary(&f).await["mergedToBase"], false);
    f.write("b.txt", "b");
    git(&f.repo, &["add", "."]);
    git(&f.repo, &["commit", "-qm", "work"]);
    git(&f.repo, &["switch", "-q", "main"]);
    git(
        &f.repo,
        &["merge", "-q", "--no-ff", "-m", "merge", "feature"],
    );
    git(&f.repo, &["push", "-q", "origin", "main"]);
    git(&f.repo, &["switch", "-q", "feature"]);
    f.service.invalidate_repo_reads("p", ".", false).await;
    assert_eq!(summary(&f).await["mergedToBase"], true);
}

#[tokio::test]
async fn linked_worktrees_are_one_group_named_after_the_primary() {
    let f = Fixture::new();
    let inside = f.repo.join(".worktrees/feat");
    git(
        &f.repo,
        &["worktree", "add", "-qb", "feat", &inside.to_string_lossy()],
    );
    let away = f.root.path().join("outside-wt");
    git(
        &f.repo,
        &["worktree", "add", "-qb", "away", &away.to_string_lossy()],
    );
    f.write("a.txt", "dirty\n");
    git(&f.repo, &["stash", "-q"]);
    let found = f
        .service
        .discover_repos(&f.ctx, "p", false)
        .await
        .expect("discover");
    let found = serde_json::to_value(found).expect("json");
    let repos = found["repos"].as_array().expect("repos");
    let paths: Vec<_> = repos.iter().map(|repo| &repo["relativePath"]).collect();
    assert_eq!(paths, [".", ".worktrees/feat"]);
    assert_eq!(repos[0]["primaryWorktree"], true);
    assert_eq!(repos[1]["primaryWorktree"], false);
    for repo in repos {
        assert_eq!(repo["stashCount"], 1);
        assert_eq!(repo["worktreeGroup"], repos[0]["worktreeGroup"]);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn containment_rejects_symlink_escapes_including_missing_clone_destinations() {
    let f = Fixture::new();
    let outside = tempfile::tempdir().expect("temp");
    std::fs::create_dir(f.repo.join("inside")).expect("mkdir");
    std::os::unix::fs::symlink(outside.path(), f.repo.join("escape")).expect("symlink");
    std::os::unix::fs::symlink(f.repo.join("inside"), f.repo.join("alias")).expect("symlink");
    for path in ["escape", "escape/new-clone", "../outside"] {
        let error = f.service.resolve_repo_dir("p", path).await.unwrap_err();
        assert!(error.to_string().contains("outside"), "{path}: {error}");
    }
    assert_eq!(
        f.service
            .resolve_repo_dir("p", "alias/new-clone")
            .await
            .expect("inside"),
        f.repo.join("inside").join("new-clone")
    );
}

#[tokio::test]
async fn overlapping_refreshes_of_the_file_status_all_answer() {
    let f = Fixture::new();
    let reads = (0..12).map(|i| f.service.project_file_status("p", i % 2 == 1));
    for status in futures::future::join_all(reads).await {
        assert!(status.expect("the newest read").files.is_empty());
    }
}
