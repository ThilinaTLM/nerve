//! View-side state per row, keyed by [`RowKey`]: it follows the row, not its
//! list index, and is dropped with the row (or with the conversation).

use std::collections::HashMap;
use std::rc::Rc;

use crate::transcript::Transcript;
use crate::transcript::rows::{Row, RowKey};

/// What the view remembers about one row. Later work packages add the parsed
/// `MarkdownDoc`, highlights, expansion and the reveal pacer here; they are
/// rebuilt when `version` no longer matches the row's.
#[allow(
    dead_code,
    reason = "fields are read by the row renderers of later work packages"
)]
pub struct RowState {
    /// The row version this state was last prepared for.
    pub version: u64,
    /// The row has been shown. Rows loaded with the conversation start
    /// entered; only rows created live play an entrance.
    pub entered: bool,
}

#[derive(Default)]
pub struct RowCache {
    states: HashMap<RowKey, RowState>,
}

impl RowCache {
    /// Marks the rows of a freshly loaded conversation as entered.
    pub fn load(&mut self, rows: &[Rc<Row>]) {
        self.states.clear();
        self.states.extend(rows.iter().map(|row| {
            (
                row.key.clone(),
                RowState {
                    version: row.version,
                    entered: true,
                },
            )
        }));
    }

    /// The row's state, brought up to the row's version.
    pub fn state(&mut self, row: &Row) -> &mut RowState {
        let state = self.states.entry(row.key.clone()).or_insert(RowState {
            version: row.version,
            entered: false,
        });
        if state.version != row.version {
            state.version = row.version;
        }
        state
    }

    /// Drops the state of rows that left the transcript.
    pub fn retain_rows(&mut self, transcript: &Transcript) {
        self.states
            .retain(|key, _| transcript.index_of(key).is_some());
    }
}
