use serde_json::json;

use super::*;
use crate::panels::git::repos::tests::repo;

fn change(path: &str, index: char, worktree: char) -> Change {
    Change {
        repo: ".".into(),
        path: path.into(),
        renamed_from: None,
        index,
        worktree,
        staged: index != ' ' && index != '?',
        untracked: index == '?',
    }
}

fn shown(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| match row {
            Row::Group { title, count, .. } => format!("{title} {count}"),
            Row::File(_, GitKey::File(_, area, path)) => format!("{} {path}", area.id()),
            row => format!("{row:?}"),
        })
        .collect()
}

#[test]
fn a_conflict_is_listed_once_and_a_partly_staged_file_twice() {
    let changes = [
        change("src/b.rs", 'M', 'M'),
        change("both.rs", 'U', 'U'),
        change("added.rs", 'A', 'A'),
        change("A.md", '?', '?'),
    ];
    let rows = rows(true, None, &changes);
    assert_eq!(
        shown(&rows),
        [
            "Head",
            "Conflicts 2",
            "unstaged added.rs",
            "unstaged both.rs",
            "Staged 1",
            "staged src/b.rs",
            "Not staged 2",
            "unstaged A.md",
            "unstaged src/b.rs",
        ]
    );
    // "Stage all" must not mark a conflict as resolved.
    assert_eq!(files_of(&rows, Group::Unstaged).len(), 2);
}

#[test]
fn a_page_without_files_says_why() {
    assert_eq!(shown(&rows(false, None, &[])), ["Head", "Loading"]);
    let failed = rows(false, Some("timed out"), &[]);
    assert_eq!(shown(&failed), ["Head", "Failed(\"timed out\")"]);
    assert_eq!(shown(&rows(true, None, &[])), ["Head", "Clean"]);
    assert_eq!(
        shown(&rows(true, None, &[change("a", ' ', 'M')]))[1],
        "Changes 1"
    );
}

#[test]
fn only_the_rows_that_differ_are_replaced() {
    let old = rows(true, None, &[change("a", ' ', 'M'), change("c", ' ', 'M')]);
    let new = rows(
        true,
        None,
        &[
            change("a", ' ', 'M'),
            change("b", ' ', 'M'),
            change("c", ' ', 'M'),
        ],
    );
    // The heading's count, `a`, and the new `b`.
    assert_eq!(changed_range(&old, &new), (1..3, 3));
    assert_eq!(changed_range(&old, &old), (4..4, 0));
}

#[test]
fn a_file_says_its_state_and_place() {
    let mut renamed = change("src/new.rs", 'R', 'M');
    renamed.renamed_from = Some("src/old.rs".into());
    assert_eq!(
        describe(&renamed, Area::Staged),
        ("Renamed", Tone::Info, "src \u{b7} from old.rs".to_string())
    );
    // Its later edit is not a rename.
    assert_eq!(
        describe(&renamed, Area::Unstaged),
        ("Modified", Tone::Warning, "src".to_string())
    );
    renamed.renamed_from = Some("lib/old.rs".into());
    assert_eq!(
        describe(&renamed, Area::Staged),
        ("Moved from", Tone::Info, "lib/old.rs".to_string())
    );
}

#[test]
fn the_branch_says_what_its_action_moves() {
    let of = |extra| {
        let repo = repo(".", extra);
        (sync_line(&repo), sync_label(&repo).0)
    };
    let is = |line: &str, label: &str| (line.to_string(), label.to_string());
    assert_eq!(of(json!({})), is("Up to date", "Sync"));
    assert_eq!(of(json!({"ahead": 1})), is("1 commit to push", "Push 1"));
    assert_eq!(
        of(json!({"ahead": 2, "behind": 3})),
        is("3 to pull \u{b7} 2 to push", "Pull 3, push 2")
    );
    assert_eq!(
        of(json!({"hasUpstream": false, "ahead": null, "behind": null, "unpublishedCount": 4})),
        is("Not published \u{b7} 4 commits", "Publish branch")
    );
}

#[test]
fn commits_what_is_staged_or_everything() {
    let feature = repo(".", json!({"onBaseBranch": false}));
    let all = commit(&feature, &[change("a", ' ', 'M'), change("b", '?', '?')]);
    assert_eq!(
        all,
        Some(Commit {
            label: "Commit 2 changes".into(),
            prompt: Some("Commit the changes locally.".into()),
        })
    );
    let some = commit(
        &repo("api", json!({})),
        &[change("a", 'M', ' '), change("b", '?', '?')],
    );
    assert_eq!(
        some,
        Some(Commit {
            label: "Commit 1 staged".into(),
            prompt: Some(
                "Commit only the staged changes locally on a new branch. Do this in `api`.".into()
            ),
        })
    );
    let blocked = commit(&feature, &[change("a", 'U', 'U'), change("b", 'M', ' ')]);
    assert_eq!(blocked.expect("a button").prompt, None);
    assert_eq!(commit(&feature, &[]), None);
}
