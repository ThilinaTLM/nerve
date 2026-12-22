//! The extensions and accounts of one Settings tab (the web's
//! `ScopedExtensionsState` and `accounts-state`). A project tab also reads the
//! user's view: its values are what the project inherits. Every write names
//! its level and is checked against that level's file revision and digest;
//! a conflict reads again and is never sent again.

use std::rc::Rc;

use gpui::{Context, Task};
use nerve_client::contracts::CredentialKey;
use serde_json::{Map, Value, json};

use super::model::{Account, Accounts, Extension, ExtensionsView};
use super::view::{Level, entry_with_enabled, entry_with_setting};
use crate::settings::api::{Method, SettingsApi};

/// One stored choice to write or, with `None`, to remove.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Enabled(Option<bool>),
    Setting(String, Option<Value>),
}

pub struct Extensions {
    api: Rc<dyn SettingsApi>,
    project_id: Option<String>,
    /// What the tab shows: the project's view, or the user's.
    view: Option<ExtensionsView>,
    /// The user's view while a project is shown.
    inherited: Option<ExtensionsView>,
    accounts: Accounts,
    /// `extensions.ui.contributions` pages of the project.
    pages: Vec<Value>,
    error: Option<String>,
    saving: bool,
    generation: u64,
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("Unexpected reply: {e}"))
}

/// What a refused save says.
fn refusal(result: &Value) -> String {
    match result["status"].as_str() {
        Some("conflict") => "The extension settings changed elsewhere. Review the current values \
                             and try again."
            .to_string(),
        Some("unavailable") => {
            "The extension settings file is unavailable. Fix or reset it first.".to_string()
        }
        Some("read-only") => result["message"].as_str().unwrap_or_default().to_string(),
        Some("invalid") => result["issues"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|issue| issue["message"].as_str())
            .collect::<Vec<_>>()
            .join(" "),
        _ => "Unexpected reply.".to_string(),
    }
}

