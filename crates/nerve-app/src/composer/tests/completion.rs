use super::*;

#[test]
fn finds_mention_and_slash_tokens() {
    let t = token_at("look at @src/ma", 15).unwrap();
    assert_eq!(
        (t.kind, t.range, t.query.as_str()),
        (TokenKind::Mention, 8..15, "src/ma")
    );
    assert!(token_at("mail me@host", 12).is_none());
    assert!(token_at("a @b c", 6).is_none());
    let t = token_at("/pro", 4).unwrap();
    assert_eq!((t.kind, t.query.as_str()), (TokenKind::Slash, "pro"));
    assert!(token_at("x /pro", 6).is_none());
    assert!(token_at("/a\n/b", 5).is_none());
    assert_eq!(token_at("@", 1).unwrap().query, "");
}

#[test]
fn parses_slash_commands() {
    assert_eq!(parse_slash(" /plan "), Some(SlashCommand::Plan));
    assert_eq!(
        parse_slash("/profile coding"),
        Some(SlashCommand::Profile("coding".into()))
    );
    assert_eq!(parse_slash("/plan now"), None);
    assert_eq!(parse_slash("/unknown"), None);
    assert_eq!(parse_slash("plan"), None);
}

#[test]
fn highlights_tokens() {
    let text = "/compact";
    assert_eq!(highlight_ranges(text), vec![0..8]);
    let text = "see @a.rs and \"@b c\" or me@x @";
    let ranges = highlight_ranges(text);
    let words: Vec<&str> = ranges.iter().map(|r| &text[r.clone()]).collect();
    assert_eq!(words, ["@a.rs", "\"@b"]);
}

#[test]
fn expands_slash_rows() {
    let commands = vec![
        ("/plan".to_string(), None),
        ("/profile <name>".to_string(), None),
        ("/abort".to_string(), None),
    ];
    let profiles = vec![("coding".to_string(), "Coding".to_string())];
    let labels = |rows: Vec<Row>| rows.into_iter().map(|r| r.label).collect::<Vec<_>>();
    assert_eq!(
        labels(slash_rows(&commands, &profiles, false, "")),
        ["/plan", "/profile coding"]
    );
    assert_eq!(
        labels(slash_rows(&commands, &profiles, true, "ab")),
        ["/abort"]
    );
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
fn arranges_mentions_by_group_without_files() {
    let rows = vec![
        mention("skill", "s1", false),
        mention("file", "f", true),
        mention("tool", "t1", true),
        mention("directory", "d", true),
        mention("skill", "s2", true),
        mention("issue", "i1", true),
    ];
    let out = arrange_mentions(rows.clone(), false);
    let labels: Vec<_> = out.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["i1", "s2", "s1", "t1"]);
    let recent = arrange_mentions(rows, true);
    assert!(recent.iter().all(|r| r.group.as_deref() == Some("Recent")));
    assert_eq!(recent.len(), 4);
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
            row("file", false),
            row("directory", true),
            row("subagent", true),
        ]
    };
    let kinds = |query: &str| -> Vec<String> {
        mention_rows(rows(), query)
            .into_iter()
            .map(|r| r.kind)
            .collect()
    };
    assert_eq!(kinds("file:ma"), ["directory", "file"]);
    assert_eq!(kinds("src/"), ["directory", "file"]);
    assert_eq!(kinds("Profile:"), ["subagent"]);
    assert_eq!(kinds("ma"), ["skill", "subagent"]);
}
