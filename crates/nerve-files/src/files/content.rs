use super::relative_slash;
use crate::ignore_rules::{GIT_DIRECTORY, walk_builder};
use grep_matcher::LineTerminator;
use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkMatch};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{WalkBuilder, WalkState};
use nerve_compat::path::RealPath as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_FILE_SIZE: u64 = 10 * 1024 * 1024;
const MAX_RANGES_PER_LINE: usize = 50;
pub const DEFAULT_MAX_RESULTS: usize = 1_000;
pub const DEFAULT_PREVIEW_CHARS: usize = 300;

#[derive(Clone, Debug, Default)]
pub struct ContentOptions {
    pub query: String,
    pub regex: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub include_ignored: bool,
    pub max_results: Option<usize>,
    pub max_preview_chars: Option<usize>,
    pub timeout: Option<Duration>,
}

#[derive(Debug)]
pub struct LineMatch {
    pub line: u64,
    pub text: String,
    pub ranges: Vec<(u32, u32)>,
}

#[derive(Debug)]
pub struct FileMatches {
    pub path: String,
    pub matches: Vec<LineMatch>,
}

#[derive(Debug, Default)]
pub struct ContentSearchOutput {
    pub files: Vec<FileMatches>,
    pub truncated: bool,
    pub searched_files: usize,
}

struct Shared {
    matcher: RegexMatcher,
    preview: usize,
    max_results: usize,
    deadline: Option<Instant>,
    cancel: Arc<AtomicBool>,
    found: AtomicUsize,
    searched: AtomicUsize,
    truncated: AtomicBool,
    results: Mutex<Vec<FileMatches>>,
}

impl Shared {
    fn should_stop(&self) -> bool {
        if self.cancel.load(Ordering::Relaxed) {
            return true;
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.truncated.store(true, Ordering::Relaxed);
            return true;
        }
        self.truncated.load(Ordering::Relaxed)
    }
}

pub fn search_content(
    root: &Path,
    options: ContentOptions,
    cancel: Arc<AtomicBool>,
) -> Result<ContentSearchOutput, String> {
    if options.query.is_empty() {
        return Err("Search query must not be empty".into());
    }
    let root = root
        .realpath()
        .map_err(|error| format!("Could not resolve project root: {error}"))?;
    let include = globs(&root, &options.include)?;
    let shared = Shared {
        matcher: matcher(&options, &options.query, !options.regex)?,
        preview: options
            .max_preview_chars
            .unwrap_or(DEFAULT_PREVIEW_CHARS)
            .clamp(20, 10_000),
        max_results: options
            .max_results
            .unwrap_or(DEFAULT_MAX_RESULTS)
            .clamp(1, 100_000),
        deadline: options.timeout.map(|timeout| Instant::now() + timeout),
        cancel,
        found: AtomicUsize::new(0),
        searched: AtomicUsize::new(0),
        truncated: AtomicBool::new(false),
        results: Mutex::new(Vec::new()),
    };

    let mut walker = walker(&root, &options)?;
    walker.max_filesize(Some(MAX_FILE_SIZE));
    walker.build_parallel().run(|| {
        let shared = &shared;
        let root = &root;
        let include = &include;
        let mut searcher = SearcherBuilder::new()
            .line_terminator(LineTerminator::crlf())
            .line_number(true)
            .binary_detection(BinaryDetection::quit(0))
            .build();
        Box::new(move |result| {
            if shared.should_stop() {
                return WalkState::Quit;
            }
            let Ok(entry) = result else {
                return WalkState::Continue;
            };
            if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                return WalkState::Continue;
            }
            let Some(relative) = relative_slash(root, entry.path()) else {
                return WalkState::Continue;
            };
            if let Some(include) = include
                && !include
                    .matched_path_or_any_parents(Path::new(&relative), false)
                    .is_ignore()
            {
                return WalkState::Continue;
            }
            shared.searched.fetch_add(1, Ordering::Relaxed);
            let mut sink = FileSink {
                shared,
                matches: Vec::new(),
            };
            let _ = searcher.search_path(&shared.matcher, entry.path(), &mut sink);
            if !sink.matches.is_empty() {
                shared
                    .results
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(FileMatches {
                        path: relative,
                        matches: sink.matches,
                    });
            }
            if shared.should_stop() {
                WalkState::Quit
            } else {
                WalkState::Continue
            }
        })
    });

    if shared.cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    let mut files = shared
        .results
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ContentSearchOutput {
        files,
        truncated: shared.truncated.load(Ordering::Relaxed),
        searched_files: shared.searched.load(Ordering::Relaxed),
    })
}

/// The matcher of `pattern` with the query's case and word options.
pub(super) fn matcher(
    options: &ContentOptions,
    pattern: &str,
    literal: bool,
) -> Result<RegexMatcher, String> {
    RegexMatcherBuilder::new()
        .case_insensitive(!options.case_sensitive)
        .word(options.whole_word)
        .fixed_strings(literal)
        // `$` also matches before `\r\n`; a match never holds either byte.
        .multi_line(true)
        .crlf(true)
        .build(pattern)
        .map_err(|error| invalid_pattern_error(&error.to_string(), pattern))
}

