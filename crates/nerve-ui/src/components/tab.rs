//! `Tab`: the editor tab of a strip (the Electron editor tab): status glyph,
//! title and a close button. The selected tab is the editor surface filling the
//! track; the others are muted until hovered. The caller
//! adds interaction (click, drag, tooltip) through the element traits.

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, InteractiveElement, Interactivity, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, rems,
};

use crate::components::Tooltip;
use crate::icon::{Icon, IconName};
use crate::label::TextColor;
use crate::style::{IconSize, StyledExt, TextRole, radius};
use crate::theme::ActiveTheme;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Width of a tab; long titles truncate.
const TAB_WIDTH: gpui::Rems = rems(11.5);

#[derive(IntoElement)]
pub struct Tab {
    base: Stateful<Div>,
    title: SharedString,
    selected: bool,
    italic: bool,
    glyph: Option<AnyElement>,
    mark: Option<AnyElement>,
    glyph_button: Option<(ElementId, SharedString, AnyElement, ClickHandler)>,
    close: Option<(ElementId, SharedString, ClickHandler)>,
}

impl Tab {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            base: div().id(id),
            title: title.into(),
            selected: false,
            italic: false,
            glyph: None,
            mark: None,
            glyph_button: None,
            close: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// An italic title marks a preview tab, which the next preview replaces.
    pub fn italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    /// The status glyph at the start.
    pub fn glyph(mut self, glyph: impl IntoElement) -> Self {
        self.glyph = Some(glyph.into_any_element());
        self
    }

    /// A small mark before the title, beside the glyph.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }

    /// A button in the leading glyph slot: `glyph` shows inside it, `label` is
    /// its accessible name and tooltip, and a click runs `handler` (which calls
    /// `cx.stop_propagation()` so the tab is not selected).
    pub fn glyph_button(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        glyph: impl IntoElement,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.glyph_button = Some((
            id.into(),
            label.into(),
            glyph.into_any_element(),
            Box::new(handler),
        ));
        self
    }

    /// Show a close button (`id`, accessible `label`) that runs `handler`.
    pub fn on_close(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.close = Some((id.into(), label.into(), Box::new(handler)));
        self
    }
}

impl InteractiveElement for Tab {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl StatefulInteractiveElement for Tab {}

/// Children are laid out before the title; for gesture areas.
impl ParentElement for Tab {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.base.extend(elements);
    }
}

impl RenderOnce for Tab {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let hover = c.ghost.hover;
        let hover_fg = c.text.default;
        let focus = c.border.focused;
        let danger = (c.destructive.background, c.destructive.fg);
        self.base
            .role(Role::Tab)
            .aria_label(self.title.clone())
            .aria_selected(self.selected)
            .tab_index(0)
            .relative()
            .flex_none()
            .w(TAB_WIDTH)
            .h_flex()
            .border_r_1()
            .border_color(c.border.variant)
            .text_role(TextRole::Ui)
            .cursor_pointer()
            .map(|el| {
                if self.selected {
                    el.bg(c.surface.editor).text_color(c.text.default)
                } else {
                    el.border_b_1()
                        .text_color(c.text.muted)
                        .hover(move |s| s.bg(hover).text_color(hover_fg))
                }
            })
            .focus_visible(move |s| s.border_1().border_color(focus))
            .child(
                div()
                    .flex_none()
                    .w(rems(1.375))
                    .pl_1p5()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when_some(self.glyph_button, |el, (id, label, glyph, handler)| {
                        el.child(
                            div()
                                .id(id)
                                .role(Role::Button)
                                .aria_label(label.clone())
                                .tooltip(Tooltip::text(label))
                                .size(rems(1.15))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(radius::SM)
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover))
                                .on_click(handler)
                                .child(glyph),
                        )
                    })
                    .when_some(self.glyph, |el, glyph| el.child(glyph)),
            )
            .when_some(self.mark, |el, mark| {
                el.child(div().flex_none().flex().items_center().pl_1().child(mark))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px_1()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .when(self.italic, |el| el.italic())
                    .child(self.title),
            )
            .when_some(self.close, |el, (id, label, handler)| {
                // The full tab height, dimmed until hovered, red on hover.
                el.child(
                    div()
                        .id(id)
                        .role(Role::Button)
                        .aria_label(label)
                        .flex_none()
                        .w(rems(1.375))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.62)
                        .hover(move |s| s.opacity(1.).bg(danger.0).text_color(danger.1))
                        .on_click(handler)
                        .child(
                            Icon::new(IconName::X)
                                .size(IconSize::Small)
                                .color(TextColor::Default),
                        ),
                )
            })
    }
}
