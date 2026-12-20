//! The host's share of a preview's floating chrome. A file tab owns the
//! Rendered/Source switch (top start) and Save, Find and More (top end); the
//! preview draws them inside its own `FloatingLayer`, so there is one layer
//! per pane and its anchors never overlap.

use std::rc::Rc;

use gpui::{AnyElement, App, Window};

/// Builds an element each frame (a toolbar, usually).
pub type ChromeSlot = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(Clone, Default)]
pub struct Chrome {
    /// Before the view's own top-start items (the Rendered/Source switch).
    pub top_start: Option<ChromeSlot>,
    /// After the view's own actions (Save, More).
    pub top_end: Option<ChromeSlot>,
}
