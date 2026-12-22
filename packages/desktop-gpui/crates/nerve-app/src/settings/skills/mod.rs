//! Settings › Skills (the web's `SkillsSettingsPage.svelte` and
//! `SkillReviewPage.svelte`): skills grouped by origin with a switch per
//! layer, and the page of a skill that needs a decision. The rules are in
//! `catalog`.

mod catalog;
mod view;

pub use view::SkillsPage;
