//! Composer completions: which token the caret is in (`@mention` or `/command`, both at
//! the start of a word), the rows the mention popup shows, and the ranges the editor
//! highlights. Mentions stay plain text: the submitted prompt contains the `@…` tokens
//! themselves.

use std::ops::Range;

/// The completion the caret is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// Byte range of the token, trigger included.
    pub range: Range<usize>,
    /// The text after the trigger.
    pub query: String,
}

/// The start of the word that ends at the caret, and the word.
fn word_before(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let start = before.rfind(|c: char| c.is_whitespace()).map_or(0, |i| {
        i + before[i..].chars().next().map_or(1, char::len_utf8)
    });
    Some((start, &before[start..]))
}

/// The `@mention` ending at `cursor`, if the caret is in one.
pub fn mention_at(text: &str, cursor: usize) -> Option<Token> {
    let (start, word) = word_before(text, cursor)?;
    let query = word.strip_prefix('@').filter(|q| !q.contains('@'))?;
    Some(Token {
        range: start..cursor,
        query: query.to_string(),
    })
}

/// The `/command` the caret is in, whole. A path such as `/usr/bin` is none.
pub fn command_at(text: &str, cursor: usize) -> Option<Token> {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '-';
    let (start, word) = word_before(text, cursor)?;
    let query = word.strip_prefix('/').filter(|q| q.chars().all(part))?;
    let after = &text[cursor..];
    let rest = after.find(|c| !part(c)).unwrap_or(after.len());
    let ends = after[rest..].chars().next().is_none_or(char::is_whitespace);
    ends.then(|| Token {
        range: start..cursor + rest,
        query: query.to_string(),
    })
}

/// Where the quoted mention at `start` (`"@a path"`, as [`path_reference`]
/// writes it) ends, its closing quote included. `None` when there is none or
/// its line has no closing quote.
pub fn quoted_mention_end(text: &str, start: usize) -> Option<usize> {
    let body = text[start..].strip_prefix("\"@")?;
    let mut previous = '@';
    for (i, c) in body.char_indices() {
        match c {
            '\n' => return None,
            '"' if previous != '\\' => return Some(start + 2 + i + 1),
            _ => previous = c,
        }
    }
    None
}

/// Ranges to highlight: `@tokens` that start a word, without the sentence
/// punctuation after them, and quoted ones whole.
pub fn highlight_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut word_start = None;
    let mut previous_space = true;
    let mut quoted_end = 0;
    for (i, c) in text.char_indices() {
        if i < quoted_end {
            continue;
        }
        if previous_space && let Some(end) = quoted_mention_end(text, i) {
            ranges.push(i..end);
            quoted_end = end;
            previous_space = false;
            continue;
        }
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
    for range in &mut ranges {
        let token = text[range.clone()].trim_end_matches(|c| ".,;:!?)]}'".contains(c));
        range.end = range.start + token.len();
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

/// One popup row.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub detail: Option<String>,
    /// Text that replaces the token when accepted.
    pub apply: String,
    /// `repository`, `pull_request`, `skill`, …
    pub kind: String,
    pub group: Option<String>,
    pub available: bool,
    /// A skill, tool or agent that is turned off here; accepting a skill
    /// turns it on.
    pub off: bool,
    pub reason: Option<String>,
}

/// Mention groups in popup order.
const MENTION_GROUPS: [&str; 7] = [
    "Repositories",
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
/// suggested.
pub fn mention_group(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "repository" | "worktree" => "Repositories",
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
/// `@pr:` or `@repo:`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub label: &'static str,
    kinds: &'static [&'static str],
}

/// The most rows of one category.
pub const SCOPED_ROWS: u64 = 12;

/// The scope a mention query (without the `@`) starts with.
pub fn mention_scope(query: &str) -> Option<Scope> {
    let (name, _) = query.split_once(':')?;
    let (label, kinds): (_, &'static [&'static str]) = match name.to_ascii_lowercase().as_str() {
        "repo" => ("Repositories", &["repository", "worktree"]),
        "worktree" => ("Worktrees", &["worktree"]),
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

/// The rows for a mention query: one category when it names a scope, else the
/// mixed groups.
pub fn mention_rows(rows: Vec<Row>, query: &str) -> Vec<Row> {
    let Some(scope) = mention_scope(query) else {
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
