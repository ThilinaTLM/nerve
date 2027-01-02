//! Edit message (the web's `ComposerSession` edit target): the composer holds
//! a sent user message and its text instead of the conversation's draft.
//! Sending rewinds to the event before the message and submits the new text
//! there, so the edit becomes a new branch; cancelling touches nothing. The
//! draft is never written while editing, so it comes back afterwards.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Focusable, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div,
};
use nerve_ui::prelude::*;

use super::Composer;
use crate::composer::drafts;
use crate::composer::state::Target;

/// A user message being rewritten.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditTarget {
    pub conversation_id: String,
    /// The edited message's event.
    pub event_id: String,
    /// Where the edit branches off: the event before the message (`None`
    /// for the first message).
    pub previous_event_id: Option<String>,
    pub text: String,
}

impl Composer {
    /// Starts editing a sent message: its text replaces the draft in the
    /// composer, which takes focus.
    pub fn edit_message(
        &mut self,
        target: EditTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.conversation_id() != Some(target.conversation_id.as_str()) {
            return;
        }
        let text = target.text.clone();
        self.edit = Some(target);
        self.panel = None;
        self.error = None;
        self.editor
            .update(cx, |editor, cx| editor.load_document(text, cx));
        window.focus(&self.editor.focus_handle(cx), cx);
        cx.notify();
    }

    /// Leaves edit mode and brings the draft back.
    pub fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.take().is_none() {
            return;
        }
        self.restore_draft(cx);
        window.focus(&self.editor.focus_handle(cx), cx);
        cx.notify();
    }

    /// Sends the edited text from the edited message's parent. Returns
    /// whether edit mode handled the submit.
    pub(super) fn submit_edit(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self.edit.clone() else {
            return false;
        };
        let text = self.editor.read(cx).text(cx).trim().to_string();
        // The server would refuse, and the text would be lost.
        if text.is_empty() || !self.controls(cx).send || self.edit_held(cx) {
            return true;
        }
        let sent = self.hub.update(cx, |hub, cx| {
            hub.submit_edit(
                edit.conversation_id.clone(),
                edit.previous_event_id.clone(),
                text,
                cx,
            )
        });
        if sent {
            self.edit = None;
            self.error = None;
            self.restore_draft(cx);
        }
        true
    }

    /// An edit rewinds the conversation, so it waits for the work there to end.
    pub(super) fn edit_held(&self, cx: &App) -> bool {
        self.edit
            .as_ref()
            .is_some_and(|edit| self.hub.read(cx).rewind_locked(&edit.conversation_id, cx))
    }

    /// Puts the saved draft of the current target back in the editor.
    pub(super) fn restore_draft(&mut self, cx: &mut Context<Self>) {
        let text = self
            .target
            .as_ref()
            .and_then(|t: &Target| drafts::load(t, cx))
            .unwrap_or_default();
        self.editor
            .update(cx, |editor, cx| editor.load_document(text, cx));
    }

    /// The band at the top of the composer card while editing: what is
    /// being edited, what sending does, and Cancel (also Escape).
    pub(super) fn render_edit_band(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.edit.as_ref()?;
        let hint = if self.edit_held(cx) {
            "You can send it when the current work ends"
        } else {
            "Sending starts a new branch at that message"
        };
        let c = cx.theme().colors.clone();
        Some(
            h_flex()
                .id("composer-edit-band")
                .role(gpui::Role::Status)
                .aria_label("Editing a sent message")
                .w_full()
                .gap_1p5()
                .pl_3()
                .pr_1p5()
                .py_1()
                .when(!super::is_phone_layout(), |el| el.rounded_t_lg())
                .border_b_1()
                .border_color(c.border.variant)
                .bg(c.info.background)
                .child(
                    Icon::new(IconName::Pencil)
                        .size(IconSize::Small)
                        .color(Tone::Info),
                )
                .child(
                    Label::new("Editing message")
                        .role(TextRole::Caption)
                        .color(Tone::Info),
                )
                .child(
                    div().flex_1().min_w_0().truncate().child(
                        Label::new(hint)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    ),
                )
                .child(
                    Button::new("composer-edit-cancel", "Cancel")
                        .size(ControlSize::Small)
                        .on_click(cx.listener(|this, _, window, cx| this.cancel_edit(window, cx))),
                )
                .into_any_element(),
        )
    }
}
