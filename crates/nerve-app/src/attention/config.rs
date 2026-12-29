//! The configuration items of the selected project (and the user) that wait
//! for a decision or do not work: the model behind the bell, the island, the
//! marker, the welcome's reminder and the settings badges (the web's
//! `configurationAttention` and `ConfigurationAttentionWatcher.svelte`).

use std::collections::HashSet;
use std::time::Duration;

use gpui::{Context, Entity, Subscription, Task};
use nerve_client::Client;
use nerve_client::contracts::AgentConfigurationChangedNoticeScope;
use nerve_client::contracts::operations::{AgentProfilesList, ConfigurationAttention};
use nerve_client::contracts::{ConfigurationAttentionParams, ConfigurationResource};

use super::entries::{self, Entry, Scope};
use crate::hub::{Hub, HubEvent};
use crate::model::assign;

/// Change events arrive in bursts; one read follows the last.
const REFRESH_DELAY: Duration = Duration::from_millis(300);

/// Events after which a resource may have become broken, pending or fine.
const CHANGE_EVENTS: &[&str] = &[
    "configuration.decided",
    "extensions.changed",
    "settings.updated",
    "agentProfiles.changed",
    "launchCatalog.changed",
    "mcp.changed",
    "project.configuration.health",
    "project.permissions.updated",
    "prompt_suggestions.enabled_updated",
    "prompt_suggestions.created",
    "promptTemplates.changed",
];

pub struct Attention {
    hub: Entity<Hub>,
    client: Client,
    workbench: Client,
    /// The project the resources were read for.
    project_id: Option<String>,
    resources: Vec<ConfigurationResource>,
    /// Sub-agent-only profiles, decided on Sub-agents rather than Agents.
    sub_agents: HashSet<(Scope, String)>,
    /// A real read for `project_id` arrived.
    loaded: bool,
    /// Bumped per read; late answers are dropped.
    request: u64,
    /// Bumped per finished read, so followers read the reviews again.
    reads: u64,
    debounce: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Attention {
    pub fn new(
        hub: Entity<Hub>,
        client: Client,
        workbench: Client,
        index: Entity<crate::project_index::ProjectIndex>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.subscribe(&hub, |this, _, event: &HubEvent, cx| match event {
                HubEvent::Connected => this.refresh(cx),
                HubEvent::WorkbenchNotice { event_type, .. }
                    if CHANGE_EVENTS.contains(&event_type.as_str()) =>
                {
                    this.refresh_soon(cx)
                }
                // General reloads an agent.json: the bell and the nav badges
                // follow. The web's watcher does not listen to this.
                HubEvent::AgentConfigurationChanged(notice)
                    if !matches!(
                        notice.scope,
                        AgentConfigurationChangedNoticeScope::Conversation { .. }
                    ) =>
                {
                    this.refresh_soon(cx)
                }
                _ => {}
            }),
            cx.observe(&index, |this, index, cx| {
                let selected = index.read(cx).selected().map(str::to_string);
                if selected != this.project_id {
                    this.reset(selected, cx);
                }
            }),
        ];
        Self {
            hub,
            client,
            workbench,
            project_id: None,
            resources: Vec::new(),
            sub_agents: HashSet::new(),
            loaded: false,
            request: 0,
            reads: 0,
            debounce: None,
            _subscriptions: subscriptions,
        }
    }

    /// The project the entries were read for.
    pub fn project_id(&self) -> Option<&str> {
        self.project_id.as_deref()
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn reads(&self) -> u64 {
        self.reads
    }

    /// What was read, declined items included (the entries leave them out).
    pub fn resources(&self) -> &[ConfigurationResource] {
        &self.resources
    }

    /// Which of the two profile pages lists a profile; `None` means Agents.
    pub fn profile_page(&self, scope: Scope, name: &str) -> Option<&'static str> {
        self.sub_agents
            .contains(&(scope, name.to_string()))
            .then_some("sub-agents")
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries_excluding(&[])
    }

    /// The entries without the files at `shown`, which the bell's health
    /// notices already list.
    pub fn entries_excluding(&self, shown: &[String]) -> Vec<Entry> {
        entries::entries(&self.resources, shown, &|scope, name| {
            self.profile_page(scope, name)
        })
    }

    /// The project closed or changed: nothing from the old one stays.
    fn reset(&mut self, project_id: Option<String>, cx: &mut Context<Self>) {
        self.project_id = project_id;
        self.resources.clear();
        self.sub_agents.clear();
        self.loaded = false;
        cx.notify();
        self.refresh(cx);
    }

    pub fn refresh_soon(&mut self, cx: &mut Context<Self>) {
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REFRESH_DELAY).await;
            let _ = this.update(cx, |this, cx| this.refresh(cx));
        }));
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.hub.read(cx).is_connected(cx) {
            return;
        }
        self.request += 1;
        let request = self.request;
        let client = self.client.clone();
        let workbench = self.workbench.clone();
        let project_id = self.project_id.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<ConfigurationAttention>(&ConfigurationAttentionParams {
                    project_id: project_id.clone(),
                })
                .await;
            let resources = match result {
                Ok(result) => result.resources,
                Err(e) => {
                    tracing::warn!("configuration.attention: {e}");
                    return;
                }
            };
            // A profile's page depends on who may use it; read once one waits.
            let profiles = resources.iter().any(|r| {
                r.kind == nerve_client::contracts::ConfigurationResourceKind::AgentProfile
                    && r.state == nerve_client::contracts::ConfigurationResourceState::NeedsReview
            });
            let _ = this.update(cx, |this, cx| {
                if request != this.request {
                    return;
                }
                this.reads += 1;
                this.loaded = true;
                let _ = assign(&mut this.resources, resources);
                // Each read notifies: followers read the reviews again.
                cx.notify();
            });
            let (true, Some(project_id)) = (profiles, project_id) else {
                return;
            };
            let result = workbench
                .request_json::<AgentProfilesList>(serde_json::json!({
                    "scope": { "scope": "project", "projectId": project_id }
                }))
                .await;
            let Ok(result) = result else {
                return;
            };
            let sub_agents: HashSet<(Scope, String)> = result["profiles"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p["usableBy"] == "subagent")
                .filter_map(|p| {
                    let scope = match p["source"].as_str()? {
                        "user" => Scope::User,
                        "project" => Scope::Project,
                        _ => return None,
                    };
                    Some((scope, p["name"].as_str()?.to_string()))
                })
                .collect();
            let _ = this.update(cx, |this, cx| {
                if request == this.request && assign(&mut this.sub_agents, sub_agents) {
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
