//! The transcript of the open conversation: gpui's `list` over the model's
//! rows, following the tail. The model reports row changes; the view applies
//! exactly those to the `ListState` and keeps per-row state in a `RowCache`.

mod activity;
pub mod answer;
mod cache;
mod fold;
mod latest;
mod menu;
mod messages;
mod notices;
mod reading;
mod rows;
mod scroll;
mod select;
pub(crate) mod tools;

pub(crate) use select::copy;

pub use latest::{JumpToLatest, LatestLink};
pub use menu::install_menu_host;
pub(crate) use menu::is_menu_key;
pub use messages::install_message_host;
pub use tools::ExtensionTools;
pub use tools::install_subagent_host;
pub use tools::{find_urls, terminal_line, thousands, visible_text};

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, FollowMode, Global,
    InteractiveElement, IntoElement, KeyDownEvent, ListAlignment, ListState, ParentElement, Render,
    Role, StatefulInteractiveElement, Styled, Subscription, Task, Window, div, linear_color_stop,
    linear_gradient, list, prelude::FluentBuilder, px,
};
use nerve_ui::components::Callout;
use nerve_ui::prelude::*;

use crate::branches::Branches;
use crate::conversation::{Conversation, TranscriptModel};
use crate::transcript::RowChange;
use crate::transcript::fold::FoldedRows;
use crate::transcript::rows::RowKey;
use crate::transcript::rows::RowKind;

use cache::RowCache;
use scroll::{EDGE_FADE_HEIGHT, RememberedScroll, ScrollController, ScrollKey};

/// How far beyond the viewport rows are laid out, as in Zed.
const OVERDRAW: gpui::Pixels = px(2048.);

/// Space after the last row (rows have no bottom padding; the web
/// transcript's `paddingEnd` is 18 px, a last reply's actions need more). The composer adds its top padding and
/// the header row's gap below it, so the last message clears the
/// suggestions and the activity island by the web's distance.
const LIST_PADDING_END: gpui::Rems = gpui::rems(1.375);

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
    conversation: Entity<Conversation>,
    transcript: Entity<TranscriptModel>,
    list_state: ListState,
    /// The branches the rows were last measured with.
    branches: Option<Rc<Branches>>,
    /// The transcript the list was last synced with.
    epoch: u64,
    /// Calls whose outcome is unknown and not dismissed, for the banner.
    unknown_outcomes: usize,
    /// Calls the reader dismissed the banner for. Kept only here, so the
    /// banner is back when the conversation is opened again.
    dismissed_outcomes: HashSet<RowKey>,
    /// Rows in the list.
    len: usize,
    /// The keys of the rows as of the last non-live change; live changes only
    /// touch the draft rows after them.
    keys: Vec<RowKey>,
    cache: RowCache,
    /// The transcript's rows with tool folds applied: what the list shows.
    folded: FoldedRows,
    /// Origin of the folding clock.
    clock: Instant,
    /// The timer that takes the next member into its fold.
    absorb_task: Option<(RowKey, i64, Task<()>)>,
    scroll: ScrollController,
    focus: FocusHandle,
    /// Whether "Jump to latest" is offered; the composer shows the button.
    latest: Entity<LatestLink>,
    latest_wake: Option<Task<()>>,
    /// This view, for handlers that run outside it (row remeasures).
    weak: gpui::WeakEntity<Self>,
    /// Where the reader left this conversation, applied once rows arrive.
    pending_restore: Option<scroll::Remembered>,
    _observe: [Subscription; 2],
    _release: Subscription,
    _jump: Subscription,
    /// The transcript menu (`menu.rs`) and the handler rows open it with.
    menu: menu::MenuState,
    open_menu: menu::OpenMenu,
    /// Text selection across rows (`select.rs`).
    select: select::SelectState,
    /// What is read aloud in this conversation (`reading.rs`).
    reading: reading::ReadingView,
}

