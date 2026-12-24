//! Read-only text selection that spans several texts (Zed's `markdown`
//! crate is the reference). The transcript's rows and the file viewer share it.
//!
//! - [`model`]: positions as (row, text slot, source offset), ordering, units.
//! - [`SourceMap`]: rendered text offsets ↔ source offsets.
//! - [`Host`]: what the last frame painted, per frame: each [`Selectable`]
//!   text registers its layout and bounds, so a pointer position resolves to a
//!   [`Pos`] and a [`Pos`] range paints behind the text.
//! - [`PointerLayer`] and [`Gesture`]: window-level mouse tracking with a drag
//!   threshold, so clicks, links and buttons keep working.
//!
//! The owner keeps the selection itself (anchor and head as [`Anchor`]s with
//! its own row keys); this module never holds element references.

mod element;
mod gesture;
mod host;
mod layer;
mod map;
mod model;

pub use element::{Rows, Selectable};
pub use gesture::{DRAG_THRESHOLD, Gesture, Moved, Released, edge_scroll};
pub use host::{Hit, Host, Piece, RowScope, TextSlot, current_row, set_current_row};
pub use layer::{LongPressHandler, Pointer, PointerHandler, PointerLayer};
pub use map::{Bias, Run, SourceMap, SourceMapBuilder};
pub use model::{Anchor, Pos, Selection, TextKind, Unit, extend_unit, local_range, unit_range};
