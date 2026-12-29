//! What a template's text means: its placeholders, how it is shown on one line, and
//! which command names and `/` queries match.

use nerve_client::contracts::{PromptTemplate, PromptTemplateState};

/// Where the caret goes after inserting; one per template.
pub const CURSOR: &str = "{{cursor}}";
/// Becomes the copied text.
pub const CLIPBOARD: &str = "{{clipboard}}";

/// The longest command, as the server checks it.
const NAME_MAX: usize = 64;
/// The words of the text that suggest a command.
const SUGGESTED_WORDS: usize = 3;
/// A shorter query matches commands only, not the text.
const TEXT_QUERY_MIN: usize = 3;

/// The text on one line, for lists.
pub fn summary(text: &str) -> String {
    let text = text.replace(CURSOR, "").replace(CLIPBOARD, "[clipboard]");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text to insert, and where the caret goes in it. The copied text goes in as it
/// is: a placeholder inside it stays.
pub fn expand(text: &str, copied: &str) -> (String, usize) {
    let copied = copied.replace("\r\n", "\n");
    let copied = copied.trim_end_matches('\n');
    let fill = |part: &str| part.replace(CLIPBOARD, copied);
    let (before, after) = text.split_once(CURSOR).unwrap_or((text, ""));
    let before = fill(before);
    let caret = before.len();
    // A file written by hand may have a second cursor.
    (before + &fill(&after.replace(CURSOR, "")), caret)
}

/// `text` as a command: lowercase letters, digits and single hyphens.
pub fn command_name(text: &str) -> String {
    let words = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty());
    let mut name = words.collect::<Vec<_>>().join("-").to_ascii_lowercase();
    name.truncate(NAME_MAX);
    name.trim_end_matches('-').to_string()
}

/// The command a new template starts with.
pub fn suggested_name(text: &str) -> String {
    let text = text.replace(CURSOR, " ").replace(CLIPBOARD, " ");
    let words: Vec<&str> = text
        .split_whitespace()
        .filter(|word| word.chars().any(|c| c.is_ascii_alphanumeric()))
        .take(SUGGESTED_WORDS)
        .collect();
    command_name(&words.join(" "))
}

/// Puts `token` over the bytes `at` of `text` and returns the new text and the caret
/// behind the token. There is one cursor, so placing it again moves it.
pub fn place(text: &str, at: std::ops::Range<usize>, token: &str) -> (String, usize) {
    let (mut before, mut after) = (text[..at.start].to_string(), text[at.end..].to_string());
    if token == CURSOR {
        before = before.replace(CURSOR, "");
        after = after.replace(CURSOR, "");
    }
    let caret = before.len() + token.len();
    (format!("{before}{token}{after}"), caret)
}

/// The templates the `/` list offers for `query`: commands that start with it, then
/// commands that contain it, then texts that do.
pub fn matching(templates: &[PromptTemplate], query: &str) -> Vec<PromptTemplate> {
    let query = query.to_lowercase();
    let rank = |template: &PromptTemplate| {
        if template.name.starts_with(&query) {
            Some(0)
        } else if template.name.contains(&query) {
            Some(1)
        } else if query.len() >= TEXT_QUERY_MIN && template.text.to_lowercase().contains(&query) {
            Some(2)
        } else {
            None
        }
    };
    let mut found: Vec<_> = templates
        .iter()
        .filter(|t| !t.overridden && t.state != PromptTemplateState::Declined)
        .filter_map(|t| Some((rank(t)?, t)))
        .collect();
    // The whole command comes before longer ones.
    found.sort_by_key(|(rank, t)| (*rank, t.name != query));
    found.into_iter().map(|(_, t)| t.clone()).collect()
}

#[cfg(test)]
#[path = "tests/text.rs"]
mod tests;
