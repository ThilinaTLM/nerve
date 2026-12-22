//! Settings › Sub-agents (the web's `ProfilesSettingsPage`, `ProfilesList`
//! and `ProfileDetail` for sub-agents): the profiles by origin with their
//! launch switches, and a read-only page per profile with its review.
//! Editing profiles is not ported yet. The rules are in `catalog`.

mod catalog;
mod view;

pub use view::SubagentsPage;