/// Walks what the options do not exclude. `include` is the caller's to check.
pub(super) fn walker(root: &Path, options: &ContentOptions) -> Result<WalkBuilder, String> {
    let exclude = globs(root, &options.exclude)?;
    let mut walker = walk_builder(root);
    if options.include_ignored {
        walker
            .ignore(false)
            .git_ignore(false)
            .git_global(false)
            .git_exclude(false)
            .parents(false);
    }
    walker.threads(
        std::thread::available_parallelism()
            .map_or(2, usize::from)
            .clamp(1, 4),
    );
    let root = root.to_path_buf();
    walker.filter_entry(move |entry| {
        if entry.file_name() == GIT_DIRECTORY {
            return false;
        }
        let Some(exclude) = &exclude else {
            return true;
        };
        let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
        match entry.path().strip_prefix(&root) {
            Ok(relative) if !relative.as_os_str().is_empty() => !exclude
                .matched_path_or_any_parents(relative, is_dir)
                .is_ignore(),
            _ => true,
        }
    });
    Ok(walker)
}

pub(super) fn globs(root: &Path, patterns: &[String]) -> Result<Option<Gitignore>, String> {
    let patterns: Vec<_> = patterns
        .iter()
        .map(|pattern| pattern.trim())
        .filter(|pattern| !pattern.is_empty())
        .collect();
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GitignoreBuilder::new(root);
    for pattern in patterns {
        builder
            .add_line(None, pattern)
            .map_err(|error| format!("Invalid glob '{pattern}': {error}"))?;
    }
    builder
        .build()
        .map(Some)
        .map_err(|error| format!("Invalid glob: {error}"))
}

/// Prefix of the structured error raised for an invalid search pattern. The
/// message is `INVALID_SEARCH_PATTERN:<1-based column or empty>:<description>`.
pub const INVALID_PATTERN_CODE: &str = "INVALID_SEARCH_PATTERN";

/// Condenses a regex engine diagnostic (a multi-line snippet with a caret) into
/// a short description and, when the caret points inside the user's query, the
/// 1-based column. The engine reports the pattern wrapped as `(?:<query>)`.
pub(super) fn invalid_pattern_error(raw: &str, query: &str) -> String {
    const WRAPPER: usize = 3;
    let lines: Vec<&str> = raw.lines().collect();
    let description = lines
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix("error: "))
        .unwrap_or_else(|| lines.first().copied().unwrap_or("Invalid pattern"))
        .trim();
    let mut chars = description.chars();
    let description = match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Invalid pattern".to_string(),
    };
    let column = lines
        .iter()
        .find(|line| line.trim_start().starts_with('^'))
        .and_then(|line| {
            let caret = line.len() - line.trim_start().len();
            let offset = caret.checked_sub(4 + WRAPPER)?;
            (offset < query.encode_utf16().count()).then_some(offset + 1)
        });
    let column = column.map(|column| column.to_string()).unwrap_or_default();
    format!("{INVALID_PATTERN_CODE}:{column}:{description}")
}

struct FileSink<'a> {
    shared: &'a Shared,
    matches: Vec<LineMatch>,
}

impl Sink for FileSink<'_> {
    type Error = std::io::Error;

    fn matched(&mut self, _: &Searcher, mat: &SinkMatch<'_>) -> Result<bool, Self::Error> {
        if self.shared.should_stop() {
            return Ok(false);
        }
        if self.shared.found.fetch_add(1, Ordering::Relaxed) >= self.shared.max_results {
            self.shared.truncated.store(true, Ordering::Relaxed);
            return Ok(false);
        }
        let line = String::from_utf8_lossy(mat.bytes());
        let line = line.trim_end_matches(['\n', '\r']);
        let (text, ranges) = preview(&self.shared.matcher, line, self.shared.preview);
        self.matches.push(LineMatch {
            line: mat.line_number().unwrap_or(0),
            text,
            ranges,
        });
        Ok(true)
    }
}

/// Windowed preview of `line` plus UTF-16 match ranges relative to the preview.
pub(super) fn preview(
    matcher: &RegexMatcher,
    line: &str,
    max_chars: usize,
) -> (String, Vec<(u32, u32)>) {
    let mut byte_ranges: Vec<(usize, usize)> = Vec::new();
    let _ = matcher.find_iter(line.as_bytes(), |found| {
        if found.end() > found.start() {
            byte_ranges.push((found.start(), found.end()));
        }
        byte_ranges.len() < MAX_RANGES_PER_LINE
    });
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let char_at = |byte: usize| chars.partition_point(|(offset, _)| *offset < byte);
    let (start, end) = if chars.len() > max_chars {
        let first = byte_ranges.first().map_or(0, |(start, _)| char_at(*start));
        let start = first
            .saturating_sub(max_chars / 4)
            .min(chars.len() - max_chars);
        (start, start + max_chars)
    } else {
        (0, chars.len())
    };
    let window = &chars[start..end];
    let text: String = window.iter().map(|(_, ch)| *ch).collect();
    let mut prefix = Vec::with_capacity(window.len() + 1);
    let mut offset = 0u32;
    for (_, ch) in window {
        prefix.push(offset);
        offset += ch.len_utf16() as u32;
    }
    prefix.push(offset);
    let ranges = byte_ranges
        .into_iter()
        .filter_map(|(from, to)| {
            let (from, to) = (char_at(from).max(start), char_at(to).min(end));
            (from < to).then(|| (prefix[from - start], prefix[to - start]))
        })
        .collect();
    (text, ranges)
}

#[cfg(test)]
#[path = "tests/content.rs"]
mod tests;
