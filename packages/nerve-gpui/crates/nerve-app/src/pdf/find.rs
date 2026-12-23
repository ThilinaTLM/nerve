//! Find in a PDF: matching one page's text with the code editor's search
//! options (`nerve_ui::search`), and the match list the view scans into.
//!
//! A page is searched as one string where line breaks read as spaces, and a
//! hyphen ending a line before a lowercase letter is dropped, so a phrase or
//! a hyphenated word that wraps still matches; after any other hyphen the
//! wrap adds no space.

use std::ops::Range;

use nerve_ui::search::MAX_MATCHES;
use regex::Regex;

use super::select::range_rects;
use super::text::{CharKind, PageText, Rect};

/// One match: characters `chars` of page `page`, with its highlight
/// rectangles (page points) so painting and scrolling to it don't need the
/// page's text.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub page: usize,
    pub chars: Range<usize>,
    pub rects: Vec<Rect>,
}

/// The page's text as find sees it, with each character's index in the page.
struct Searchable {
    text: String,
    /// (byte offset in `text`, character index in the page), one per character.
    map: Vec<(usize, usize)>,
}

fn searchable(page: &PageText) -> Searchable {
    let mut text = String::with_capacity(page.text.len());
    let mut map = Vec::with_capacity(page.chars.len());
    let chars: Vec<char> = page.text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let soft_wrap = c == '-'
            && page
                .chars
                .get(i + 1)
                .is_some_and(|n| n.kind == CharKind::Break)
            && i > 0
            && chars[i - 1].is_alphabetic()
            && chars.get(i + 2).is_some_and(|n| n.is_lowercase());
        if soft_wrap {
            i += 2;
            continue;
        }
        // After a hyphen that stays, the wrap adds no space ("Java-Script").
        if page.chars[i].kind == CharKind::Break && i > 0 && chars[i - 1] == '-' {
            i += 1;
            continue;
        }
        map.push((text.len(), i));
        text.push(if page.chars[i].kind == CharKind::Break {
            ' '
        } else {
            c
        });
        i += 1;
    }
    Searchable { text, map }
}

/// The matches of `re` on `page` (page index `index`), at most `limit`.
pub fn page_matches(index: usize, page: &PageText, re: &Regex, limit: usize) -> Vec<Match> {
    if page.is_empty() || limit == 0 {
        return Vec::new();
    }
    let s = searchable(page);
    let char_at = |byte: usize| s.map.partition_point(|(b, _)| *b < byte);
    re.find_iter(&s.text)
        .filter(|m| !m.is_empty())
        .take(limit)
        .map(|m| {
            let first = s.map[char_at(m.start())].1;
            let last = s.map[char_at(m.end()) - 1].1;
            let chars = first..last + 1;
            Match {
                page: index,
                rects: range_rects(page, chars.clone()),
                chars,
            }
        })
        .collect()
}

/// The index of the match to show first, stepping `forward` from `current`
/// (wrapping), or from page `from` when nothing is current.
pub fn step(
    matches: &[Match],
    current: Option<usize>,
    forward: bool,
    from: usize,
) -> Option<usize> {
    let n = matches.len();
    if n == 0 {
        return None;
    }
    Some(match current {
        Some(c) if forward => (c + 1) % n,
        Some(c) => (c + n - 1) % n,
        None if forward => {
            let at = matches.partition_point(|m| m.page < from);
            if at == n { 0 } else { at }
        }
        None => {
            let at = matches.partition_point(|m| m.page <= from);
            if at == 0 { n - 1 } else { at - 1 }
        }
    })
}

/// The find panel's count: empty without a query, the scan's progress
/// while it runs, then "3 of 27", "No results" or a capped count.
pub fn readout(
    has_query: bool,
    invalid: bool,
    matches: usize,
    current: Option<usize>,
    scanned: usize,
    pages: usize,
) -> String {
    let current = current.map_or(0, |c| c + 1);
    if !has_query {
        String::new()
    } else if invalid {
        "Invalid".into()
    } else if matches >= MAX_MATCHES {
        format!("{current} of {}+", MAX_MATCHES)
    } else if scanned < pages {
        if matches == 0 {
            format!("Page {}/{pages}", scanned + 1)
        } else {
            format!("{current} of {matches}+")
        }
    } else if matches == 0 {
        "No results".into()
    } else {
        format!("{current} of {matches}")
    }
}

#[cfg(test)]
#[path = "tests/find.rs"]
mod tests;
