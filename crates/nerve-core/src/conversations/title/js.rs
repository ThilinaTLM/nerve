//! The reference's patterns, run with ECMAScript semantics so that titles stay the same.

use nerve_compat::regex::Regex;
use std::ops::Range;

/// The groups of one match.
pub(crate) struct Groups<'t> {
    text: &'t str,
    pub range: Range<usize>,
    groups: Vec<Option<Range<usize>>>,
}

impl<'t> Groups<'t> {
    pub fn all(&self) -> &'t str {
        &self.text[self.range.clone()]
    }

    /// The capture group, counted from 1.
    pub fn get(&self, index: usize) -> Option<&'t str> {
        let range = self.groups.get(index - 1)?.clone()?;
        Some(&self.text[range])
    }
}

/// Defines a lazily compiled pattern written in this repository.
macro_rules! js {
    ($name:ident, $pattern:expr, $flags:expr) => {
        static $name: std::sync::LazyLock<nerve_compat::regex::Regex> =
            std::sync::LazyLock::new(|| crate::conversations::title::js::compile($pattern, $flags));
    };
}
pub(crate) use js;

pub(crate) fn compile(pattern: &str, flags: &str) -> Regex {
    Regex::with_flags(pattern, flags).expect("a valid pattern")
}

pub(crate) fn matches<'r, 't>(
    pattern: &'r Regex,
    text: &'t str,
) -> impl Iterator<Item = Groups<'t>> + use<'r, 't> {
    pattern.find_iter(text).map(move |found| Groups {
        text,
        range: found.range(),
        groups: found.captures.clone(),
    })
}

pub(crate) fn test(pattern: &Regex, text: &str) -> bool {
    pattern.find(text).is_some()
}

/// `text.replace(/.../g, callback)`.
pub(crate) fn replace_with(
    pattern: &Regex,
    text: &str,
    mut replacement: impl FnMut(&Groups<'_>) -> String,
) -> String {
    let mut result = String::with_capacity(text.len());
    let mut end = 0;
    for found in matches(pattern, text) {
        result.push_str(&text[end..found.range.start]);
        result.push_str(&replacement(&found));
        end = found.range.end;
    }
    result.push_str(&text[end..]);
    result
}

/// Replaces every match; `$1` in the replacement is the first group.
pub(crate) fn replace(pattern: &Regex, text: &str, replacement: &str) -> String {
    replace_with(pattern, text, |found| match replacement.split_once("$1") {
        Some((before, after)) => format!("{before}{}{after}", found.get(1).unwrap_or_default()),
        None => replacement.to_owned(),
    })
}

/// `text.split(pattern)` for a pattern without groups.
pub(crate) fn split<'t>(pattern: &Regex, text: &'t str) -> Vec<&'t str> {
    let mut parts = Vec::new();
    let mut end = 0;
    for found in pattern.find_iter(text) {
        parts.push(&text[end..found.start()]);
        end = found.end();
    }
    parts.push(&text[end..]);
    parts
}
