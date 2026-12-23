//! Read aloud in a Markdown preview (the web's `DocumentReaderBar` and
//! `MarkdownPreviewPane`): the bar at the bottom end, the highlight and
//! following the sentence being read. A scroll by the user stops following
//! until "Back to reading".

use std::ops::Range;
use std::time::Duration;
use web_time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Context, Entity, IntoElement, ParentElement as _, Pixels, Point, SharedString,
    Subscription, Task, Window, point, px,
};
use nerve_ui::components::{
    FloatingLayer, FloatingNotice, FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup,
};
use nerve_ui::prelude::*;
use nerve_ui::selection::Pos;

use super::MarkdownFileView;
use crate::markdown::BlockBounds;
use crate::read_aloud::follow::{Follower, follow_distance, viewport_start_block};
use crate::read_aloud::{self, Content, Phase, ReadingState, Source, SpeechPlayer, Start};

const CHANGED_NOTICE: &str = "Stopped reading: the document changed.";
const NOTICE_SHOWN: Duration = Duration::from_secs(6);

/// What the preview shows of the player.
#[derive(Clone, Default, PartialEq)]
struct Shown {
    state: Option<ReadingState>,
    point: Option<Range<usize>>,
    highlighted: bool,
}

impl Shown {
    fn of(player: &SpeechPlayer, source: &Source) -> Self {
        Self {
            state: player.state(source),
            point: player.read_point(source),
            highlighted: player.highlight(source).is_some(),
        }
    }
}

pub struct Reader {
    player: Option<Entity<SpeechPlayer>>,
    source: Source,
    shown: Shown,
    follower: Follower,
    /// Where the last frame left the scroll offset: another one means that
    /// the user scrolled.
    offset: Option<Pixels>,
    /// The top-level blocks as last laid out.
    pub blocks: BlockBounds,
    /// Shows [`CHANGED_NOTICE`] while it runs.
    notice: Option<Task<()>>,
    _observe: Option<Subscription>,
}

impl Reader {
    pub fn new(cx: &mut Context<MarkdownFileView>) -> Self {
        let source = Source::Document(cx.entity_id());
        let player = read_aloud::player(cx);
        Self {
            shown: player
                .as_ref()
                .map(|p| Shown::of(p.read(cx), &source))
                .unwrap_or_default(),
            source,
            follower: Follower::default(),
            offset: None,
            blocks: BlockBounds::default(),
            notice: None,
            _observe: player
                .as_ref()
                .map(|p| cx.observe(p, |this, player, cx| this.player_changed(&player, cx))),
            player,
        }
    }

    /// Stops the reading of this document; returns whether there was one.
    pub fn stop(&self, cx: &mut App) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| p.update(cx, |p, cx| p.stop_reading(&self.source, cx)))
    }
}

impl MarkdownFileView {
    fn player_changed(&mut self, player: &Entity<SpeechPlayer>, cx: &mut Context<Self>) {
        let shown = Shown::of(player.read(cx), &self.reader.source);
        if shown == self.reader.shown {
            return;
        }
        if shown.state.is_some() && self.reader.shown.state.is_none() {
            self.reader.follower.follow();
        }
        self.reader.shown = shown;
        cx.notify();
    }

    /// The app can read aloud (not so in the preview binaries).
    pub fn can_read_aloud(&self) -> bool {
        self.reader.player.is_some()
    }

    fn read(&mut self, content: Content, cx: &mut Context<Self>) {
        self.reader.notice = None;
        self.reader.follower.follow();
        if let Some(player) = &self.reader.player {
            let source = self.reader.source.clone();
            player.update(cx, |player, cx| player.read(source, content, cx));
        }
        cx.notify();
    }

    fn read_from(&mut self, start: Start, cx: &mut Context<Self>) {
        let content = Content::Markdown {
            text: self.body.clone(),
            start,
        };
        self.read(content, cx);
    }

