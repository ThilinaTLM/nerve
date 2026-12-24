//! `SectionTab`: a tab that switches the section shown inside one pane (the
//! pull request's Conversation, Commits, …), with an optional state mark,
//! count and trailing detail. Put them in an element with `Role::TabList`.
//! The tabs of the editor strip are [`Tab`](super::Tab).

use gpui::{
    AnyElement, App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, Styled, Window, div, prelude::FluentBuilder,
};

use crate::components::ButtonLike;
use crate::theme::ActiveTheme;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct SectionTab {
    id: ElementId,
    label: SharedString,
    selected: bool,
    count: usize,
    mark: Option<(SharedString, AnyElement)>,
    trailing: Option<AnyElement>,
    on_click: Option<ClickHandler>,
}

impl SectionTab {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            selected: false,
            count: 0,
            mark: None,
            trailing: None,
            on_click: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// How many items the section holds; zero is not shown.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// The section's state as a glyph before the count; `name` says it to a
    /// screen reader.
    pub fn mark(mut self, name: impl Into<SharedString>, glyph: impl IntoElement) -> Self {
        self.mark = Some((name.into(), glyph.into_any_element()));
        self
    }

    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing = Some(element.into_any_element());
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

impl RenderOnce for SectionTab {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().colors.text.muted;
        let mut name = self.label.to_string();
        if self.count > 0 {
            name.push_str(&format!(" {}", self.count));
        }
        if let Some((state, _)) = &self.mark {
            name.push_str(&format!(", {state}"));
        }
        let mut tab = ButtonLike::new(self.id, name)
            .role(Role::Tab)
            .selected(self.selected);
        if let Some(handler) = self.on_click {
            tab = tab.on_click(handler);
        }
        tab.child(self.label)
            .children(self.mark.map(|(_, glyph)| glyph))
            .when(self.count > 0, |el| {
                el.child(div().text_color(muted).child(self.count.to_string()))
            })
            .children(self.trailing)
    }
}
