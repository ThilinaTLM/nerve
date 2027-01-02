//! Every branch of a conversation, from `conversation.getTree`: the stored
//! events folded into cards, one per message of yours, per reply and per
//! compaction.
//! Pure data, unit-tested; [`crate::views::history`] draws it.

use std::collections::HashMap;

use gpui::SharedString;
use nerve_client::contracts::{EventTreeNode, EventTreeNodeType};

/// More of a message than a card shows.
const BRIEF_CHARS: usize = 1200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    /// A message of yours.
    Message,
    /// Everything the agent did up to your next message or a compaction, tool
    /// calls and notices included.
    Reply,
    /// Where the context above was replaced by a summary.
    Compaction,
}

/// A box of the graph.
#[derive(Clone, Debug)]
pub struct Card {
    pub kind: CardKind,
    /// The first event of the card.
    event: usize,
    /// The event `text` is from.
    written: usize,
    /// Your message as you wrote it, the last text of the reply, or the
    /// summary of a compaction.
    pub text: String,
    /// The start of the text, ready to draw.
    pub brief: SharedString,
    /// How many tool calls the agent made.
    pub tools: usize,
    pub created_at: String,
    pub parent: Option<usize>,
    /// The cards that follow this one, oldest first.
    pub children: Vec<usize>,
    /// The last event of a reply or a compaction: where "Continue from here"
    /// lands.
    end: Option<usize>,
    /// Cards from here down, this one included.
    pub size: usize,
    /// The newest event from here down: where the branch was left.
    latest: usize,
}

/// What follows the point a conversation was taken back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAside {
    /// Where the newest of it ends.
    pub restore: String,
    /// Your messages in it.
    pub messages: usize,
    /// How many branches start there.
    pub branches: usize,
    /// The first message of the newest branch, and its event.
    pub first: Option<(SharedString, String)>,
}

/// Events and cards are numbered in the order they were stored, so a number
/// stays valid when a newer tree arrives, and parents precede children.
#[derive(Debug, Default)]
pub struct Branches {
    ids: Vec<String>,
    index: HashMap<String, usize>,
    previous: Vec<Option<usize>>,
    /// Not a system event: something the user would miss.
    content: Vec<bool>,
    card_of: Vec<Option<usize>>,
    cards: Vec<Card>,
    /// Your first messages: several after the first one was edited.
    roots: Vec<usize>,
}

impl Branches {
    pub fn new(nodes: Vec<EventTreeNode>) -> Self {
        let mut this = Self::default();
        for (ix, node) in nodes.into_iter().enumerate() {
            let previous = (node.previous_event_id.as_ref())
                .and_then(|id| this.index.get(id))
                .copied();
            let mut card = previous.and_then(|p| this.card_of[p]);
            match node.type_ {
                EventTreeNodeType::UserMessage => {
                    card = Some(this.add(card, CardKind::Message, ix, node.text, node.created_at));
                }
                EventTreeNodeType::AssistantMessage => {
                    if let Some(at) = card {
                        let reply = if this.cards[at].kind != CardKind::Reply {
                            this.add(card, CardKind::Reply, ix, node.text, node.created_at)
                        } else {
                            let reply = &mut this.cards[at];
                            if !node.text.trim().is_empty() {
                                reply.brief = brief(&node.text);
                                reply.text = node.text;
                                reply.written = ix;
                            }
                            reply.created_at = node.created_at;
                            at
                        };
                        this.cards[reply].tools += node.tool_calls as usize;
                        this.cards[reply].end = Some(ix);
                        card = Some(reply);
                    }
                }
                EventTreeNodeType::ToolCallResponse => {
                    if let Some(card) = card {
                        this.cards[card].end = Some(ix);
                    }
                }
                EventTreeNodeType::Compaction => {
                    if card.is_some() {
                        let new =
                            this.add(card, CardKind::Compaction, ix, node.text, node.created_at);
                        this.cards[new].end = Some(ix);
                        card = Some(new);
                    }
                }
                EventTreeNodeType::SystemEvent => {}
            }
            if let Some(card) = card {
                this.cards[card].latest = ix;
            }
            this.content.push(!matches!(
                node.type_,
                EventTreeNodeType::SystemEvent | EventTreeNodeType::Compaction
            ));
            this.card_of.push(card);
            this.previous.push(previous);
            this.index.insert(node.id.clone(), ix);
            this.ids.push(node.id);
        }
        for ix in (0..this.cards.len()).rev() {
            let (size, latest) = (this.cards[ix].size, this.cards[ix].latest);
            if let Some(parent) = this.cards[ix].parent {
                let parent = &mut this.cards[parent];
                parent.size += size;
                parent.latest = parent.latest.max(latest);
            }
        }
        this
    }

    /// A new card below `parent`, or at the top.
    fn add(
        &mut self,
        parent: Option<usize>,
        kind: CardKind,
        event: usize,
        text: String,
        created_at: String,
    ) -> usize {
        let new = self.cards.len();
        match parent {
            Some(parent) => self.cards[parent].children.push(new),
            None => self.roots.push(new),
        }
        self.cards.push(Card {
            kind,
            event,
            written: event,
            brief: brief(&text),
            text,
            tools: 0,
            created_at,
            parent,
            children: Vec::new(),
            end: None,
            size: 1,
            latest: event,
        });
        new
    }

    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    pub fn roots(&self) -> &[usize] {
        &self.roots
    }

