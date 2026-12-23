//! `DetailRow`: one dense fact in a [`PageList`](super::PageList): a small
//! mark, a title, an optional muted line under it and trailing text. For
//! sidebars, where a [`PageItem`](super::PageItem) is too tall. A row with
//! `on_open` is a button.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};

use crate::components::Tooltip;
use crate::style::{StyledExt, TextRole, h_flex, v_flex};
use crate::theme::ActiveTheme;

type Handler = Box<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct DetailRow {
    id: SharedString,
    title: SharedString,
    truncate: bool,
    leading: Option<AnyElement>,
    detail: Option<SharedString>,
    trailing: Option<AnyElement>,
    on_open: Option<(SharedString, Handler)>,
}

impl DetailRow {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            truncate: false,
            leading: None,
            detail: None,
            trailing: None,
            on_open: None,
        }
    }

    /// Cuts a long title (a name) off at one line and shows it in full on
    /// hover; other titles wrap.
    pub fn truncate(mut self) -> Self {
        self.truncate = true;
        self
    }

    /// An icon or avatar, centred on the title.
    pub fn leading(mut self, mark: impl IntoElement) -> Self {
        self.leading = Some(mark.into_any_element());
        self
    }

    /// A muted line under the title, which wraps.
    pub fn detail(mut self, text: impl Into<SharedString>) -> Self {
        self.detail = Some(text.into());
        self
    }

    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing = Some(element.into_any_element());
        self
    }

    /// Makes the whole row a button; `label` names what it does.
    pub fn on_open(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open = Some((label.into(), Box::new(handler)));
        self
    }
}

impl RenderOnce for DetailRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let hover = c.ghost.hover;
        let line = TextRole::Ui.line_height();
        let name = match &self.detail {
            Some(detail) => SharedString::from(format!("{}, {detail}", self.title)),
            None => self.title.clone(),
        };
        let row = h_flex()
            .id(self.id.clone())
            .w_full()
            .min_w_0()
            .items_start()
            .gap_2()
            .px_3()
            .py_1p5()
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            .children(
                self.leading
                    .map(|mark| h_flex().flex_none().h(line).child(mark)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .id(SharedString::from(format!("{}-title", self.id)))
                            .when(self.truncate, |el| {
                                el.truncate().tooltip(Tooltip::text(self.title.clone()))
                            })
                            .child(self.title),
                    )
                    .when_some(self.detail, |el, detail| {
                        el.child(
                            div()
                                .text_role(TextRole::Caption)
                                .text_color(c.text.muted)
                                .child(detail),
                        )
                    }),
            )
            .children(
                self.trailing
                    .map(|el| h_flex().flex_none().h(line).child(el)),
            );
        match self.on_open {
            Some((label, handler)) => row
                .role(Role::Button)
                .aria_label(label)
                .tab_index(0)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .focus_visible(move |s| s.bg(hover))
                .on_click(move |_, window, cx| handler(window, cx))
                .into_any_element(),
            None => row.role(Role::ListItem).aria_label(name).into_any_element(),
        }
    }
}
