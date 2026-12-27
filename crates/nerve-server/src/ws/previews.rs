//! Tool arguments while a model writes them: only the latest text of each call
//! is kept, sent at most every 50 ms, and never after what settles its turn.
//! Port of `tool-argument-delivery.ts`.

use std::collections::HashMap;
use std::time::Duration;

use indexmap::IndexMap;
use nerve_contracts::LiveDelta;
use tokio::time::Instant;

const INTERVAL: Duration = Duration::from_millis(50);
pub(super) const MAX_ITEMS: usize = 256;
pub(super) const MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    conversation: String,
    turn: String,
    content_index: u64,
    call: String,
}

pub struct Preview {
    pub conversation_id: String,
    pub delta: LiveDelta,
    bytes: usize,
}

/// Too much is waiting to be sent: the client has to read the stored state again.
#[derive(Debug, PartialEq, Eq)]
pub struct Overflow;

struct Turn {
    /// Empty while every turn is blocked.
    id: String,
    closed: bool,
}

#[derive(Default)]
pub struct Previews {
    pending: IndexMap<Key, Preview>,
    turns: HashMap<String, Turn>,
    bytes: usize,
    next_send: Option<Instant>,
}

impl Previews {
    /// Keeps `delta`, a `tool_call_arguments` delta, unless its turn is over.
    pub fn snapshot(&mut self, conversation: &str, delta: LiveDelta) -> Result<(), Overflow> {
        let LiveDelta::ToolCallArguments {
            turn_id,
            content_index,
            provider_call_id,
            name,
            partial_args_text,
        } = &delta
        else {
            return Ok(());
        };
        let turn = self.turns.get(conversation);
        if turn.is_some_and(|turn| turn.closed && (turn.id.is_empty() || turn.id == *turn_id)) {
            return Ok(());
        }
        let known = turn.is_some();
        if turn.is_none_or(|turn| turn.id != *turn_id) {
            self.drop_of(conversation);
            if !known && self.turns.len() >= MAX_ITEMS {
                return Err(Overflow);
            }
            let id = turn_id.clone();
            self.turns
                .insert(conversation.to_owned(), Turn { id, closed: false });
        }
        let key = Key {
            conversation: conversation.to_owned(),
            turn: turn_id.clone(),
            content_index: *content_index,
            call: provider_call_id.clone(),
        };
        let text = conversation.len()
            + turn_id.len()
            + provider_call_id.len()
            + name.as_str().len()
            + partial_args_text.len();
        let bytes = 512 + 2 * text;
        let preview = Preview {
            conversation_id: conversation.to_owned(),
            delta,
            bytes,
        };
        if let Some(previous) = self.pending.insert(key, preview) {
            self.bytes -= previous.bytes;
        }
        self.bytes += bytes;
        if self.pending.len() > MAX_ITEMS || self.bytes > MAX_BYTES {
            return Err(Overflow);
        }
        Ok(())
    }

    /// When [`Self::due`] has something.
    pub fn deadline(&self) -> Option<Instant> {
        if self.pending.is_empty() {
            return None;
        }
        Some(self.next_send.unwrap_or_else(Instant::now))
    }

    /// Everything waiting, and starts the next interval.
    pub fn due(&mut self) -> Vec<Preview> {
        self.next_send = Some(Instant::now() + INTERVAL);
        self.bytes = 0;
        self.pending.drain(..).map(|(_, preview)| preview).collect()
    }

    fn take_of(&mut self, conversation: &str) -> Vec<Preview> {
        let mut taken = Vec::new();
        let mut kept = IndexMap::new();
        for (key, preview) in self.pending.drain(..) {
            if key.conversation == conversation {
                self.bytes -= preview.bytes;
                taken.push(preview);
            } else {
                kept.insert(key, preview);
            }
        }
        self.pending = kept;
        taken
    }

    fn drop_of(&mut self, conversation: &str) {
        self.take_of(conversation);
    }

    /// The answer of `turn` is stored: returns what must reach the client before
    /// it, and nothing more of that turn follows.
    pub fn answered(
        &mut self,
        conversation: &str,
        turn: Option<&str>,
        active: bool,
    ) -> Vec<Preview> {
        let room = self.turns.len() < MAX_ITEMS;
        match (self.turns.get_mut(conversation), turn) {
            (Some(known), Some(turn)) if known.id == turn => known.closed = true,
            (_, Some(turn)) if active && room => {
                let id = turn.to_owned();
                self.turns
                    .insert(conversation.to_owned(), Turn { id, closed: true });
            }
            _ => {}
        }
        self.take_of(conversation)
    }

    /// Drops what waits. `close` blocks every turn until a start or retry opens one.
    pub fn invalidate(&mut self, conversation: &str, close: bool, active: bool) {
        self.drop_of(conversation);
        if !active {
            self.turns.remove(conversation);
            return;
        }
        let room = self.turns.len() < MAX_ITEMS;
        match self.turns.get_mut(conversation) {
            Some(turn) => {
                turn.closed = close;
                if close {
                    turn.id.clear();
                }
            }
            None if close && room => {
                let turn = Turn {
                    id: String::new(),
                    closed: true,
                };
                self.turns.insert(conversation.to_owned(), turn);
            }
            None => {}
        }
    }
}

#[cfg(test)]
#[path = "tests/previews.rs"]
mod tests;
