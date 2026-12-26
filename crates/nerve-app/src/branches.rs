//! Every branch of a conversation, from `conversation.getTree`: the stored
//! events folded into cards, one per message of yours with the reply it got.
//! Pure data, unit-tested; [`crate::views::history`] draws it.

use std::collections::HashMap;

use gpui::SharedString;
use nerve_client::contracts::{EventTreeNode, EventTreeNodeType};

/// More of a message than a card shows.
const BRIEF_CHARS: usize = 1200;

/// A message of yours and what the agent did with it. Everything up to your
/// next message belongs to it, tool calls and notices included.
#[derive(Clone, Debug)]
pub struct Card {
    /// Your message's event.
    event: usize,
    /// Your message as you wrote it.
    pub text: String,
    /// The start of your message and of the last reply, ready to draw.
    pub brief: SharedString,
    pub reply: Option<SharedString>,
    /// How many tool calls the agent made.
    pub tools: usize,
    pub created_at: String,
    pub parent: Option<usize>,
    /// Your messages that follow this one, oldest first.
    pub children: Vec<usize>,
    /// The last reply or tool result: where "Continue from here" lands.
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
                    let new = this.cards.len();
                    match card {
                        Some(parent) => this.cards[parent].children.push(new),
                        None => this.roots.push(new),
                    }
                    this.cards.push(Card {
                        event: ix,
                        brief: brief(&node.text),
                        text: node.text,
                        reply: None,
                        tools: 0,
                        created_at: node.created_at,
                        parent: card,
                        children: Vec::new(),
                        end: None,
                        size: 1,
                        latest: ix,
                    });
                    card = Some(new);
                }
                EventTreeNodeType::AssistantMessage => {
                    if let Some(card) = card.map(|c| &mut this.cards[c]) {
                        if !node.text.trim().is_empty() {
                            card.reply = Some(brief(&node.text));
                        }
                        card.tools += node.tool_calls as usize;
                        card.end = Some(ix);
                    }
                }
                EventTreeNodeType::ToolCallResponse => {
                    if let Some(card) = card {
                        this.cards[card].end = Some(ix);
                    }
                }
                EventTreeNodeType::SystemEvent | EventTreeNodeType::Compaction => {}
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

    /// The card whose message is this event.
    fn card_at(&self, event: &str) -> Option<usize> {
        self.card_of(event)
            .filter(|card| self.message_event(*card) == event)
    }

    pub fn message_event(&self, card: usize) -> &str {
        &self.ids[self.cards[card].event]
    }

    /// The event before the message, where an edit of it starts.
    pub fn before(&self, card: usize) -> Option<&str> {
        self.previous[self.cards[card].event].map(|ix| self.ids[ix].as_str())
    }

    /// The last reply or tool result of the card.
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
            .map_or(0, |card| self.siblings(card).len() - 1)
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
        let messages = self.cards.iter().filter(|c| after[c.event]).count();
        let first: Vec<usize> = (0..self.cards.len())
            .filter(|c| after[self.cards[*c].event])
            .filter(|c| {
                self.cards[*c]
                    .parent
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
            messages,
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
