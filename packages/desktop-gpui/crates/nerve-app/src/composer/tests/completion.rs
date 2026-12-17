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
