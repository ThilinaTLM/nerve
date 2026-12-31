//! What a search found, ready to draw.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui::SharedString;
use nerve_client::contracts::{
    FilesystemProjectContentSearchResult, FilesystemProjectEntriesSearchResult,
    FilesystemProjectPathMatchKind,
};

use super::highlight::{byte_ranges, split_ranges};
use crate::files::paths::base_name;

/// How much of a line stays before its first match when the rest is cut.
const PREVIEW_LEAD: usize = 12;

/// The answer to a search, cheap to clone.
#[derive(Clone, Debug)]
pub enum Found {
    Text(Arc<Results>),
    Names(Arc<NameResults>),
}

impl Found {
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text(a), Self::Text(b)) => Arc::ptr_eq(a, b),
            (Self::Names(a), Self::Names(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Text(results) => results.files.is_empty(),
            Self::Names(results) => results.entries.is_empty(),
        }
    }

    pub fn truncated(&self) -> bool {
        match self {
            Self::Text(results) => results.truncated,
            Self::Names(results) => results.truncated,
        }
    }
}

impl From<FilesystemProjectContentSearchResult> for Found {
    fn from(result: FilesystemProjectContentSearchResult) -> Self {
        Self::Text(Arc::new(result.into()))
    }
}

impl From<FilesystemProjectEntriesSearchResult> for Found {
    fn from(result: FilesystemProjectEntriesSearchResult) -> Self {
        Self::Names(Arc::new(result.into()))
    }
}

/// A file or folder whose name or path matches.
#[derive(Clone, Debug, PartialEq)]
pub struct NameHit {
    pub path: Arc<str>,
    pub directory: bool,
    /// The matches in its name and in the path of its folder, in bytes.
    pub in_name: Vec<Range<usize>>,
    pub in_folder: Vec<Range<usize>>,
}

#[derive(Debug, Default)]
pub struct NameResults {
    pub entries: Vec<NameHit>,
    by_path: HashMap<Arc<str>, usize>,
    /// The result limit or the daemon's time limit was reached.
    pub truncated: bool,
    pub searched: u64,
}

impl NameResults {
    pub fn entry(&self, path: &str) -> Option<&NameHit> {
        self.entries.get(*self.by_path.get(path)?)
    }
}

impl From<FilesystemProjectEntriesSearchResult> for NameResults {
    fn from(result: FilesystemProjectEntriesSearchResult) -> Self {
        let entries: Vec<NameHit> = result
            .entries
            .into_iter()
            .map(|found| {
                let units = found
                    .ranges
                    .iter()
                    .map(|&(start, end)| (start as usize, end as usize));
                let matched = byte_ranges(&found.path, units);
                let name_at = found.path.len() - base_name(&found.path).len();
                let (in_folder, in_name) = split_ranges(&matched, name_at);
                NameHit {
                    directory: found.kind == FilesystemProjectPathMatchKind::Directory,
                    path: found.path.into(),
                    in_name,
                    in_folder,
                }
            })
            .collect();
        Self {
            by_path: entries
                .iter()
                .enumerate()
                .map(|(ix, entry)| (entry.path.clone(), ix))
                .collect(),
            entries,
            truncated: result.truncated,
            searched: result.searched_entries,
        }
    }
}

/// A matching line.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// 1-based.
    pub line: u32,
    /// The line without its indentation, cut to keep the match in view.
    pub text: SharedString,
    /// The matches in `text`, in bytes.
    pub ranges: Vec<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileHits {
    pub path: Arc<str>,
    pub hits: Vec<Hit>,
}

#[derive(Debug, Default)]
pub struct Results {
    pub files: Vec<FileHits>,
    by_path: HashMap<Arc<str>, usize>,
    /// Matching lines in all files.
    pub hits: usize,
    /// The result limit or the daemon's time limit was reached.
    pub truncated: bool,
    pub searched_files: u64,
}

impl Results {
    pub fn new(files: Vec<FileHits>, truncated: bool, searched_files: u64) -> Self {
        Self {
            by_path: files
                .iter()
                .enumerate()
                .map(|(ix, file)| (file.path.clone(), ix))
                .collect(),
            hits: files.iter().map(|file| file.hits.len()).sum(),
            files,
            truncated,
            searched_files,
        }
    }

    pub fn file(&self, path: &str) -> Option<&FileHits> {
        self.files.get(*self.by_path.get(path)?)
    }
}

impl From<FilesystemProjectContentSearchResult> for Results {
    fn from(result: FilesystemProjectContentSearchResult) -> Self {
        let files = result
            .files
            .into_iter()
            .map(|file| FileHits {
                path: file.path.into(),
                hits: file
                    .matches
                    .into_iter()
                    .map(|found| {
                        let ranges = found.ranges.iter().map(|(start, end)| {
                            let unit = |at: &i64| usize::try_from(*at).unwrap_or(0);
                            (unit(start), unit(end))
                        });
                        let (text, ranges) = preview(&found.text, ranges);
                        Hit {
                            line: u32::try_from(found.line).unwrap_or(u32::MAX),
                            text: text.into(),
                            ranges,
                        }
                    })
                    .collect(),
            })
            .collect();
        Self::new(files, result.truncated, result.searched_files)
    }
}

/// Drops the indentation and, when the first match is far into the line,
/// what comes before it, so that the match shows in a narrow panel. `utf16`
/// are the matches as the daemon counts them.
fn preview(
    text: &str,
    utf16: impl IntoIterator<Item = (usize, usize)>,
) -> (String, Vec<Range<usize>>) {
    let matches = byte_ranges(text, utf16);
    let mut cut = text.len() - text.trim_start().len();
    let mut prefix = "";
    if let Some(first) = matches.first().map(|r| r.start).filter(|at| *at > cut)
        && let Some((lead, _)) = text[cut..first].char_indices().nth_back(PREVIEW_LEAD - 1)
        && lead > 0
    {
        cut += lead;
        prefix = "…";
    }
    let shift = |at: usize| at.max(cut) - cut + prefix.len();
    let ranges = matches
        .iter()
        .map(|r| shift(r.start)..shift(r.end))
        .filter(|r| r.start < r.end)
        .collect();
    // A tab would take the width of several characters.
    let text = text[cut..].replace('\t', " ");
    (format!("{prefix}{text}"), ranges)
}

/// The patterns of a field: separated by commas or lines.
pub fn parse_globs(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|glob| !glob.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
#[path = "tests/results.rs"]
mod tests;
