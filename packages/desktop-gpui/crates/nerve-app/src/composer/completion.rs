//! Composer completions: which token the caret is in (`@mention` anywhere
//! after whitespace, `/command` at the very start), the rows the popup shows,
//! and the ranges the editor highlights. Mentions stay plain text: the
//! submitted prompt contains the `@…` tokens themselves.

use std::ops::Range;

/// The completion the caret is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    /// Byte range of the token, trigger included.
    pub range: Range<usize>,
    /// The text after the trigger.
    pub query: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Mention,
    Slash,
}

/// The token ending at `cursor`, if the caret is in one.
pub fn token_at(text: &str, cursor: usize) -> Option<Token> {
    let before = text.get(..cursor)?;
    // `/command` only as the whole start of the first line.
    if before.starts_with('/')
        && before[1..]
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_' || c == ' ')
        && !before.contains('\n')
        // `/profile name` keeps one space; a second word ends it.
        && before.matches(' ').count() <= 1
    {
        return Some(Token {
            kind: TokenKind::Slash,
            range: 0..cursor,
            query: before[1..].to_string(),
        });
    }
    let start = before.rfind(|c: char| c.is_whitespace()).map_or(0, |i| {
        i + before[i..].chars().next().map_or(1, char::len_utf8)
    });
    let word = &before[start..];
    if let Some(query) = word.strip_prefix('@')
        && !query.contains('@')
    {
        return Some(Token {
            kind: TokenKind::Mention,
            range: start..cursor,
            query: query.to_string(),
        });
    }
    None
}

/// Ranges to highlight: `@tokens` that start a word, and a leading
/// recognised `/command`.
pub fn highlight_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    if parse_slash(text).is_some() {
        ranges.push(0..text.trim_end().len());
    }
    let mut word_start = None;
    let mut previous_space = true;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            if let Some(start) = word_start.take()
                && i > start + 1
            {
                ranges.push(start..i);
            }
            previous_space = true;
            continue;
        }
        if previous_space && (c == '@' || (c == '"' && text[i + 1..].starts_with('@'))) {
            word_start = Some(i);
        }
        previous_space = false;
    }
    if let Some(start) = word_start
        && text.len() > start + 1
    {
        ranges.push(start..text.len());
    }
    ranges
}

/// A recognised slash command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlashCommand {
    Plan,
    Profile(String),
    Compact,
    Abort,
    New,
}

/// Parses the whole composer text as a slash command (`parseSlashCommand`).
pub fn parse_slash(text: &str) -> Option<SlashCommand> {
    let rest = text.trim().strip_prefix('/')?;
    let mut words = rest.split_whitespace();
    let name = words.next()?;
    let argument = words.next();
    if words.next().is_some() {
        return None;
    }
    match (name, argument) {
        ("profile", Some(profile)) => Some(SlashCommand::Profile(profile.to_string())),
        (_, Some(_)) => None,
        ("plan", None) => Some(SlashCommand::Plan),
        ("compact", None) => Some(SlashCommand::Compact),
        ("abort", None) => Some(SlashCommand::Abort),
        ("new", None) => Some(SlashCommand::New),
        _ => None,
    }
}

/// One popup row.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub detail: Option<String>,
    /// Text that replaces the token when accepted.
    pub apply: String,
    /// `file`, `directory`, `pull_request`, `skill`, `slash`, …
    pub kind: String,
    pub group: Option<String>,
    pub available: bool,
    pub reason: Option<String>,
}

/// Slash rows for `query`: the static commands with `/profile` expanded per
/// lead profile, `/abort` only while running.
pub fn slash_rows(
    commands: &[(String, Option<String>)],
    profiles: &[(String, String)],
    running: bool,
    query: &str,
) -> Vec<Row> {
    let query = query.trim().to_lowercase();
    commands
        .iter()
        .flat_map(|(label, detail)| {
            if label.starts_with("/profile") {
                profiles
                    .iter()
                    .map(|(name, title)| Row {
                        label: format!("/profile {name}"),
                        detail: Some(format!("Switch to {title}")),
                        apply: format!("/profile {name}"),
                        kind: "slash".into(),
                        group: None,
                        available: true,
                        reason: None,
                    })
                    .collect::<Vec<_>>()
            } else {
                vec![Row {
                    label: label.clone(),
                    detail: detail.clone(),
                    apply: label.clone(),
                    kind: "slash".into(),
                    group: None,
                    available: true,
                    reason: None,
                }]
            }
        })
        .filter(|row| running || row.label != "/abort")
        .filter(|row| row.label[1..].to_lowercase().starts_with(&query) || query.is_empty())
        .collect()
}

/// Quotes a path reference that contains whitespace, as the web does.
pub fn path_reference(path: &str) -> String {
    if path.chars().any(char::is_whitespace) {
        format!("\"@{}\"", path.replace('"', "\\\""))
    } else {
        format!("@{path}")
    }
}

#[cfg(test)]
mod tests {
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
}
