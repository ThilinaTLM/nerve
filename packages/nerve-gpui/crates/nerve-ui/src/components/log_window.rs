//! The data behind a log view: a port of the web's `createLogWindow`
//! (`ui-kit/…/log-view/log-window.ts`) without its async loop, which lives
//! with the view (`nerve-app` `views/log_view`). Pure, so the paging rules
//! are unit-tested.
//!
//! Lines are kept in segments, one per page, each remembering the cursor
//! before its first line, so trimming whole segments always leaves a cursor
//! to page back from. Lines are deduplicated by key; a line seen again
//! replaces the old one (an unterminated last line that grew).

use std::collections::HashMap;

/// Lines per request.
pub const DEFAULT_PAGE_SIZE: usize = 500;
/// Upper bound of loaded lines.
pub const DEFAULT_MAX_LINES: usize = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogStream {
    Stdout,
    Stderr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

/// One output line. `key` is unique and stable while the source exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub key: String,
    pub text: String,
    pub ts: Option<String>,
    pub stream: Option<LogStream>,
    pub level: Option<LogLevel>,
}

impl LogLine {
    pub fn new(key: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            text: text.into(),
            ts: None,
            stream: None,
            level: None,
        }
    }

    /// The line is an error: written to stderr or logged at error level.
    pub fn is_error(&self) -> bool {
        self.stream == Some(LogStream::Stderr) || self.level == Some(LogLevel::Error)
    }
}

/// A page of consecutive lines, oldest first. Cursors are opaque to the
/// window: sequence numbers, byte offsets or provider tokens all fit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogPage {
    pub lines: Vec<LogLine>,
    /// Cursor for the lines before this page's first line; `None`: none.
    pub before: Option<String>,
    /// Cursor for the lines after this page's last line.
    pub after: String,
    /// Older output existed but was discarded.
    pub truncated: bool,
}

/// A page of `after`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogAfterPage {
    pub page: LogPage,
    /// More lines are already available after `after`; fetch them now.
    pub more: bool,
}

#[derive(Debug)]
struct Segment {
    id: u64,
    lines: Vec<LogLine>,
    before: Option<String>,
}

/// The loaded lines and the rules of paging through them.
#[derive(Debug)]
pub struct LogState {
    page_size: usize,
    max_lines: usize,
    segments: Vec<Segment>,
    /// Line key → id of the segment holding it.
    owners: HashMap<String, u64>,
    next_segment: u64,
    /// Where catching up resumes; `None` while not following.
    pub after_cursor: Option<String>,
    pub truncated: bool,
    /// The window holds the newest lines and keeps appending. Paging back
    /// past the cap gives up the newest lines and stops following until a
    /// reload.
    pub following: bool,
    pub loaded: bool,
    /// The reader scrolled away from the end: appends must not trim the
    /// lines being read.
    pub held: bool,
    /// Appends were skipped while held.
    pub held_back: bool,
}

impl LogState {
    pub fn new(page_size: usize, max_lines: usize) -> Self {
        assert!(
            page_size <= max_lines,
            "a log window's page size must not exceed its line cap"
        );
        Self {
            page_size,
            max_lines,
            segments: Vec::new(),
            owners: HashMap::new(),
            next_segment: 0,
            after_cursor: None,
            truncated: false,
            following: true,
            loaded: false,
            held: false,
            held_back: false,
        }
    }

    pub fn page_size(&self) -> usize {
        self.page_size
    }