impl TranscriptView {
    pub fn new(conversation: Entity<Conversation>, cx: &mut Context<Self>) -> Self {
        let id = conversation.read(cx).id.clone();
        let transcript = conversation.read(cx).transcript.clone();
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
                    this.reading.scrolled_away();
                    cx.notify();
                })
                .ok();
            });
        });
        let observe = [
            cx.observe(&transcript, |this, _, cx| this.sync(cx)),
            // Whether it is loaded, and what cards say about its sub-agents.
            cx.observe(&conversation, |this, _, cx| {
                this.sync_branches(cx);
                this.reveal_message(cx);
                cx.notify();
            }),
        ];
        let release = cx.on_release(|this, cx| {
            this.stop_reading(cx);
            let id = this.conversation.read(cx).id.clone();
            cx.default_global::<RememberedScroll>()
                .put(&id, this.scroll.remember());
            let saved = SavedList {
                conversation_id: id,
                state: this.list_state.clone(),
                keys: this.folded.keys(),
                len: this.len,
            };
            cx.default_global::<SavedLists>().put(saved);
        });
        let latest = cx.new(|_| LatestLink::default());
        let jump = cx.subscribe(&latest, |this, _, _: &JumpToLatest, cx| {
            this.reading.scrolled_away();
            this.scroll
                .jump_to_latest(cx.reduce_motion(), Instant::now());
            cx.notify();
        });
        let reading = reading::ReadingView::new(&conversation.read(cx).id.clone(), cx);
        let mut view = Self {
            branches: conversation.read(cx).branches.clone(),
            conversation,
            transcript,
            scroll: ScrollController::new(list_state.clone()),
            // A tab stop, so the keyboard reaches the scroll keys.
            focus: cx.focus_handle().tab_stop(true),
            latest,
            latest_wake: None,
            weak: cx.weak_entity(),
            pending_restore,
            list_state,
            epoch: 0,
            unknown_outcomes: 0,
            dismissed_outcomes: HashSet::new(),
            len,
            keys,
            cache: RowCache::default(),
            folded: FoldedRows::default(),
            clock: Instant::now(),
            absorb_task: None,
            _observe: observe,
            _release: release,
            _jump: jump,
            menu: menu::MenuState::new(cx),
            open_menu: menu::opener(cx.weak_entity()),
            select: select::SelectState::new(),
            reading,
        };
        view.sync(cx);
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

    fn count_unknown_outcomes(&mut self, cx: &mut Context<Self>) {
        let transcript = self.transcript.read(cx).transcript();
        let count = transcript
            .unknown_outcomes()
            .filter(|key| !self.dismissed_outcomes.contains(key))
            .count();
        if self.unknown_outcomes != count {
            self.unknown_outcomes = count;
            cx.notify();
        }
    }

    /// Hides the recovery banner until another call's outcome is unknown.
    fn dismiss_recovery(&mut self, cx: &mut Context<Self>) {
        let transcript = self.transcript.read(cx).transcript();
        self.dismissed_outcomes
            .extend(transcript.unknown_outcomes().cloned());
        self.count_unknown_outcomes(cx);
    }

    /// Applies what changed in the model to the list.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let (epoch, changes) = self
            .transcript
            .update(cx, |t, _| (t.transcript().epoch(), t.take_changes()));
        if epoch != self.epoch || !changes.is_empty() {
            self.count_unknown_outcomes(cx);
        }
        if epoch != self.epoch {
            if self.waits_for_history(cx) {
                return;
            }
            self.reload(epoch, cx);
            self.reveal_message(cx);
            self.schedule_absorb(cx);
            cx.notify();
            return;
        }
        let now = self.fold_now();
        let changes = {
            let transcript = self.transcript.read(cx).transcript();
            self.folded
                .apply(transcript.rows(), &changes, transcript.running(), now)
        };
        self.apply_shown_changes(&changes, cx);
        self.schedule_absorb(cx);
        if !changes.is_empty() {
            cx.notify();
        }
    }

    /// Applies changes of the shown rows to the list and the row cache.
    fn apply_shown_changes(&mut self, changes: &[RowChange], cx: &mut Context<Self>) {
        let mut spliced = false;
        let mut removed = false;
        let mut last_updated = None;
        for change in changes {
            match change {
                RowChange::Splice { range, count } => {
                    self.list_state.splice(range.clone(), *count);
                    self.len = self.len - range.len() + count;
                    spliced = true;
                    removed |= !range.is_empty();
                }
                RowChange::Updated(ix) if last_updated != Some(*ix) => {
                    self.list_state.remeasure_items(*ix..*ix + 1);
                    last_updated = Some(*ix);
                }
                RowChange::Updated(_) => {}
            }
        }
        if removed {
            let transcript = self.transcript.read(cx).transcript();
            self.cache.retain_rows(transcript, &self.folded);
        }
        if spliced {
            self.keys = self.folded.keys();
        }
    }

    /// Milliseconds on the folding clock.
    fn fold_now(&self) -> i64 {
        self.clock.elapsed().as_millis() as i64
    }

    /// Arms the timer for the next member due to join its fold.
    fn schedule_absorb(&mut self, cx: &mut Context<Self>) {
        let Some((key, at)) = self.folded.next_absorb().cloned() else {
            self.absorb_task = None;
            return;
        };
        if self
            .absorb_task
            .as_ref()
            .is_some_and(|(k, a, _)| *k == key && *a == at)
        {
            return;
        }
        let delay = Duration::from_millis((at - self.fold_now()).max(0) as u64);
        let admit = key.clone();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| this.absorb(admit, cx)).ok();
        });
        self.absorb_task = Some((key, at, task));
    }

    /// Takes `key` into its fold.
    fn absorb(&mut self, key: RowKey, cx: &mut Context<Self>) {
        self.absorb_task = None;
        let now = self.fold_now();
        let changes = {
            let transcript = self.transcript.read(cx).transcript();
            self.folded
                .admit(key, transcript.rows(), transcript.running(), now)
        };
        self.apply_shown_changes(&changes, cx);
        self.schedule_absorb(cx);
        cx.notify();
    }

    /// Whether the list keeps what it has until more is loaded: applying the
    /// empty transcript would lose the place in a saved list, and so would the
    /// newest events alone when that place, or the message to show, may be
    /// further up.
    fn waits_for_history(&self, cx: &Context<Self>) -> bool {
        let conversation = self.conversation.read(cx);
        if conversation.loaded {
            return false;
        }
        let left_above = match &self.pending_restore {
            Some(position) => !position.at_end,
            None => !self.keys.is_empty() && !self.scroll.at_end(),
        };
        !self.transcript.read(cx).partial || left_above || conversation.reveal.is_some()
    }

    /// A different transcript was loaded: keep the rows at the start and the
    /// end that are still there, replace the rest. Older history that arrives
    /// above the newest rows so leaves the reader's place alone.
    fn reload(&mut self, epoch: u64, cx: &mut Context<Self>) {
        let now = self.fold_now();
        let transcript = self.transcript.read(cx).transcript();
        self.folded
            .refold(transcript.rows(), transcript.running(), now);
        let keys = self.folded.keys();
        let common = keys
            .iter()
            .zip(&self.keys)
            .take_while(|(a, b)| a == b)
            .count();
        let ending = if self.keys.len() == self.len {
            let (new, old) = (&keys[common..], &self.keys[common..]);
            let pairs = new.iter().rev().zip(old.iter().rev());
            pairs.take_while(|(a, b)| a == b).count()
        } else {
            0
        };
        self.list_state
            .splice(common..self.len - ending, keys.len() - common - ending);
        // What the last rows show (drafts, activity) may have changed.
        self.list_state
            .remeasure_items(keys.len() - ending..keys.len());
        // A fold keeps its key (its first member) when the branch changes
        // inside it, so its height may not hold.
        for (ix, key) in keys[..common].iter().enumerate() {
            if matches!(key, RowKey::Fold { .. }) {
                self.list_state.remeasure_items(ix..ix + 1);
            }
        }
        self.len = self.folded.len();
        self.keys = keys;
        self.cache.load(transcript.rows());
        self.epoch = epoch;
        if !self.keys.is_empty()
            && let Some(position) = self.pending_restore.take()
        {
            self.scroll.restore(position);
        }
    }

    /// Shows the message the conversation was opened at. Until its branch is
    /// loaded the request waits.
    fn reveal_message(&mut self, cx: &mut Context<Self>) {
        let Some(message) = self.conversation.read(cx).reveal.clone() else {
            return;
        };
        let transcript = self.transcript.read(cx).transcript();
        let found = (0..self.folded.len()).find(|ix| {
            (self.folded.row(*ix, transcript.rows())).is_some_and(|row| match &row.kind {
                RowKind::Text { .. } => {
                    (transcript.anchor(&row.key)).is_some_and(|at| at.event_id == message)
                }
                kind => rows::message_event(kind) == Some(message.as_str()),
            })
        });
        if let Some(ix) = found {
            self.conversation.update(cx, |c, _| c.reveal = None);
            self.reading.scrolled_away();
            self.scroll.reveal_far(ix);
            cx.notify();
        }
    }

    /// Measures the messages again that gained or lost other branches.
    fn sync_branches(&mut self, cx: &mut Context<Self>) {
        let branches = self.conversation.read(cx).branches.clone();
        let same = match (&branches, &self.branches) {
            (Some(new), Some(old)) => Rc::ptr_eq(new, old),
            (new, old) => new.is_none() && old.is_none(),
        };
        if same {
            return;
        }
        let others = |branches: &Option<Rc<Branches>>, event: &str| {
            branches.as_ref().map_or(0, |b| b.others(event))
        };
        let rows = self.transcript.read(cx).transcript().rows();
        for ix in 0..self.folded.len() {
            if let Some(row) = self.folded.row(ix, rows)
                && let Some(event) = rows::message_event(&row.kind)
                && others(&branches, event) != others(&self.branches, event)
            {
                self.list_state.remeasure_items(ix..ix + 1);
            }
        }
        self.branches = branches;
    }

    /// Scrolls to your previous (-1) or next (1) message, counted from the
    /// reading line below the top fade.
    pub fn step_message(&mut self, direction: isize, cx: &mut Context<Self>) {
        let line = self.list_state.viewport_bounds().top() + scroll::REVEAL_MARGIN;
        let slack = gpui::px(4.);
        // The row across the line, and where it starts.
        let Some((at, top)) = (0..self.folded.len()).find_map(|ix| {
            let row = self.list_state.bounds_for_item(ix)?;
            (row.bottom() > line).then(|| (ix, row.top()))
        }) else {
            return;
        };
        let rows = self.transcript.read(cx).transcript().rows();
        let yours = |ix: &usize| {
            self.folded
                .row(*ix, rows)
                .is_some_and(|row| matches!(row.kind, RowKind::User { .. }))
        };
        let target = if direction < 0 {
            let end = at + usize::from(top < line - slack);
            (0..end).rev().find(yours)
        } else {
            let start = at + usize::from(top <= line + slack);
            (start..self.folded.len()).find(yours)
        };
        if let Some(target) = target {
            self.reading.scrolled_away();
            match self.list_state.bounds_for_item(target) {
                Some(_) => self.scroll.reveal(target),
                None => self.scroll.reveal_far(target),
            }
            cx.notify();
        }
    }

    fn render_row(&mut self, ix: usize, window: &mut Window, cx: &mut App) -> AnyElement {
        nerve_ui::perf_count!("transcript.row_built");
        let Some(row) = self
            .folded
            .row(ix, self.transcript.read(cx).transcript().rows())
        else {
            return div().into_any_element();
        };
        let prev = ix.checked_sub(1).and_then(|p| {
            self.folded
                .row(p, self.transcript.read(cx).transcript().rows())
        });
        let now = self.fold_now();
        let ctx = rows::RowContext {
            absorbing: self.folded.absorbing(now).cloned(),
            list: self.list_state.clone(),
            settled: self.settled_handler(&row.key),
            cwd: self.conversation.read(cx).working_directory.clone().into(),
            conversation_id: self.conversation.read(cx).id.clone().into(),
            other_branches: (self.branches.as_ref())
                .zip(rows::message_event(&row.kind))
                .map_or(0, |(branches, event)| branches.others(event)),
        };
        if select::is_card(&row.kind) {
            self.select.cards.drew(ix, &row.key);
        }
        let state = self.cache.state(&row);
        // Texts built while the row renders join the selection as this row.
        nerve_ui::selection::set_current_row(
            cx,
            Some(nerve_ui::selection::RowScope {
                host: self.select.host.clone(),
                row: ix,
            }),
        );
        let element = rows::render_row(&row, prev.as_deref(), state, &ctx, window, cx);
        nerve_ui::selection::set_current_row(cx, None);
        menu::with_menu(element, row, &self.open_menu)
    }

    /// Remeasures the row with `key` once a height animation inside it comes
    /// to rest (`AnimatedSize::on_settled`), so the list's cached height is
    /// right. Looked up by key: the row's index may have moved meanwhile.
    fn settled_handler(&self, key: &RowKey) -> rows::Settled {
        let list = self.list_state.clone();
        let view = self.weak.clone();
        let key = key.clone();
        std::rc::Rc::new(move |_, cx| {
            let Some(view) = view.upgrade() else {
                return;
            };
            if let Some(ix) = view.read(cx).folded.index_of(&key) {
                list.remeasure_items(ix..ix + 1);
            }
        })
    }
}

