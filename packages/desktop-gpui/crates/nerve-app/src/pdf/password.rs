//! The password field of an encrypted PDF: a masked single-line field. The
//! password lives in this struct only (memory, for this view) and is wiped
//! when it is submitted.

use gpui::{
    App, ClipboardItem, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

/// Characters shown per typed character.
const MASK: char = '•';

pub struct PasswordField {
    text: String,
    pub focus: FocusHandle,
}

pub enum KeyOutcome {
    Edited,
    Submit,
    Ignored,
}

impl PasswordField {
    pub fn new(cx: &mut App) -> Self {
        Self {
            text: String::new(),
            focus: cx.focus_handle(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The typed password, leaving the field empty.
    pub fn take(&mut self) -> String {
        std::mem::take(&mut self.text)
    }

    pub fn on_key(&mut self, event: &KeyDownEvent, cx: &App) -> KeyOutcome {
        let key = &event.keystroke;
        let modifiers = key.modifiers;
        match key.key.as_str() {
            "enter" => return KeyOutcome::Submit,
            "backspace" => {
                self.text.pop();
                return KeyOutcome::Edited;
            }
            "v" if modifiers.secondary(cx) => {
                if let Some(text) = cx
                    .read_from_clipboard()
                    .and_then(|item: ClipboardItem| item.text())
                {
                    self.text.push_str(text.trim_end_matches(['\r', '\n']));
                    return KeyOutcome::Edited;
                }
                return KeyOutcome::Ignored;
            }
            _ => {}
        }
        if modifiers.control || modifiers.platform || modifiers.alt {
            return KeyOutcome::Ignored;
        }
        match &key.key_char {
            Some(text) if !text.chars().any(char::is_control) => {
                self.text.push_str(text);
                KeyOutcome::Edited
            }
            _ => KeyOutcome::Ignored,
        }
    }

    pub fn render(&self, window: &Window, cx: &App, error: bool) -> impl IntoElement {
        let c = &cx.theme().colors;
        let focused = self.focus.is_focused(window);
        let shown: SharedString = self.text.chars().map(|_| MASK).collect::<String>().into();
        let border = if error {
            c.destructive.fg
        } else if focused {
            c.border.focused
        } else {
            c.border.default
        };
        h_flex()
            .id("pdf-password-field")
            .role(gpui::Role::TextInput)
            .aria_label("Password")
            .track_focus(&self.focus)
            .on_mouse_down(gpui::MouseButton::Left, {
                let focus = self.focus.clone();
                move |_, window, cx| window.focus(&focus, cx)
            })
            .h(ControlSize::Medium.height())
            .px_2()
            .rounded(radius::MD)
            .border_1()
            .border_color(border)
            .bg(c.surface.well)
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            .overflow_hidden()
            .child(div().min_w_0().child(shown))
            .when(focused, |el| {
                el.child(div().w(px(1.)).h(px(14.)).ml_px().bg(c.text.default))
            })
            .when(self.text.is_empty() && !focused, |el| {
                el.child(div().text_color(c.text.placeholder).child("Password"))
            })
    }
}