    pub fn len(&self) -> usize {
        self.segments.iter().map(|s| s.lines.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The line at `ix`, oldest first. Walks the few segments.
    pub fn line(&self, mut ix: usize) -> Option<&LogLine> {
        for segment in &self.segments {
            if ix < segment.lines.len() {
                return segment.lines.get(ix);
            }
            ix -= segment.lines.len();
        }
        None
    }

    pub fn iter(&self) -> impl Iterator<Item = &LogLine> {
        self.segments.iter().flat_map(|s| s.lines.iter())
    }

    /// The cursor to page back from, when older lines can be loaded.
    pub fn earlier_cursor(&self) -> Option<&str> {
        self.segments.first()?.before.as_deref()
    }

    pub fn has_more_before(&self) -> bool {
        self.earlier_cursor().is_some()
    }

    /// Catching up now would trim lines the reader holds.
    pub fn must_hold_back(&self) -> bool {
        self.held && self.len() + self.page_size > self.max_lines
    }

    fn new_segment(&mut self, lines: Vec<LogLine>, before: Option<String>) -> Segment {
        let id = self.next_segment;
        self.next_segment += 1;
        Segment { id, lines, before }
    }

    /// Replaces lines already loaded; returns the new ones and whether
    /// anything changed.
    fn absorb(&mut self, lines: Vec<LogLine>) -> (Vec<LogLine>, bool) {
        let mut fresh = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut changed = false;
        for line in lines {
            if !seen.insert(line.key.clone()) {
                continue;
            }
            let Some(owner) = self.owners.get(&line.key).copied() else {
                fresh.push(line);
                changed = true;
                continue;
            };
            let Some(segment) = self.segments.iter_mut().find(|s| s.id == owner) else {
                continue;
            };
            if let Some(current) = segment.lines.iter_mut().rev().find(|l| l.key == line.key)
                && *current != line
            {
                *current = line;
                changed = true;
            }
        }
        (fresh, changed)
    }

    fn forget(&mut self, segment: &Segment) {
        for line in &segment.lines {
            if self.owners.get(&line.key) == Some(&segment.id) {
                self.owners.remove(&line.key);
            }
        }
    }

    /// Starts over with the newest page: following, and loaded.
    pub fn replace_all(&mut self, page: LogPage) {
        self.segments.clear();
        self.owners.clear();
        let (fresh, _) = self.absorb(page.lines);
        let segment = self.new_segment(Vec::new(), page.before);
        let id = segment.id;
        for line in &fresh {
            self.owners.insert(line.key.clone(), id);
        }
        self.segments.push(Segment {
            lines: fresh,
            ..segment
        });
        self.truncated = page.truncated;
        self.after_cursor = Some(page.after);
        self.following = true;
        self.loaded = true;
        self.held_back = false;
    }

    /// Adds newer lines; returns whether anything changed. Oldest segments
    /// are trimmed past the cap (they stay reachable by paging back).
    pub fn append(&mut self, page: LogAfterPage) -> bool {
        let LogAfterPage { page, .. } = page;
        let (fresh, changed) = self.absorb(page.lines);
        if !fresh.is_empty() {
            // Small catch-up pages join the newest segment so trimming
            // stays coarse but never coarser than one page.
            let join = self
                .segments
                .last()
                .is_some_and(|last| last.lines.len() + fresh.len() <= self.page_size);
            if !join {
                let segment = self.new_segment(Vec::new(), page.before);
                self.segments.push(segment);
            }
            let target = self.segments.last_mut().expect("a segment");
            let id = target.id;
            for line in &fresh {
                self.owners.insert(line.key.clone(), id);
            }
            target.lines.extend(fresh);
            while self.len() > self.max_lines && self.segments.len() > 1 {
                let oldest = self.segments.remove(0);
                self.forget(&oldest);
            }
        }
        if page.truncated {
            self.truncated = true;
        }
        changed
    }

    /// Adds older lines. Paging back past the cap gives up the newest lines:
    /// the window then no longer follows until it is reloaded.
    pub fn prepend(&mut self, page: LogPage) -> Prepended {
        let (fresh, _) = self.absorb(page.lines);
        let added = fresh.len();
        let segment = self.new_segment(fresh, page.before);
        for line in &segment.lines {
            self.owners.insert(line.key.clone(), segment.id);
        }
        self.segments.insert(0, segment);
        if page.truncated {
            self.truncated = true;
        }
        let mut stopped_following = false;
        if self.len() > self.max_lines {
            while self.len() > self.max_lines && self.segments.len() > 1 {
                let newest = self.segments.pop().expect("a segment");
                self.forget(&newest);
            }
            self.following = false;
            self.after_cursor = None;
            stopped_following = true;
        }
        Prepended {
            added,
            stopped_following,
        }
    }
}

/// What [`LogState::prepend`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prepended {
    /// Lines added before the old first line.
    pub added: usize,
    /// The newest lines were given up: not following any more.
    pub stopped_following: bool,
}

#[cfg(test)]
#[path = "tests/log_window.rs"]
mod tests;
