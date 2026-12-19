//! Message rows: the user bubble (delivered and queued), assistant text with
//! its actions, and thinking groups. Streaming text is paced (`RevealPacer`),
//! fresh chunks fade in (`ChunkFade`) and a caret follows the last character,
//! as the web's `Markdown.svelte` with `reveal` and `caret`.

use crate::store::Store;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClipboardItem, Global, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, relative, rems, svg,
};
use nerve_ui::motion::{Caret, ChunkFade, CrossfadeState, RevealPacer};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::cache::RowState;
use crate::markdown::{MarkdownDoc, RenderOptions, StreamDecor};
use crate::transcript::rows::{QueuedState, RowKey};

/// What a row asks of the workspace: the composer and the store live there.
#[derive(Clone, Debug)]
pub enum MessageIntent {
    /// Quote a message in the composer (Markdown blockquote).
    Quote(String),
    /// Interrupt the turn and deliver every queued prompt now.
    ForcePushQueued,
    /// Withdraw a queued prompt and put its text in the composer.
    EditQueued { input_id: String },
    /// Withdraw a queued prompt.
    DiscardQueued { input_id: String },
    /// Open another conversation (a fork's source).
    OpenConversation(String),
    /// Cancel the pending compaction request.
    CancelCompaction,
    /// Start the agent loop again after a run ended unfinished.
    Continue,
    /// Cancel the stalled provider request and retry it.
    RetryResponse,
}

type IntentHandler = Rc<dyn Fn(MessageIntent, &mut Window, &mut App)>;

/// Installed by the workspace to carry row actions to the composer and the
/// store. Without it the actions that need them do nothing.
#[derive(Clone)]
pub struct MessageHost(pub IntentHandler);

impl Global for MessageHost {}

impl MessageHost {
    pub fn new(handler: impl Fn(MessageIntent, &mut Window, &mut App) + 'static) -> Self {
        Self(Rc::new(handler))
    }
}

/// Runs a store operation on the open conversation.
fn active(
    store: &gpui::Entity<Store>,
    cx: &mut App,
    op: fn(&mut Store, String, &mut gpui::Context<Store>),
) {
    if let Some(id) = store.read(cx).active_conversation().map(str::to_string) {
        store.update(cx, |store, cx| op(store, id, cx));
    }
}

/// Carries row actions to `composer` and `store`.
pub fn install_message_host(
    store: gpui::Entity<Store>,
    composer: gpui::WeakEntity<crate::views::composer::Composer>,
    cx: &mut App,
) {
    cx.set_global(MessageHost::new(move |intent, window, cx| match intent {
        MessageIntent::Quote(text) => {
            composer
                .update(cx, |composer, cx| composer.quote(&text, window, cx))
                .ok();
        }
        MessageIntent::ForcePushQueued => active(&store, cx, Store::force_push),
        MessageIntent::EditQueued { input_id } => {
            let Some(conversation) = store.read(cx).active_conversation().map(str::to_string)
            else {
                return;
            };
            let text = store.update(cx, |store, cx| {
                store.edit_queued(&conversation, &input_id, cx)
            });
            if let Some(text) = text {
                composer
                    .update(cx, |composer, cx| composer.set_text(text, window, cx))
                    .ok();
            }
        }
        MessageIntent::DiscardQueued { input_id } => {
            store.update(cx, |store, cx| store.cancel_input(input_id, cx));
        }
        MessageIntent::OpenConversation(id) => {
            store.update(cx, |store, cx| store.open_conversation(id, cx));
        }
        MessageIntent::CancelCompaction => active(&store, cx, Store::cancel_compaction),
        MessageIntent::Continue => active(&store, cx, Store::continue_run),
        MessageIntent::RetryResponse => active(&store, cx, Store::retry_response),
    }));
}

pub(super) fn send(intent: MessageIntent, window: &mut Window, cx: &mut App) {
    if let Some(host) = cx.try_global::<MessageHost>().cloned() {
        (host.0)(intent, window, cx);
    }
}

