//! `panel_card`: the surface of one item in a side panel's list of cards (a
//! pull request, a note): raised over the dock, without an outline.

use gpui::{App, Div, Styled};

use crate::style::{StyledExt, TextRole, radius};
use crate::theme::ActiveTheme;

/// The card's surface, radius and padding. The owner adds role, focus, hover
/// and content.
pub fn panel_card(cx: &App) -> Div {
    gpui::div()
        .v_flex()
        .min_w_0()
        .gap_1()
        .px_2p5()
        .py_2()
        .rounded(radius::MD)
        .bg(cx.theme().colors.surface.card)
        .text_role(TextRole::Ui)
}
