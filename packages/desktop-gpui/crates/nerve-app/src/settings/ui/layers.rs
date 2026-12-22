//! The layered list pieces (the web's `LayerCells`, `ColumnLabels`,
//! `LayerSwitches`, `OriginGroup` and `LayerEnabledTable`): a User and a
//! Project switch per row, in equal fixed cells under quiet column labels.

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, rems,
};
use nerve_ui::components::{EmptyState, PageItem, PageList};
use nerve_ui::prelude::*;

use super::{ColumnLabel, USER_COLUMN_TIP, locked_column_tip, project_column_tip};
use crate::settings::layered::Layer;

/// The width of one layer column, the same in every layered table.
const CELL: f32 = 6.;

type LayerHandler = Rc<dyn Fn(Layer, bool, &mut Window, &mut App)>;

fn cell(content: Option<AnyElement>) -> impl IntoElement {
    h_flex()
        .w(rems(CELL))
        .flex_none()
        .justify_center()
        .children(content)
}

/// `[User] [Project]`; without a project only the User cell.
#[derive(IntoElement)]
pub struct LayerCells {
    project: bool,
    user_cell: Option<AnyElement>,
    project_cell: Option<AnyElement>,
}

impl LayerCells {
    pub fn new(project: bool) -> Self {
        Self {
            project,
            user_cell: None,
            project_cell: None,
        }
    }

    pub fn user(mut self, element: impl IntoElement) -> Self {
        self.user_cell = Some(element.into_any_element());
        self
    }

    pub fn project(mut self, element: impl IntoElement) -> Self {
        self.project_cell = Some(element.into_any_element());
        self
    }
}

impl RenderOnce for LayerCells {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        h_flex()
            .flex_none()
            .child(cell(self.user_cell))
            .when(self.project, |el| el.child(cell(self.project_cell)))
    }
}

/// "User" and "Project" over the cells of the rows below.
#[derive(IntoElement)]
pub struct ColumnLabels {
    project: SharedString,
    chevron: bool,
    project_only: bool,
    locked: bool,
}

impl ColumnLabels {
    /// `project` is the open project's name.
    pub fn new(project: impl Into<SharedString>) -> Self {
        Self {
            project: project.into(),
            chevron: false,
            project_only: false,
            locked: false,
        }
    }

    /// Reserves the rows' chevron slot.
    pub fn chevron(mut self, chevron: bool) -> Self {
        self.chevron = chevron;
        self
    }

    /// Project-defined rows: no User label, the same width.
    pub fn project_only(mut self, project_only: bool) -> Self {
        self.project_only = project_only;
        self
    }

    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }
}

impl RenderOnce for ColumnLabels {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tip = if self.locked {
            locked_column_tip(&self.project)
        } else {
            project_column_tip(&self.project)
        };
        let mut cells = LayerCells::new(true).project(ColumnLabel {
            text: "Project",
            tip: tip.into(),
            locked: self.locked,
        });
        if !self.project_only {
            cells = cells.user(ColumnLabel {
                text: "User",
                tip: USER_COLUMN_TIP.into(),
                locked: false,
            });
        }
        h_flex()
            .flex_none()
            .text_role(TextRole::Caption)
            .text_color(cx.theme().colors.text.muted)
            .child(cells)
            // The row's gap and chevron slot.
            .when(self.chevron, |el| {
                el.child(div().ml_2().w(rems(1.)).flex_none())
            })
    }
}

/// The project half of [`LayerSwitches`].
struct ProjectLayer {
    name: SharedString,
    value: bool,
    set: bool,
}

