use super::*;

#[test]
fn parses_changed_renamed_unmerged_and_untracked_entries() {
    let files = parse_porcelain_v2(concat!(
        "# branch.head main\n",
        "1 M. N... 100644 100644 100644 a b src/a file.ts\r\n",
        "2 R. N... 100644 100644 100644 a b R100 new.ts\told.ts\n",
        "u UU N... 100644 100644 100644 100644 a b c both.ts\n",
        "? new file\n",
        "! ignored\n",
    ));
    let seen: Vec<_> = files
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.index.as_str(),
                file.worktree.as_str(),
                file.staged,
                file.untracked,
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("src/a file.ts", "M", " ", true, false),
            ("new.ts", "R", " ", true, false),
            ("both.ts", "U", "U", false, false),
            ("new file", "?", "?", false, true),
            ("ignored", "!", "!", false, false),
        ]
    );
    assert_eq!(files[1].renamed_from.as_deref(), Some("old.ts"));
}
