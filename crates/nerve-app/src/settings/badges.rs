//! The count badges of the Settings nav.

use std::collections::HashMap;

use gpui::{App, Entity};

use crate::attention::entries::{self, Scope};
use crate::hub::Hub;

/// The number of items waiting for review per page id (`pages.rs`), for the
/// user and the tab's `project_id` together (the web's `attentionCounts`).
/// Pages without such items are left out. The view observes `hub.attention`.
pub fn nav_badge_counts(
    hub: &Entity<Hub>,
    project_id: Option<&str>,
    cx: &App,
) -> HashMap<String, usize> {
    let attention = hub.read(cx).attention.read(cx);
    let mut entries = attention.entries();
    // Project items only when they were read for this project.
    entries.retain(|e| {
        e.scope == Scope::User || (project_id.is_some() && attention.project_id() == project_id)
    });
    let counts = entries::counts(&entries);
    counts
        .user_pages
        .keys()
        .chain(counts.project_pages.keys())
        .map(|page| (page.to_string(), counts.page(page)))
        .collect()
}
