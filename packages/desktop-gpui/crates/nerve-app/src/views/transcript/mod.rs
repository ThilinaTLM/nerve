//! The transcript of the open conversation: gpui's `list` over the model's
//! rows, following the tail. The model reports row changes; the view applies
//! exactly those to the `ListState` and keeps per-row state in a `RowCache`.

mod cache;
mod rows;

use gpui::{
    AnyElement, App, Context, Entity, FollowMode, Global, InteractiveElement, IntoElement,
    ListAlignment, ListState, ParentElement, Render, Role, StatefulInteractiveElement, Styled,
    Subscription, Window, div, list, px,
};
use nerve_ui::prelude::*;

use crate::dev::frame_stats;
use crate::store::Thread;
use crate::transcript::RowChange;
use crate::transcript::rows::RowKey;

use cache::RowCache;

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
    /// A frame is pending since a live change notified the view.
    frame_pending: bool,
    /// A live change arrived while a frame was pending.
    dirty_in_frame: bool,
    _observe: Subscription,
    _release: Subscription,
}

impl TranscriptView {
    pub fn new(thread: Entity<Thread>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let id = thread.read(cx).id.clone();
        let saved = cx.default_global::<SavedLists>().take(&id);
        let (list_state, keys, len) = match saved {
            Some(saved) => (saved.state, saved.keys, saved.len),
            None => {
                let state = ListState::new(0, ListAlignment::Top, OVERDRAW);
                state.set_follow_mode(FollowMode::Tail);
                (state, Vec::new(), 0)
            }
        };
        let observe = cx.observe_in(&thread, window, |this, _, window, cx| this.sync(window, cx));
        let release = cx.on_release(|this, cx| {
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
        let mut view = Self {
            thread,
            list_state,
            epoch: 0,
            len,
            keys,
            cache: RowCache::default(),
            frame_pending: false,
            dirty_in_frame: false,
            _observe: observe,
            _release: release,
        };
        view.sync(window, cx);
        view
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
    }

    fn render_row(&mut self, ix: usize, _window: &mut Window, cx: &mut App) -> AnyElement {
        frame_stats::count_row_render();
        let Some(row) = self.thread.read(cx).transcript.row(ix) else {
            return div().into_any_element();
        };
        let state = self.cache.state(&row);
        state.entered = true;
        rows::render_row(&row, ix, state, cx)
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
        let thread = self.thread.read(cx);
        if let Some(error) = &thread.error {
            return centered(
                Label::new(format!("Could not load the conversation: {error}"))
                    .color(Tone::Destructive),
            )
            .into_any_element();
        }
        if !thread.loaded {
            return centered(Spinner::new().size(IconSize::Large)).into_any_element();
        }
        div()
            .id("transcript")
            .role(Role::Log)
            .aria_label("Transcript")
            .size_full()
            .child(
                list(
                    self.list_state.clone(),
                    cx.processor(|this, ix, window, cx| this.render_row(ix, window, cx)),
                )
                .size_full(),
            )
            .into_any_element()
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
