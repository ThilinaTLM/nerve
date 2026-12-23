//! What tool cards and notices show, for copying. Their text is made while
//! they render (clipped, without escapes), so it is taken from what the last
//! frame painted, and kept for the selected cards that scroll out of view.

use std::collections::HashMap;
use std::ops::Range;

use nerve_ui::selection::{Host, SourceMap};

use super::copy::{Source, SourceKind};
use crate::transcript::rows::{RowKey, RowKind};
use crate::views::transcript::menu::{notice_content, tool_content};

/// Whether the row is drawn as a card.
pub fn is_card(kind: &RowKind) -> bool {
    !matches!(
        kind,
        RowKind::User { .. }
            | RowKind::Text { .. }
            | RowKind::ThinkingGroup { .. }
            | RowKind::Activity(_)
    )
}

struct CardText {
    slot: u32,
    text: String,
    map: SourceMap,
    shown: Range<usize>,
    tight: bool,
}

#[derive(Default)]
pub struct Cards {
    /// The cards built for the last frame, with the rank they had then.
    drawn: Vec<(usize, RowKey)>,
    /// The texts of selected cards, as last drawn.
    kept: HashMap<RowKey, Vec<CardText>>,
}

impl Cards {
    pub fn drew(&mut self, rank: usize, key: &RowKey) {
        self.drawn.push((rank, key.clone()));
    }

    /// Ends a frame: keeps the texts of the drawn cards that `selected`
    /// accepts, or forgets everything when nothing is selected.
    pub fn end_frame(&mut self, host: &Host, selected: Option<impl Fn(&RowKey) -> bool>) {
        let drawn = std::mem::take(&mut self.drawn);
        let Some(selected) = selected else {
            self.kept = HashMap::new();
            return;
        };
        for (rank, key) in drawn {
            if selected(&key) {
                self.kept.insert(key, painted(host, rank));
            }
        }
    }

    /// Adds the texts of the card `key`, now at `rank`, to `out`. A card that
    /// was never drawn (Shift+click after a jump) gives its whole content.
    pub fn sources(
        &self,
        host: &Host,
        rank: usize,
        key: &RowKey,
        kind: &RowKind,
        out: &mut Vec<Source>,
    ) {
        let fresh = self
            .drawn
            .iter()
            .find(|(_, k)| k == key)
            .map(|(rank, _)| painted(host, *rank));
        let Some(texts) = fresh.as_ref().or_else(|| self.kept.get(key)) else {
            let text = match kind {
                RowKind::Tool(tool) => Some(tool_content(tool)),
                RowKind::Compaction(n)
                | RowKind::RunStatus(n)
                | RowKind::Task(n)
                | RowKind::System(n) => notice_content(n),
                RowKind::ToolError(message) => Some(message.to_string()),
                _ => None,
            };
            out.extend(text.map(|text| Source {
                row: rank,
                slot: 0,
                text,
                kind: SourceKind::Plain,
                tight: false,
            }));
            return;
        };
        out.extend(texts.iter().map(|t| Source {
            row: rank,
            slot: t.slot,
            text: t.text.clone(),
            kind: SourceKind::Shown(t.map.clone(), t.shown.clone()),
            tight: t.tight,
        }));
    }
}

/// The texts the last frame painted for the row at `rank`, top to bottom.
fn painted(host: &Host, rank: usize) -> Vec<CardText> {
    let mut texts: Vec<CardText> = host
        .pieces()
        .iter()
        .filter(|p| p.row == rank)
        .map(|p| CardText {
            slot: p.slot,
            text: p.text.to_string(),
            map: p.map.clone(),
            shown: p.shown.clone(),
            tight: p.tight,
        })
        .collect();
    // Stable: the blocks of one Markdown text share its slot.
    texts.sort_by_key(|t| t.slot);
    texts
}
