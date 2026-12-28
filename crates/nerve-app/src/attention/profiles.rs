//! Open conversations whose applied agent profile has changed since it was
//! applied. The bell lists them; nothing here alerts.
//!
//! The daemon reads a profile file again only when told to (a save, a
//! reload, a restart), and then says so: configuration notices are all there is
//! to follow. Requests go one conversation at a time, however many tabs are
//! open.

use std::collections::{HashMap, VecDeque};

use gpui::{Context, Entity, Subscription, Task};
use nerve_client::Client;
use nerve_client::contracts::AgentConfigurationChangedNoticeScope as Scope;
use nerve_client::contracts::operations::{
    AgentConfigurationGetEffective, ConversationPreviewAgentProfile,
};
use serde_json::{Value, json};

use crate::hub::{Hub, HubEvent};
use crate::open_tabs::OpenTabs;

/// A profile that differs from the copy a conversation uses.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileUpdate {
    pub profile: String,
    /// The daemon's `ProfileTransitionPreview`.
    pub preview: Value,
}

impl ProfileUpdate {
    /// The profile's label, as the composer shows it, else its name.
    pub fn label(&self) -> &str {
        self.preview["targetDefinition"]["label"]
            .as_str()
            .unwrap_or(&self.profile)
    }

    /// Whether `other` previews the same transition: applying either does
    /// the same.
    pub fn same_as(&self, other: &ProfileUpdate) -> bool {
        ["targetProfile", "expectedRevision", "expectedDigest"]
            .iter()
            .all(|key| self.preview[key] == other.preview[key])
    }
}

/// The update `preview` (a ready preview's answer) is for a conversation that
/// applied the profile with `applied_digest`.
fn update_of(profile: &str, applied_digest: &Value, preview: &Value) -> Option<ProfileUpdate> {
    (preview["status"] == "ready"
        && preview["preview"]["targetProfile"]["digest"] != *applied_digest)
        .then(|| ProfileUpdate {
            profile: profile.to_string(),
            preview: preview["preview"].clone(),
        })
}

/// Asks the daemon about one conversation. `Ok(None)`: nothing to offer (no
/// profile, a sub-agent, unchanged, or the profile cannot be applied now,
/// such as while it waits for review).
pub(crate) async fn look(client: &Client, id: &str) -> Result<Option<ProfileUpdate>, String> {
    let effective = client
        .request_json::<AgentConfigurationGetEffective>(json!({ "conversationId": id }))
        .await
        .map_err(|e| e.to_string())?;
    let applied = &effective["appliedProfile"];
    let Some(profile) = applied["name"].as_str() else {
        return Ok(None);
    };
    if effective["status"] != "available" || effective["role"] == "child" {
        return Ok(None);
    }
    let preview = client
        .request_json::<ConversationPreviewAgentProfile>(json!({
            "conversationId": id, "profile": profile
        }))
        .await
        .map_err(|e| e.to_string())?;
    Ok(update_of(profile, &applied["sourceDigest"], &preview))
}

/// Conversations to ask about, one at a time.
#[derive(Default)]
struct Checks {
    waiting: VecDeque<String>,
    /// The one being asked about, and whether its answer is already old.
    current: Option<(String, bool)>,
}

impl Checks {
    fn want(&mut self, id: &str) {
        if let Some((current, old)) = &mut self.current
            && current == id
        {
            *old = true;
        }
        if !self.waiting.iter().any(|w| w == id) {
            self.waiting.push_back(id.to_string());
        }
    }

    /// The next to ask about; `None` while one is being asked about.
    fn start(&mut self) -> Option<String> {
        if self.current.is_some() {
            return None;
        }
        let id = self.waiting.pop_front()?;
        self.current = Some((id.clone(), false));
        Some(id)
    }

    /// Ends the current check; whether its answer still counts.
    fn finish(&mut self) -> bool {
        self.current.take().is_some_and(|(_, old)| !old)
    }

