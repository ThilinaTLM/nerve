//! The open centre tabs, the sub-agent each conversation tab shows, and
//! which file tabs have unsaved changes.

use std::collections::HashSet;

use gpui::Context;

use crate::agent_view::AgentViews;
use crate::tabs::{TabKey, Tabs};

#[derive(Default)]
pub struct OpenTabs {
    /// The open tabs (conversations, drafts, files, …) in order, per project.
    tabs: Tabs,
    /// The sub-agent each conversation tab shows in place of its lead.
    agent_views: AgentViews,
    /// File tabs with unsaved changes.
    dirty_files: HashSet<TabKey>,
}

impl OpenTabs {
    pub fn tabs(&self) -> &Tabs {
        &self.tabs
    }

    /// Changes the tabs. Tabs change on user actions, so this always
    /// notifies; do not call it when there is nothing to change.
    pub fn update_tabs<R>(
        &mut self,
        update: impl FnOnce(&mut Tabs) -> R,
        cx: &mut Context<Self>,
    ) -> R {
        cx.notify();
        update(&mut self.tabs)
    }

    /// The conversation on screen: the sub-agent the active tab shows, else
    /// the tab's own.
    pub fn viewed_conversation(&self) -> Option<&str> {
        let lead = self.tabs.active_conversation()?;
        Some(self.agent_views.viewed(lead).unwrap_or(lead))
    }

    /// The tab's lead while one of its sub-agents is on screen.
    pub fn viewing_agent(&self) -> Option<&str> {
        let lead = self.tabs.active_conversation()?;
        self.agent_views.viewed(lead).map(|_| lead)
    }

    /// Whether any tab shows this sub-agent in place of its lead.
    pub fn is_viewed(&self, conversation_id: &str) -> bool {
        self.agent_views.is_viewed(conversation_id)
    }

    /// Shows a sub-agent in its lead's tab; returns the one it replaced.
    pub fn show_agent(
        &mut self,
        lead: &str,
        agent: &str,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        cx.notify();
        self.agent_views.show(lead, agent)
    }

    /// Returns a tab to its lead; returns the sub-agent it showed.
    pub fn show_lead(&mut self, lead: &str, cx: &mut Context<Self>) -> Option<String> {
        let agent = self.agent_views.back(lead);
        if agent.is_some() {
            cx.notify();
        }
        agent
    }

    pub fn is_dirty(&self, key: &TabKey) -> bool {
        self.dirty_files.contains(key)
    }

    pub fn dirty_files(&self) -> impl Iterator<Item = &TabKey> {
        self.dirty_files.iter()
    }

    /// Records whether a file tab has unsaved changes; true when that
    /// changed.
    pub fn set_dirty(&mut self, key: &TabKey, dirty: bool, cx: &mut Context<Self>) -> bool {
        let changed = if dirty {
            self.dirty_files.insert(key.clone())
        } else {
            self.dirty_files.remove(key)
        };
        if changed {
            cx.notify();
        }
        changed
    }
}