/// `quoteMarkdown`: the text as a blockquote, without surrounding blank
/// lines.
pub fn quote_markdown(text: &str) -> String {
    let lines: Vec<&str> = text.trim_end().split('\n').collect();
    let first = lines
        .iter()
        .position(|l| !l.trim().is_empty())
        .unwrap_or(lines.len());
    lines[first..]
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                ">".to_string()
            } else {
                format!("> {}", line.trim_end())
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// --- streaming text ----------------------------------------------------------

/// Longest frame step the pacer sees, so a stall does not dump the backlog.
const MAX_FRAME_STEP_MS: f32 = 100.;

/// The paced reveal of one growing text and the Markdown of what is shown.
pub struct Stream {
    pacer: RevealPacer,
    fade: ChunkFade,
    /// Zero of the fade's clock.
    epoch: Instant,
    last_frame: Option<Instant>,
    /// Characters and bytes of the source counted so far.
    counted: (usize, usize),
    /// Characters and bytes revealed.
    shown: (usize, usize),
    doc: MarkdownDoc,
}

/// One frame of a [`Stream`].
pub struct StreamFrame<'a> {
    pub doc: &'a MarkdownDoc,
    pub decor: StreamDecor,
    /// Revealing or fading: the next frame changes something.
    pub animating: bool,
    /// Everything is revealed, the source is complete and nothing fades.
    pub finished: bool,
}

impl Stream {
    /// Starts with `text` already revealed: a row seen mid-stream (opened
    /// late, scrolled back in) never replays what was there.
    pub fn new(text: &str, now: Instant) -> Self {
        let chars = text.chars().count();
        Self {
            pacer: RevealPacer::new(chars),
            fade: ChunkFade::new(text),
            epoch: now,
            last_frame: None,
            counted: (chars, text.len()),
            shown: (chars, text.len()),
            doc: MarkdownDoc::new(text, true),
        }
    }

    fn count(&mut self, text: &str) -> usize {
        let (chars, bytes) = self.counted;
        let appended = text.len() >= bytes && text.is_char_boundary(bytes);
        self.counted = if appended {
            (chars + text[bytes..].chars().count(), text.len())
        } else {
            (text.chars().count(), text.len())
        };
        self.counted.0
    }

    fn reveal_bytes(&mut self, text: &str, chars: usize) -> usize {
        let (shown_chars, shown_bytes) = self.shown;
        let bytes = if chars >= shown_chars && text.is_char_boundary(shown_bytes) {
            text[shown_bytes..]
                .char_indices()
                .nth(chars - shown_chars)
                .map_or(text.len(), |(ix, _)| shown_bytes + ix)
        } else {
            nerve_ui::motion::char_to_byte(text, chars)
        };
        self.shown = (chars, bytes);
        bytes
    }

    /// Advances to `now` and returns what to draw. `streaming`: the source
    /// may still grow; `caret`: draw the caret.
    pub fn frame(
        &mut self,
        text: &str,
        streaming: bool,
        caret: bool,
        now: Instant,
        reduce_motion: bool,
    ) -> StreamFrame<'_> {
        let target = self.count(text);
        self.pacer.set_target(target, !streaming);
        let dt = self.last_frame.map_or(0., |last| {
            (now.saturating_duration_since(last).as_secs_f32() * 1000.).min(MAX_FRAME_STEP_MS)
        });
        self.last_frame = Some(now);
        if reduce_motion {
            self.pacer.snap();
        }
        let chars = self.pacer.advance(dt);
        let bytes = self.reveal_bytes(text, chars);
        let revealed = &text[..bytes];
        let clock = now.saturating_duration_since(self.epoch);
        self.fade.update(revealed, clock);
        self.fade.prune(clock);
        if reduce_motion {
            self.fade.settle();
        }
        self.doc.update(revealed, true);
        let settled = self.pacer.settled();
        let fading = self.fade.fresh_count() > 0;
        StreamFrame {
            doc: &self.doc,
            decor: StreamDecor::new(self.fade.segments(0..revealed.len(), clock), caret),
            animating: !settled || fading,
            finished: settled && !fading && !streaming,
        }
    }
}