impl Render for TranscriptView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        // Set together with `loaded`, so this is the first render of the load.
        if let Some(timing) = self.transcript.update(cx, |t, _| t.load_timing.take()) {
            window.on_next_frame(move |_, _| timing.first_paint());
        }
        let (error, loaded) = {
            let conversation = self.conversation.read(cx);
            // The newest rows show before the rest is loaded.
            let transcript = self.transcript.read(cx);
            let shown = transcript.partial && transcript.transcript().epoch() == self.epoch;
            (conversation.error.clone(), conversation.loaded || shown)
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
        self.prepare_selection(window, cx);
        self.prepare_reading(window, cx);
        let now = Instant::now();
        let frame = self.scroll.frame(now, cx.reduce_motion());
        if frame.animating {
            nerve_ui::perf_count!("transcript.animation_frame");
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
        let view = cx.weak_entity();
        let touched = view.clone();
        let long_press: nerve_ui::selection::LongPressHandler =
            Rc::new(move |event, hovered, window, cx| {
                touched
                    .update(cx, |this, cx| this.long_press(event, hovered, window, cx))
                    .unwrap_or(false)
            });
        let pointer: nerve_ui::selection::PointerHandler = Rc::new(move |event, _window, cx| {
            view.update(cx, |this, cx| this.pointer(event, cx))
                .unwrap_or(false)
        });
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
        let list = div()
            .id("transcript")
            .role(Role::Log)
            .aria_label("Transcript")
            .relative()
            .size_full()
            // `track_focus` focuses the transcript on a mouse down that no
            // focusable descendant (a button, a text field) took: gpui's
            // focus transfer stops at the innermost focusable element.
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                if this.select_key(keystroke, cx) {
                    cx.stop_propagation();
                    return;
                }
                if keystroke.modifiers.platform
                    || keystroke.modifiers.control
                    || keystroke.modifiers.alt
                {
                    return;
                }
                // Space belongs to a focused button (activation) or text
                // field (typing); it pages only from the transcript itself.
                if keystroke.key == "space" && !this.focus.is_focused(window) {
                    return;
                }
                if let Some(key) = ScrollKey::parse(&keystroke.key, keystroke.modifiers.shift) {
                    this.scroll.key(key, cx.reduce_motion());
                    this.reading.scrolled_away();
                    // No stop_propagation: gpui then skips keystroke
                    // observers, and the scrollbar shows on keys through one.
                    cx.notify();
                }
            }))
            .child(
                nerve_ui::selection::PointerLayer::new(
                    list(
                        self.list_state.clone(),
                        cx.processor(|this, ix, window, cx| this.render_row(ix, window, cx)),
                    )
                    .size_full()
                    .pb(LIST_PADDING_END),
                    pointer,
                )
                .host(self.select.host.clone())
                .long_press(long_press),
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
            .children(self.menu_overlay(window, cx))
            // The focus ring of the transcript itself, over its edges.
            .when(
                self.focus.is_focused(window) && window.last_input_was_keyboard(),
                |el| {
                    el.child(
                        div()
                            .absolute()
                            .inset_0()
                            .border_1()
                            .border_color(colors.border.focused),
                    )
                },
            );
        if self.unknown_outcomes == 0 {
            return list.into_any_element();
        }
        v_flex()
            .size_full()
            .child(
                div().flex_none().p_2().child(
                    recovery_banner(self.unknown_outcomes).action(
                        IconButton::new("recovery-dismiss", IconName::X, "Dismiss")
                            .size(ControlSize::Medium)
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_recovery(cx))),
                    ),
                ),
            )
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }
}

/// The web's "Recovery needs review" banner.
fn recovery_banner(count: usize) -> Callout {
    let outcomes = if count == 1 { " is" } else { "s are" };
    Callout::new("recovery-banner", Tone::Warning, "Recovery needs review").text(format!(
        "{count} external operation outcome{outcomes} unknown. Nerve did not repeat the \
         operation. Inspect the transcript before taking any further action."
    ))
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

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
