//! The Settings tab: the web's settings surface (`features/settings`,
//! `presentation/settings`; rules in `docs/ui/settings.md`). A tab belongs
//! to the project it was opened in for its whole life.

pub(crate) mod api;
mod appearance;
mod badges;
mod documents;
mod extensions;
mod general;
mod general_view;
mod item_review;
mod layered;
mod mcp;
mod page;
pub mod pages;
mod permissions;
mod profiles;
mod project_columns;
mod project_page_diffs;
mod skills;
mod state;
mod store;
mod suggestions;
mod tools;
mod ui;
pub mod view;
mod writes;