    pub fn contains(&self, event: &str) -> bool {
        self.index.contains_key(event)
    }

    pub fn last_event(&self) -> Option<&str> {
        self.ids.last().map(String::as_str)
    }

    /// The card an event belongs to; `None` before your first message.
    pub fn card_of(&self, event: &str) -> Option<usize> {
        self.card_of[*self.index.get(event)?]
    }

    /// The card that starts with this event.
    fn card_at(&self, event: &str) -> Option<usize> {
        self.card_of(event)
            .filter(|card| self.message_event(*card) == event)
    }

    pub fn message_event(&self, card: usize) -> &str {
        &self.ids[self.cards[card].event]
    }

    /// Where the conversation shows the card: its text, or your message when a
    /// reply has none.
    pub fn text_event(&self, card: usize) -> &str {
        let at = &self.cards[card];
        match at.parent {
            Some(parent) if at.kind == CardKind::Reply && at.brief.is_empty() => {
                self.message_event(parent)
            }
            _ => &self.ids[at.written],
        }
    }

    /// Your message before the card's own.
    fn message_above(&self, card: usize) -> Option<usize> {
        let mut above = self.cards[card].parent;
        while let Some(card) = above.filter(|card| self.cards[*card].kind != CardKind::Message) {
            above = self.cards[card].parent;
        }
        above
    }

    /// The event before the message, where an edit of it starts.
    pub fn before(&self, card: usize) -> Option<&str> {
        self.previous[self.cards[card].event].map(|ix| self.ids[ix].as_str())
    }

    /// The last message or tool result of a reply, or the compaction.
    pub fn end(&self, card: usize) -> Option<&str> {
        self.cards[card].end.map(|ix| self.ids[ix].as_str())
    }

    /// Where the user left the branch that goes through `card`.
    pub fn leaf(&self, card: usize) -> &str {
        &self.ids[self.cards[card].latest]
    }

    /// The cards from the first one down to `card`.
    pub fn path(&self, card: usize) -> Vec<usize> {
        let mut path = vec![card];
        while let Some(parent) = self.cards[path[path.len() - 1]].parent {
            path.push(parent);
        }
        path.reverse();
        path
    }

    /// The card and the others that start at the same point.
    pub fn siblings(&self, card: usize) -> &[usize] {
        match self.cards[card].parent {
            Some(parent) => &self.cards[parent].children,
            None => &self.roots,
        }
    }

    /// How many other branches start where this message does.
    pub fn others(&self, message_event: &str) -> usize {
        self.card_at(message_event)
            .map_or(0, |card| self.versions(card) - 1)
    }

    /// The messages and replies that continue the same one as `card`, itself
    /// included; a compaction between them does not count as either.
    fn versions(&self, card: usize) -> usize {
        let compaction = |card: usize| self.cards[card].kind == CardKind::Compaction;
        let mut start = card;
        while let Some(parent) = self.cards[start].parent.filter(|p| compaction(*p)) {
            start = parent;
        }
        let mut waiting = self.siblings(start).to_vec();
        let mut count = 0;
        while let Some(card) = waiting.pop() {
            if compaction(card) {
                waiting.extend(&self.cards[card].children);
            } else {
                count += 1;
            }
        }
        count
    }

    /// How many branches there are; an unbranched conversation is one.
    pub fn count(&self) -> usize {
        (self.cards.iter())
            .filter(|card| card.children.is_empty())
            .count()
            .max(1)
    }

    /// What was said after `head` on any branch.
    pub fn set_aside(&self, head: &str) -> Option<SetAside> {
        let head = *self.index.get(head)?;
        let mut after = vec![false; self.ids.len()];
        after[head] = true;
        let mut last = None;
        for ix in head + 1..self.ids.len() {
            after[ix] = self.previous[ix].is_some_and(|p| after[p]);
            if after[ix] && self.content[ix] {
                last = Some(ix);
            }
        }
        let last = last?;
        after[head] = false;
        let messages: Vec<usize> = (0..self.cards.len())
            .filter(|c| self.cards[*c].kind == CardKind::Message && after[self.cards[*c].event])
            .collect();
        let first: Vec<usize> = (messages.iter().copied())
            .filter(|c| {
                self.message_above(*c)
                    .is_none_or(|p| !after[self.cards[p].event])
            })
            .collect();
        // The end of the run it belongs to, with its closing system event.
        let restore = (last..self.ids.len())
            .rev()
            .find(|ix| after[*ix])
            .unwrap_or(last);
        let newest = (first.iter().copied()).max_by_key(|card| self.cards[*card].latest);
        Some(SetAside {
            restore: self.ids[restore].clone(),
            messages: messages.len(),
            branches: first.len().max(1),
            first: newest.map(|card| {
                (
                    self.cards[card].brief.clone(),
                    self.message_event(card).to_string(),
                )
            }),
        })
    }
}

/// The start of a message without its Markdown marks and blank lines.
fn brief(text: &str) -> SharedString {
    let mut out = String::new();
    for line in text.lines().map(str::trim) {
        let line = line.trim_start_matches('#').trim_start();
        if line.is_empty() || line.starts_with("```") {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line.replace("**", "").replace('`', ""));
        if out.len() >= BRIEF_CHARS {
            let end = out.floor_char_boundary(BRIEF_CHARS);
            out.truncate(end);
            out.push('…');
            break;
        }
    }
    out.into()
}

#[cfg(test)]
#[path = "tests/branches.rs"]
pub mod tests;
