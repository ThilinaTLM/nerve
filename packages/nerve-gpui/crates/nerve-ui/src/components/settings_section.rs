//! `SettingsSection`: a heading outside a bordered card, the web's
//! `PageSection`. `divided` draws hairline-separated rows.

use gpui::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder,
};

use crate::components::Tooltip;
use crate::icon::{Icon, IconName};
use crate::style::{IconSize, StyledExt, TextRole, h_flex, radius, v_flex};
use crate::theme::ActiveTheme;

#[derive(IntoElement)]
pub struct SettingsSection {
    id: ElementId,
    title: SharedString,
    description: Option<SharedString>,
    info: Option<SharedString>,
    above: Option<AnyElement>,
    actions: Vec<AnyElement>,
    rows: Vec<AnyElement>,
    divided: bool,
    surface: bool,
}

impl SettingsSection {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            info: None,
            above: None,
            actions: Vec::new(),
            rows: Vec::new(),
            divided: false,
            surface: true,
        }
    }

    /// One muted line under the heading.
    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Longer detail in a tooltip beside the title.
    pub fn info(mut self, text: impl Into<SharedString>) -> Self {
        self.info = Some(text.into());
        self
    }

    /// A line directly above the card (column labels).
    pub fn above(mut self, element: impl IntoElement) -> Self {
        self.above = Some(element.into_any_element());
        self
    }

    /// Quiet buttons at the right of the heading.
    pub fn action(mut self, element: impl IntoElement) -> Self {
        self.actions.push(element.into_any_element());
        self
    }

    /// Hairlines between the rows.
    pub fn divided(mut self) -> Self {
        self.divided = true;
        self
    }

    /// Without the card, for a list that draws its own surface.
    pub fn bare(mut self) -> Self {
        self.surface = false;
        self
    }

    /// Adds one row.
    pub fn row(mut self, row: impl IntoElement) -> Self {
        self.rows.push(row.into_any_element());
        self
    }

    /// Adds a row that may not apply.
    pub fn rows(mut self, rows: impl IntoIterator<Item = AnyElement>) -> Self {
        self.rows.extend(rows);
        self
    }
}

impl RenderOnce for SettingsSection {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let heading = h_flex()
            .gap_1()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.title.clone()),
            )
            .when_some(self.info, |el, info| {
                el.child(
                    div()
                        .id("info")
                        .role(Role::Image)
                        .aria_label(SharedString::from(format!("About {}", self.title)))
                        .tab_index(0)
                        .child(Icon::new(IconName::Info).size(IconSize::Small))
                        .tooltip(Tooltip::text(info)),
                )
            });
        let divided = self.divided;
        let border = c.border.variant;
        v_flex()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.title)
            .w_full()
            .gap_1p5()
            .text_role(TextRole::Ui)
            .child(
                h_flex()
                    .items_end()
                    .gap_2()
                    .child(v_flex().flex_1().min_w_0().child(heading).when_some(
                        self.description,
                        |el, text| {
                            el.child(
                                div()
                                    .text_role(TextRole::Caption)
                                    .text_color(c.text.muted)
                                    .child(text),
                            )
                        },
                    ))
                    .children(self.actions),
            )
            .children(self.above)
            .child(
                v_flex()
                    .w_full()
                    .when(self.surface, |el| {
                        el.rounded(radius::LG)
                            .border_1()
                            .border_color(c.border.default)
                            .bg(c.surface.card)
                    })
                    .children(self.rows.into_iter().enumerate().map(move |(ix, row)| {
                        div()
                            .w_full()
                            .when(divided && ix > 0, |el| el.border_t_1().border_color(border))
                            .child(row)
                    })),
            )
    }
}