    /// Reads from the sentence at `position` (window coordinates), or from
    /// its block when that has no text (a diagram).
    pub fn read_from_position(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        // Blocks have margins between them: the first that ends below.
        let block = self
            .reader
            .blocks
            .borrow()
            .iter()
            .position(|b| b.bottom() >= position.y)
            .unwrap_or(0);
        let range = self.doc.blocks().nth(block).map(|b| b.range.clone());
        let start = self
            .select
            .host
            .hit(position)
            .map(|hit| hit.pos.at)
            .filter(|at| range.is_some_and(|r| (r.start..=r.end).contains(at)))
            .map_or(Start::Block(block), Start::Source);
        self.read_from(start, cx);
    }

    /// Whether there is selected text to read.
    pub fn has_selection(&self) -> bool {
        !self.select.is_empty()
    }

    pub fn read_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.select.selected_text(&self.body, &self.doc) {
            self.read(Content::Selection(text), cx);
        }
    }

    /// Where the visible page starts.
    fn start_block(&self) -> usize {
        let viewport = self.scroll.bounds();
        let blocks: Vec<Range<f32>> = self
            .reader
            .blocks
            .borrow()
            .iter()
            .map(|b| f32::from(b.top() - viewport.top())..f32::from(b.bottom() - viewport.top()))
            .collect();
        let top = -f32::from(self.scroll.offset().y);
        viewport_start_block(top, f32::from(viewport.size.height), &blocks)
    }

    /// The text is about to change: what is read is no longer what is shown.
    pub(super) fn stop_for_change(&mut self, cx: &mut Context<Self>) {
        if self.reader.stop(cx) {
            self.reader.notice = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(NOTICE_SHOWN).await;
                this.update(cx, |this, cx| {
                    this.reader.notice = None;
                    cx.notify();
                })
                .ok();
            }));
        }
    }

    /// Per frame: hands the sentence to the painted texts and scrolls to it.
    pub(super) fn prepare_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(point) = self.reader.shown.point.clone() else {
            self.select.host.set_reading(None, false);
            self.reader.offset = None;
            return;
        };
        let range = Pos::new(0, 0, point.start)..Pos::new(0, 0, point.end);
        self.select
            .host
            .set_reading(Some(range), self.reader.shown.highlighted);
        let offset = self.scroll.offset().y;
        // Layout may round the offset by less than a pixel.
        if self
            .reader
            .offset
            .is_some_and(|last| (last - offset).abs() > px(1.))
        {
            self.reader.follower.scrolled_away();
        }
        if let Some((distance, more)) = self.reader.follower.step(Instant::now()) {
            self.scroll_by(px(distance));
            if more {
                window.request_animation_frame();
            }
        }
        self.reader.offset = Some(self.scroll.offset().y);
        if self.reader.follower.moved_to(&point) {
            // Where the sentence is, is known once this frame is painted.
            cx.on_next_frame(window, |this, _, cx| this.follow_reading(cx));
        }
    }

    fn follow_reading(&mut self, cx: &mut Context<Self>) {
        if !self.reader.follower.following {
            return;
        }
        // A diagram has no text to find: its block stands for it.
        let bounds = self.select.host.reading_bounds().or_else(|| {
            let point = self.reader.shown.point.as_ref()?;
            let block = self
                .doc
                .blocks()
                .position(|b| b.range.contains(&point.start))?;
            self.reader.blocks.borrow().get(block).copied()
        });
        let Some(bounds) = bounds else { return };
        let viewport = self.scroll.bounds();
        let height = f32::from(viewport.size.height);
        let top = f32::from(bounds.top() - viewport.top());
        let bottom = f32::from(bounds.bottom() - viewport.top());
        let Some(distance) = follow_distance(height, top..bottom) else {
            return;
        };
        let above = -f32::from(self.scroll.offset().y);
        let max = f32::from(self.scroll.max_offset().y);
        let distance = distance.clamp(-above.max(0.), (max - above).max(0.));
        if distance.abs() < 1. {
            return;
        }
        let at_once = self
            .reader
            .follower
            .scroll(distance, height, cx.reduce_motion());
        self.scroll_by(px(at_once));
        self.reader.offset = Some(self.scroll.offset().y);
        cx.notify();
    }

    /// The reader bar and notice over the page. `group` is the pane's hover
    /// group: at rest the bar only shows while the pane is hovered.
    pub(super) fn reader_layer(
        &self,
        group: SharedString,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let shown = &self.reader.shown;
        let bar = match shown.state {
            Some(state) => Some(self.playing_bar(state, cx)),
            None if self.can_read_aloud() && !self.body.trim().is_empty() => {
                let read = cx.listener(|this, _, _, cx| {
                    this.read_from(Start::Block(this.start_block()), cx)
                });
                Some(
                    FloatingToolbar::new("reader", "Preview controls")
                        .reveal_on_hover(group)
                        .group(
                            FloatingToolbarGroup::new().child(
                                FloatingToolbarButton::new("reader-read", "Read aloud")
                                    .icon(IconName::Volume2)
                                    .on_click(read),
                            ),
                        ),
                )
            }
            None => None,
        };
        let notice = self.reader.notice.is_some().then(|| {
            FloatingNotice::new("reader-notice", CHANGED_NOTICE).on_dismiss(cx.listener(
                |this, _, _, cx| {
                    this.reader.notice = None;
                    cx.notify();
                },
            ))
        });
        (bar.is_some() || notice.is_some()).then(|| {
            FloatingLayer::new()
                .when_some(notice, |layer, notice| layer.bottom_start(notice))
                .when_some(bar, |layer, bar| layer.bottom_end(bar))
        })
    }

    fn playing_bar(&self, state: ReadingState, cx: &Context<Self>) -> FloatingToolbar {
        let skip = |id: &'static str, label: &'static str, icon: IconName, forward: bool| {
            FloatingToolbarButton::new(id, label)
                .icon(icon)
                .disabled(!state.can_skip)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.reader.follower.follow();
                    if let Some(player) = &this.reader.player {
                        player.update(cx, |player, cx| player.skip(forward, cx));
                    }
                }))
        };
        let (label, icon) = match (state.phase, state.paused) {
            (Phase::Preparing, _) => ("Preparing", IconName::Pause),
            (_, true) => ("Resume", IconName::Play),
            (_, false) => ("Pause", IconName::Pause),
        };
        let pause = FloatingToolbarButton::new("reader-pause", label)
            .icon(icon)
            .busy(state.phase == Phase::Preparing)
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(player) = &this.reader.player {
                    player.update(cx, |player, cx| player.set_paused(!state.paused, cx));
                }
            }));
        let stop = FloatingToolbarButton::new("reader-stop", "Stop")
            .icon(IconName::Square)
            .on_click(cx.listener(|this, _, _, cx| {
                this.reader.stop(cx);
            }));
        let away = self.reader.shown.point.is_some() && !self.reader.follower.following;
        FloatingToolbar::new("reader", "Read aloud")
            .when(away, |bar| {
                bar.group(
                    FloatingToolbarGroup::new().child(
                        FloatingToolbarButton::new(
                            "reader-back",
                            "Scroll back to the sentence being read",
                        )
                        .text("Back to reading")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.reader.follower.follow();
                            cx.notify();
                        })),
                    ),
                )
            })
            .group(
                FloatingToolbarGroup::new()
                    .child(skip(
                        "reader-previous",
                        "Previous paragraph",
                        IconName::SkipBack,
                        false,
                    ))
                    .child(pause)
                    .child(skip(
                        "reader-next",
                        "Next paragraph",
                        IconName::SkipForward,
                        true,
                    ))
                    .child(stop),
            )
    }
}
