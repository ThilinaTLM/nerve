use super::*;

#[test]
fn finds_mention_tokens() {
    let t = mention_at("look at @src/ma", 15).unwrap();
    assert_eq!((t.range, t.query.as_str()), (8..15, "src/ma"));
    assert!(mention_at("mail me@host", 12).is_none());
    assert!(mention_at("a @b c", 6).is_none());
    assert_eq!(mention_at("@", 1).unwrap().query, "");
}

#[test]
fn finds_commands_at_the_start_of_a_word_but_no_paths() {
    let t = command_at("fix it /pro", 11).unwrap();
    assert_eq!((t.range, t.query.as_str()), (7..11, "pro"));
    // The caret inside the command: the whole one is replaced.
    let t = command_at("a\n/pr now", 4).unwrap();
    assert_eq!((t.range, t.query.as_str()), (2..5, "p"));
    assert_eq!(command_at("/", 1).unwrap().query, "");
    assert!(command_at("and/or", 6).is_none());
    assert!(command_at("/usr/bin", 8).is_none());
    assert!(command_at("/usr/bin", 4).is_none());
    assert!(command_at("/pr now", 7).is_none());
}

#[test]
fn highlights_tokens() {
    let text = "see @a.rs and \"@b c\" or me@x @";
    let ranges = highlight_ranges(text);
    let words: Vec<&str> = ranges.iter().map(|r| &text[r.clone()]).collect();
    assert_eq!(words, ["@a.rs", "\"@b c\""]);
    // As the chip, which leaves the punctuation outside.
    assert_eq!(highlight_ranges("in @a.rs, or"), vec![3..8]);
}

#[test]
fn quotes_paths_with_spaces() {
    assert_eq!(path_reference("a b/c"), "\"@a b/c\"");
}

#[test]
fn quote_ranges_skip_fences_and_deep_indent() {
    let text = "> a\nplain\n   > b\n```\n> code\n```\n    > not";
    let ranges = quote_ranges(text);
    let quoted: Vec<&str> = ranges.iter().map(|r| &text[r.clone()]).collect();
    assert_eq!(quoted, vec!["> a", "   > b"]);
}

fn mention(kind: &str, label: &str, available: bool) -> Row {
    Row {
        label: label.into(),
        detail: None,
        apply: label.into(),
        kind: kind.into(),
        group: None,
        available,
        off: false,
        reason: None,
    }
}

#[test]
fn arranges_mentions_by_group() {
    let rows = vec![
        mention("skill", "s1", false),
        mention("worktree", "w1", true),
        mention("tool", "t1", true),
        mention("slash", "c", true),
        mention("skill", "s2", true),
        mention("issue", "i1", true),
    ];
    let out = arrange_mentions(rows.clone(), false);
    let labels: Vec<_> = out.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["w1", "i1", "s2", "s1", "t1"]);
    let recent = arrange_mentions(rows, true);
    assert!(recent.iter().all(|r| r.group.as_deref() == Some("Recent")));
    assert_eq!(recent.len(), 5);
}

#[test]
fn a_scope_lists_one_category() {
    let row = |kind: &str, available: bool| Row {
        label: kind.into(),
        detail: None,
        apply: kind.into(),
        kind: kind.into(),
        group: None,
        available,
        off: false,
        reason: None,
    };
    let rows = || {
        vec![
            row("skill", true),
            row("repository", false),
            row("worktree", true),
            row("subagent", true),
        ]
    };
    let kinds = |query: &str| -> Vec<String> {
        mention_rows(rows(), query)
            .into_iter()
            .map(|r| r.kind)
            .collect()
    };
    assert_eq!(kinds("repo:ma"), ["worktree", "repository"]);
    assert_eq!(kinds("worktree:"), ["worktree"]);
    assert_eq!(kinds("Profile:"), ["subagent"]);
    let mixed = ["worktree", "repository", "skill", "subagent"];
    assert_eq!(kinds("ma"), mixed);
    assert_eq!(kinds("feature/x"), mixed);
}
