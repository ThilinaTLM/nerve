//! `EmptyState`: the centred "nothing here" message of a panel: optional
//! icon, a medium-weight title, a muted caption and an optional action.

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div, prelude::FluentBuilder,
};

use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::style::{IconSize, StyledExt, TextRole, radius};
use crate::theme::ActiveTheme;

#[derive(IntoElement)]
pub struct EmptyState {
    title: SharedString,
    detail: SharedString,
    icon: Option<IconName>,
    action: Option<AnyElement>,
    card: bool,
}

impl EmptyState {
    pub fn new(title: impl Into<SharedString>, detail: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            icon: None,
            action: None,
            card: false,
        }
    }

    /// A bordered card in a page's flow instead of filling a panel; an empty
    /// `detail` shows the title alone.
    pub fn card(mut self) -> Self {
        self.card = true;
        self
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let card = self.card;
        div()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_1()
            .px_6()
            .when(!card, |el| el.flex_1().pb_12())
            .when(card, |el| {
                let c = &cx.theme().colors;
                el.w_full()
                    .py_8()
                    .rounded(radius::LG)
                    .border_1()
                    .border_color(c.border.default)
                    .bg(c.surface.card)
            })
            .children(self.icon.map(|icon| {
                div().mb_1().child(
                    Icon::new(icon)
                        .size(IconSize::Large)
                        .color(TextColor::Placeholder),
                )
            }))
            .child(Label::new(self.title).weight(FontWeight::MEDIUM))
            .when(!self.detail.is_empty(), |el| {
                el.child(
                    div().text_center().child(
                        Label::new(self.detail)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    ),
                )
            })
            .children(self.action.map(|action| div().mt_2().child(action)))
    }
}
