//! The phone's answer panel: what the conversation waits for (a question, an
//! approval, a plan review), in the composer's place
//! (`docs/ui/mobile-wireframe.html`). The transcript's cards then only say that
//! the answer is given here. What a request shows and does belongs to its
//! tool (`tools/interactive.rs`); this is the frame around it.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollHandle, StatefulInteractiveElement, Styled, Subscription, Window, div, point, px,
};
use nerve_ui::phone::{TOUCH_TARGET, keyboard_open, visible};
use nerve_ui::prelude::*;

use super::tools::interactive;

use crate::conversation::{Conversation, TranscriptModel};
use crate::transcript::rows::{Row, RowKind, ToolRow};

/// Which request is on screen, and how.
#[derive(Debug, Default)]
struct Shown {
    /// The request that took the composer's place.
    id: Option<String>,
    folded: bool,
}

impl Shown {
    /// `id` is waiting. It takes the composer's place once the user is not
    /// typing there; until then it stays a line above the composer.
    fn arrive(&mut self, id: &str, typing: bool) {
        if !typing && self.id.as_deref() != Some(id) {
            self.open(id);
        }
    }

    fn open(&mut self, id: &str) {
        self.id = Some(id.to_string());
        self.folded = false;
    }

    fn replaces_composer(&self, id: &str) -> bool {
        self.id.as_deref() == Some(id)
    }
}

pub struct AnswerPanel {
    conversation: Entity<Conversation>,
    /// The calls that wait, in order; the first one is shown.
    waiting: Vec<Rc<Row>>,
    shown: Shown,
    scroll: ScrollHandle,
    /// The part of the request the scroll position belongs to.
    part: (String, usize),
    keyboard: bool,
    _observe: Subscription,
}

impl AnswerPanel {
    pub fn new(conversation: Entity<Conversation>, cx: &mut Context<Self>) -> Self {
        let transcript = conversation.read(cx).transcript.clone();
        let mut this = Self {
            conversation,
            waiting: Vec::new(),
            shown: Shown::default(),
            scroll: ScrollHandle::new(),
            part: Default::default(),
            keyboard: false,
            _observe: cx.observe(&transcript, |this, transcript, cx| {
                this.sync(&transcript, cx)
            }),
        };
        this.sync(&transcript, cx);
        this
    }

    pub fn conversation(&self) -> &Entity<Conversation> {
        &self.conversation
    }

    fn sync(&mut self, transcript: &Entity<TranscriptModel>, cx: &mut Context<Self>) {
        let rows = transcript.read(cx).transcript().rows();
        let waiting = rows.iter().filter(|row| waits(row));
        let same = |a: &Rc<Row>, b: &Rc<Row>| a.key == b.key && a.version == b.version;
        if waiting.clone().count() == self.waiting.len()
            && waiting.clone().zip(&self.waiting).all(|(a, b)| same(a, b))
        {
            return;
        }
        self.waiting = waiting.cloned().collect();
        cx.notify();
    }

    fn current(&self) -> Option<&ToolRow> {
        match &self.waiting.first()?.kind {
            RowKind::Tool(row) => Some(row),
            _ => None,
        }
    }

    fn current_id(&self) -> Option<String> {
        self.current()?.record_id.clone()
    }

    /// Whether a request waits, and whether it takes the composer's place.
    /// `typing`: the user is writing in the composer.
    pub fn place(&mut self, typing: bool) -> Option<bool> {
        let id = self.current_id()?;
        self.shown.arrive(&id, typing);
        Some(self.shown.replaces_composer(&id))
    }

    /// The line with the kind of request, which folds the panel away or
    /// opens it.
    fn header(
        &self,
        icon: IconName,
        title: AnyElement,
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        h_flex()
            .id("answer-header")
            .role(gpui::Role::Button)
            .aria_label("Request")
            .aria_expanded(open)
            .flex_none()
            .w_full()
            .h(TOUCH_TARGET)
            .px_4()
            .gap_2()
            .cursor_pointer()
            .child(
                Icon::new(icon)
                    .size(IconSize::Small)
                    .color(TextColor::Status(Tone::Warning)),
            )
            .child(title)
            .child(
                Icon::new(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronUp
                })
                .size(IconSize::Small)
                .color(TextColor::Muted),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                let Some(id) = this.current_id() else { return };
                if this.shown.replaces_composer(&id) {
                    this.shown.folded = !this.shown.folded;
                } else {
                    this.shown.open(&id);
                }
                // Folding closes the keyboard, and opening does not leave it
                // to a composer that is gone.
                window.blur(cx);
                cx.notify();
            }))
            .into_any_element()
    }
}

fn waits(row: &Row) -> bool {
    matches!(&row.kind, RowKind::Tool(row) if interactive::is_waiting(row))
}

fn title(text: gpui::SharedString, more: usize) -> AnyElement {
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .child(Label::new(text).weight(gpui::FontWeight::MEDIUM).truncate())
        .children((more > 0).then(|| {
            Label::new(format!("{more} more"))
                .role(TextRole::Caption)
                .color(TextColor::Muted)
        }))
        .into_any_element()
}

impl Render for AnswerPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let frame = v_flex()
            .id("answer-panel")
            .w_full()
            .flex_none()
            .border_t_1()
            .border_color(c.border.default)
            .bg(c.surface.card);
        let Some(row) = self.waiting.first().cloned() else {
            return frame;
        };
        let RowKind::Tool(row) = &row.kind else {
            return frame;
        };
        let (cwd, conversation_id) = {
            let conversation = self.conversation.read(cx);
            (
                conversation.working_directory.clone(),
                conversation.id.clone(),
            )
        };
        let view = cx.entity_id();
        let Some(waiting) = interactive::waiting(row, &cwd, &conversation_id, view, window, cx)
        else {
            return frame;
        };
        let id = row.record_id.clone().unwrap_or_default();
        let open = self.shown.replaces_composer(&id) && !self.shown.folded;
        let title = title(waiting.title, self.waiting.len() - 1);
        let header = self.header(waiting.icon, title, open, cx);
        if !open {
            return frame.child(header);
        }
        let part = (id, waiting.part);
        if self.part != part {
            self.part = part;
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        // The answer field is at the end, and the keyboard takes its room.
        let keyboard = keyboard_open(window);
        if keyboard && !self.keyboard {
            self.scroll.scroll_to_bottom();
        }
        self.keyboard = keyboard;
        let most = visible(window).size.height * if keyboard { 0.5 } else { 0.6 };
        frame
            .child(header)
            .child(
                div()
                    .id("answer-body")
                    .w_full()
                    .min_h_0()
                    .max_h(most)
                    .border_t_1()
                    .border_color(c.border.variant)
                    .v_flex()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(
                        waiting
                            .sections
                            .into_iter()
                            .map(|section| div().flex_none().w_full().px_1p5().child(section)),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .w_full()
                    .justify_end()
                    .px_4()
                    .pt_2()
                    // Clear of the rounded screen corners.
                    .pb_4()
                    .child(waiting.actions),
            )
    }
}

#[cfg(test)]
#[path = "tests/answer.rs"]
mod tests;