impl Extensions {
    pub fn new(
        api: Rc<dyn SettingsApi>,
        project_id: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            api,
            project_id,
            view: None,
            inherited: None,
            accounts: Accounts::default(),
            pages: Vec::new(),
            error: None,
            saving: false,
            generation: 0,
        };
        this.load(cx);
        this
    }

    pub fn api(&self) -> Rc<dyn SettingsApi> {
        self.api.clone()
    }

    pub fn project_id(&self) -> Option<&str> {
        self.project_id.as_deref()
    }

    pub fn view(&self) -> Option<&ExtensionsView> {
        self.view.as_ref()
    }

    /// The user's view: the tab's own without a project.
    pub fn user_view(&self) -> Option<&ExtensionsView> {
        match self.project_id {
            Some(_) => self.inherited.as_ref(),
            None => self.view.as_ref(),
        }
    }

    pub fn view_at(&self, level: Level) -> Option<&ExtensionsView> {
        match level {
            Level::User => self.user_view(),
            Level::Project => self.project_id.as_ref().and(self.view.as_ref()),
        }
    }

    pub fn accounts(&self) -> &Accounts {
        &self.accounts
    }

    /// The labels of the pages an extension adds to the project.
    pub fn pages_of(&self, id: &str) -> Vec<String> {
        self.pages
            .iter()
            .filter(|page| page["extensionId"] == id)
            .filter_map(|page| page["label"].as_str().map(str::to_string))
            .collect()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn saving(&self) -> bool {
        self.saving
    }

    fn target(&self, level: Level) -> Value {
        match (level, &self.project_id) {
            (Level::Project, Some(id)) => json!({ "scope": "project", "projectId": id }),
            _ => json!({ "scope": "user" }),
        }
    }

    /// The level of the tab's own view.
    fn own(&self) -> Level {
        match self.project_id {
            Some(_) => Level::Project,
            None => Level::User,
        }
    }

    /// Reads everything again. What a refused write says stays until the next
    /// write or [`Self::retry`].
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let view = self.api.call(
            Method::ExtensionsGet,
            json!({ "target": self.target(self.own()) }),
        );
        let inherited = self.project_id.is_some().then(|| {
            self.api.call(
                Method::ExtensionsGet,
                json!({ "target": self.target(Level::User) }),
            )
        });
        let accounts = self.api.call(Method::AccountsList, json!({}));
        let pages = self.project_id.as_ref().map(|id| {
            self.api
                .call(Method::ExtensionPages, json!({ "projectId": id }))
        });
        cx.spawn(async move |this, cx| {
            let pages = match pages {
                Some(reply) => reply.await.ok(),
                None => None,
            };
            let view = view.await.and_then(parse::<ExtensionsView>);
            let inherited = match inherited {
                Some(reply) => Some(reply.await.and_then(parse::<ExtensionsView>)),
                None => None,
            };
            let accounts = accounts.await.and_then(parse::<Accounts>);
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match view {
                    Ok(view) => this.view = Some(view),
                    Err(error) => this.error = Some(error),
                }
                match inherited {
                    Some(Ok(view)) => this.inherited = Some(view),
                    Some(Err(error)) => this.error = Some(error),
                    None => {}
                }
                this.pages = pages
                    .and_then(|reply| reply["pages"].as_array().cloned())
                    .unwrap_or_default();
                match accounts {
                    Ok(accounts) => this.accounts = accounts,
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The error's Reload button.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.load(cx);
    }

    /// The write of one change at one level, against what is shown now.
    fn request(&self, level: Level, id: &str, change: &Change) -> Result<(Method, Value), String> {
        let view = self
            .view_at(level)
            .ok_or("The extension settings are not loaded.")?;
        let extension = view
            .extension(id)
            .ok_or("That extension is no longer there.")?;
        let mut params = json!({
            "target": self.target(level),
            "expected": { "revision": view.file.revision, "digest": view.file.digest },
            "id": id,
        });
        let method = match change {
            Change::Enabled(None) => {
                params["fields"] = json!(["enabled"]);
                Method::ExtensionsReset
            }
            Change::Enabled(Some(on)) => {
                params["entry"] = entry_with_enabled(extension, *on);
                Method::ExtensionsSave
            }
            Change::Setting(key, None) => {
                params["fields"] = json!([key]);
                Method::ExtensionsReset
            }
            Change::Setting(key, Some(value)) => {
                params["entry"] = entry_with_setting(extension, key, Some(value.clone()));
                Method::ExtensionsSave
            }
        };
        Ok((method, params))
    }

    fn store(&mut self, level: Level, view: ExtensionsView, cx: &mut Context<Self>) {
        // A read still in flight is older than this answer.
        self.generation += 1;
        if level == self.own() {
            self.view = Some(view);
        } else {
            self.inherited = Some(view);
        }
        cx.notify();
    }

    /// Writes the changes of one extension in order, stopping at the first
    /// that is refused.
    pub fn apply(&mut self, id: String, changes: Vec<(Level, Change)>, cx: &mut Context<Self>) {
        if self.saving || changes.is_empty() {
            return;
        }
        self.saving = true;
        self.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut reread = false;
            for (level, change) in changes {
                let request = this.update(cx, |this, _| {
                    this.request(level, &id, &change)
                        .map(|(method, params)| this.api.call(method, params))
                });
                let Ok(request) = request else {
                    return;
                };
                let result = match request {
                    Ok(reply) => reply.await,
                    Err(error) => Err(error),
                };
                let saved = this.update(cx, |this, cx| {
                    let outcome = result.and_then(|result| {
                        if result["status"] == "saved" {
                            parse::<ExtensionsView>(result["view"].clone()).map(Ok)
                        } else {
                            Ok(Err((refusal(&result), result["status"] == "conflict")))
                        }
                    });
                    match outcome {
                        Ok(Ok(view)) => {
                            // The project resolves the user's values.
                            reread |= level != this.own();
                            this.store(level, view, cx);
                            true
                        }
                        Ok(Err((message, conflict))) => {
                            if conflict {
                                this.load(cx);
                            }
                            this.error = Some(message);
                            false
                        }
                        Err(error) => {
                            this.error = Some(error);
                            false
                        }
                    }
                });
                if !matches!(saved, Ok(true)) {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                if reread && this.error.is_none() {
                    this.load(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trust_project(&mut self, trusted: bool, cx: &mut Context<Self>) {
        let (Some(project), Some(view)) = (&self.project_id, &self.view) else {
            return;
        };
        if self.saving {
            return;
        }
        let params = json!({
            "projectId": project,
            "expectedDigest": view.file.digest,
            "trusted": trusted,
        });
        self.installed(Method::ExtensionsTrust, params, cx);
    }

    /// Reads the installed extensions from disk again; never grants consent.
    pub fn reload_installed(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let params = json!({ "target": self.target(self.own()) });
        self.installed(Method::ExtensionsReload, params, cx);
    }

    /// A request answering with the tab's view.
    fn installed(&mut self, method: Method, params: Value, cx: &mut Context<Self>) {
        self.saving = true;
        cx.notify();
        let reply = self.api.call(method, params);
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(result) if result["status"] == "conflict" => {
                        this.load(cx);
                        this.error = Some(
                            "The project's extension file changed. Review it again.".to_string(),
                        );
                    }
                    Ok(result) => match parse::<ExtensionsView>(result["view"].clone()) {
                        Ok(view) => {
                            this.error = None;
                            let own = this.own();
                            this.store(own, view, cx);
                        }
                        Err(error) => this.error = Some(error),
                    },
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Saves an account. The typed secrets leave only as envelopes encrypted
    /// for this daemon; the error keeps the dialog open.
    pub fn save_account(
        &mut self,
        mut params: Value,
        secrets: std::collections::BTreeMap<String, String>,
        cx: &mut Context<Self>,
    ) -> Task<Result<Account, String>> {
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            if !secrets.is_empty() {
                let key: CredentialKey = parse(api.call(Method::CredentialKey, json!({})).await?)?;
                let mut envelopes = Map::new();
                for (name, secret) in secrets {
                    let envelope = nerve_client::encrypt_secret(&key, &secret)
                        .map_err(|_| "Could not encrypt the secret.".to_string())?;
                    envelopes.insert(
                        name,
                        serde_json::to_value(envelope).map_err(|e| e.to_string())?,
                    );
                }
                params["secrets"] = Value::Object(envelopes);
            }
            let reply = api.call(Method::AccountsSave, params).await?;
            let account = parse::<Account>(reply["account"].clone())?;
            let _ = this.update(cx, |this, cx| this.load(cx));
            Ok(account)
        })
    }

    pub fn delete_account(
        &mut self,
        kind: &str,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let reply = self
            .api
            .call(Method::AccountsDelete, json!({ "kind": kind, "id": id }));
        cx.spawn(async move |this, cx| {
            reply.await?;
            let _ = this.update(cx, |this, cx| this.load(cx));
            Ok(())
        })
    }

    /// Tests the account's connection; the result is stored with it.
    pub fn test_account(
        &mut self,
        kind: &str,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<Value, String>> {
        let reply = self
            .api
            .call(Method::AccountsTest, json!({ "kind": kind, "id": id }));
        cx.spawn(async move |this, cx| {
            let health = reply.await?["health"].clone();
            let _ = this.update(cx, |this, cx| this.load(cx));
            Ok(health)
        })
    }

    /// The extension as one level stores it.
    pub fn extension_at(&self, level: Level, id: &str) -> Option<&Extension> {
        self.view_at(level)?.extension(id)
    }
}

#[cfg(test)]
#[path = "tests/state.rs"]
mod tests;
