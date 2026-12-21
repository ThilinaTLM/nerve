//! Find and replace matching. The engine's search is plain substring only, so
//! the editor does its own matching here with the `regex` crate for all three
//! modes (plain, whole word, regular expression), like the web's CodeMirror
//! panel: case, word and regexp toggles.

use std::ops::Range;

use regex::{Regex, RegexBuilder};

/// More matches than this are not highlighted or counted.
pub const MAX_MATCHES: usize = 20_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
}

/// A compiled query. `Err` carries the regex syntax error, one line, for the
/// panel's invalid state.
pub fn compile(query: &str, options: SearchOptions) -> Result<Regex, String> {
    let body = if options.regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    let pattern = if options.whole_word {
        format!(r"\b(?:{body})\b")
    } else {
        body
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(!options.match_case)
        .multi_line(true)
        .size_limit(10 << 20)
        .build()
        .map_err(|error| {
            let text = error.to_string();
            // The regex crate prints the pattern with a caret; the last line
            // names the problem.
            text.lines()
                .rev()
                .find_map(|l| l.strip_prefix("error: "))
                .unwrap_or_else(|| text.lines().next().unwrap_or("invalid regular expression"))
                .to_string()
        })
}

/// Non-empty matches, in order, up to [`MAX_MATCHES`].
pub fn find_all(text: &str, re: &Regex) -> Vec<Range<usize>> {
    re.find_iter(text)
        .filter(|m| !m.is_empty())
        .take(MAX_MATCHES)
        .map(|m| m.range())
        .collect()
}

/// What replaces the match at `range`: `with`, where a regex query expands
/// `$1` and `${name}` from the match's groups.
pub fn replacement_for(
    re: &Regex,
    text: &str,
    range: &Range<usize>,
    with: &str,
    options: SearchOptions,
) -> String {
    if !options.regex {
        return with.to_string();
    }
    // Anchors and look-around-free context: search from the match start so
    // `^` and `\b` see the same surroundings as in the whole text.
    match re
        .captures_at(text, range.start)
        .filter(|c| c.get(0).is_some_and(|m| m.range() == *range))
    {
        Some(caps) => {
            let mut out = String::new();
            caps.expand(with, &mut out);
            out
        }
        None => with.to_string(),
    }
}

/// The whole text with every match replaced.
pub fn replace_all(text: &str, re: &Regex, with: &str, options: SearchOptions) -> String {
    if options.regex {
        re.replace_all(text, with).into_owned()
    } else {
        re.replace_all(text, regex::NoExpand(with)).into_owned()
    }
}
