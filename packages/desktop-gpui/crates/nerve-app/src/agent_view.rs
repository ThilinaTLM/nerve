//! Which conversation a tab shows. As on the web (`agent-view.svelte.ts`), a
//! tab belongs to its lead conversation and may show one of the lead's
//! sub-agents in its place; the lead's thread, and so its transcript scroll,
//! stays alive underneath. Viewing is flat: opening another sub-agent
//! replaces the one on screen (the agents list holds the whole tree), and
//! Back returns straight to the lead, however deep the sub-agent is. The view
//! is not persisted; closing the tab drops it. Pure data, so unit-tested.

use std::collections::HashMap;

/// The sub-agent shown in each tab, keyed by the tab's lead conversation.
#[derive(Clone, Debug, Default)]
pub struct AgentViews {
    viewed: HashMap<String, String>,
}

impl AgentViews {
    /// The sub-agent shown in `lead`'s tab, if any.
    pub fn viewed(&self, lead: &str) -> Option<&str> {
        self.viewed.get(lead).map(String::as_str)
    }

    /// Shows `agent` in `lead`'s tab (the lead itself returns to the lead);
    /// returns the sub-agent that was on screen before, if it changed.
    pub fn show(&mut self, lead: &str, agent: &str) -> Option<String> {
        if agent == lead {
            return self.back(lead);
        }
        self.viewed
            .insert(lead.to_string(), agent.to_string())
            .filter(|previous| previous != agent)
    }

    /// Returns `lead`'s tab to the lead; the sub-agent that was on screen.
    pub fn back(&mut self, lead: &str) -> Option<String> {
        self.viewed.remove(lead)
    }

    /// Whether any tab shows `conversation` as a sub-agent.
    pub fn is_viewed(&self, conversation: &str) -> bool {
        self.viewed.values().any(|v| v == conversation)
    }
}

/// The lead at the top of `id`'s parent chain (`id` itself when it has no
/// parent). Stops on a cycle rather than looping.
pub fn root_of(id: &str, parent_of: impl Fn(&str) -> Option<String>) -> String {
    let mut current = id.to_string();
    for _ in 0..64 {
        match parent_of(&current) {
            Some(parent) if parent != id => current = parent,
            _ => break,
        }
    }
    current
}

/// What the composer lets the user do on the conversation on screen. In a
/// sub-agent the text can only come from its lead, so the editor and send
/// are off and suggestions are hidden; model, permission (read-only or
/// autonomous, filtered by the picker), usage and Stop stay usable, and the
/// profile is shown but not changed (the picker lists only the agent's own).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComposerControls {
    pub editor: bool,
    pub send: bool,
    pub suggestions: bool,
    pub stop: bool,
    pub model: bool,
    pub permission: bool,
}

impl ComposerControls {
    /// `editable`: the composer is otherwise able to take a prompt.
    pub fn of(viewing_child: bool, editable: bool) -> Self {
        Self {
            editor: editable && !viewing_child,
            send: editable && !viewing_child,
            suggestions: editable && !viewing_child,
            stop: true,
            model: true,
            permission: true,
        }
    }
}

#[cfg(test)]
#[path = "tests/agent_view.rs"]
mod tests;
