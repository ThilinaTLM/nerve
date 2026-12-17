//! The transcript of the open conversation: gpui's `list` over the model's
//! rows, following the tail. The model reports row changes; the view applies
//! exactly those to the `ListState` and keeps per-row state in a `RowCache`.

mod activity;
mod cache;
mod latest;
mod messages;
mod notices;
mod rows;
mod scroll;
mod tools;

pub use latest::{JumpToLatest, LatestLink};
pub use messages::install_message_host;

use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, FollowMode, Global,
    InteractiveElement, IntoElement, KeyDownEvent, ListAlignment, ListState, MouseDownEvent,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Task, Window,
    div, linear_color_stop, linear_gradient, list, prelude::FluentBuilder, px,
};
use nerve_ui::prelude::*;

use crate::dev::frame_stats;
use crate::store::Thread;
use crate::transcript::RowChange;
use crate::transcript::rows::RowKey;

use cache::RowCache;
use scroll::{EDGE_FADE_HEIGHT, RememberedScroll, ScrollController, ScrollKey};

/// How far beyond the viewport rows are laid out, as in Zed.
const OVERDRAW: gpui::Pixels = px(2048.);

/// Conversations whose list state (measured heights, scroll position) is
/// kept after their view closes.
const LIST_STATES_KEPT: usize = 12;

/// The list state of a closed view, to be picked up again by the next view of
/// the same conversation.
struct SavedList {
    conversation_id: String,
    state: ListState,
    /// The rows the list held, to keep the heights of those still there.
    keys: Vec<RowKey>,
    len: usize,
}

/// Least recently used last.
#[derive(Default)]
struct SavedLists(Vec<SavedList>);

impl Global for SavedLists {}

impl SavedLists {
    fn take(&mut self, conversation_id: &str) -> Option<SavedList> {
        let ix = self
            .0
            .iter()
            .position(|s| s.conversation_id == conversation_id)?;
        Some(self.0.remove(ix))
    }

    fn put(&mut self, saved: SavedList) {
        self.take(&saved.conversation_id);
        self.0.push(saved);
        if self.0.len() > LIST_STATES_KEPT {
            self.0.remove(0);
        }
    }
}

pub struct TranscriptView {
    thread: Entity<Thread>,
    list_state: ListState,
    /// The transcript the list was last synced with.
    epoch: u64,
    /// Rows in the list.
    len: usize,
    /// The keys of the rows as of the last non-live change; live changes only
    /// touch the draft rows after them.
    keys: Vec<RowKey>,
    cache: RowCache,
    scroll: ScrollController,
    focus: FocusHandle,
    /// Whether "Jump to latest" is offered; the composer shows the button.
    latest: Entity<LatestLink>,
    latest_wake: Option<Task<()>>,
    /// Where the reader left this conversation, applied once rows arrive.
    pending_restore: Option<scroll::Remembered>,
    /// A frame is pending since a live change notified the view.
    frame_pending: bool,
    /// A live change arrived while a frame was pending.
    dirty_in_frame: bool,
    _observe: Subscription,
    _release: Subscription,
    _jump: Subscription,
}

