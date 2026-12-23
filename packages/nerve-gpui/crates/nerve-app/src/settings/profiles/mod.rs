//! Settings › Agent profiles and Sub-agents (the web's
//! `ProfilesSettingsPage`, `ProfilesList`, `ProfileDetail` and their
//! dialogs): two pages over the same profile files, listed by origin, with a
//! page per profile that edits what it changes.

mod catalog;
mod change_dialog;
mod changes;
mod create_dialog;
mod detail;
mod list;
mod page;
mod repair;
mod repair_dialog;
mod summary;

pub use catalog::Kind;
pub use page::ProfilesPage;
