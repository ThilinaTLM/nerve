//! The change from one page of the phone layout to another, while it is drawn.

use std::time::Duration;

use nerve_ui::motion::{ENTER, PAGE_SWAP, PAGE_TURN, STANDARD};
use web_time::Instant;

use super::nav::{Page, Root};
use crate::tabs::TabKey;

/// What the phone's screen shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// `None` is the page of the tab bar's entry `root`.
    pub page: Option<Page>,
    pub root: Root,
    pub depth: usize,
}

impl Shown {
    /// Two pages of one kind show the same views, so only one can be drawn.
    pub fn kind(&self) -> &'static str {
        match &self.page {
            None => "page-root",
            Some(Page::Project(_)) => "page-project",
            Some(Page::Work(..)) => "page-work",
            Some(Page::Tab(..)) => "page-tab",
            Some(Page::Settings) => "page-settings",
            Some(Page::Status) => "page-status",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnKind {
    /// The new page slides over the old one from the right.
    Forward,
    /// The old page slides off the new one.
    Back,
    /// The new page is beside the old one, in a row of tabs.
    Swap,
}

#[derive(Debug)]
pub struct Turn {
    pub kind: TurnKind,
    pub from: Shown,
    since: Option<Instant>,
}

impl Turn {
    pub fn new(from: Shown, to: &Shown) -> Option<Self> {
        let kind = match to.depth.cmp(&from.depth) {
            // The tab bar is only on the pages without a depth.
            _ if to.root != from.root => TurnKind::Swap,
            std::cmp::Ordering::Greater => TurnKind::Forward,
            std::cmp::Ordering::Less => TurnKind::Back,
            std::cmp::Ordering::Equal => match (&from.page, &to.page) {
                // A draft that was sent is the same page to the user.
                (Some(Page::Tab(_, TabKey::Draft(_))), Some(Page::Tab(..))) => return None,
                _ => TurnKind::Swap,
            },
        };
        Some(Self {
            kind,
            from,
            since: None,
        })
    }

    /// How far it is, from 0 to 1, or `None` once it is over. The first frame
    /// only starts the clock: it builds the new page, which can take longer
    /// than the others.
    pub fn step(&mut self, now: Instant) -> Option<(TurnKind, f32)> {
        let (time, easing): (Duration, _) = match self.kind {
            TurnKind::Swap => (PAGE_SWAP, STANDARD),
            _ => (PAGE_TURN, ENTER),
        };
        let since = match self.since {
            Some(since) => since,
            None => {
                self.since = Some(now);
                now
            }
        };
        let part = now.saturating_duration_since(since).as_secs_f32() / time.as_secs_f32();
        (part < 1.).then(|| (self.kind, easing.ease(part)))
    }
}

#[cfg(test)]
#[path = "tests/turn.rs"]
mod tests;
