//! `CopyButton`: a ghost icon button that copies text to the clipboard and
//! confirms with a green check for [`COPIED_DURATION`]. It owns the clipboard
//! write, the confirmation state and its reset timer, so callers only pass
//! the text.

use std::time::Duration;

use gpui::{
    App, ClipboardItem, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div,
};

use crate::components::{ButtonLike, Tooltip};
use crate::icon::{Icon, IconName};
use crate::label::TextColor;
use crate::style::{ControlSize, IconSize};
use crate::theme::Tone;

/// How long a copy button shows its confirmation.
pub const COPIED_DURATION: Duration = Duration::from_millis(1500);

/// The confirmation state. Each copy starts a new generation, so an earlier
/// copy's timer cannot clear the confirmation of a later one.
#[derive(Default)]
struct CopyState {
    copied: bool,
    generation: u32,
}

impl CopyState {
    /// Marks the text copied and returns the generation its reset belongs to.
    fn start(&mut self) -> u32 {
        self.copied = true;
        self.generation += 1;
        self.generation
    }

    /// Clears the confirmation unless a later copy replaced `generation`.
    /// Returns whether it changed.
    fn finish(&mut self, generation: u32) -> bool {
        let current = self.copied && self.generation == generation;
        if current {
            self.copied = false;
        }
        current
    }
}

#[derive(IntoElement)]
pub struct CopyButton {
    id: ElementId,
    text: SharedString,
    label: SharedString,
    icon: IconName,
    size: ControlSize,
    reveal_group: Option<SharedString>,
    children: Vec<gpui::AnyElement>,
}

impl CopyButton {
    /// Copies `text`; empty text does nothing. The label is the accessible
    /// name and tooltip while idle ("Copy" until [`Self::label`]).
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            label: "Copy".into(),
            icon: IconName::Copy,
            size: ControlSize::Small,
            reveal_group: None,
            children: Vec::new(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// The idle icon, when it says better what is copied (a link).
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = icon;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// See [`ButtonLike::visible_on_hover`].
    pub fn visible_on_hover(mut self, group: impl Into<SharedString>) -> Self {
        self.reveal_group = Some(group.into());
        self
    }
}

/// Children make it a muted content button (for example a copyable id) with
/// the icon after them, instead of a square icon button.
impl ParentElement for CopyButton {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.children.extend(elements)
    }
}

impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state =
            window.use_keyed_state((self.id.clone(), "copied"), cx, |_, _| CopyState::default());
        let copied = state.read(cx).copied;
        let name: SharedString = if copied {
            "Copied".into()
        } else {
            self.label.clone()
        };
        let icon_size = match self.size {
            ControlSize::Compact => IconSize::XSmall,
            _ => IconSize::Small,
        };
        let icon = Icon::new(if copied { IconName::Check } else { self.icon })
            .size(icon_size)
            .color(if copied {
                TextColor::Status(Tone::Success)
            } else {
                TextColor::Muted
            });

        let text = self.text;
        let on_click = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            if text.is_empty() {
                return;
            }
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            let generation = state.update(cx, |state, cx| {
                cx.notify();
                state.start()
            });
            let state = state.clone();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(COPIED_DURATION).await;
                state.update(cx, |state, cx| {
                    if state.finish(generation) {
                        cx.notify();
                    }
                });
            })
            .detach();
        };

        let has_content = !self.children.is_empty();
        let mut button = ButtonLike::new(self.id.clone(), name.clone())
            .size(self.size)
            .on_click(on_click);
        if has_content {
            button = button.muted();
        } else {
            button = button.square();
        }
        if let Some(group) = self.reveal_group {
            button = button.visible_on_hover(group);
        }
        div()
            .id((self.id, "tip"))
            .flex_none()
            .tooltip(Tooltip::text(name))
            .child(button.children(self.children).child(icon))
    }
}

#[cfg(test)]
#[path = "tests/copy_button.rs"]
mod tests;
