//! `Callout`: a message box in one tone with an optional icon, a title, a
//! text line and actions (the web's `Callout`).

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};

use crate::icon::{Icon, IconName};
use crate::style::{IconSize, StyledExt, TextRole, h_flex, radius, v_flex};
use crate::theme::{ActiveTheme, Tone};

#[derive(IntoElement)]
pub struct Callout {
    id: ElementId,
    tone: Tone,
    icon: Option<IconName>,
    title: SharedString,
    text: Option<SharedString>,
    actions: Vec<AnyElement>,
    below: Option<AnyElement>,
}

impl Callout {
    pub fn new(id: impl Into<ElementId>, tone: Tone, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            tone,
            icon: None,
            title: title.into(),
            text: None,
            actions: Vec::new(),
            below: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The second line, under the title.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Content under the text, such as a list of links.
    pub fn below(mut self, element: impl IntoElement) -> Self {
        self.below = Some(element.into_any_element());
        self
    }

    /// A button after the text; call once per button.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for Callout {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tone = cx.theme().status(self.tone);
        h_flex()
            .id(self.id)
            .role(if self.tone == Tone::Destructive {
                Role::Alert
            } else {
                Role::Status
            })
            .aria_label(self.title.clone())
            .w_full()
            .min_w_0()
            .items_start()
            .gap_2()
            .px_2p5()
            .py_2()
            .rounded(radius::MD)
            .border_1()
            .border_color(tone.border)
            .bg(tone.background)
            .text_role(TextRole::Ui)
            .text_color(cx.theme().colors.text.default)
            .when_some(self.icon, |el, icon| {
                el.child(
                    div()
                        .flex_none()
                        .mt_0p5()
                        .child(Icon::new(icon).size(IconSize::Small).color(self.tone)),
                )
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(self.title)
                    .children(self.text)
                    .children(self.below),
            )
            .when(!self.actions.is_empty(), |el| {
                el.child(h_flex().flex_none().gap_1p5().children(self.actions))
            })
    }
}
