//! Search for files and folders by name. It takes the options of the content
//! search, but reads no file, so it finds binary files of any size.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use grep_matcher::Matcher;
use grep_regex::RegexMatcher;
use ignore::WalkState;
use nerve_compat::path::RealPath as _;

use super::content::{self, ContentOptions, DEFAULT_MAX_RESULTS};
use super::path_index::{PathKind, classify};
use super::relative_slash;

#[derive(Debug, PartialEq, Eq)]
pub struct EntryMatch {
    pub path: String,
    pub kind: PathKind,
    /// UTF-16 `[start, end)` offsets into `path`.
    pub ranges: Vec<(u32, u32)>,
}

#[derive(Debug, Default)]
pub struct EntrySearchOutput {
    /// Whole names first, then names that start with the match, then the rest;
    /// each in path order.
    pub entries: Vec<EntryMatch>,
    pub truncated: bool,
    pub searched_entries: usize,
}

struct Names {
    matcher: RegexMatcher,
    /// The query names folders: it is matched with the path, not the name.
    whole_path: bool,
}

impl Names {
    fn new(options: &ContentOptions) -> Result<Self, String> {
        let whole_path = options.query.contains('/');
        let wildcard = !options.regex && options.query.contains(['*', '?']);
        let matcher = if wildcard {
            content::matcher(options, &wildcard_pattern(&options.query), false)?
        } else {
            content::matcher(options, &options.query, !options.regex)?
        };
        Ok(Self {
            matcher,
            whole_path,
        })
    }

    /// The match and its place in the results.
    fn find(&self, path: String, kind: PathKind) -> Option<(u8, EntryMatch)> {
        let name_at = if self.whole_path {
            0
        } else {
            path.rfind('/').map_or(0, |at| at + 1)
        };
        let (folder, name) = path.split_at(name_at);
        if !self.matcher.is_match(name.as_bytes()).unwrap_or(false) {
            return None;
        }
        let (_, mut ranges) = content::preview(&self.matcher, name, usize::MAX);
        let units = |text: &str| u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX);
        let place = match ranges.first() {
            Some(&(0, end)) if end == units(name) => 0,
            Some(&(0, _)) => 1,
            _ => 2,
        };
        let shift = units(folder);
        for (start, end) in &mut ranges {
            *start += shift;
            *end += shift;
        }
        Some((place, EntryMatch { path, kind, ranges }))
    }
}

/// `*` and `?` stay inside a name, `**` crosses folders, and the pattern covers
/// the whole name (`*.zip`) or the end of the path (`dist/*.zip`).
fn wildcard_pattern(query: &str) -> String {
    let mut pattern = String::from("(?:^|/)");
    let mut rest = query;
    while let Some(next) = rest.chars().next() {
        let (taken, text) = if rest.starts_with("**/") {
            (3, "(?:.*/)?")
        } else if rest.starts_with("**") {
            (2, ".*")
        } else if next == '*' {
            (1, "[^/]*")
        } else if next == '?' {
            (1, "[^/]")
        } else {
            if r"\.+()|[]{}^$#&-~".contains(next) {
                pattern.push('\\');
            }
            (next.len_utf8(), &rest[..next.len_utf8()])
        };
        pattern.push_str(text);
        rest = &rest[taken..];
    }
    pattern.push('$');
    pattern
}

pub fn search_entries(
    root: &Path,
    options: &ContentOptions,
    cancel: &AtomicBool,
) -> Result<EntrySearchOutput, String> {
    if options.query.is_empty() {
        return Err("Search query must not be empty".into());
    }
    let root = root
        .realpath()
        .map_err(|error| format!("Could not resolve project root: {error}"))?;
    let names = Names::new(options)?;
    let include = content::globs(&root, &options.include)?;
    let deadline = options.timeout.map(|timeout| Instant::now() + timeout);
    let late = AtomicBool::new(false);
    let searched = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    let walker = content::walker(&root, options)?;
    walker.build_parallel().run(|| {
        let (root, names, include) = (&root, &names, &include);
        let (late, searched, found) = (&late, &searched, &found);
        Box::new(move |entry| {
            if cancel.load(Ordering::Relaxed) {
                return WalkState::Quit;
            }
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                late.store(true, Ordering::Relaxed);
                return WalkState::Quit;
            }
            let Ok(entry) = entry else {
                return WalkState::Continue;
            };
            if entry.depth() == 0 {
                return WalkState::Continue;
            }
            let (Some(kind), Some(path)) = (
                classify(entry.path(), entry.file_type()),
                relative_slash(root, entry.path()),
            ) else {
                return WalkState::Continue;
            };
            let included = include.as_ref().is_none_or(|include| {
                include
                    .matched_path_or_any_parents(Path::new(&path), kind == PathKind::Directory)
                    .is_ignore()
            });
            if !included {
                return WalkState::Continue;
            }
            searched.fetch_add(1, Ordering::Relaxed);
            if let Some(matched) = names.find(path, kind) {
                found
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(matched);
            }
            WalkState::Continue
        })
    });
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    let mut found = found
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    found.sort_by(|(a_place, a), (b_place, b)| {
        a_place.cmp(b_place).then_with(|| a.path.cmp(&b.path))
    });
    let limit = options.max_results.unwrap_or(DEFAULT_MAX_RESULTS).max(1);
    let truncated = late.into_inner() || found.len() > limit;
    found.truncate(limit);
    Ok(EntrySearchOutput {
        entries: found.into_iter().map(|(_, entry)| entry).collect(),
        truncated,
        searched_entries: searched.into_inner(),
    })
}

#[cfg(test)]
#[path = "tests/entry_search.rs"]
mod tests;
