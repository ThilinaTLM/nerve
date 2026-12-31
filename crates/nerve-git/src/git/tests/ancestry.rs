use super::{is_merged, validate_branch_name};
use crate::git::test_support::Fixture;

#[test]
fn validates_branch_names_with_git_rules() {
    assert!(validate_branch_name("feature/native").unwrap());
    assert!(!validate_branch_name("bad..branch").unwrap());
    assert!(!validate_branch_name("").unwrap());
}

/// `main` with one commit, and `feature` checked out at it.
fn feature() -> Fixture {
    let f = Fixture::new();
    commit(&f, "first");
    f.git(&["checkout", "-q", "-b", "feature"]);
    f
}

fn commit(f: &Fixture, name: &str) {
    std::fs::write(f.path.join(name), name).unwrap();
    f.git(&["add", name]);
    f.git(&["commit", "-qm", name]);
}

/// Runs each command on `main`, adds a commit there, and goes back.
fn on_main(f: &Fixture, commands: &[&[&str]], name: &str) {
    f.git(&["checkout", "-q", "main"]);
    for command in commands {
        f.git(command);
    }
    commit(f, name);
    f.git(&["checkout", "-q", "feature"]);
}

fn merged(f: &Fixture) -> bool {
    is_merged(f.path.to_str().unwrap(), "main").unwrap()
}

#[test]
fn a_rebase_counts_only_when_it_kept_commits() {
    let f = feature();
    on_main(&f, &[], "base");
    f.git(&["rebase", "-q", "main"]);
    on_main(&f, &[], "base-2");
    f.git(&["pull", "-q", "--rebase", ".", "main"]);
    on_main(&f, &[], "base-3");
    assert!(!merged(&f), "only followed main");

    commit(&f, "work");
    f.git(&["rebase", "-q", "main"]);
    assert!(!merged(&f), "not in main yet");
    on_main(&f, &[&["merge", "-q", "--ff-only", "feature"]], "base-4");
    assert!(merged(&f));
}

#[test]
fn a_branch_whose_commits_were_dropped_is_not_merged() {
    let f = feature();
    commit(&f, "work");
    f.git(&["reset", "-q", "--hard", "main"]);
    on_main(&f, &[], "base");
    assert!(!merged(&f));
}

#[test]
fn a_name_used_again_starts_without_commits() {
    let f = feature();
    commit(&f, "work");
    on_main(&f, &[&["merge", "-q", "--ff-only", "feature"]], "base");
    assert!(merged(&f));
    f.git(&["checkout", "-q", "-B", "feature", "main"]);
    on_main(&f, &[], "base-2");
    assert!(!merged(&f));
}

#[test]
fn without_a_reflog_a_branch_is_not_merged() {
    let f = feature();
    commit(&f, "work");
    on_main(&f, &[&["merge", "-q", "--ff-only", "feature"]], "base");
    f.git(&["reflog", "expire", "--expire=all", "refs/heads/feature"]);
    assert!(!merged(&f));
}
