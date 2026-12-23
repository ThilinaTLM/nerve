//! `permission.configuration.get` for one tab, and the rule saves (the web's
//! `PermissionsPageController`). Every request names the tab's own project.

use std::rc::Rc;

use gpui::{Context, Task};
use serde_json::{Value, json};

use super::rules::Origin;
use crate::settings::api::{Method, SettingsApi};

pub struct Permissions {
    api: Rc<dyn SettingsApi>,
    project_id: Option<String>,
    /// The daemon's configuration, as it sent it.
    configuration: Option<Value>,
    error: Option<String>,
    generation: u64,
}

impl Permissions {
    pub fn new(
        api: Rc<dyn SettingsApi>,
        project_id: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            api,
            project_id,
            configuration: None,
            error: None,
            generation: 0,
        };
        this.load(cx);
        this
    }

    pub fn project_id(&self) -> Option<&str> {
        self.project_id.as_deref()
    }

    pub fn configuration(&self) -> Option<&Value> {
        self.configuration.as_ref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let params = match &self.project_id {
            Some(id) => json!({ "projectId": id }),
            None => json!({}),
        };
        let reply = self.api.call(Method::PermissionGet, params);
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(configuration) => {
                        this.configuration = Some(configuration);
                        this.error = None;
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The rule set of one level; a project request names the tab's project.
    fn target(&self, origin: Origin, rule_set: &str) -> Value {
        let mut target = json!({ "scope": origin.key(), "ruleSetId": rule_set });
        if origin == Origin::Project {
            target["projectId"] = json!(self.project_id);
        }
        target
    }

    /// Adds `rule`, or replaces the rule `previous`. The error keeps the
    /// editor open.
    pub fn save_rule(
        &mut self,
        origin: Origin,
        rule_set: &str,
        rule: Value,
        previous: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let mut params = self.target(origin, rule_set);
        params["rule"] = rule;
        if let Some(previous) = previous {
            params["previousRuleId"] = json!(previous);
        }
        self.mutate(origin, Method::PermissionSave, params, cx)
    }

    pub fn delete_rule(
        &mut self,
        origin: Origin,
        rule_set: &str,
        rule_id: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let mut params = self.target(origin, rule_set);
        params["ruleId"] = json!(rule_id);
        self.mutate(origin, Method::PermissionDelete, params, cx)
    }

    fn mutate(
        &mut self,
        origin: Origin,
        method: Method,
        params: Value,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        if origin == Origin::Project && self.project_id.is_none() {
            return Task::ready(Err("No project is open.".to_string()));
        }
        let reply = self.api.call(method, params);
        cx.spawn(async move |this, cx| {
            let configuration = reply.await?;
            let _ = this.update(cx, |this, cx| this.written(origin, configuration, cx));
            Ok(())
        })
    }

    /// Takes a write's answer. A user write names no project, so the daemon
    /// answers with an empty project level (the web shows that until a
    /// reload). The level already shown is kept and read again, so the page
    /// never hides rules that still apply.
    fn written(&mut self, origin: Origin, mut configuration: Value, cx: &mut Context<Self>) {
        // A read still in flight is older than this answer.
        self.generation += 1;
        let reread = origin == Origin::User && self.project_id.is_some();
        if reread && let Some(previous) = &self.configuration {
            for key in ["projectOverlays", "projectTrust"] {
                if let Some(value) = previous.get(key) {
                    configuration[key] = value.clone();
                }
            }
        }
        self.configuration = Some(configuration);
        self.error = None;
        if reread {
            self.load(cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
#[path = "tests/state.rs"]
mod tests;
