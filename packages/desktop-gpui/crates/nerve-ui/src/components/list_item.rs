use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, Styled, Window, div, prelude::FluentBuilder, rems,
};

use crate::components::ButtonLike;
use crate::style::{ControlSize, StyledExt};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A row in a list or tree, built on [`ButtonLike`]: `start` slot (glyph,
/// icon), title, `end` slot (meta such as a time), and an `end_on_hover`
/// slot that replaces `end` while the row is hovered (row actions).
/// Selection is a tint, never a weight change.
#[derive(IntoElement)]
pub struct ListItem {
    id: ElementId,
    title: SharedString,
    start: Option<AnyElement>,
    end: Option<AnyElement>,
    end_on_hover: Option<AnyElement>,
    selected: bool,
    indent: usize,
    on_click: Option<ClickHandler>,
}

impl ListItem {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            start: None,
            end: None,
            end_on_hover: None,
            selected: false,
            indent: 0,
            on_click: None,
        }
    }

    pub fn start(mut self, el: impl IntoElement) -> Self {
        self.start = Some(el.into_any_element());
        self
    }

    pub fn end(mut self, el: impl IntoElement) -> Self {
        self.end = Some(el.into_any_element());
        self
    }

    pub fn end_on_hover(mut self, el: impl IntoElement) -> Self {
        self.end_on_hover = Some(el.into_any_element());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Tree depth; each level indents 12px.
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

impl RenderOnce for ListItem {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let group: SharedString = format!("list-item-{:?}", self.id).into();
        let has_hover_slot = self.end_on_hover.is_some();
        let mut base = ButtonLike::new(self.id, self.title.clone())
            .role(Role::ListItem)
            .size(ControlSize::Medium)
            .selected(self.selected)
            .full_width();
        if let Some(handler) = self.on_click {
            base = base.on_click(handler);
        }
        let row = div()
            .h_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(div().flex_none().w(rems(0.75 * self.indent as f32)))
            .when_some(self.start, |el, start| {
                el.child(
                    div()
                        .h_flex()
                        .flex_none()
                        .w(rems(0.875))
                        .justify_center()
                        .child(start),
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
            .when_some(self.end, |el, end| {
                el.child(
                    div()
                        .flex_none()
                        .when(has_hover_slot, |el| {
                            el.group_hover(group.clone(), |s| s.invisible())
                        })
                        .child(end),
                )
            })
            .when_some(self.end_on_hover, |el, actions| {
                el.child(
                    div()
                        .flex_none()
                        .invisible()
                        .group_hover(group.clone(), |s| s.visible())
                        .child(actions),
                )
            });
        div().group(group.clone()).w_full().child(base.child(row))
    }
}