/// View state of a message row, kept in the row cache.
#[derive(Default)]
pub struct MessageState {
    /// The live reveal while text streams (the last part of a thinking
    /// group); dropped once it has caught up with the finished text.
    stream: Option<Stream>,
    /// The parts of a thinking group, parsed once each.
    parts: Vec<MarkdownDoc>,
    /// The user bubble's delivered/queued skins.
    skin: CrossfadeState<bool>,
    /// A thinking group that streamed in this session starts open.
    streamed: bool,
    /// A thinking group's text is on screen (its thought is open): what a
    /// selection can cover.
    pub shown: bool,
    /// Shown as a member of a tool fold: no padding of its own, the fold
    /// spaces its members (`ThinkingGroup` with `onCollapsedChange`).
    pub in_fold: bool,
}

impl MessageState {
    /// A thinking group shown open, as it was while it streamed (the copy a
    /// tool fold shrinks away as it takes the group in).
    pub fn opened() -> Self {
        Self {
            streamed: true,
            ..Self::default()
        }
    }
}

/// Paced Markdown for `text` while it streams in, or `None` when nothing is
/// paced or fading: the caller then renders the plain document
/// ([`stream_options`] draws the caret).
fn streamed_markdown(
    stream: &mut Option<Stream>,
    text: &str,
    streaming: bool,
    thinking: bool,
    slot: Option<u32>,
    window: &mut Window,
    cx: &App,
) -> Option<AnyElement> {
    let now = Instant::now();
    let reduce = cx.reduce_motion();
    // Only text that streams in while shown is paced; text that arrives
    // complete renders at once.
    if stream.is_none() && streaming && !reduce {
        *stream = Some(Stream::new(text, now));
    }
    let frame = stream
        .as_mut()?
        .frame(text, streaming, streaming, now, reduce);
    if frame.finished {
        *stream = None;
        return None;
    }
    if frame.animating {
        crate::dev::frame_stats::count_animation_frame();
        window.request_animation_frame();
    }
    Some(frame.doc.render_with(
        RenderOptions {
            stream: Some(frame.decor),
            thinking,
            slot,
        },
        cx,
    ))
}

/// Options for an unpaced document: the caret while it streams.
fn stream_options(streaming: bool, thinking: bool, slot: Option<u32>) -> RenderOptions {
    RenderOptions {
        stream: streaming.then(|| StreamDecor::new(Vec::new(), true)),
        thinking,
        slot,
    }
}

// --- assistant text ----------------------------------------------------------

/// The web's `.transcript-entry` padding (`0.75rem`), vertical only: the
/// row's inset already aligns text with the tool cards, as on the web. The
/// bottom is smaller above the action row (`0.25rem`).
const ENTRY_PADDING: gpui::Rems = rems(0.75);

/// An assistant message: Markdown (paced while it streams) and, once it has
/// finished, the Copy and Quote actions.
#[allow(clippy::too_many_arguments)]
pub fn assistant_text(
    key: &RowKey,
    version: u64,
    text: &str,
    streaming: bool,
    error: Option<&str>,
    state: &mut RowState,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let body = (!text.is_empty() || streaming).then(|| {
        streamed_markdown(
            &mut state.message.stream,
            text,
            streaming,
            false,
            Some(0),
            window,
            cx,
        )
        .unwrap_or_else(|| {
            state
                .markdown(version, text, streaming)
                .render_with(stream_options(streaming, false, Some(0)), cx)
        })
    });
    let actions = !streaming && !text.trim().is_empty();
    let error = error.map(str::trim).filter(|e| !e.is_empty());
    v_flex()
        .w_full()
        .min_w_0()
        .py(ENTRY_PADDING)
        .when(actions, |el| el.pb_1())
        .children(body)
        .when_some(error, |el, error| el.child(error_block(error, cx)))
        .when(actions, |el| {
            el.child(MessageActions::new(key, text.to_string()))
        })
        .into_any_element()
}

