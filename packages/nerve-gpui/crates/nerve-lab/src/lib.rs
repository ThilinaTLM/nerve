//! A development-only window for comparing UI designs: it runs a [`Mock`] built
//! from `nerve-ui` with made-up data. Never shipped.

mod frame;
mod mock;
mod selection;
mod window;

pub use mock::{Mock, Scene, Slot};
pub use window::run;

/// What a mock file needs, besides its own components.
pub mod prelude {
    pub use crate::{Mock, Scene, Slot};
    pub use gpui::prelude::*;
    pub use gpui::{
        AnyElement, AnyView, App, Context, ElementId, Entity, FontWeight, Render, Role,
        SharedString, Window, div, px, rems,
    };
    pub use nerve_ui::prelude::*;
    pub use nerve_ui::style::radius;
}
