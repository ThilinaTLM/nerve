use super::*;

fn status(path: &str, index: char, worktree: char, untracked: bool) -> FileStatus {
    FileStatus {
        path: path.into(),
        index,
        worktree,
        untracked,
    }
}

#[test]
fn picks_the_deepest_repository_and_the_area() {
    let repos = vec![".".to_string(), "vendor/lib".to_string()];
    let files = vec![
        status("src/a.rs", ' ', 'M', false),
        status("vendor/lib/b.rs", 'M', ' ', false),
        status("new.txt", '?', '?', true),
        status("clean.rs", ' ', ' ', false),
        status("target/x", '!', '!', false),
    ];
    let tab = |path| diff_tab(path, &repos, &files);
    assert_eq!(
        tab("src/a.rs"),
        Some(GitDiffTab {
            repo: ".".into(),
            path: "src/a.rs".into(),
            staged: false
        })
    );
    assert_eq!(
        tab("vendor/lib/b.rs"),
        Some(GitDiffTab {
            repo: "vendor/lib".into(),
            path: "b.rs".into(),
            staged: true
        })
    );
    assert!(!tab("new.txt").unwrap().staged);
    assert_eq!(tab("clean.rs"), None);
    assert_eq!(tab("target/x"), None);
    assert_eq!(tab("/etc/hosts"), None);
}
