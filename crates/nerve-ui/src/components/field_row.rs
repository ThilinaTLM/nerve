//! `FieldRow`: a setting's title, description and a control column of fixed
//! width; `ToggleRow` is one with a switch, `RowGroup` a switch and the rows
//! that refine it, as one setting (the web's `FieldRow`, `ToggleRow` and
//! `SettingsRowGroup`).

use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, rems,
};

use crate::components::Switch;
use crate::style::{StyledExt, TextRole, h_flex, v_flex};
use crate::theme::ActiveTheme;

/// The control column's width (the web's `14rem`).
pub const CONTROL_WIDTH: f32 = 14.;

/// The title and description of a row.
#[derive(IntoElement)]
pub struct RowText {
    title: SharedString,
    description: Option<SharedString>,
    marks: Vec<AnyElement>,
    hint: Option<AnyElement>,
}

impl RowText {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            marks: Vec::new(),
            hint: None,
        }
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// A small mark right after the title.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.marks.push(mark.into_any_element());
        self
    }

    /// A link or note after the description.
    pub fn hint(mut self, hint: impl IntoElement) -> Self {
        self.hint = Some(hint.into_any_element());
        self
    }
}

impl RenderOnce for RowText {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().colors.text.muted;
        let described = self.description.is_some() || self.hint.is_some();
        v_flex()
            .min_w_0()
            .gap_0p5()
            .child(h_flex().gap_1p5().child(self.title).children(self.marks))
            .when(described, |el| {
                el.child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_1()
                        .text_role(TextRole::Caption)
                        .text_color(muted)
                        .children(
                            self.description
                                .map(|d| div().min_w_0().max_w_full().child(d)),
                        )
                        .children(self.hint),
                )
            })
    }
}

#[derive(IntoElement)]
pub struct FieldRow {
    text: RowText,
    control: Option<AnyElement>,
    stacked: bool,
}

impl FieldRow {
    pub fn new(text: RowText) -> Self {
        Self {
            text,
            control: None,
            stacked: false,
        }
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// Text above a full-width control, for a narrow page.
    pub fn stacked(mut self, stacked: bool) -> Self {
        self.stacked = stacked;
        self
    }
}

impl RenderOnce for FieldRow {
    fn render(mut self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        // The control's column would leave no room for the text.
        self.stacked |= crate::phone::is_phone(window);
        let row = if self.stacked {
            v_flex().gap_1p5()
        } else {
            h_flex().gap_3()
        };
        row.w_full()
            .min_h(rems(3.))
            .justify_center()
            .px_3()
            .py_2()
            .child(
                div()
                    .when(!self.stacked, |el| el.flex_1())
                    .min_w_0()
                    .child(self.text),
            )
            .when_some(self.control, |el, control| {
                el.child(
                    h_flex()
                        .min_w_0()
                        .when(self.stacked, |el| el.w_full())
                        .when(!self.stacked, |el| {
                            el.flex_none().w(rems(CONTROL_WIDTH)).justify_end()
                        })
                        .child(control),
                )
            })
    }
}

/// A row with a switch as its control; the switch keeps the row's side even
/// on a narrow page.
#[derive(IntoElement)]
pub struct ToggleRow {
    text: RowText,
    switch: Switch,
}

impl ToggleRow {
    pub fn new(text: RowText, switch: Switch) -> Self {
        Self { text, switch }
    }
}

impl RenderOnce for ToggleRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        h_flex()
            .w_full()
            .min_h(rems(3.))
            .gap_3()
            .px_3()
            .py_2()
            .child(div().flex_1().min_w_0().child(self.text))
            .child(self.switch.hide_label())
    }
}

/// A switch row and the rows that refine it: one setting, with no rule
/// between them.
#[derive(IntoElement, Default)]
pub struct RowGroup {
    rows: Vec<AnyElement>,
}

impl RowGroup {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn row(mut self, row: impl IntoElement) -> Self {
        self.rows.push(row.into_any_element());
        self
    }
}

impl RenderOnce for RowGroup {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        v_flex().w_full().children(
            self.rows
                .into_iter()
                .enumerate()
                // The refining rows sit closer to the row they belong to.
                .map(|(ix, row)| {
                    div()
                        .w_full()
                        .when(ix > 0, |el| el.mt(rems(-0.5)))
                        .child(row)
                }),
        )
    }
}
