//! Drag and drop payloads and the drag preview.

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{Context, EntityId, IntoElement, ParentElement, Render, SharedString, Styled, Window};

use crate::label::{Label, TextColor};
use crate::style::{Elevation, StyledExt, TextRole, h_flex};
use crate::theme::ActiveTheme;

/// What dropping would do, answered by the consumer for the row under the
/// pointer. Holding Alt turns a move into a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropEffect {
    None,
    Move,
    Copy,
    Link,
}

/// Where a drop lands: a branch or section row, or the empty space under the
/// rows. Dropping on a leaf targets the branch that contains it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropTarget<K> {
    Root,
    Row(K),
}

/// The payload of a drag that starts on a row: the row, or the whole marked
/// set when the row is part of it.
#[derive(Clone)]
pub struct DraggedTreeItems<K> {
    /// The tree the drag started in.
    pub tree: EntityId,
    /// The row under the pointer when the drag began.
    pub origin: K,
    pub items: Rc<Vec<K>>,
    /// The first item's name, for the preview.
    pub label: SharedString,
}

/// The drag preview: the first row's name and a count.
pub(super) struct DragPreview {
    pub label: SharedString,
    pub count: usize,
}

impl Render for DragPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        let c = cx.theme().colors.clone();
        let more = self.count.saturating_sub(1);
        h_flex()
            .elevation(Elevation::Elevated, cx)
            .gap_2()
            .px_2()
            .py_1()
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            .child(Label::new(self.label.clone()).truncate())
            .when(more > 0, |el| {
                el.child(Label::new(format!("+{more}")).color(TextColor::Muted))
            })
    }
}
