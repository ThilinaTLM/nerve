//! The Settings tab: the web's settings surface (`features/settings`,
//! `presentation/settings`; rules in `docs/ui/settings.md`). A tab belongs
//! to the project it was opened in for its whole life.

mod accounts;
pub(crate) mod api;
mod app_config;
mod appearance;
mod badges;
mod check_ins;
mod documents;
mod extensions;
pub(crate) mod general;
mod general_view;
mod item_review;
mod layered;
mod mcp;
mod models;
mod notifications_page;
mod page;
pub mod pages;
mod permissions;
mod profiles;
mod project_columns;
mod project_page_diffs;
mod providers;
mod remote;
pub(crate) use remote::model::phone_tunnel_summary;
mod prompt_templates;
mod sign_in;
mod skills;
mod speech;
mod state;
pub(crate) mod storage;
pub mod store;
mod suggestions;
mod system;
mod titles;
mod tools;
pub(crate) use appearance::{theme_card, theme_choice};
pub(crate) use tools::model::ROWS as TOOL_ROWS;
pub(crate) mod ui;
pub mod view;
mod writes;
