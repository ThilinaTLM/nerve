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

/// Markdown quote lines (`> …`, up to three spaces of indent) outside code
/// fences, as byte ranges without the line break.
pub fn quote_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut fenced = false;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        let trimmed = content.trim_start_matches(' ');
        let indent = content.len() - trimmed.len();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced && indent <= 3 && trimmed.starts_with('>') {
            ranges.push(start..start + content.len());
        }
        start += line.len();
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
    /// A skill, tool or agent that is turned off here; accepting a skill
    /// turns it on.
    pub off: bool,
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
                        off: false,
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
                    off: false,
                    reason: None,
                }]
            }
        })
        .filter(|row| running || row.label != "/abort")
        .filter(|row| row.label[1..].to_lowercase().starts_with(&query) || query.is_empty())
        .collect()
}

/// Mention groups in popup order (the web's scope order, without files).
const MENTION_GROUPS: [&str; 6] = [
    "Pull requests",
    "Issues",
    "Skills",
    "Tools",
    "Agents",
    "Launches",
];
/// Rows kept per group while searching (the web shows three; the popup scrolls).
const GROUP_ROWS: usize = 5;
/// Rows of a bare `@` ("Recent").
const RECENT_ROWS: usize = 8;

/// The popup group of a completion kind; `None` for kinds that are not
/// suggested (files and folders).
pub fn mention_group(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "pull_request" => "Pull requests",
        "issue" => "Issues",
        "skill" => "Skills",
        "tool" => "Tools",
        "agent_profile" | "subagent" => "Agents",
        "launch" | "launch_definition" => "Launches",
        _ => return None,
    })
}

/// A category a mention can be narrowed to with a leading `scope:`, as in
/// `@pr:` or `@file:` (the web's `COMPLETION_SCOPES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub label: &'static str,
    kinds: &'static [&'static str],
}

/// The most rows of one category.
pub const SCOPED_ROWS: u64 = 12;

const FILES: Scope = Scope {
    label: "Files",
    kinds: &["file", "directory"],
};

/// The scope a mention query (without the `@`) starts with.
pub fn mention_scope(query: &str) -> Option<Scope> {
    let (name, _) = query.split_once(':')?;
    let (label, kinds): (_, &'static [&'static str]) = match name.to_ascii_lowercase().as_str() {
        "file" => return Some(FILES),
        "pr" => ("Pull requests", &["pull_request"]),
        "issue" => ("Issues", &["issue"]),
        "skill" => ("Skills", &["skill"]),
        "tool" => ("Tools", &["tool"]),
        "agent" | "profile" => ("Agents", &["agent_profile", "subagent"]),
        "launch" => ("Launches", &["launch", "launch_definition"]),
        _ => return None,
    };
    Some(Scope { label, kinds })
}

/// The rows for a mention query: one category when it names a scope or a
/// path, else the mixed groups.
pub fn mention_rows(rows: Vec<Row>, query: &str) -> Vec<Row> {
    // A path (after a folder was accepted, say) lists files.
    let scope = mention_scope(query).or_else(|| query.contains('/').then_some(FILES));
    let Some(scope) = scope else {
        return arrange_mentions(rows, query.is_empty());
    };
    let mut rows: Vec<Row> = rows
        .into_iter()
        .filter(|row| scope.kinds.contains(&row.kind.as_str()))
        .map(|mut row| {
            row.group = Some(scope.label.to_string());
            row
        })
        .collect();
    rows.sort_by_key(|r| !r.available);
    rows.truncate(SCOPED_ROWS as usize);
    rows
}

/// Drops unsuggested kinds and arranges the rest: a bare `@` is one flat
/// "Recent" group in server order, a search has each group once in a fixed
/// order. Unavailable rows come last within a group; server order is kept
/// otherwise.
pub fn arrange_mentions(rows: Vec<Row>, recent: bool) -> Vec<Row> {
    let mut rows: Vec<Row> = rows
        .into_iter()
        .filter_map(|mut row| {
            let group = mention_group(&row.kind)?;
            row.group = Some(if recent { "Recent" } else { group }.to_string());
            Some(row)
        })
        .collect();
    if recent {
        rows.sort_by_key(|r| !r.available);
        rows.truncate(RECENT_ROWS);
        return rows;
    }
    let position = |row: &Row| {
        MENTION_GROUPS
            .iter()
            .position(|g| Some(*g) == row.group.as_deref())
            .unwrap_or(MENTION_GROUPS.len())
    };
    // Stable: relevance order survives inside each (group, availability).
    rows.sort_by_key(|r| (position(r), !r.available));
    let mut seen: Vec<usize> = vec![0; MENTION_GROUPS.len() + 1];
    rows.retain(|r| {
        let count = &mut seen[position(r)];
        *count += 1;
        *count <= GROUP_ROWS
    });
    rows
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
#[path = "tests/completion.rs"]
mod tests;