impl TranscriptView {
    pub fn new(thread: Entity<Thread>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let id = thread.read(cx).id.clone();
        let saved = cx.default_global::<SavedLists>().take(&id);
        let restored = saved.is_none();
        let (list_state, keys, len) = match saved {
            Some(saved) => (saved.state, saved.keys, saved.len),
            None => {
                let state = ListState::new(0, ListAlignment::Top, OVERDRAW);
                state.set_follow_mode(FollowMode::Tail);
                (state, Vec::new(), 0)
            }
        };
        // A saved list state keeps its own position; otherwise the position
        // remembered for the conversation applies once its rows are in.
        let pending_restore = restored
            .then(|| cx.default_global::<RememberedScroll>().take(&id))
            .flatten();
        // The list calls this inside its own borrow: read after it returns.
        let this = cx.weak_entity();
        list_state.set_scroll_handler(move |_, _, cx| {
            let this = this.clone();
            cx.defer(move |cx| {
                this.update(cx, |this, cx| {
                    this.scroll.scrolled();
                    cx.notify();
                })
                .ok();
            });
        });
        let observe = cx.observe_in(&thread, window, |this, _, window, cx| this.sync(window, cx));
        let release = cx.on_release(|this, cx| {
            let id = this.thread.read(cx).id.clone();
            cx.default_global::<RememberedScroll>()
                .put(&id, this.scroll.remember());
            let thread = this.thread.read(cx);
            let saved = SavedList {
                conversation_id: thread.id.clone(),
                state: this.list_state.clone(),
                keys: thread
                    .transcript
                    .rows()
                    .iter()
                    .map(|r| r.key.clone())
                    .collect(),
                len: this.len,
            };
            cx.default_global::<SavedLists>().put(saved);
        });
        let latest = cx.new(|_| LatestLink::default());
        let jump = cx.subscribe(&latest, |this, _, _: &JumpToLatest, cx| {
            this.scroll
                .jump_to_latest(cx.reduce_motion(), Instant::now());
            cx.notify();
        });
        let mut view = Self {
            thread,
            scroll: ScrollController::new(list_state.clone()),
            focus: cx.focus_handle(),
            latest,
            latest_wake: None,
            pending_restore,
            list_state,
            epoch: 0,
            len,
            keys,
            cache: RowCache::default(),
            frame_pending: false,
            dirty_in_frame: false,
            _observe: observe,
            _release: release,
            _jump: jump,
        };
        view.sync(window, cx);
        view
    }

    /// The "Jump to latest" state this view drives, for the composer.
    pub fn latest(&self) -> Entity<LatestLink> {
        self.latest.clone()
    }

    /// Publishes whether "Jump to latest" is offered. Deferred: the composer
    /// observes it and must not be notified in the middle of this render.
    fn publish_latest(&self, shown: bool, cx: &mut Context<Self>) {
        if self.latest.read(cx).shown() == shown {
            return;
        }
        let latest = self.latest.clone();
        cx.defer(move |cx| latest.update(cx, |latest, cx| latest.set_shown(shown, cx)));
    }

    /// Applies what changed in the model to the list.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (epoch, changes, live_only) = self.thread.update(cx, |thread, _| {
            let (changes, live_only) = thread.transcript.take_changes();
            (thread.transcript.epoch(), changes, live_only)
        });
        if epoch != self.epoch {
            self.reload(epoch, cx);
            cx.notify();
            return;
        }
        let removed = changes
            .iter()
            .any(|c| matches!(c, RowChange::Splice { range, .. } if !range.is_empty()));
        let mut last_updated = None;
        for change in &changes {
            match change {
                RowChange::Splice { range, count } => {
                    self.list_state.splice(range.clone(), *count);
                    self.len = self.len - range.len() + count;
                }
                RowChange::Updated(ix) if last_updated != Some(*ix) => {
                    self.list_state.remeasure_items(*ix..*ix + 1);
                    last_updated = Some(*ix);
                }
                RowChange::Updated(_) => {}
            }
        }
        if removed {
            let transcript = &self.thread.read(cx).transcript;
            self.cache.retain_rows(transcript);
        }
        if !live_only {
            self.keys = self
                .thread
                .read(cx)
                .transcript
                .rows()
                .iter()
                .map(|r| r.key.clone())
                .collect();
        }
        if changes.is_empty() || !live_only {
            cx.notify();
        } else {
            self.notify_once_per_frame(window, cx);
        }
    }

    /// The first live change of a frame notifies at once; the rest wait for
    /// the next frame and notify together.
    fn notify_once_per_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.frame_pending {
            self.dirty_in_frame = true;
            return;
        }
        self.frame_pending = true;
        cx.notify();
        cx.on_next_frame(window, |this, _, cx| {
            this.frame_pending = false;
            if std::mem::take(&mut this.dirty_in_frame) {
                cx.notify();
            }
        });
    }

    /// A different transcript was loaded: keep the heights of the leading
    /// rows that are still there, replace the rest.
    fn reload(&mut self, epoch: u64, cx: &mut Context<Self>) {
        let transcript = &self.thread.read(cx).transcript;
        let keys: Vec<RowKey> = transcript.rows().iter().map(|r| r.key.clone()).collect();
        let common = keys
            .iter()
            .zip(&self.keys)
            .take_while(|(a, b)| a == b)
            .count();
        self.list_state
            .splice(common..self.len, keys.len() - common);
        self.len = keys.len();
        self.keys = keys;
        self.cache.load(transcript.rows());
        self.epoch = epoch;
        if !self.keys.is_empty()
            && let Some(position) = self.pending_restore.take()
        {
            self.scroll.restore(position);
        }
    }

    fn render_row(&mut self, ix: usize, window: &mut Window, cx: &mut App) -> AnyElement {
        frame_stats::count_row_render();
        let Some(row) = self.thread.read(cx).transcript.row(ix) else {
            return div().into_any_element();
        };
        let ctx = rows::RowContext {
            settled: self.settled_handler(&row.key),
            cwd: self.thread.read(cx).working_directory.clone().into(),
            conversation_id: self.thread.read(cx).id.clone().into(),
        };
        let state = self.cache.state(&row);
        rows::render_row(&row, ix, state, &ctx, window, cx)
    }

    /// Remeasures the row with `key` once a height animation inside it comes
    /// to rest (`AnimatedSize::on_settled`), so the list's cached height is
    /// right. Looked up by key: the row's index may have moved meanwhile.
    fn settled_handler(&self, key: &RowKey) -> rows::Settled {
        let list = self.list_state.clone();
        let thread = self.thread.downgrade();
        let key = key.clone();
        std::rc::Rc::new(move |_, cx| {
            let Some(thread) = thread.upgrade() else {
                return;
            };
            if let Some(ix) = thread.read(cx).transcript.index_of(&key) {
                list.remeasure_items(ix..ix + 1);
            }
        })
    }
}

