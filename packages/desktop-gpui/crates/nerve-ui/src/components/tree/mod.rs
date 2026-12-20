//! A reusable virtualized tree: a pure model ([`TreeModel`]) and a GPUI view
//! ([`TreeView`]) with selection, keyboard navigation, typeahead, drag and
//! drop, inline editing, indent guides and sticky ancestor rows. Nothing in
//! it is specific to files or git (docs/proposals/native-files-panel.md).
//!
//! Call [`bind_keys`] once at startup to register the `TreeView` key
//! bindings.

mod actions;
mod decoration;
mod drag;
mod edit;
mod guides;
mod model;
mod reorder;
mod view;

pub use actions::*;
pub use drag::{DraggedTreeItems, DropEffect, DropTarget};
pub use edit::RowEdit;
pub use guides::{Guide, Sticky, indent_guides, sticky_rows};
pub use model::{
    EditTarget, FoldedSegment, Move, NodeKind, NodeSpec, Placeholder, RowKind, Selection,
    TYPEAHEAD_RESET_MS, TreeKey, TreeModel, TreeRow, stem_len,
};
pub use reorder::{ReorderConfig, ReorderKey, ReorderZone, zone_from_ratio};
pub use view::{HOVER_EXPAND, RowState, TreeEvent, TreeView};