    /// The conversation is no longer open.
    fn forget(&mut self, id: &str) {
        self.waiting.retain(|w| w != id);
        if let Some((current, old)) = &mut self.current
            && current == id
        {
            *old = true;
        }
    }
}

pub struct ProfileUpdates {
    client: Client,
    /// The conversations with a tab, in any project.
    open: Vec<String>,
    updates: HashMap<String, ProfileUpdate>,
    checks: Checks,
    request: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ProfileUpdates {
    pub fn new(
        hub: Entity<Hub>,
        tabs: Entity<OpenTabs>,
        client: Client,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.subscribe(&hub, |this, _, event: &HubEvent, cx| match event {
                HubEvent::Connected => this.refresh(cx),
                HubEvent::AgentConfigurationChanged(notice) => match &notice.scope {
                    Scope::Conversation { conversation_id } => {
                        this.check(std::slice::from_ref(conversation_id), cx)
                    }
                    _ => this.refresh(cx),
                },
                // A trust decision or a saved profile.
                HubEvent::WorkbenchNotice { event_type, .. }
                    if event_type == "configuration.decided"
                        || event_type == "agentProfiles.changed" =>
                {
                    this.refresh(cx)
                }
                _ => {}
            }),
            cx.observe(&tabs, |this, tabs, cx| {
                let open = tabs.read(cx).tabs().all_conversations();
                this.use_open(open, cx);
            }),
        ];
        Self {
            client,
            open: Vec::new(),
            updates: HashMap::new(),
            checks: Checks::default(),
            request: None,
            _subscriptions: subscriptions,
        }
    }

    /// The conversations to list, in tab order.
    pub fn list(&self) -> impl Iterator<Item = (&str, &ProfileUpdate)> {
        self.open
            .iter()
            .filter_map(|id| Some((id.as_str(), self.updates.get(id)?)))
    }

    pub fn get(&self, id: &str) -> Option<&ProfileUpdate> {
        self.updates.get(id)
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.check(&self.open.clone(), cx);
    }

    /// Records what a check found (the dialog's own, or the queue's).
    pub fn set(&mut self, id: &str, update: Option<ProfileUpdate>, cx: &mut Context<Self>) {
        let changed = match update {
            Some(update) if self.open.iter().any(|o| o == id) => {
                self.updates.insert(id.to_string(), update.clone()) != Some(update)
            }
            _ => self.updates.remove(id).is_some(),
        };
        if changed {
            cx.notify();
        }
    }

    fn use_open(&mut self, open: Vec<String>, cx: &mut Context<Self>) {
        if open == self.open {
            return;
        }
        let before = std::mem::replace(&mut self.open, open);
        for id in before.iter().filter(|id| !self.open.contains(id)) {
            self.checks.forget(id);
            if self.updates.remove(id).is_some() {
                cx.notify();
            }
        }
        let new: Vec<String> = self
            .open
            .iter()
            .filter(|id| !before.contains(id))
            .cloned()
            .collect();
        self.check(&new, cx);
    }

    fn check(&mut self, ids: &[String], cx: &mut Context<Self>) {
        for id in ids {
            if self.open.contains(id) {
                self.checks.want(id);
            }
        }
        self.next(cx);
    }

    fn next(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.checks.start() else {
            return;
        };
        let client = self.client.clone();
        self.request = Some(cx.spawn(async move |this, cx| {
            let found = look(&client, &id).await;
            let _ = this.update(cx, |this, cx| {
                if this.checks.finish() {
                    match found {
                        Ok(update) => this.set(&id, update, cx),
                        // Keep what is known; a later check asks again.
                        Err(e) => tracing::warn!("checking a conversation's agent profile: {e}"),
                    }
                }
                this.next(cx);
            });
        }));
    }
}

#[cfg(test)]
#[path = "tests/profiles.rs"]
mod tests;
