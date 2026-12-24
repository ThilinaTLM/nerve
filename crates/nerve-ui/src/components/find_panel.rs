//! [`FindPanel`]: the find (and replace) panel of the code editor, the diff
//! and the PDF view, one layout for all of them, inside a [`FloatingPanel`].
//!
//! ```text
//! [›] [Find ........ 3 of 27  Aa ab .*]  ↑  ↓  ✕
//!     [Replace .......................]  ⇄  ⇄⇄
//! ```
//!
//! - The count and the option toggles sit inside the find field, so they
//!   read as part of the query and the count's width moves nothing else;
//!   the count turns destructive for an invalid query.
//! - After each field come three equal button slots, so the fields share
//!   both edges and the buttons line up in columns.
//! - The replace toggle exists only where replacing does (the editor).

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, IntoElement, ParentElement, Rems, RenderOnce,
    SharedString, Styled, Window, div, px, rems,
};

use super::{FloatingPanel, FloatingPanelSize, FloatingToolbarButton, TextInput};
use crate::icon::IconName;
use crate::style::{ControlSize, StyledExt, TextRole};
use crate::text_area::TextArea;
use crate::theme::ActiveTheme;

type Handler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The box of a one-line [`TextInput`] without its 1 px borders: a `Ui`
/// line and 0.25 rem padding above and below. The buttons beside a field
/// sit in a column this tall, 1 px down, so they centre on the field and
/// not on the error text under it.
fn field_inner_height() -> Rems {
    rems(TextRole::Ui.line_height().0 + 0.5)
}

/// A column beside a field, centred on the field's box.
fn beside_field() -> gpui::Div {
    div()
        .mt(px(1.))
        .h(field_inner_height())
        .flex_none()
        .h_flex()
}

/// A search option shown as a toggle inside the find field, or in the suffix
/// of a [`SearchField`](super::SearchField).
#[derive(IntoElement)]
pub struct FindToggle {
    id: ElementId,
    label: SharedString,
    icon: IconName,
    pressed: bool,
    on_click: Option<Handler>,
}

impl FindToggle {
    /// `label` is the tooltip and accessible name ("Match case").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, icon: IconName) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon,
            pressed: false,
            on_click: None,
        }
    }

    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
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

impl RenderOnce for FindToggle {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut button = FloatingToolbarButton::new(self.id, self.label)
            .icon(self.icon)
            .compact()
            .pressed(self.pressed);
        if let Some(handler) = self.on_click {
            button = button.on_click(handler);
        }
        button
    }
}

/// The replace row and the toggle that shows it.
pub struct ReplaceRow {
    input: Entity<TextArea>,
    open: bool,
    /// Nothing to replace (no matches).
    disabled: bool,
    on_toggle: Option<Handler>,
    on_replace: Option<Handler>,
    on_replace_all: Option<Handler>,
}

impl ReplaceRow {
    pub fn new(input: &Entity<TextArea>, open: bool) -> Self {
        Self {
            input: input.clone(),
            open,
            disabled: false,
            on_toggle: None,
            on_replace: None,
            on_replace_all: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }

    pub fn on_replace(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_replace = Some(Box::new(handler));
        self
    }

    pub fn on_replace_all(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_replace_all = Some(Box::new(handler));
        self
    }
}

#[derive(IntoElement)]
pub struct FindPanel {
    id: SharedString,
    label: SharedString,
    input: Entity<TextArea>,
    count: SharedString,
    can_step: bool,
    error: Option<SharedString>,
    toggles: Vec<FindToggle>,
    replace: Option<ReplaceRow>,
    on_previous: Option<Handler>,
    on_next: Option<Handler>,
    on_close: Option<Handler>,
}

impl FindPanel {
    /// `id` prefixes the ids of the panel's parts; `label` names the panel
    /// ("Find in PDF").
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        input: &Entity<TextArea>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            input: input.clone(),
            count: SharedString::default(),
            can_step: false,
            error: None,
            toggles: Vec::new(),
            replace: None,
            on_previous: None,
            on_next: None,
            on_close: None,
        }
    }

    /// The match readout ("3 of 27", "No results"); empty without a query.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = count.into();
        self
    }

    /// Whether there are matches to step through (enables ↑ ↓).
    pub fn can_step(mut self, can_step: bool) -> Self {
        self.can_step = can_step;
        self
    }

    /// An invalid query: shown under the field, and the count turns red.
    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub fn toggle(mut self, toggle: FindToggle) -> Self {
        self.toggles.push(toggle);
        self
    }

    pub fn replace(mut self, replace: ReplaceRow) -> Self {
        self.replace = Some(replace);
        self
    }

    pub fn on_previous(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_previous = Some(Box::new(handler));
        self
    }

    pub fn on_next(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_next = Some(Box::new(handler));
        self
    }

    pub fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Box::new(handler));
        self
    }
}

