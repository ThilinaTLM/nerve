use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::icon::{Icon, IconName};
use crate::style::{CONTROL_HEIGHT, StyledExt, TextRole, radius};
use crate::theme::ActiveTheme;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A navigation row: leading icon, title, trailing slot. Selection is the
/// brand tint plus a primary leading icon, never a weight change.
#[derive(IntoElement)]
pub struct ListRow {
    id: ElementId,
    title: SharedString,
    icon: Option<IconName>,
    leading: Option<AnyElement>,
    trailing: Option<AnyElement>,
    selected: bool,
    indent: usize,
    on_click: Option<ClickHandler>,
}

impl ListRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            leading: None,
            trailing: None,
            selected: false,
            indent: 0,
            on_click: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A custom leading element (status dot, spinner) instead of an icon.
    pub fn leading(mut self, el: impl IntoElement) -> Self {
        self.leading = Some(el.into_any_element());
        self
    }

    pub fn trailing(mut self, el: impl IntoElement) -> Self {
        self.trailing = Some(el.into_any_element());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn indent(mut self, level: usize) -> Self {
        self.indent = level;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ListRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let hover = c.hover;
        let icon_color = if self.selected {
            c.primary
        } else {
            c.muted_foreground
        };
        div()
            .id(self.id)
            .role(Role::ListItem)
            .aria_label(self.title.clone())
            .aria_selected(self.selected)
            .flex()
            .items_center()
            .gap_2()
            .h(CONTROL_HEIGHT)
            .pl(px(8. + 14. * self.indent as f32))
            .pr(px(6.))
            .rounded(radius::MD)
            .text_role(TextRole::Ui)
            .text_color(c.foreground)
            .cursor_pointer()
            .when(self.selected, |el| el.bg(c.selected))
            .when(!self.selected, |el| el.hover(move |s| s.bg(hover)))
            .when_some(self.icon, |el, icon| {
                el.child(Icon::new(icon).size(px(14.)).color(icon_color))
            })
            .when_some(self.leading, |el, leading| {
                el.child(
                    div()
                        .flex()
                        .flex_none()
                        .w(px(14.))
                        .justify_center()
                        .child(leading),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(self.title),
            )
            .when_some(self.trailing, |el, trailing| el.child(trailing))
            .when_some(self.on_click, |el, handler| el.on_click(handler))
    }
}