/// The failure text of a message that ended in an error.
fn error_block(error: &str, cx: &App) -> impl IntoElement {
    let tone = cx.theme().status(Tone::Destructive);
    div()
        .mt_2()
        .p_3()
        .rounded(radius::MD)
        .border_1()
        .border_color(tone.border)
        .bg(tone.background)
        .font_mono()
        .text_role(TextRole::Ui)
        .text_color(tone.fg)
        .child(error.to_string())
}

/// How long Copy shows "Copied".
const COPIED_FOR: Duration = Duration::from_millis(1500);

/// The quiet action row under a finished assistant message: Copy and Quote.
/// Read aloud joins them later (docs/proposals/native-read-aloud.md).
#[derive(IntoElement)]
struct MessageActions {
    id: SharedString,
    text: SharedString,
}

impl MessageActions {
    fn new(key: &RowKey, text: String) -> Self {
        Self {
            id: format!("message-actions:{}", key.id_string()).into(),
            text: text.into(),
        }
    }
}

#[derive(Default)]
struct CopyState {
    copied: bool,
    generation: u32,
}

impl RenderOnce for MessageActions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let copy = window.use_keyed_state(
            gpui::ElementId::Name(format!("{}:copied", self.id).into()),
            cx,
            |_, _| CopyState::default(),
        );
        let copied = copy.read(cx).copied;
        let text = self.text.clone();
        let copy_button = action_button(
            format!("{}:copy", self.id).into(),
            if copied {
                IconName::Check
            } else {
                IconName::Copy
            },
            if copied { "Copied" } else { "Copy" },
            copied.then_some(Tone::Success),
            move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                let generation = copy.update(cx, |state, cx| {
                    state.copied = true;
                    state.generation += 1;
                    cx.notify();
                    state.generation
                });
                let copy = copy.clone();
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(COPIED_FOR).await;
                    copy.update(cx, |state, cx| {
                        if state.generation == generation {
                            state.copied = false;
                            cx.notify();
                        }
                    });
                })
                .detach();
            },
            cx,
        );
        let text = self.text.clone();
        let quote = action_button(
            format!("{}:quote", self.id).into(),
            IconName::TextQuote,
            "Quote",
            None,
            move |window, cx| send(MessageIntent::Quote(quote_markdown(&text)), window, cx),
            cx,
        );
        // The negative margin puts the first glyph on the text's edge.
        h_flex()
            .id(gpui::ElementId::Name(self.id))
            .role(gpui::Role::Group)
            .aria_label("Message actions")
            .ml(rems(-0.25))
            .mt_1()
            .gap_0p5()
            .child(copy_button)
            .child(quote)
    }
}

/// `IconAction`: a ghost icon button with a tooltip, muted until hovered.
fn action_button(
    id: SharedString,
    icon: IconName,
    label: &'static str,
    tone: Option<Tone>,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let c = &cx.theme().colors;
    let (rest, hover) = match tone {
        Some(tone) => {
            let fg = cx.theme().status(tone).fg;
            (fg, fg)
        }
        None => (c.text.muted, c.text.default),
    };
    div()
        .id(gpui::ElementId::Name(format!("{id}:tip").into()))
        .group(id.clone())
        .tooltip(Tooltip::text(label))
        .child(
            ButtonLike::new(id.clone(), label)
                .size(ControlSize::Small)
                .square()
                .on_click(move |_, window, cx| on_click(window, cx))
                .child(
                    svg()
                        .path(icon.path())
                        .flex_none()
                        .size(IconSize::Small.rems())
                        .text_color(rest)
                        .group_hover(id, move |s| s.text_color(hover)),
                ),
        )
        .into_any_element()
}

// --- thinking ------------------------------------------------------------------

/// Space between the steps of a thinking group (`gap: 0.625rem`).
const THINKING_STEP_GAP: gpui::Rems = rems(0.625);
const REDACTED: &str = "Provider returned redacted thinking.";

