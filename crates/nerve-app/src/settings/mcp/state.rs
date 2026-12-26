//! The MCP servers of one Settings tab as the daemon reports them (the web's
//! `McpServersState` and `mcp-api.ts`). A project tab also lists the user's
//! servers it inherits. Every write names the server's own scope.

use std::rc::Rc;

use gpui::Entity;
use gpui::{Context, Subscription, Task};
use nerve_client::contracts::ConfigurationResourceKind;
use serde::Deserialize;
use serde_json::{Value, json};

use super::form::Submission;
use super::row::{Scope, ServerRow};
use crate::hub::{Hub, HubEvent};
use crate::model::assign;
use crate::settings::api::{Method, SettingsApi};

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FileStatus {
    pub path: String,
    pub problems: Vec<String>,
}

#[derive(Deserialize)]
struct Listing {
    servers: Vec<ServerRow>,
    file: FileStatus,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SaveOutcome {
    Saved {
        server: Box<ServerRow>,
    },
    /// The entry is not valid; nothing was written.
    Invalid {
        problems: Vec<String>,
    },
    /// The file on disk is invalid; nothing was written.
    FileInvalid {
        problems: Vec<String>,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Tool {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TestResult {
    Ok {
        server: Option<ServerInfo>,
        tools: Vec<Tool>,
        resources: Vec<Value>,
    },
    /// Could not connect; `error` ends with the program's stderr.
    Failed { error: String },
    /// Not tested: not approved, switched off, or missing.
    Refused { reason: String },
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("Unexpected reply: {e}"))
}

pub struct McpServers {
    hub: Entity<Hub>,
    api: Rc<dyn SettingsApi>,
    /// The tab's project; it never changes.
    project_id: Option<String>,
    rows: Vec<ServerRow>,
    file: Option<FileStatus>,
    error: Option<String>,
    loaded: bool,
    generation: u64,
    /// What the bell knows about MCP entries; the files change without an
    /// event, so a change here reads them again.
    waiting: Vec<(String, String)>,
    _subscriptions: Vec<Subscription>,
}

impl McpServers {
    pub fn new(
        hub: Entity<Hub>,
        api: Rc<dyn SettingsApi>,
        project_id: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let attention = hub.read(cx).attention.clone();
        let subscriptions = vec![
            cx.subscribe(&hub, |this: &mut Self, _, event: &HubEvent, cx| {
                if this.concerns(event) {
                    this.load(cx);
                }
            }),
            cx.observe(&attention, |this: &mut Self, _, cx| {
                let waiting = this.waiting_now(cx);
                if assign(&mut this.waiting, waiting) {
                    this.load(cx);
                }
            }),
        ];
        let mut this = Self {
            hub,
            api,
            project_id,
            rows: Vec::new(),
            file: None,
            error: None,
            loaded: false,
            generation: 0,
            waiting: Vec::new(),
            _subscriptions: subscriptions,
        };
        this.waiting = this.waiting_now(cx);
        this.load(cx);
        this
    }

    fn waiting_now(&self, cx: &Context<Self>) -> Vec<(String, String)> {
        let attention = self.hub.read(cx).attention.read(cx);
        attention
            .entries()
            .into_iter()
            .filter(|e| e.kind == ConfigurationResourceKind::McpServers)
            .map(|e| (e.key, e.detail))
            .collect()
    }

    fn concerns(&self, event: &HubEvent) -> bool {
        match event {
            HubEvent::WorkbenchConnected => true,
            HubEvent::WorkbenchNotice { event_type, data } => match event_type.as_str() {
                "configuration.decided" => true,
                "mcp.changed" => {
                    let scope = &data["scope"];
                    scope["scope"] == "user"
                        || (scope["scope"] == "project"
                            && scope["projectId"].as_str() == self.project_id.as_deref())
                }
                _ => false,
            },
            _ => false,
        }
    }

    pub fn project_id(&self) -> Option<&str> {
        self.project_id.as_deref()
    }

    pub fn rows(&self) -> &[ServerRow] {
        &self.rows
    }

    pub fn row(&self, scope: Scope, name: &str) -> Option<&ServerRow> {
        self.rows
            .iter()
            .find(|row| row.scope == scope && row.name == name)
    }

    pub fn file(&self) -> Option<&FileStatus> {
        self.file.as_ref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Where an operation on a server of `scope` acts.
    fn target(&self, scope: Scope) -> Value {
        match (scope, &self.project_id) {
            (Scope::Project, Some(id)) => json!({ "scope": "project", "projectId": id }),
            _ => json!({ "scope": "user" }),
        }
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let scope = if self.project_id.is_some() {
            Scope::Project
        } else {
            Scope::User
        };
        let reply = self
            .api
            .call(Method::McpList, json!({ "target": self.target(scope) }));
        cx.spawn(async move |this, cx| {
            let result = reply.await.and_then(parse::<Listing>);
            this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                let changed = match result {
                    Ok(listing) => {
                        let rows = assign(&mut this.rows, listing.servers);
                        let file = assign(&mut this.file, Some(listing.file));
                        let error = assign(&mut this.error, None);
                        let loaded = assign(&mut this.loaded, true);
                        rows || file || error || loaded
                    }
                    Err(error) => assign(&mut this.error, Some(error)),
                };
                if changed {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Runs one operation and reads the list again. Detach the task to let it
    /// finish when its page closes.
    fn run<T: serde::de::DeserializeOwned + 'static>(
        &mut self,
        method: Method,
        params: Value,
        cx: &mut Context<Self>,
    ) -> Task<Result<T, String>> {
        let reply = self.api.call(method, params);
        cx.spawn(async move |this, cx| {
            let result = reply.await.and_then(parse::<T>);
            this.update(cx, |this, cx| this.load(cx)).ok();
            result
        })
    }

    /// Adds or edits an entry in the file of `scope`; secret values go to the
    /// vault and are not kept here.
    pub fn save(
        &mut self,
        scope: Scope,
        submission: Submission,
        previous_name: Option<String>,
        replace_invalid: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<SaveOutcome, String>> {
        let mut params = json!({
            "target": self.target(scope),
            "name": submission.name,
            "entry": submission.entry,
        });
        if let Some(previous) = previous_name.filter(|p| *p != submission.name) {
            params["previousName"] = previous.into();
        }
        if !submission.secrets.is_empty() {
            params["secrets"] = Value::Object(submission.secrets);
        }
        if replace_invalid {
            params["replaceInvalid"] = true.into();
        }
        let previous = params["previousName"].as_str().map(str::to_string);
        let reply = self.api.call(Method::McpSave, params);
        cx.spawn(async move |this, cx| {
            let result = reply.await.and_then(parse::<SaveOutcome>);
            this.update(cx, |this, cx| {
                if let Ok(SaveOutcome::Saved { server }) = &result {
                    this.adopt(previous.as_deref(), server, cx);
                }
                this.load(cx);
            })
            .ok();
            result
        })
    }

    /// Lists a saved entry at once, so its page is there before the next read.
    fn adopt(&mut self, previous: Option<&str>, server: &ServerRow, cx: &mut Context<Self>) {
        let name = previous.unwrap_or(&server.name);
        match self
            .rows
            .iter_mut()
            .find(|row| row.scope == server.scope && row.name == name)
        {
            Some(row) => *row = server.clone(),
            None => self.rows.push(server.clone()),
        }
        cx.notify();
    }

    fn named(&self, scope: Scope, name: &str) -> Value {
        json!({ "target": self.target(scope), "name": name })
    }

    pub fn remove(
        &mut self,
        scope: Scope,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<Value, String>> {
        let params = self.named(scope, name);
        self.run(Method::McpRemove, params, cx)
    }

    pub fn disconnect(
        &mut self,
        scope: Scope,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<Value, String>> {
        let params = self.named(scope, name);
        self.run(Method::McpDisconnect, params, cx)
    }

    pub fn test(
        &mut self,
        scope: Scope,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<TestResult, String>> {
        let params = self.named(scope, name);
        self.run(Method::McpTest, params, cx)
    }
}

#[cfg(test)]
#[path = "tests/state.rs"]
mod tests;
