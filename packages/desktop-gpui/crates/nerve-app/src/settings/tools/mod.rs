//! Settings › Tools (the web's `ToolsSettingsPage.svelte` and its dialog):
//! one list of the core tools and the tools extensions add, with a switch per
//! layer. The rules are in `model` and `links`.

mod dialog;
pub(in crate::settings) mod form;
mod links;
pub(in crate::settings) mod model;
mod view;

pub use view::ToolsPage;