impl Render for TranscriptView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        frame_stats::count_transcript_render();
        // Set together with `loaded`, so this is the first render of the load.
        if let Some(timing) = self
            .thread
            .update(cx, |thread, _| thread.load_timing.take())
        {
            window.on_next_frame(move |_, _| timing.first_paint());
        }
        let (error, loaded) = {
            let thread = self.thread.read(cx);
            (thread.error.clone(), thread.loaded)
        };
        if error.is_some() || !loaded {
            self.publish_latest(false, cx);
        }
        if let Some(error) = error {
            return centered(
                Label::new(format!("Could not load the conversation: {error}"))
                    .color(Tone::Destructive),
            )
            .into_any_element();
        }
        if !loaded {
            return centered(Spinner::new().size(IconSize::Large)).into_any_element();
        }
        let now = Instant::now();
        let frame = self.scroll.frame(now, cx.reduce_motion());
        if frame.animating {
            window.request_animation_frame();
        }
        self.publish_latest(frame.show_latest, cx);
        if let Some(wake_in) = frame.wake_in
            && self.latest_wake.is_none()
        {
            self.latest_wake = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wake_in).await;
                this.update(cx, |this, cx| {
                    this.latest_wake = None;
                    cx.notify();
                })
                .ok();
            }));
        }
        let colors = cx.theme().colors.clone();
        let fade = |angle: f32, opacity: f32| {
            let from = colors.surface.editor.opacity(opacity);
            let to = colors.surface.editor.opacity(0.);
            linear_gradient(
                angle,
                linear_color_stop(from, 0.),
                linear_color_stop(to, 1.),
            )
        };
        div()
            .id("transcript")
            .role(Role::Log)
            .aria_label("Transcript")
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let keystroke = &event.keystroke;
                if keystroke.modifiers.platform
                    || keystroke.modifiers.control
                    || keystroke.modifiers.alt
                {
                    return;
                }
                if let Some(key) = ScrollKey::parse(&keystroke.key, keystroke.modifiers.shift) {
                    this.scroll.key(key);
                    // No stop_propagation: gpui then skips keystroke
                    // observers, and the scrollbar shows on keys through one.
                    cx.notify();
                }
            }))
            .child(
                list(
                    self.list_state.clone(),
                    cx.processor(|this, ix, window, cx| this.render_row(ix, window, cx)),
                )
                .size_full(),
            )
            .when(frame.top_fade > 0., |el| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(EDGE_FADE_HEIGHT)
                        .bg(fade(180., frame.top_fade)),
                )
            })
            .when(frame.bottom_fade > 0., |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(EDGE_FADE_HEIGHT)
                        .bg(fade(0., frame.bottom_fade)),
                )
            })
            .child(Scrollbar::new(
                "transcript-scrollbar",
                self.list_state.clone(),
            ))
            .into_any_element()
    }
}

impl Focusable for TranscriptView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn centered(child: impl IntoElement) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(child)
}