/// A thinking group (`ThinkingGroup`). While it streams, the reasoning shows
/// in full with the caret. Once settled it sits behind a one-line header,
/// `Thought` and the first sentence, that toggles the full text: open when
/// it streamed in this session (so nothing jumps while it is read),
/// collapsed in history.
#[allow(clippy::too_many_arguments)]
pub fn thinking_group(
    id: &str,
    parts: &[String],
    streaming: bool,
    redacted: bool,
    select: bool,
    state: &mut MessageState,
    settled: &super::rows::Settled,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let live = streaming.then(|| parts.len().saturating_sub(1));
    state.parts.truncate(parts.len());
    for (ix, part) in parts.iter().enumerate() {
        let streaming = live == Some(ix);
        match state.parts.get_mut(ix) {
            Some(doc) => {
                doc.update(part, streaming);
            }
            None => state.parts.push(MarkdownDoc::new(part, streaming)),
        }
    }
    if live.is_none() {
        state.stream = None;
    } else {
        state.streamed = true;
    }
    let fold = window.use_keyed_state(
        gpui::ElementId::Name(format!("{id}:thought").into()),
        cx,
        |_, _| ThoughtFold {
            open: state.streamed,
            closing: false,
        },
    );
    let ThoughtFold { open, closing } = *fold.read(cx);
    let mounted = streaming || open || closing;
    state.shown = mounted;

    let mut steps: Vec<AnyElement> = Vec::new();
    if mounted {
        for (ix, part) in parts.iter().enumerate() {
            let is_live = live == Some(ix);
            if redacted && part.is_empty() {
                steps.push(redacted_step(is_live, cx));
                continue;
            }
            let slot = select.then_some(ix as u32);
            let paced = if is_live {
                streamed_markdown(&mut state.stream, part, true, true, slot, window, cx)
            } else {
                None
            };
            steps.push(paced.unwrap_or_else(|| {
                state.parts[ix].render_with(stream_options(is_live, true, slot), cx)
            }));
        }
    }
    let content = v_flex()
        .w_full()
        .min_w_0()
        .gap(THINKING_STEP_GAP)
        .text_color(cx.theme().colors.text.muted)
        .children(steps);
    if streaming {
        return div()
            .w_full()
            .min_w_0()
            .py(ENTRY_PADDING)
            .child(content)
            .into_any_element();
    }

    let summary = if open {
        String::new()
    } else {
        let first = parts.iter().find(|p| !p.trim().is_empty());
        match first {
            Some(text) => thought_summary(text),
            None if redacted => REDACTED.to_string(),
            None => String::new(),
        }
    };
    let view = window.current_view();
    let toggle = fold.clone();
    let after = settled.clone();
    let c = &cx.theme().colors;
    let (hover, active, focus) = (c.ghost.hover, c.ghost.active, c.border.focused);
    let header = div()
        .id(gpui::ElementId::Name(format!("{id}:thought-toggle").into()))
        .group(super::tools::TOGGLE_GROUP)
        .role(gpui::Role::Button)
        .aria_label(if open { "Hide thought" } else { "Show thought" })
        .aria_expanded(open)
        .tab_index(0)
        .cursor_pointer()
        .min_w_0()
        .mx(rems(-0.25))
        .px_1()
        .py_0p5()
        .rounded(radius::SM)
        .border_1()
        .border_color(gpui::transparent_black())
        .hover(move |st| st.bg(hover))
        .active(move |st| st.bg(active))
        .focus_visible(move |st| st.border_color(focus))
        .on_click(move |_, _, cx| {
            toggle.update(cx, |fold, _| {
                fold.closing = fold.open;
                fold.open = !fold.open;
            });
            cx.notify(view);
        })
        .child(
            h_flex()
                .min_w_0()
                .gap_1p5()
                .text_role(TextRole::Ui)
                .line_height(rems(1.5))
                .text_color(c.text.muted)
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .child(
                            Icon::new(IconName::Brain)
                                .size(IconSize::Medium)
                                .color(TextColor::Muted),
                        )
                        .child(super::tools::expand_badge(open, cx)),
                )
                .child(
                    div()
                        .flex_none()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child("Thought"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .italic()
                        .child(summary),
                ),
        );
    let body = nerve_ui::motion::AnimatedSize::new(gpui::ElementId::Name(
        format!("{id}:thought-body").into(),
    ))
    .collapsed(!open)
    .w_full()
    .on_settled(move |window, cx| {
        let closed = fold.update(cx, |fold, _| std::mem::take(&mut fold.closing));
        if closed {
            window.refresh();
        }
        after(window, cx);
    })
    .child(div().w_full().pt_1().pb_2().child(content));
    let in_fold = state.in_fold;
    v_flex()
        .w_full()
        .min_w_0()
        .when(!in_fold, |el| el.py_1p5())
        .child(header)
        .child(body)
        .into_any_element()
}

