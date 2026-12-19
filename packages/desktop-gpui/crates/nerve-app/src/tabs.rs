//! The centre's open tabs: conversations and not-yet-sent drafts in one
//! ordered list, and which of them is active. Pure data, so the rules
//! (neighbour selection, in-place promotion, reordering) are unit-tested.

/// A locally generated id of a draft; the daemon never sees it.
pub type DraftId = String;

/// A "New Conversation" tab. It creates nothing on the daemon until its
/// first message is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftTab {
    pub id: DraftId,
    pub project_id: String,
    /// The profile it was started with (a launchpad starter); `None` uses
    /// the project's default.
    pub profile: Option<String>,
    /// The composer holds unsent text for it.
    pub has_text: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    Conversation(String),
    Draft(DraftTab),
}

/// Identifies a tab.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TabKey {
    Conversation(String),
    Draft(DraftId),
}

impl Tab {
    pub fn key(&self) -> TabKey {
        match self {
            Tab::Conversation(id) => TabKey::Conversation(id.clone()),
            Tab::Draft(draft) => TabKey::Draft(draft.id.clone()),
        }
    }
}

#[derive(Default)]
pub struct Tabs {
    items: Vec<Tab>,
    active: Option<TabKey>,
}

impl Tabs {
    pub fn items(&self) -> &[Tab] {
        &self.items
    }

    pub fn active(&self) -> Option<&TabKey> {
        self.active.as_ref()
    }

    pub fn active_conversation(&self) -> Option<&str> {
        match &self.active {
            Some(TabKey::Conversation(id)) => Some(id),
            _ => None,
        }
    }

    pub fn active_draft(&self) -> Option<&DraftTab> {
        match &self.active {
            Some(TabKey::Draft(id)) => self.draft(id),
            _ => None,
        }
    }

    pub fn draft(&self, id: &str) -> Option<&DraftTab> {
        self.items.iter().find_map(|t| match t {
            Tab::Draft(d) if d.id == id => Some(d),
            _ => None,
        })
    }

    pub fn draft_mut(&mut self, id: &str) -> Option<&mut DraftTab> {
        self.items.iter_mut().find_map(|t| match t {
            Tab::Draft(d) if d.id == id => Some(d),
            _ => None,
        })
    }

    pub fn has_conversation(&self, id: &str) -> bool {
        self.position(&TabKey::Conversation(id.to_string()))
            .is_some()
    }

    pub fn position(&self, key: &TabKey) -> Option<usize> {
        self.items.iter().position(|t| &t.key() == key)
    }

    /// Opens a conversation (appended unless already open) and activates it.
    pub fn open_conversation(&mut self, id: &str) {
        if !self.has_conversation(id) {
            self.items.push(Tab::Conversation(id.to_string()));
        }
        self.active = Some(TabKey::Conversation(id.to_string()));
    }

    /// Appends a draft and activates it.
    pub fn open_draft(&mut self, draft: DraftTab) {
        self.active = Some(TabKey::Draft(draft.id.clone()));
        self.items.push(Tab::Draft(draft));
    }

    /// Activates an open tab; `false` when there is none for `key`.
    pub fn activate(&mut self, key: &TabKey) -> bool {
        let open = self.position(key).is_some();
        if open {
            self.active = Some(key.clone());
        }
        open
    }

    /// Closes a tab. When it was active, the neighbour to the right (else to
    /// the left) becomes active, whatever its kind. Returns the removed tab.
    pub fn close(&mut self, key: &TabKey) -> Option<Tab> {
        let ix = self.position(key)?;
        let tab = self.items.remove(ix);
        if self.active.as_ref() == Some(key) {
            self.active = self
                .items
                .get(ix)
                .or_else(|| ix.checked_sub(1).and_then(|i| self.items.get(i)))
                .map(Tab::key);
        }
        Some(tab)
    }

    /// The draft became `conversation_id`: the conversation takes its place
    /// in the strip, and its active state.
    pub fn promote(&mut self, draft_id: &str, conversation_id: &str) {
        let key = TabKey::Draft(draft_id.to_string());
        let Some(ix) = self.position(&key) else {
            self.open_conversation(conversation_id);
            return;
        };
        let was_active = self.active.as_ref() == Some(&key);
        if self.has_conversation(conversation_id) {
            // Already open elsewhere: keep that one, drop the draft.
            self.items.remove(ix);
        } else {
            self.items[ix] = Tab::Conversation(conversation_id.to_string());
        }
        if was_active {
            self.active = Some(TabKey::Conversation(conversation_id.to_string()));
        }
    }

    /// Moves a tab to `to`, an index in the current order (the slot it is
    /// dropped before).
    pub fn move_tab(&mut self, key: &TabKey, to: usize) {
        let Some(from) = self.position(key) else {
            return;
        };
        let tab = self.items.remove(from);
        let to = if from < to { to - 1 } else { to };
        self.items.insert(to.min(self.items.len()), tab);
    }
}

#[cfg(test)]
#[path = "tests/tabs.rs"]
mod tests;
