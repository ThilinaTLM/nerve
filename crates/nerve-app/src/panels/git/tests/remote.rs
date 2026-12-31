use super::*;
use crate::panels::git::repos::tests::{activity, repo};
use serde_json::json;

fn state(r: &GitRepo, op: RemoteOp, facts: &Facts) -> OpState {
    op_state(r, op, None, facts, &HashSet::new())
}

#[test]
fn primary_action_follows_the_branch_state() {
    let p = |extra| primary_action(&repo("a", extra));
    assert_eq!(
        (p(json!({})).op, p(json!({})).label),
        (RemoteOp::Sync, "Sync")
    );
    assert_eq!(p(json!({"behind": 3})).op, RemoteOp::Pull);
    assert_eq!(p(json!({"ahead": 3})).op, RemoteOp::Push);
    assert_eq!(p(json!({"ahead": 1, "behind": 2})).op, RemoteOp::Sync);
    let publish = p(json!({"hasUpstream": false, "unpublishedCount": 2}));
    assert_eq!(
        (publish.op, publish.label),
        (RemoteOp::Push, "Publish branch")
    );
    assert_eq!(publish.help, "Publish main to origin (2 commits)");
}

#[test]
fn operations_explain_why_they_are_disabled() {
    let facts = Facts::default();
    let r = repo("a", json!({}));
    assert_eq!(
        state(&r, RemoteOp::Pull, &facts).reason,
        "No incoming commits."
    );
    assert_eq!(
        state(&r, RemoteOp::Push, &facts).reason,
        "No outgoing commits."
    );
    assert_eq!(
        state(&r, RemoteOp::SwitchBase, &facts).reason,
        "Already on main."
    );
    assert!(!state(&r, RemoteOp::Sync, &facts).disabled);
    let behind = repo("a", json!({"behind": 2}));
    assert_eq!(state(&behind, RemoteOp::Pull, &facts).label, "Pull (2)");
    assert!(!state(&behind, RemoteOp::Pull, &facts).disabled);
    let no_remote = repo("a", json!({"hasRemote": false}));
    assert_eq!(
        state(&no_remote, RemoteOp::Fetch, &facts).reason,
        "Add a remote first."
    );
    let detached = repo("a", json!({"detached": true}));
    assert!(state(&detached, RemoteOp::Sync, &facts).disabled);
    assert!(!state(&detached, RemoteOp::Fetch, &facts).disabled);
}

#[test]
fn a_running_operation_is_stopped_and_blocks_the_others() {
    let facts = Facts {
        activities: vec![activity(
            "op1",
            "git.pull",
            "running",
            "a",
            "2026-01-01T00:00:01Z",
        )],
        ..Default::default()
    };
    let r = repo("a", json!({"behind": 1}));
    let pull = state(&r, RemoteOp::Pull, &facts);
    assert!(pull.can_stop && !pull.disabled);
    assert_eq!(pull.label, "Stop pull (1)");
    assert_eq!(pull.activity.as_deref(), Some("op1"));
    assert!(state(&r, RemoteOp::Fetch, &facts).disabled);
    let cancelling = HashSet::from(["op1".to_string()]);
    let waiting = op_state(&r, RemoteOp::Pull, None, &facts, &cancelling);
    assert!(waiting.pending && waiting.disabled);
}

#[test]
fn sync_click_runs_what_the_glyph_announces() {
    let facts = Facts::default();
    let r = repo("a", json!({}));
    let click = |kind| {
        let s = SyncState {
            kind,
            ..SyncState::NONE
        };
        sync_click(&r, &s, &facts)
    };
    assert_eq!(click(SyncKind::Behind), SyncClick::Run(RemoteOp::Pull));
    assert_eq!(click(SyncKind::Diverged), SyncClick::Run(RemoteOp::Sync));
    assert_eq!(click(SyncKind::Unpublished), SyncClick::Run(RemoteOp::Push));
    assert_eq!(click(SyncKind::Failed), SyncClick::Nothing);
}

#[test]
fn glyph_labels() {
    let s = SyncState {
        kind: SyncKind::Diverged,
        behind: 1,
        ahead: 2,
        unpublished: 0,
    };
    assert_eq!(
        sync_glyph(&s, None, None).unwrap().label,
        "1 commit to pull, 2 commits to push. Click to sync."
    );
    let failed = SyncState {
        kind: SyncKind::Failed,
        ..SyncState::NONE
    };
    assert_eq!(
        sync_glyph(&failed, Some("Push"), Some("rejected"))
            .unwrap()
            .label,
        "Push failed: rejected. Click to retry."
    );
    assert!(sync_glyph(&SyncState::NONE, None, None).is_none());
}

