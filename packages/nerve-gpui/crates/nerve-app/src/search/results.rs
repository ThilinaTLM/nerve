//! What a search in files found, ready to draw (the web's
//! `content-search-results.ts`).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui::SharedString;
use nerve_client::contracts::FilesystemProjectContentSearchResult;

use super::highlight::byte_ranges;

/// How much of a line stays before its first match when the rest is cut.
const PREVIEW_LEAD: usize = 12;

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
                            line: u32::try_from(found.line.get()).unwrap_or(u32::MAX),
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
