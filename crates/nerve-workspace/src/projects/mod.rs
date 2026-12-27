//! What a project has beside its conversations: an icon and the external
//! programs that open it.

pub mod icon;
pub mod open;

pub use icon::{ProjectIcon, ProjectIcons};
pub use open::{ProjectEditors, ProjectTerminals};