/// The two switches a layered row ends with, each showing the value that
/// applies at that layer. It only reports intent; the page decides what that
/// writes. Put it in [`PageItem::meta`].
#[derive(IntoElement)]
pub struct LayerSwitches {
    id: SharedString,
    name: SharedString,
    user: bool,
    project: Option<ProjectLayer>,
    project_only: bool,
    pending: bool,
    inapplicable: bool,
    locked: bool,
    user_locked: bool,
    disabled: bool,
    on_change: Option<LayerHandler>,
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

impl LayerSwitches {
    /// `name` names the item in the switches' accessible labels.
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, user: bool) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            user,
            project: None,
            project_only: false,
            pending: false,
            inapplicable: false,
            locked: false,
            user_locked: false,
            disabled: false,
            on_change: None,
        }
    }

    /// Adds the project column: the value that applies there and whether the
    /// project sets it itself.
    pub fn project(mut self, project: impl Into<SharedString>, value: bool, set: bool) -> Self {
        self.project = Some(ProjectLayer {
            name: project.into(),
            value,
            set,
        });
        self
    }

    /// Defined by the project: there is no User layer.
    pub fn project_only(mut self, project_only: bool) -> Self {
        self.project_only = project_only;
        self
    }

    /// Waiting for review: no switches, the row says why.
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// The project layer does not apply; a badge on the row says why.
    pub fn inapplicable(mut self, inapplicable: bool) -> Self {
        self.inapplicable = inapplicable;
        self
    }

    /// The project's settings file is not trusted: its switch is disabled and
    /// shows User's value.
    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    /// The user's settings file is not trusted: its switch is disabled and
    /// shows the value in effect.
    pub fn user_locked(mut self, locked: bool) -> Self {
        self.user_locked = locked;
        self
    }

    /// While a layer is being saved.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(Layer, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for LayerSwitches {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let id = self.id;
        let handler = self.on_change;
        let switch = |layer: Layer, label: String, value: bool, disabled: bool, tip: String| {
            let part = match layer {
                Layer::User => "user",
                Layer::Project => "project",
            };
            let handler = handler.clone();
            div()
                .id(SharedString::from(format!("{id}-{part}-tip")))
                .child(
                    Switch::new(SharedString::from(format!("{id}-{part}")), label, value)
                        .hide_label()
                        .disabled(disabled)
                        .on_toggle(move |on, window, cx| {
                            if let Some(handler) = &handler {
                                handler(layer, on, window, cx)
                            }
                        }),
                )
                .tooltip(Tooltip::text(tip))
        };
        let project = self.project;
        let mut cells = LayerCells::new(project.is_some());
        let user_locked = self.user_locked;
        if !self.pending && !self.project_only {
            let scope = if project.is_some() {
                " that doesn't set its own"
            } else {
                ""
            };
            cells = cells.user(switch(
                Layer::User,
                format!("{} at User level", self.name),
                self.user,
                self.disabled || user_locked,
                if user_locked {
                    super::LOCKED_USER_TIP.to_string()
                } else {
                    format!("User: {} in every project{scope}", on_off(self.user))
                },
            ));
        }
        if let Some(project) = project
            && !self.pending
            && !self.inapplicable
        {
            let label = format!("{} in this project", self.name);
            cells = cells.project(if self.locked {
                switch(
                    Layer::Project,
                    label,
                    self.user,
                    true,
                    locked_column_tip(&project.name),
                )
            } else {
                let tip = if project.set {
                    format!(
                        "Project: set here. Switch to {} to follow User again.",
                        on_off(self.user)
                    )
                } else {
                    format!("Project: follows User ({})", on_off(self.user))
                };
                switch(Layer::Project, label, project.value, self.disabled, tip)
            });
        }
        cells
    }
}

/// Where a group of items comes from. Lists order groups Project, User, other
/// sources, Built-in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Project,
    User,
    Builtin,
    AgentBrowser,
    BrowserValet,
    Extension(SharedString),
}

impl Origin {
    pub fn label(&self) -> SharedString {
        match self {
            Origin::Project => "Project".into(),
            Origin::User => "User".into(),
            Origin::Builtin => "Built-in".into(),
            Origin::AgentBrowser => "Agent Browser".into(),
            Origin::BrowserValet => "Browser Valet".into(),
            Origin::Extension(name) => name.clone(),
        }
    }

    pub fn tip(&self, project: Option<&str>) -> String {
        match self {
            Origin::Project => format!(
                "Defined in {name}'s .nerve folder and shared with everyone who opens the \
                 repository. Only exists in {name}.",
                name = project.unwrap_or("the project")
            ),
            Origin::User => "Defined in your Nerve home. Available in every project.".into(),
            Origin::Builtin => "Comes with Nerve.".into(),
            Origin::AgentBrowser => "Provided by Agent Browser.".into(),
            Origin::BrowserValet => {
                "Provided by Browser Valet (bvl). Drives your own Chrome.".into()
            }
            Origin::Extension(name) => format!("Provided by {name}."),
        }
    }

