//! A value setting with wide controls. Without a project column: the title
//! left, one control column right. With one: the title takes the full width
//! and the controls sit below in two halves, User then Project, each
//! `[control][↺ slot]`. A narrow page stacks the halves and names each.

use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::components::{CONTROL_WIDTH, RowText};
use nerve_ui::prelude::*;

use super::{ColumnLabel, USER_COLUMN_TIP, locked_column_tip, project_column_tip};

#[derive(IntoElement)]
pub struct LayerRow {
    text: RowText,
    user: AnyElement,
    project: Option<AnyElement>,
    user_reset: Option<AnyElement>,
    project_reset: Option<AnyElement>,
    stacked: bool,
    switches: bool,
}

impl LayerRow {
    /// `user` alone is the single-control row.
    pub fn new(text: RowText, user: impl IntoElement) -> Self {
        Self {
            text,
            user: user.into_any_element(),
            project: None,
            user_reset: None,
            project_reset: None,
            stacked: false,
            switches: false,
        }
    }

    /// The controls are switches: a single one stays beside the text even
    /// on a narrow page.
    pub fn switches(mut self) -> Self {
        self.switches = true;
        self
    }

    /// Adds the project half.
    pub fn project(mut self, control: impl IntoElement) -> Self {
        self.project = Some(control.into_any_element());
        self
    }

    pub fn user_reset(mut self, reset: Option<impl IntoElement>) -> Self {
        self.user_reset = reset.map(IntoElement::into_any_element);
        self
    }

    pub fn project_reset(mut self, reset: Option<impl IntoElement>) -> Self {
        self.project_reset = reset.map(IntoElement::into_any_element);
        self
    }

    /// Too narrow for the two halves, or for text beside a control.
    pub fn stacked(mut self, stacked: bool) -> Self {
        self.stacked = stacked;
        self
    }
}

fn reset_slot(reset: Option<AnyElement>) -> impl IntoElement {
    h_flex()
        .w(rems(1.75))
        .flex_none()
        .justify_center()
        .children(reset)
}

impl RenderOnce for LayerRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let stacked = self.stacked;
        let Some(project) = self.project else {
            let stacked = stacked && !self.switches;
            let control = h_flex()
                .min_w_0()
                .gap_1()
                .justify_end()
                .when(stacked, |el| el.w_full())
                .when(!stacked, |el| el.flex_none())
                .children(self.user_reset)
                .child(
                    h_flex()
                        .min_w_0()
                        .when(stacked, |el| el.flex_1())
                        .when(!stacked && !self.switches, |el| el.w(rems(CONTROL_WIDTH)))
                        .justify_end()
                        .child(self.user),
                );
            let row = if stacked {
                v_flex().gap_1p5()
            } else {
                h_flex().gap_3()
            };
            return row
                .w_full()
                .min_h(rems(3.))
                .justify_center()
                .px_3()
                .py_2()
                .child(
                    div()
                        .min_w_0()
                        .when(!stacked, |el| el.flex_1())
                        .child(self.text),
                )
                .child(control);
        };
        let muted = cx.theme().colors.text.muted;
        let half = |name: &'static str, control: AnyElement, reset: Option<AnyElement>| {
            h_flex()
                .min_w_0()
                .gap_1()
                .when(!stacked, |el| el.flex_1().flex_basis(rems(0.)))
                .when(stacked, |el| {
                    el.w_full().child(
                        div()
                            .w(rems(3.5))
                            .flex_none()
                            .text_role(TextRole::Caption)
                            .text_color(muted)
                            .child(name),
                    )
                })
                .child(h_flex().flex_1().min_w_0().child(control))
                .child(reset_slot(reset))
        };
        let halves = if stacked {
            v_flex().gap_1p5()
        } else {
            h_flex().gap_3()
        };
        v_flex()
            .w_full()
            .gap_2()
            .px_3()
            .py_2p5()
            .child(self.text)
            .child(
                halves
                    .w_full()
                    .child(half("User", self.user, self.user_reset))
                    .child(half("Project", project, self.project_reset)),
            )
    }
}

/// Quiet labels over the two halves of the rows below, on the line above
/// their card.
#[derive(IntoElement)]
pub struct SplitColumns {
    project: SharedString,
    locked: bool,
}

impl SplitColumns {
    pub fn new(project: impl Into<SharedString>, locked: bool) -> Self {
        Self {
            project: project.into(),
            locked,
        }
    }
}

impl RenderOnce for SplitColumns {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tip = if self.locked {
            locked_column_tip(&self.project)
        } else {
            project_column_tip(&self.project)
        };
        let half = || h_flex().flex_1().flex_basis(rems(0.)).min_w_0();
        // The row's padding plus the card's 1px border.
        h_flex()
            .w_full()
            .gap_3()
            .px(rems(0.8125))
            .text_role(TextRole::Caption)
            .text_color(cx.theme().colors.text.muted)
            .child(half().child(ColumnLabel {
                text: "User",
                tip: USER_COLUMN_TIP.into(),
                locked: false,
            }))
            .child(half().child(ColumnLabel {
                text: "Project",
                tip: tip.into(),
                locked: self.locked,
            }))
    }
}
