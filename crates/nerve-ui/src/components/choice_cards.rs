use std::rc::Rc;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Toggled, Window, div, prelude::FluentBuilder,
    rems,
};

use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::phone::touch_sizes;
use crate::style::{IconSize, StyledExt, TextRole, h_flex, radius};
use crate::theme::ActiveTheme;

type SelectHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App) + 'static>;

/// One card of [`ChoiceCards`].
pub struct ChoiceCard {
    value: SharedString,
    label: SharedString,
    detail: Option<SharedString>,
    icon: Option<IconName>,
    preview: Option<AnyElement>,
}

impl ChoiceCard {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            detail: None,
            icon: None,
            preview: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Shows what the choice looks like, above the label.
    pub fn preview(mut self, preview: impl IntoElement) -> Self {
        self.preview = Some(preview.into_any_element());
        self
    }
}

/// One choice out of a few that are easier to pick by looking at them: cards
/// with a preview, side by side. A [`SegmentedControl`](super::SegmentedControl)
/// switches a view instead, and a [`RadioGroup`](super::RadioGroup) lists
/// options that only text explains.
#[derive(IntoElement)]
pub struct ChoiceCards {
    id: SharedString,
    name: SharedString,
    cards: Vec<ChoiceCard>,
    selected: Option<SharedString>,
    columns: Option<usize>,
    on_select: Option<SelectHandler>,
}

impl ChoiceCards {
    /// `name` is the group's accessible name.
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            cards: Vec::new(),
            selected: None,
            columns: None,
            on_select: None,
        }
    }

    pub fn cards(mut self, cards: impl IntoIterator<Item = ChoiceCard>) -> Self {
        self.cards.extend(cards);
        self
    }

    pub fn selected(mut self, value: Option<impl Into<SharedString>>) -> Self {
        self.selected = value.map(Into::into);
        self
    }

    /// As many equal columns. By default as many as fit.
    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = Some(columns.max(1));
        self
    }

    /// Called with the chosen card's value; not called for the selected one.
    pub fn on_select(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ChoiceCards {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let gap = rems(if touch_sizes() { 0.625 } else { 0.5 });
        let columns = self.columns;
        let mut cards = self.cards.into_iter().map(|card| {
            let selected = self.selected.as_ref() == Some(&card.value);
            let handler = self.on_select.clone().filter(|_| !selected);
            let value = card.value.clone();
            div()
                .id(SharedString::from(format!("{}-{}", self.id, card.value)))
                .role(Role::RadioButton)
                .aria_label(card.label.clone())
                .aria_toggled(if selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .tab_index(0)
                .cursor_pointer()
                .map(|el| match columns {
                    Some(_) => el.flex_1().min_w_0(),
                    None => el.w(rems(13.)).flex_grow(1.),
                })
                .v_flex()
                .gap_1p5()
                .p_2()
                .rounded(radius::LG)
                .border_1()
                .border_color(if selected {
                    c.border.focused
                } else {
                    c.border.default
                })
                .when(selected, |el| el.bg(c.ghost.selected))
                .hover(|el| el.bg(c.ghost.hover))
                .active(|el| el.bg(c.ghost.active))
                .focus_visible(|el| el.border_color(c.border.focused))
                .when_some(handler, |el, handler| {
                    el.on_click(move |_, window, cx| handler(&value, window, cx))
                })
                .children(card.preview)
                .child(
                    h_flex()
                        .w_full()
                        .gap_1p5()
                        .children(card.icon.map(|icon| Icon::new(icon).size(IconSize::Small)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Label::new(card.label).truncate()),
                        )
                        .when(selected, |el| {
                            el.child(
                                Icon::new(IconName::Check)
                                    .size(IconSize::Small)
                                    .color(TextColor::Accent),
                            )
                        }),
                )
                .children(card.detail.map(|detail| {
                    div()
                        .text_role(TextRole::Caption)
                        .text_color(c.text.muted)
                        .child(detail)
                }))
                .into_any_element()
        });
        let group = div()
            .id(self.id.clone())
            .role(Role::RadioGroup)
            .aria_label(self.name)
            .w_full();
        let Some(columns) = columns else {
            return group
                .h_flex()
                .flex_wrap()
                .items_stretch()
                .gap(gap)
                .children(cards);
        };
        let mut rows = Vec::new();
        loop {
            let mut row: Vec<AnyElement> = cards.by_ref().take(columns).collect();
            if row.is_empty() {
                break;
            }
            // The last row keeps the others' widths.
            row.resize_with(columns, || div().flex_1().into_any_element());
            rows.push(h_flex().w_full().items_stretch().gap(gap).children(row));
        }
        group.v_flex().gap(gap).children(rows)
    }
}
