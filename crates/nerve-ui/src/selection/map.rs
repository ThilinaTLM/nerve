//! Maps between a text as rendered and the source it came from.
//!
//! Rendered Markdown drops marks (`**`, `[`, `](url)`, fences) and replaces
//! escapes and entities, so a position in the rendered text and a position in
//! the source differ. A map is a list of runs, in order. In a *linear* run
//! (the rendered and the source text have the same length) offsets map one to
//! one. In an *atomic* run (an entity, a soft break, padding) they map to the
//! run's edges.

use std::ops::Range;
use std::sync::Arc;

/// Which way an offset that falls between runs snaps when it goes from the
/// source to the rendered text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bias {
    /// Forward: the start of a selection.
    Start,
    /// Backward: the end of a selection.
    End,
}

/// A rendered stretch and the source stretch it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: Range<usize>,
    pub source: Range<usize>,
}

impl Run {
    fn linear(&self) -> bool {
        self.text.len() == self.source.len()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceMap {
    runs: Arc<[Run]>,
}

impl SourceMap {
    /// Text that is its source, starting at `base` in the source.
    pub fn identity(len: usize, base: usize) -> Self {
        Self::from_runs(vec![Run {
            text: 0..len,
            source: base..base + len,
        }])
    }

    pub fn from_runs(runs: Vec<Run>) -> Self {
        Self { runs: runs.into() }
    }

    pub fn builder() -> SourceMapBuilder {
        SourceMapBuilder::default()
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// The source range the whole text covers, without the marks around it.
    pub fn extent(&self) -> Option<Range<usize>> {
        let first = self.runs.first()?;
        let last = self.runs.last()?;
        Some(first.source.start..last.source.end)
    }

    fn text_len(&self) -> usize {
        self.runs.last().map_or(0, |r| r.text.end)
    }

    /// The source offset of a rendered offset. At the boundary of two runs it
    /// is the start of the later one.
    pub fn to_source(&self, text: usize) -> usize {
        for run in self.runs.iter() {
            if text >= run.text.end {
                continue;
            }
            if text <= run.text.start {
                return run.source.start;
            }
            if run.linear() {
                return run.source.start + (text - run.text.start);
            }
            let middle = run.text.start + run.text.len() / 2;
            return if text <= middle {
                run.source.start
            } else {
                run.source.end
            };
        }
        self.runs.last().map_or(0, |r| r.source.end)
    }

    /// The rendered offset of a source offset. Inside marks it snaps in the
    /// direction of `bias`, so a selection that starts in `**` starts at the
    /// first character after it.
    pub fn to_text(&self, source: usize, bias: Bias) -> usize {
        match bias {
            Bias::Start => {
                for run in self.runs.iter() {
                    if source <= run.source.start {
                        return run.text.start;
                    }
                    if source < run.source.end {
                        return if run.linear() {
                            run.text.start + (source - run.source.start)
                        } else {
                            run.text.end
                        };
                    }
                }
                self.text_len()
            }
            Bias::End => {
                let mut out = 0;
                for run in self.runs.iter() {
                    if source < run.source.start {
                        break;
                    }
                    out = if source >= run.source.end {
                        run.text.end
                    } else if run.linear() {
                        run.text.start + (source - run.source.start)
                    } else {
                        run.text.start
                    };
                }
                out
            }
        }
    }

    /// The rendered range a source range covers.
    pub fn text_range(&self, source: Range<usize>) -> Range<usize> {
        let start = self.to_text(source.start, Bias::Start);
        let end = self.to_text(source.end, Bias::End);
        start..end.max(start)
    }

    /// The map after `len` bytes of text with no source of their own (padding)
    /// are inserted at rendered offset `at`. A linear run that `at` falls in
    /// splits; an atomic run stays whole and the padding goes before it.
    pub fn insert(&self, at: usize, len: usize) -> Self {
        let mut runs: Vec<Run> = Vec::with_capacity(self.runs.len() + 2);
        let mut inserted = false;
        let pad = |source: usize| Run {
            text: at..at + len,
            source: source..source,
        };
        for run in self.runs.iter() {
            if inserted {
                runs.push(shifted(run, len));
            } else if run.text.start >= at {
                runs.push(pad(run.source.start));
                runs.push(shifted(run, len));
                inserted = true;
            } else if run.text.end > at && run.linear() {
                let cut = run.source.start + (at - run.text.start);
                runs.push(Run {
                    text: run.text.start..at,
                    source: run.source.start..cut,
                });
                runs.push(pad(cut));
                runs.push(Run {
                    text: at + len..run.text.end + len,
                    source: cut..run.source.end,
                });
                inserted = true;
            } else if run.text.end > at {
                runs.push(pad(run.source.start));
                runs.push(shifted(run, len));
                inserted = true;
            } else {
                runs.push(run.clone());
            }
        }
        if !inserted {
            let end = self.runs.last().map_or(0, |r| r.source.end);
            runs.push(pad(end));
        }
        Self::from_runs(runs)
    }

    /// How many source bytes the rendered range `text` came from.
    pub fn source_len(&self, text: &Range<usize>) -> usize {
        self.replace(text.clone(), 1)
            .runs
            .iter()
            .find(|run| run.text.start == text.start)
            .map_or(0, |run| run.source.len())
    }

    /// The map after the rendered range `at` is replaced by `len` bytes that
    /// stand for its source as one piece (a chip).
    pub fn replace(&self, at: Range<usize>, len: usize) -> Self {
        let mut before = Vec::with_capacity(self.runs.len() + 1);
        let mut after = Vec::new();
        let mut source: Option<Range<usize>> = None;
        for run in self.runs.iter() {
            if run.text.end <= at.start {
                before.push(run.clone());
                continue;
            }
            if run.text.start >= at.end {
                after.push(Run {
                    text: run.text.start - at.len() + len..run.text.end - at.len() + len,
                    source: run.source.clone(),
                });
                continue;
            }
            let mut covered = run.source.clone();
            if run.linear() && run.text.start < at.start {
                covered.start += at.start - run.text.start;
                before.push(Run {
                    text: run.text.start..at.start,
                    source: run.source.start..covered.start,
                });
            }
            if run.linear() && run.text.end > at.end {
                covered.end -= run.text.end - at.end;
                after.push(Run {
                    text: at.start + len..run.text.end - at.len() + len,
                    source: covered.end..run.source.end,
                });
            }
            source = Some(source.map_or(covered.clone(), |s| s.start..covered.end));
        }
        if let Some(source) = source {
            before.push(Run {
                text: at.start..at.start + len,
                source,
            });
        }
        before.extend(after);
        Self::from_runs(before)
    }

    /// Keeps the first `len` rendered bytes.
    pub fn truncated(&self, len: usize) -> Self {
        let mut runs = Vec::with_capacity(self.runs.len());
        for run in self.runs.iter() {
            if run.text.start >= len && !runs.is_empty() {
                break;
            }
            if run.text.end <= len {
                runs.push(run.clone());
            } else if run.linear() {
                runs.push(Run {
                    text: run.text.start..len,
                    source: run.source.start..run.source.start + (len - run.text.start),
                });
            } else {
                runs.push(Run {
                    text: run.text.start..len,
                    source: run.source.clone(),
                });
            }
        }
        Self::from_runs(runs)
    }
}

fn shifted(run: &Run, by: usize) -> Run {
    Run {
        text: run.text.start + by..run.text.end + by,
        source: run.source.clone(),
    }
}

/// Builds a map as rendered text is appended.
#[derive(Debug, Default)]
pub struct SourceMapBuilder {
    runs: Vec<Run>,
    len: usize,
}

impl SourceMapBuilder {
    /// `len` rendered bytes that came from `source`.
    pub fn push(&mut self, len: usize, source: Range<usize>) {
        if len > 0 {
            self.runs.push(Run {
                text: self.len..self.len + len,
                source,
            });
            self.len += len;
        }
    }

    /// `len` rendered bytes with no source of their own, placed where the
    /// source stands.
    pub fn push_synthetic(&mut self, len: usize) {
        let at = self.runs.last().map_or(0, |r| r.source.end);
        self.push(len, at..at);
    }

    pub fn finish(self) -> SourceMap {
        SourceMap::from_runs(self.runs)
    }
}

#[cfg(test)]
#[path = "tests/map.rs"]
mod tests;
