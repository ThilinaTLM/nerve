use super::*;

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

#[test]
fn worktree_entry_paths_are_recognised_on_both_path_styles() {
    let touches = |path: &str| touches_worktree_entries(&strings(&[path]));
    assert!(touches("/r/.git/worktrees/wt1/HEAD"));
    assert!(touches("C:\\r\\.git\\worktrees"));
    assert!(!touches("/r/.git/refs/heads/main"));
    assert!(!touches("/r/my-worktrees/file"));
}

#[test]
fn only_polls_that_prove_nothing_are_uncertain() {
    let uncertain = |class, causes: &[&str]| is_uncertain_poll(class, &strings(causes));
    assert!(uncertain(ScopeClass::Directory, &["poll"]));
    assert!(uncertain(ScopeClass::Directory, &["poll", "poll_error"]));
    assert!(uncertain(ScopeClass::Git, &["poll_error"]));
    assert!(!uncertain(ScopeClass::Git, &["poll"]));
    assert!(!uncertain(ScopeClass::Directory, &["poll", "filesystem"]));
    assert!(!uncertain(ScopeClass::Directory, &[]));
}

#[test]
fn remote_ref_paths_name_their_branches() {
    let branches = |paths: &[&str]| remote_ref_branches(&strings(paths));
    assert_eq!(branches(&["/r/.git/refs/heads/main"]), None);
    assert_eq!(branches(&["/r/.git/refs/remotes/origin/x.lock"]), None);
    assert_eq!(branches(&["/r/.git/packed-refs"]), Some(vec![]));
    assert_eq!(
        branches(&[
            "C:\\r\\.git\\refs\\remotes\\origin\\feat\\a",
            "/r/.git/refs/remotes/origin/feat/a",
            "/r/.git/refs/remotes/origin/HEAD",
        ]),
        Some(strings(&["feat/a"]))
    );
}