/// Whether a settled thought is open, and whether it is still closing (its
/// text stays mounted until the height reaches zero).
#[derive(Clone, Copy)]
struct ThoughtFold {
    open: bool,
    closing: bool,
}

/// `summaryOf`: the first heading (`**Title**`) or first sentence of the
/// first line, without Markdown marks.
pub fn thought_summary(text: &str) -> String {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let plain: String = first
        .trim_start_matches(|c: char| c == '#' || c == '>' || c.is_whitespace())
        .chars()
        .filter(|c| *c != '*' && *c != '`')
        .collect();
    let plain = plain.trim().to_string();
    let trimmed = first.trim();
    let heading = trimmed.len() > 4
        && trimmed.starts_with("**")
        && trimmed.ends_with("**")
        && !trimmed[2..trimmed.len() - 2].contains('*');
    if heading {
        return plain;
    }
    let bytes: Vec<(usize, char)> = plain.char_indices().collect();
    for (i, (at, ch)) in bytes.iter().enumerate() {
        if matches!(ch, '.' | '!' | '?') {
            let next = bytes.get(i + 1).map(|(_, c)| *c);
            if next.is_none_or(char::is_whitespace) {
                return plain[..at + ch.len_utf8()].to_string();
            }
        }
    }
    plain
}

fn redacted_step(live: bool, cx: &App) -> AnyElement {
    h_flex()
        .text_role(TextRole::Body)
        .text_color(cx.theme().colors.text.muted)
        .child(REDACTED)
        .when(live, |el| {
            el.child(
                div()
                    .ml(rems(0.3 * TextRole::Body.size().0))
                    .child(Caret::new()),
            )
        })
        .into_any_element()
}

// --- user bubble ---------------------------------------------------------------

/// Widest a bubble grows, as a share of the transcript (`max-w-[70%]`).
const BUBBLE_MAX_WIDTH: f32 = 0.7;
/// The tail corner (`rounded-br-sm`).
const BUBBLE_TAIL_RADIUS: gpui::Rems = radius::SM;

/// A user message, or a prompt queued for the next turn. One row owns both
/// states: the delivered and queued skins stay mounted and crossfade, so
/// delivery changes neither content nor geometry (`UserMessageBubble`).
pub fn user_bubble(
    key: &RowKey,
    text: &str,
    queued: Option<&QueuedState>,
    state: &mut MessageState,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    // A prompt about to start already wears the delivered skin.
    let is_queued = queued.is_some_and(|q| q.waiting);
    let skin = state
        .skin
        .frame(Instant::now(), &is_queued, cx.reduce_motion());
    if skin.animating {
        crate::dev::frame_stats::count_animation_frame();
        window.request_animation_frame();
    }
    let delivered = if is_queued {
        1. - skin.incoming
    } else {
        skin.incoming
    };
    let group: SharedString = format!("user-bubble:{}", key.id_string()).into();
    let layer = || {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(radius::LG)
            .rounded_br(BUBBLE_TAIL_RADIUS)
            .border_1()
    };
    let bubble = div()
        .id(gpui::ElementId::Name(group.clone()))
        .group(group.clone())
        .role(gpui::Role::Article)
        .aria_label(if is_queued {
            "Queued user prompt"
        } else {
            "User message"
        })
        .relative()
        .min_w_0()
        .max_w(relative(BUBBLE_MAX_WIDTH))
        .px_3()
        .py_2()
        .text_role(TextRole::Body)
        .text_color(c.text.default)
        .child(
            layer()
                .border_color(c.border.default)
                .bg(c.ghost.selected)
                .opacity(delivered),
        )
        .child(
            layer()
                .border_dashed()
                .border_color(c.border.default)
                .bg(c.surface.chrome)
                .opacity(1. - delivered),
        )
        .child(div().relative().min_w_0().child(plain_text(text, cx)))
        .when_some(queued, |el, queued| {
            el.child(queued_actions(group.clone(), queued, window, cx))
        });
    h_flex()
        .w_full()
        .justify_end()
        .py(ENTRY_PADDING)
        .child(bubble)
        .into_any_element()
}

