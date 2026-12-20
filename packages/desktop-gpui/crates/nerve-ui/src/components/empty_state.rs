//! `EmptyState`: the centred "nothing here" message of a panel: optional
//! icon, a medium-weight title, a muted caption and an optional action.

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div,
};

use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::style::{IconSize, StyledExt, TextRole};

#[derive(IntoElement)]
pub struct EmptyState {
    title: SharedString,
    detail: SharedString,
    icon: Option<IconName>,
    action: Option<AnyElement>,
}

impl EmptyState {
    pub fn new(title: impl Into<SharedString>, detail: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            icon: None,
            action: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// An element (usually a button) below the caption.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_1()
            .px_6()
            .pb_12()
            .children(self.icon.map(|icon| {
                div().mb_1().child(
                    Icon::new(icon)
                        .size(IconSize::Large)
                        .color(TextColor::Placeholder),
                )
            }))
            .child(Label::new(self.title).weight(FontWeight::MEDIUM))
            .child(
                div().text_center().child(
                    Label::new(self.detail)
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                ),
            )
            .children(self.action.map(|action| div().mt_2().child(action)))
    }
}