#[test]
fn menus_follow_worktree_kind_and_github() {
    let primary = repo("a", json!({}));
    let linked = repo(
        "a2",
        json!({"worktreeGroup": "a", "primaryWorktree": false}),
    );
    let group = Group {
        key: "a".into(),
        name: "a".into(),
        repos: vec![primary.clone(), linked.clone()],
    };
    let facts = Facts::default();
    let acts = |r: &GitRepo, url| -> Vec<Act> {
        branch_menu(r, &group, &facts, &HashSet::new(), url)
            .into_iter()
            .filter_map(|e| match e {
                Entry::Item { act, .. } => Some(act),
                Entry::Separator => None,
            })
            .collect()
    };
    assert!(acts(&primary, None).contains(&Act::Op(RemoteOp::SwitchBase)));
    assert!(!acts(&primary, None).contains(&Act::RemoveWorktree));
    assert!(!acts(&linked, None).contains(&Act::Op(RemoteOp::SwitchBase)));
    assert!(acts(&linked, None).contains(&Act::RemoveWorktree));
    assert!(acts(&linked, Some("https://github.com/o/r")).contains(&Act::CopyUrl));
    let no_github = repo("a", json!({"hasGithubRemote": false}));
    assert!(!acts(&no_github, None).contains(&Act::OpenGithub));
}

#[test]
fn compare_url_encodes_the_branches() {
    let r = repo("a", json!({"currentBranch": "feat/a b"}));
    assert_eq!(
        compare_url(Some("https://github.com/o/r"), &r).as_deref(),
        Some("https://github.com/o/r/compare/main...feat/a%20b?expand=1")
    );
    assert_eq!(compare_url(None, &r), None);
}

#[test]
fn worktree_ids() {
    assert_eq!(worktree_slug("  Feat/New Thing!! "), "feat-new-thing");
    assert_eq!(worktree_slug("--.x.--"), "x");
    assert_eq!(
        worktree_id_from_branch("feat/x", "My Repo", true),
        "my-repo-feat-x"
    );
    assert_eq!(
        worktree_id_from_branch("feat/x", "My Repo", false),
        "feat-x"
    );
    assert_eq!(worktree_id_from_branch("!!!", "r", true), "");
    assert!(is_valid_worktree_id("a.b_c-1"));
    assert!(
        !is_valid_worktree_id("-a") && !is_valid_worktree_id("a.") && !is_valid_worktree_id("")
    );
    let taken = HashSet::from(["x".to_string(), "x-2".to_string()]);
    assert_eq!(unique_worktree_id("x", &taken), "x-3");
    assert_eq!(unique_worktree_id("y", &taken), "y");
    assert_eq!(
        worktree_problem("b", "", "x", &taken, Some("wt")).as_deref(),
        Some("b is already checked out in wt.")
    );
    assert!(
        worktree_problem("b", "x", "x", &taken, None)
            .unwrap()
            .contains("already exists")
    );
    assert!(worktree_problem("b", "", "y", &taken, None).is_none());
    let primary = repo("pkg/app", json!({"absDir": "/work/pkg/app"}));
    assert_eq!(worktree_preview(&primary, "x"), "/work/.worktrees/x");
}

#[test]
fn a_merged_branch_offers_what_is_left_to_do() {
    let branch = |extra| {
        let mut base =
            json!({"currentBranch": "feat", "onBaseBranch": false, "mergedToBase": true});
        let extra: serde_json::Value = extra;
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        repo("a", base)
    };
    let act = |r: &GitRepo| merged_glyph(r, "").and_then(|(_, act)| act);
    assert_eq!(act(&branch(json!({}))), Some(Act::Op(RemoteOp::SwitchBase)));
    assert_eq!(
        act(&branch(json!({"primaryWorktree": false}))),
        Some(Act::RemoveWorktree)
    );
    // Uncommitted work is never one click from being discarded.
    let dirty = branch(json!({"primaryWorktree": false, "changeCount": 2, "dirty": true}));
    let (glyph, dirty_act) = merged_glyph(&dirty, "").unwrap();
    assert_eq!(dirty_act, None);
    assert_eq!(
        glyph.label,
        "Merged into main. 2 uncommitted changes left here."
    );
    assert!(merged_glyph(&branch(json!({"mergedToBase": false})), "").is_none());
    assert!(merged_glyph(&branch(json!({"onBaseBranch": true})), "").is_none());
    // Why it cannot run now replaces the offer.
    let (glyph, _) = merged_glyph(&branch(json!({})), "main is checked out in b.").unwrap();
    assert_eq!(glyph.label, "Merged into main. main is checked out in b.");
}