    fn icon(&self) -> IconName {
        match self {
            Origin::Project => IconName::BriefcaseBusiness,
            Origin::User => IconName::CircleUser,
            Origin::Builtin => IconName::Package,
            Origin::AgentBrowser => IconName::SkillAgentBrowser,
            Origin::BrowserValet => IconName::SkillBrowserValet,
            Origin::Extension(_) => IconName::Blocks,
        }
    }
}

/// One origin's caption (icon, name, count, column labels) above its rows. A
/// group of no rows is hidden unless it has empty text.
#[derive(IntoElement)]
pub struct OriginGroup {
    origin: Origin,
    project: Option<SharedString>,
    rows: Vec<PageItem>,
    layers: bool,
    locked: bool,
    icon: Option<IconName>,
    note: Option<SharedString>,
    action: Option<AnyElement>,
    empty: Option<(SharedString, SharedString, Option<AnyElement>)>,
}

impl OriginGroup {
    /// `project` is the open project's name; without one there is no project
    /// column.
    pub fn new(origin: Origin, project: Option<SharedString>) -> Self {
        Self {
            origin,
            project,
            rows: Vec::new(),
            layers: true,
            locked: false,
            icon: None,
            note: None,
            action: None,
            empty: None,
        }
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = PageItem>) -> Self {
        self.rows.extend(rows);
        self
    }

    /// Off for lists without [`LayerSwitches`]: no column labels.
    pub fn layers(mut self, layers: bool) -> Self {
        self.layers = layers;
        self
    }

    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Replaces the origin's tooltip.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// An action beside the caption.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// Shown while the group has no rows, with its add action.
    pub fn empty(
        mut self,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
        action: Option<AnyElement>,
    ) -> Self {
        self.empty = Some((title.into(), description.into(), action));
        self
    }
}

impl RenderOnce for OriginGroup {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let count = self.rows.len();
        if count == 0 && self.empty.is_none() {
            return div().into_any_element();
        }
        let label = self.origin.label();
        let tip = self.note.unwrap_or_else(|| {
            self.origin
                .tip(self.project.as_ref().map(SharedString::as_ref))
                .into()
        });
        let show_labels = self.layers && self.origin != Origin::Project && count > 0;
        let name = |part: &str| SharedString::from(format!("origin-{label}-{part}"));
        let caption = h_flex()
            .w_full()
            .min_h_6()
            .items_end()
            .gap_2()
            // The rows' padding and the card's 1px border.
            .pr(rems(0.8125))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        // The icon's box is 2px wider than the icon on each
                        // side; pulled back so the icon starts at the card's edge.
                        div()
                            .id(name("caption"))
                            .ml(rems(-0.125))
                            .child(
                                GroupLabel::new(label.clone())
                                    .icon(self.icon.unwrap_or_else(|| self.origin.icon()))
                                    .count(count)
                                    .flush(),
                            )
                            .tooltip(Tooltip::text(tip)),
                    )
                    .children(self.action),
            )
            .children(
                self.project
                    .filter(|_| show_labels)
                    .map(|project| ColumnLabels::new(project).chevron(true).locked(self.locked)),
            );
        let body = match self.empty {
            Some((title, description, action)) if count == 0 => {
                let mut empty = EmptyState::new(title, description).card();
                if let Some(action) = action {
                    empty = empty.action(action);
                }
                empty.into_any_element()
            }
            _ => PageList::new(name("list"), label.clone())
                .rows(self.rows)
                .into_any_element(),
        };
        v_flex()
            .w_full()
            .gap_1p5()
            .child(caption)
            .child(body)
            .into_any_element()
    }
}

/// An item page's "Enabled" row under its column labels. `switches` is the
/// row's [`LayerSwitches`]; `locked` and `project_only` as on it.
pub fn layer_enabled_table(
    description: impl Into<SharedString>,
    project: Option<SharedString>,
    project_only: bool,
    locked: bool,
    switches: LayerSwitches,
) -> AnyElement {
    let labels = project.map(|project| {
        h_flex().w_full().justify_end().pr(rems(0.8125)).child(
            ColumnLabels::new(project)
                .chevron(true)
                .project_only(project_only)
                .locked(locked),
        )
    });
    v_flex()
        .w_full()
        .gap_1p5()
        .children(labels)
        .child(
            PageList::new("layer-enabled", "Enabled").row(
                PageItem::new("layer-enabled-row", "Enabled")
                    .summary(description)
                    .meta(switches),
            ),
        )
        .into_any_element()
}
