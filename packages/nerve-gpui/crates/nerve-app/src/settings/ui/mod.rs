//! The layer-aware settings primitives (the web's `presentation/settings`):
//! what puts a User and a Project value side by side.

mod agent_notice;
mod entity_row;
mod item_review;
mod layer_row;
mod layers;
mod level_menu;
mod marks;
mod progress;

pub use agent_notice::{AgentNotices, agent_notices};
pub use entity_row::EntityRow;
pub use item_review::{file_review_callout, item_review_callout, item_review_sections};
pub use layer_row::{LayerRow, SplitColumns};
pub use layers::{ColumnLabels, LayerSwitches, Origin, OriginGroup, layer_enabled_table};
pub use level_menu::LevelMenu;
pub use marks::{ChangeIndicator, ProjectColumnsToggle, ProjectOverrideMark};
pub use progress::progress_bar;

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nerve_ui::prelude::*;

pub const USER_COLUMN_TIP: &str =
    "Your setting. Applies in every project unless the project sets its own.";

pub fn project_column_tip(project: &str) -> String {
    format!("Project: settings for {project} only. Follows User until set.")
}

/// Why the User controls are read-only while the user's file is not trusted.
pub const LOCKED_USER_TIP: &str = "In effect now. Your agent settings file is not trusted, so \
    this can't be changed here.";

/// Why a project column is disabled: its settings file is not trusted yet.
pub fn locked_column_tip(project: &str) -> String {
    format!("Not applied until you review {project}'s settings file")
}

/// One quiet column label with its explanation; the locked project column
/// carries the one lock.
#[derive(IntoElement)]
struct ColumnLabel {
    text: &'static str,
    tip: SharedString,
    locked: bool,
}

impl RenderOnce for ColumnLabel {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .id(self.text)
            .h_flex()
            .gap_1()
            .when(self.locked, |el| {
                el.child(Icon::new(IconName::Lock).size(IconSize::XSmall))
            })
            .child(self.text)
            .tooltip(Tooltip::text(self.tip))
    }
}

/// A compact button as a link after a row's description: its text starts where
/// the description's does, with the border and padding hanging left of it.
pub fn hanging_link(button: nerve_ui::components::Button) -> gpui::Div {
    use gpui::{ParentElement as _, Styled as _, div, px, rems};
    div()
        .ml(px(-1.))
        .child(div().ml(rems(-0.375)).child(button))
}
