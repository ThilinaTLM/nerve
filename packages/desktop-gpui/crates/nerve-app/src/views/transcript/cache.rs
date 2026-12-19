//! View-side state per row, keyed by [`RowKey`]: it follows the row, not its
//! list index, and is dropped with the row (or with the conversation).

use std::collections::HashMap;
use std::rc::Rc;

use super::activity::ActivitySlot;
use super::fold::FoldState;
use super::messages::MessageState;
use super::rows::Entrance;
use crate::markdown::MarkdownDoc;
use crate::transcript::Transcript;
use crate::transcript::fold::FoldedRows;
use crate::transcript::rows::{Row, RowKey};

/// What the view remembers about one row: the parsed Markdown now, later
/// expansion and the reveal pacer. Parts derived from the row are refreshed
/// when `version` no longer matches the row's.
pub struct RowState {
    /// The row version this state was last prepared for.
    pub version: u64,
    /// The row has been shown. Rows loaded with the conversation start
    /// entered; only rows created live play an entrance.
    pub entered: bool,
    /// The row's Markdown text, parsed once and updated as the row changes.
    markdown: Option<(u64, MarkdownDoc)>,
    /// Message rows: the streaming reveal, thinking parts, bubble skins.
    pub message: MessageState,
    /// The entrance of a row created live, while it plays.
    pub entrance: Option<Entrance>,
    /// The activity row's own view and its open/close transition.
    pub activity: ActivitySlot,
    /// Fold rows: summary, member states and the absorb animation.
    pub fold: FoldState,
}

impl RowState {
    /// The Markdown document for `text`, updated only when the row's
    /// `version` changed. An appended draft re-parses from the split; the
    /// stored event that replaces a draft keeps the key, so it updates the
    /// same document.
    pub fn markdown(&mut self, version: u64, text: &str, streaming: bool) -> &MarkdownDoc {
        match &mut self.markdown {
            Some((seen, doc)) => {
                if *seen != version {
                    doc.update(text, streaming);
                    *seen = version;
                }
            }
            slot => *slot = Some((version, MarkdownDoc::new(text, streaming))),
        }
        &self.markdown.as_ref().expect("set above").1
    }
}

#[derive(Default)]
pub struct RowCache {
    states: HashMap<RowKey, RowState>,
}

impl RowCache {
    /// Marks the rows of a freshly loaded conversation as entered. Rows
    /// that were already there (a reload, another branch of the same
    /// conversation) keep their state: parsed Markdown, open thoughts.
    pub fn load(&mut self, rows: &[Rc<Row>]) {
        let mut kept = std::mem::take(&mut self.states);
        self.states.extend(rows.iter().map(|row| {
            if let Some(state) = kept.remove(&row.key) {
                return (row.key.clone(), state);
            }
            (
                row.key.clone(),
                RowState {
                    version: row.version,
                    entered: true,
                    markdown: None,
                    message: MessageState::default(),
                    entrance: None,
                    activity: ActivitySlot::default(),
                    fold: FoldState::default(),
                },
            )
        }));
    }

    /// The state of the row with `key`, if it has been shown.
    pub fn get(&self, key: &RowKey) -> Option<&RowState> {
        self.states.get(key)
    }

    /// The row's state, brought up to the row's version.
    pub fn state(&mut self, row: &Row) -> &mut RowState {
        let state = self.states.entry(row.key.clone()).or_insert(RowState {
            version: row.version,
            entered: false,
            markdown: None,
            message: MessageState::default(),
            entrance: None,
            activity: ActivitySlot::default(),
            fold: FoldState::default(),
        });
        if state.version != row.version {
            state.version = row.version;
        }
        state
    }

    /// Drops the state of rows that left the transcript: neither a
    /// transcript row nor a shown row (a fold) any more.
    pub fn retain_rows(&mut self, transcript: &Transcript, folded: &FoldedRows) {
        self.states
            .retain(|key, _| transcript.index_of(key).is_some() || folded.index_of(key).is_some());
    }
}
