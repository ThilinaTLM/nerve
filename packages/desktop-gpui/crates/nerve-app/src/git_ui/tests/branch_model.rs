use super::*;

const NOW: i64 = 1_700_000_000_000;
const DAY: i64 = 86_400_000;

fn at(days_ago: i64) -> Option<String> {
    Some(
        DateTime::from_timestamp_millis(NOW - days_ago * DAY)
            .unwrap()
            .to_rfc3339(),
    )
}

fn branch(name: &str, days_ago: Option<i64>) -> GitBranch {
    GitBranch {
        name: name.into(),
        current: false,
        remote: name.starts_with("origin/"),
        upstream: None,
        updated_at: days_ago.and_then(at),
    }
}

fn names(rows: &[BranchRow]) -> Vec<&str> {
    rows.iter().map(|r| r.branch.name.as_str()).collect()
}

fn pr(number: u64, head: &str, repo: Option<&str>) -> PrHead {
    PrHead {
        number,
        head_ref_name: head.into(),
        head_repository: repo.map(Into::into),
        is_draft: false,
    }
}

#[test]
fn sorts_current_then_base_then_recent_then_name() {
    let mut current = branch("topic", Some(30));
    current.current = true;
    let branches = vec![
        branch("zeta", Some(1)),
        branch("alpha", Some(1)),
        branch("old", Some(9)),
        branch("unknown", None),
        branch("main", Some(100)),
        current,
        branch("origin/main", Some(2)),
    ];
    let groups = group_branches(&branches, "", Some("main"), None, NOW);
    assert_eq!(
        names(&groups.all),
        [
            "topic",
            "main",
            "alpha",
            "zeta",
            "origin/main",
            "old",
            "unknown"
        ]
    );
    assert_eq!(
        names(&groups.local),
        ["topic", "main", "alpha", "zeta", "old", "unknown"]
    );
    assert_eq!(names(&groups.remote), ["origin/main"]);
}

#[test]
fn base_rank_applies_to_local_branches_only() {
    let branches = vec![branch("origin/main", Some(1)), branch("x", Some(5))];
    let groups = group_branches(&branches, "", Some("origin/main"), None, NOW);
    assert_eq!(names(&groups.all), ["origin/main", "x"]);
    let groups = group_branches(&branches, "", Some("origin/main"), None, NOW);
    assert!(!groups.all[0].is_base("origin/main"));
}

#[test]
fn filters_on_name_upstream_and_pr_number() {
    let mut tracked = branch("feat/login", Some(1));
    tracked.upstream = Some("origin/feat/login".into());
    let branches = vec![tracked, branch("other", Some(1)), branch("fix", Some(1))];
    let heads = PrHeads {
        repository: "Acme/App".into(),
        prs: vec![pr(42, "fix", Some("acme/app"))],
    };
    let run = |q: &str| {
        names(&group_branches(&branches, q, None, Some(&heads), NOW).all)
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>()
    };
    assert_eq!(run("LOGIN"), ["feat/login"]);
    assert_eq!(run("origin/feat"), ["feat/login"]);
    assert_eq!(run("#42"), ["fix"]);
    assert_eq!(run("  "), ["feat/login", "fix", "other"]);
}

#[test]
fn pr_badges_need_a_head_in_the_same_repository() {
    let branches = vec![
        branch("fork-branch", Some(1)),
        branch("mine", Some(1)),
        branch("origin/mine", Some(1)),
    ];
    let heads = PrHeads {
        repository: "acme/app".into(),
        prs: vec![
            pr(1, "fork-branch", Some("someone/app")),
            pr(2, "mine", Some("acme/app")),
            pr(3, "mine", Some("acme/app")),
            pr(4, "gone", None),
        ],
    };
    let groups = group_branches(&branches, "", None, Some(&heads), NOW);
    let number = |name: &str| {
        groups
            .all
            .iter()
            .find(|r| r.branch.name == name)
            .and_then(|r| r.pull_request.as_ref().map(|p| p.number))
    };
    assert_eq!(number("fork-branch"), None);
    assert_eq!(number("mine"), Some(2));
    // A remote branch matches by its name without the remote.
    assert_eq!(number("origin/mine"), Some(2));
}

#[test]
fn rows_carry_the_age_and_the_dialog_label() {
    let groups = group_branches(
        &[branch("a", Some(4)), branch("b", None)],
        "",
        None,
        None,
        NOW,
    );
    assert_eq!(groups.all[0].age, "4d ago");
    assert_eq!(groups.all[0].updated_label(), "Updated 4d ago");
    assert_eq!(groups.all[1].updated_label(), "Update time unavailable");
}

#[test]
fn only_plain_local_branches_can_be_deleted() {
    let mut b = branch("topic", None);
    assert!(can_delete_branch(&b, Some("main")));
    assert!(!can_delete_branch(&b, Some("topic")));
    b.current = true;
    assert!(!can_delete_branch(&b, None));
    assert!(!can_delete_branch(&branch("origin/topic", None), None));
}

#[test]
fn plausible_branch_names() {
    for ok in ["feat/x", " topic ", "a.b", "v1.0-rc"] {
        assert!(is_plausible_branch_name(ok), "{ok}");
    }
    for bad in [
        "", "  ", "a b", "-x", "/x", "x/", "a..b", "a~b", "a^b", "a:b", "a?b", "a*b", "a[b",
        "a\\b", "a\u{1}b",
    ] {
        assert!(!is_plausible_branch_name(bad), "{bad:?}");
    }
}

#[test]
fn splits_long_names_keeping_the_tail() {
    assert_eq!(split_branch_name("main"), ("main".into(), String::new()));
    let short = "a".repeat(22);
    assert_eq!(split_branch_name(&short), (short.clone(), String::new()));
    let (head, tail) = split_branch_name("feature/some-long-branch-name-here");
    assert_eq!(tail, "-name-here");
    assert_eq!(head, "feature/some-long-branch");
    assert_eq!(
        format!("{head}{tail}"),
        "feature/some-long-branch-name-here"
    );
}

fn repo(path: &str, group: &str, dir: &str, branch: Option<&str>) -> GitRepo {
    GitRepo {
        abs_dir: dir.into(),
        ahead: None,
        base_branch: "main".into(),
        behind: None,
        change_count: 0,
        current_branch: branch.map(Into::into),
        detached: branch.is_none(),
        dirty: false,
        has_github_remote: false,
        has_remote: false,
        has_upstream: false,
        is_repo: true,
        merged_to_base: false,
        name: "app".into(),
        on_base_branch: false,
        primary_worktree: path == ".",
        relative_path: path.into(),
        stash_count: 0,
        unpublished_count: None,
        worktree_group: group.into(),
    }
}

#[test]
fn checked_out_elsewhere_maps_other_worktrees_of_the_group() {
    let repos = vec![
        repo(".", "g1", "/work/app", Some("main")),
        repo(
            ".worktrees/a",
            "g1",
            "/work/app/.worktrees/a/",
            Some("topic"),
        ),
        repo(".worktrees/b", "g1", "/work/app/.worktrees/b", None),
        repo("other", "g2", "/work/other", Some("main")),
    ];
    let map = checked_out_elsewhere(&repos, &repos[0]);
    assert_eq!(map.len(), 1);
    assert_eq!(map["topic"], "a");
    assert_eq!(repo_path_label(&repos[0]), "project root");
    assert_eq!(repo_path_label(&repos[1]), ".worktrees/a");
}