/// The buttons after a field: one 22 px slot each, the same three slots on
/// both rows, so the buttons line up in columns and the fields share their
/// right edge.
fn slots(buttons: [Option<AnyElement>; 3]) -> gpui::Div {
    beside_field()
        .gap_0p5()
        .children(buttons.into_iter().map(|b| {
            div()
                .size(ControlSize::Small.height())
                .flex_none()
                .children(b)
        }))
}

fn button(
    id: String,
    label: &'static str,
    icon: IconName,
    handler: Option<Handler>,
) -> FloatingToolbarButton {
    let mut b = FloatingToolbarButton::new(SharedString::from(id), label).icon(icon);
    if let Some(handler) = handler {
        b = b.on_click(handler);
    }
    b
}

impl RenderOnce for FindPanel {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let item = |name: &str| format!("{id}-{name}");
        let invalid = self.error.is_some();
        let can_step = self.can_step && !invalid;
        let lead = |el: gpui::Div, child: Option<AnyElement>| {
            el.child(
                beside_field()
                    .w(ControlSize::Small.height())
                    .children(child),
            )
        };

        // The count leads the field's suffix, so its width never moves the
        // buttons outside the field.
        let colors = &cx.theme().colors;
        let count = (!self.count.is_empty()).then(|| {
            div()
                .flex_none()
                .pr_1()
                .text_role(TextRole::Caption)
                .whitespace_nowrap()
                .text_color(if invalid {
                    colors.destructive.fg
                } else {
                    colors.text.muted
                })
                .child(self.count)
        });
        let field = TextInput::new(&self.input).error(self.error).suffix(
            div()
                .h_flex()
                .gap_px()
                .children(count)
                .children(self.toggles),
        );

        let trailing = slots([
            Some(
                button(
                    item("prev"),
                    "Previous match",
                    IconName::ArrowUp,
                    self.on_previous,
                )
                .shortcut("Shift+Enter")
                .disabled(!can_step)
                .into_any_element(),
            ),
            Some(
                button(
                    item("next"),
                    "Next match",
                    IconName::ArrowDown,
                    self.on_next,
                )
                .shortcut("Enter")
                .disabled(!can_step)
                .into_any_element(),
            ),
            Some(
                button(item("close"), "Close", IconName::X, self.on_close)
                    .shortcut("Esc")
                    .into_any_element(),
            ),
        ]);

        let mut find_row = div().h_flex().items_start().gap_1();
        let mut replace_row = None;
        if let Some(replace) = self.replace {
            let toggle = button(
                item("replace-toggle"),
                "Toggle replace",
                if replace.open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                },
                replace.on_toggle,
            );
            find_row = lead(find_row, Some(toggle.into_any_element()));
            if replace.open {
                let row = lead(div().h_flex().items_start().gap_1(), None)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(TextInput::new(&replace.input)),
                    )
                    .child(slots([
                        Some(
                            button(
                                item("replace-one"),
                                "Replace",
                                IconName::Replace,
                                replace.on_replace,
                            )
                            .shortcut("Enter")
                            .disabled(replace.disabled)
                            .into_any_element(),
                        ),
                        Some(
                            button(
                                item("replace-all"),
                                "Replace all",
                                IconName::ReplaceAll,
                                replace.on_replace_all,
                            )
                            .disabled(replace.disabled)
                            .into_any_element(),
                        ),
                        None,
                    ]));
                replace_row = Some(row);
            }
        }
        let find_row = find_row
            .child(div().flex_1().min_w_0().child(field))
            .child(trailing);

        FloatingPanel::new(SharedString::from(item("panel")), self.label)
            .size(FloatingPanelSize::Large)
            .child(find_row)
            .children(replace_row)
    }
}
