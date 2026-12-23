//! Read aloud in the transcript: what the player reads of this conversation,
//! the highlight of the sentence, and following it. A scroll by the user
//! stops following; it resumes once the sentence being read is back in the
//! middle of the view.

use std::ops::Range;
use std::time::Instant;

use gpui::{App, Context, Entity, ListOffset, Subscription, Window, px};
use nerve_ui::selection::Pos;

use super::TranscriptView;
use crate::read_aloud::follow::{Follower, follow_distance};
use crate::read_aloud::{self, Content, ReadingState, Source, SpeechPlayer};
use crate::transcript::rows::RowKey;

/// What the transcript shows of the player.
#[derive(Clone, Default, PartialEq)]
struct Shown {
    row: Option<(RowKey, ReadingState)>,
    /// The sentence being read, as source bytes of the row's text.
    point: Option<Range<usize>>,
    highlighted: bool,
}

impl Shown {
    fn of(player: &SpeechPlayer, conversation: &str) -> Self {
        let source = player.source().filter(
            |s| matches!(s, Source::Message { conversation_id, .. } if conversation_id == conversation),
        );
        let row = source.and_then(|source| match source {
            Source::Message { row, .. } => Some((row.clone(), player.state(source)?)),
            _ => None,
        });
        Self {
            row,
            point: source.and_then(|s| player.read_point(s)),
            highlighted: source.is_some_and(|s| player.highlight(s).is_some()),
        }
    }
}

pub struct ReadingView {
    player: Option<Entity<SpeechPlayer>>,
    shown: Shown,
    follower: Follower,
    _observe: Option<Subscription>,
}

impl ReadingView {
    pub fn new(conversation: &str, cx: &mut Context<TranscriptView>) -> Self {
        let player = read_aloud::player(cx);
        Self {
            shown: player
                .as_ref()
                .map(|p| Shown::of(p.read(cx), conversation))
                .unwrap_or_default(),
            follower: Follower::default(),
            _observe: player
                .as_ref()
                .map(|p| cx.observe(p, |this, player, cx| this.player_changed(&player, cx))),
            player,
        }
    }

    pub fn scrolled_away(&mut self) {
        self.follower.scrolled_away();
    }

    /// The app can read aloud (not so in the preview binaries).
    pub fn available(&self) -> bool {
        self.player.is_some()
    }

    pub fn is_reading(&self, row: &RowKey) -> bool {
        self.shown.row.as_ref().is_some_and(|(key, _)| key == row)
    }
}

impl TranscriptView {
    fn player_changed(&mut self, player: &Entity<SpeechPlayer>, cx: &mut Context<Self>) {
        let shown = Shown::of(player.read(cx), &self.conversation.read(cx).id);
        if shown == self.reading.shown {
            return;
        }
        let row = |shown: &Shown| shown.row.as_ref().map(|(row, _)| row.clone());
        if row(&shown) != row(&self.reading.shown) {
            self.reading.follower.follow();
        }
        self.reading.shown = shown;
        cx.notify();
    }

    /// Reads text of `row` aloud.
    pub(super) fn read_aloud(&self, row: RowKey, content: Content, cx: &mut App) {
        let conversation_id = self.conversation.read(cx).id.clone();
        if let Some(player) = &self.reading.player {
            let source = Source::Message {
                conversation_id,
                row,
            };
            player.update(cx, |player, cx| player.read(source, content, cx));
        }
    }

    /// Stops a reading in this conversation.
    pub(super) fn stop_reading(&self, cx: &mut App) {
        let id = self.conversation.read(cx).id.clone();
        if let Some(player) = &self.reading.player {
            player.update(cx, |player, cx| player.leave_conversation(&id, cx));
        }
    }

    /// Per frame: hands the sentence to the painted texts and scrolls to it.
    pub(super) fn prepare_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = &self.reading.shown;
        let row = shown
            .row
            .as_ref()
            .and_then(|(key, _)| self.folded.index_of(key));
        let (Some(row), Some(point)) = (row, shown.point.clone()) else {
            self.select.host.set_reading(None, false);
            return;
        };
        let range = Pos::new(row, 0, point.start)..Pos::new(row, 0, point.end);
        self.select.host.set_reading(Some(range), shown.highlighted);
        if self.list_state.is_scrollbar_dragging() {
            self.reading.scrolled_away();
        }
        if let Some((distance, more)) = self.reading.follower.step(Instant::now()) {
            self.list_state.scroll_by(px(distance));
            if more {
                window.request_animation_frame();
            }
        }
        if self.reading.follower.moved_to(&point) {
            // Where the sentence is, is known once this frame is painted.
            cx.on_next_frame(window, move |this, _, cx| this.follow_reading(row, cx));
        }
    }

    fn follow_reading(&mut self, row: usize, cx: &mut Context<Self>) {
        let viewport = self.list_state.viewport_bounds();
        let height = f32::from(viewport.size.height);
        let Some(bounds) = self.select.host.reading_bounds() else {
            // The row is too far away to be laid out: go there and look again.
            if self.reading.follower.following && self.list_state.bounds_for_item(row).is_none() {
                self.list_state.scroll_to(ListOffset {
                    item_ix: row,
                    offset_in_item: px(0.),
                });
                self.reading.follower.follow();
                cx.notify();
            }
            return;
        };
        let top = f32::from(bounds.top() - viewport.top());
        let bottom = f32::from(bounds.bottom() - viewport.top());
        let distance = follow_distance(height, top..bottom);
        let follower = &mut self.reading.follower;
        if !follower.following {
            follower.following = distance.is_none();
            return;
        }
        let Some(distance) = distance else { return };
        let above = -f32::from(self.list_state.scroll_px_offset_for_scrollbar().y);
        let max = f32::from(self.list_state.max_offset_for_scrollbar().y);
        let distance = distance.clamp(-above.max(0.), (max - above).max(0.));
        if distance.abs() < 1. {
            return;
        }
        let at_once = follower.scroll(distance, height, cx.reduce_motion());
        self.list_state.scroll_by(px(at_once));
        cx.notify();
    }
}