/// `text` as selectable plain text: slot 0 of the row being built.
fn plain_text(text: &str, cx: &App) -> AnyElement {
    let styled = gpui::StyledText::new(text.to_string());
    let Some(slot) = nerve_ui::selection::TextSlot::current(cx, 0) else {
        return styled.into_any_element();
    };
    let layout = styled.layout().clone();
    nerve_ui::selection::Selectable::new(
        styled.into_any_element(),
        layout,
        slot,
        nerve_ui::selection::TextKind::Prose,
        text.to_string(),
        nerve_ui::selection::SourceMap::identity(text.len(), 0),
    )
    .into_any_element()
}

/// Height of the floating action bar, so it can straddle the bubble's top
/// edge (`-translate-y-1/2`): a small button, 2 px padding, 1 px border.
const QUEUED_BAR_HALF: f32 = (22. + 4. + 2.) / 2.;

/// Force push, Cancel & Edit and Discard, shown while the bubble is hovered.
fn queued_actions(
    group: SharedString,
    queued: &QueuedState,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    // The bar also shows while one of its buttons has keyboard focus.
    let focus = window
        .use_keyed_state(
            gpui::ElementId::Name(format!("{group}:actions-focus").into()),
            cx,
            |_, cx| cx.focus_handle().tab_stop(false),
        )
        .read(cx)
        .clone();
    let focused = focus.contains_focused(window, cx);
    let c = &cx.theme().colors;
    let input_id = queued.input_id.clone();
    let button =
        |name: &'static str, icon: IconName, label: &'static str, intent: MessageIntent| {
            let id: SharedString = format!("{group}:{name}").into();
            div()
                .id(gpui::ElementId::Name(format!("{id}:tip").into()))
                .tooltip(Tooltip::text(label))
                .child(
                    IconButton::new(gpui::ElementId::Name(id), icon, label)
                        .on_click(move |_, window, cx| send(intent.clone(), window, cx)),
                )
        };
    h_flex()
        .id(gpui::ElementId::Name(format!("{group}:actions").into()))
        .role(gpui::Role::Group)
        .aria_label("Queued prompt actions")
        .track_focus(&focus)
        .absolute()
        .top(px(-QUEUED_BAR_HALF))
        .right_2()
        .gap_0p5()
        .p_0p5()
        .rounded(radius::MD)
        .border_1()
        .border_color(c.border.default)
        .bg(c.surface.elevated)
        .shadow_sm()
        // Transparent, not invisible: hidden elements are no tab stops.
        // Shown while the bubble or the bar itself is hovered.
        .when(!focused, |el| {
            el.opacity(0.)
                .group_hover(group.clone(), |s| s.opacity(1.))
                .hover(|s| s.opacity(1.))
        })
        .child(button(
            "force-push",
            IconName::ArrowUpToLine,
            "Force push all queued prompts",
            MessageIntent::ForcePushQueued,
        ))
        .child(button(
            "edit",
            IconName::Pencil,
            "Cancel & Edit",
            MessageIntent::EditQueued {
                input_id: input_id.clone(),
            },
        ))
        .child(button(
            "discard",
            IconName::Trash2,
            "Discard",
            MessageIntent::DiscardQueued { input_id },
        ))
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/messages.rs"]
mod tests;
