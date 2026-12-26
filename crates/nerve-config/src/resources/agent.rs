//! Agent preferences (`agent.json`, conversation defaults) and agent profiles, including
//! the checks of hand-edited files. Port of `agent-configuration-provider.ts` and
//! `hand-edits.ts`.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::TrustState;
use serde_json::{Value, json};

use super::findings::{Approval, Finding, resources_from_findings, warning};
use super::{ResourceContext, ResourceProvider};
use crate::agent::documents::{Target, issue_diagnostics};
use crate::agent::profiles::Lookup;
use crate::agent::service::AgentService;
use crate::error::Result;
use crate::permissions::PermissionSource;
use crate::store::{Accept, DocumentIssue, Health};

const GENERAL_PROJECT: &str = "Settings → General, project column";
const GENERAL_USER: &str = "Settings → General";
const PROFILES: &str = "Settings → Agents or Sub-agents";

/// What a diagnostic code means and what to do next, with the parser's detail.
pub fn explain(code: &str, detail: Option<&str>) -> String {
    let meaning = match code {
        "malformed-json" => "Not valid JSON, so the whole file is ignored. Fix the syntax.",
        "invalid-value" => {
            "Invalid value. Correct it against the file's JSON Schema in the configure-nerve skill."
        }
        "unknown-field" => {
            "Unknown field; unknown keys are rejected. Remove it or correct its name."
        }
        "future-version" => {
            "Written by a newer Nerve version, which this version cannot read. Leave the file as it is and tell the user to upgrade Nerve."
        }
        "io-error" => {
            "Could not be read. Check that it exists and is readable by the user running Nerve."
        }
        "legacy-conversion-required" => {
            "Uses an older format that could not be converted automatically. Leave the file as it is; the user can repair it in Settings."
        }
        _ => return detail.unwrap_or(code).to_owned(),
    };
    match detail {
        Some(detail) if !detail.is_empty() && !meaning.contains(detail) => {
            format!("{meaning} Detail: {detail}")
        }
        _ => meaning.to_owned(),
    }
}

fn identify(document: &str) -> (&'static str, String) {
    match document.strip_prefix("profile:") {
        Some(name) => ("agent-profile", name.to_owned()),
        None if document == "agent" => ("agent-preferences", "agent.json".into()),
        None => ("agent-preferences", format!("{document}.json")),
    }
}

/// The diagnostic record of agent configuration, as a finding.
fn finding(issue: &Value, previous_version_active: bool) -> Finding {
    let text = |key: &str| issue[key].as_str().unwrap_or_default();
    let (kind, id) = identify(text("document"));
    let at = Finding {
        kind,
        id,
        scope: text("scope").to_owned(),
        path: Some(text("path").to_owned()),
        ..Finding::default()
    };
    let place = if text("document") != "agent" {
        PROFILES
    } else if text("scope") == "user" {
        GENERAL_USER
    } else {
        GENERAL_PROJECT
    };
    let code = text("code");
    if code == "needs-review" || code == "declined" {
        return Finding {
            approval: Some(Approval::trust(place)),
            declined: code == "declined",
            ..at
        };
    }
    let mut diagnostic = json!({
        "level": "error",
        "code": code,
        "message": explain(code, issue["message"].as_str()),
    });
    if !text("pointer").is_empty() {
        diagnostic["pointer"] = text("pointer").into();
    }
    Finding {
        previous_version_active,
        diagnostic: Some(diagnostic),
        ..at
    }
}

/// Only the scope's own files.
fn own(context: &ResourceContext, issue: &Value) -> bool {
    issue["scope"] == context.scope()
        && (!context.project_scope || issue["scopeId"] == json!(context.project_id))
}

/// Selecting a rule set that does not exist blocks every tool call, so such a file never
/// replaces loaded preferences.
fn selects_known_rule_set(mut ids: Vec<String>) -> Arc<Accept> {
    ids.sort();
    Arc::new(
        move |document: &Value| match document["overrides"]["permissionRuleSetId"].as_str() {
            Some(id) if !ids.iter().any(|known| known == id) => vec![DocumentIssue {
                code: "invalid-value".into(),
                pointer: "/overrides/permissionRuleSetId".into(),
                message: Some(format!(
                    "No selectable rule set has the id \"{id}\". Available: {}.",
                    ids.join(", ")
                )),
            }],
            _ => Vec::new(),
        },
    )
}

pub struct AgentResources {
    pub service: AgentService,
    /// Which rule sets preferences may select.
    pub permissions: PermissionSource,
}

impl AgentResources {
    fn target(&self, context: &ResourceContext) -> Result<Target> {
        Ok(match context.project_scope {
            true => Target::Project(context.project()?.to_owned()),
            false => Target::User,
        })
    }

    async fn untrusted(&self, context: &ResourceContext) -> Result<Vec<Finding>> {
        let target = self.target(context)?;
        let state = self.service.ensure_loaded(&target).await?;
        let path = self
            .service
            .agent_path(&target)?
            .to_string_lossy()
            .into_owned();
        // A broken file waits for approval too, once it can be read.
        let digest = match &state {
            Health::Unavailable { source_digest, .. } => source_digest.as_deref(),
            _ => state.loaded().map(|loaded| loaded.digest.as_str()),
        };
        let trust = self.service.trust_state(&target, &path, digest);
        if trust == TrustState::Trusted {
            return Ok(Vec::new());
        }
        Ok(vec![Finding {
            kind: "agent-preferences",
            id: "agent.json".into(),
            scope: context.scope().into(),
            path: Some(path),
            approval: Some(Approval::trust(if context.project_scope {
                GENERAL_PROJECT
            } else {
                GENERAL_USER
            })),
            declined: trust == TrustState::Declined,
            ..Finding::default()
        }])
    }

    /// Sub-agent settings that name a profile that no longer exists.
    async fn missing_subagents(&self, context: &ResourceContext) -> Result<Vec<Finding>> {
        let target = self.target(context)?;
        let state = self.service.ensure_loaded(&target).await?;
        let Some(loaded) = state.loaded() else {
            return Ok(Vec::new());
        };
        let path = self
            .service
            .agent_path(&target)?
            .to_string_lossy()
            .into_owned();
        let project = context
            .project_id
            .as_deref()
            .filter(|_| context.project_scope);
        let mut found = Vec::new();
        let subagents = loaded.document["overrides"]["subagents"].as_object();
        for name in subagents.into_iter().flat_map(|all| all.keys()) {
            let lookup = self.service.profiles().get(name, project, true).await?;
            let Lookup::Unavailable { diagnostics } = lookup else {
                continue;
            };
            if !diagnostics.iter().any(|d| d["code"] == "missing-profile") {
                continue;
            }
            let mut diagnostic = warning(
                "missing-profile",
                format!(
                    "No profile is named \"{name}\", so this setting has no effect. Remove the entry, or rename it if the profile was renamed."
                ),
            );
            diagnostic["pointer"] = format!("/overrides/subagents/{name}").into();
            found.push(Finding {
                kind: "agent-preferences",
                id: "agent.json".into(),
                scope: context.scope().into(),
                path: Some(path.clone()),
                diagnostic: Some(diagnostic),
                ..Finding::default()
            });
        }
        Ok(found)
    }

    async fn preferences(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let target = self.target(context)?;
        let agent = self.service.ensure_loaded(&target).await?;
        let creation = self.service.load_creation(&target).await?;
        let mut found = Vec::new();
        for (id, state, path) in [
            ("agent.json", agent, self.service.agent_path(&target)?),
            (
                "conversation-defaults.json",
                creation,
                self.service.creation_path(&target)?,
            ),
        ] {
            // An absent optional file is not a resource.
            if matches!(state, crate::store::Health::MissingOptional(_)) {
                continue;
            }
            found.push(Finding {
                kind: "agent-preferences",
                id: id.into(),
                scope: context.scope().into(),
                path: Some(path.to_string_lossy().into_owned()),
                ..Finding::default()
            });
        }
        found.extend(
            self.service
                .health()
                .iter()
                .filter(|issue| own(context, issue))
                .filter(|issue| {
                    !issue["document"]
                        .as_str()
                        .is_some_and(|d| d.starts_with("profile:"))
                })
                .map(|issue| finding(issue, false)),
        );
        found.extend(self.missing_subagents(context).await?);
        found.extend(self.untrusted(context).await?);
        Ok(resources_from_findings(found))
    }

    /// The entries and listing diagnostics of the scope's profile catalog.
    async fn listing(&self, target: &Target) -> Result<(Vec<Value>, Vec<Value>)> {
        let listing = self
            .service
            .profiles()
            .list_for_editing(target, false)
            .await?;
        let part = |key: &str| listing[key].as_array().cloned().unwrap_or_default();
        Ok((part("profiles"), part("diagnostics")))
    }

    async fn rule_set_ids(&self) -> Vec<String> {
        self.permissions.selectable_rule_set_ids().await
    }

    /// A profile that names a missing rule set loads, but blocks every tool call.
    fn unknown_rule_sets(entry: &Value, ids: &[String]) -> Vec<Finding> {
        let mut found = Vec::new();
        for section in ["recommendations", "requirements"] {
            let selected = entry["definition"][section]["permissionRuleSetId"].as_str();
            let Some(id) = selected.filter(|id| !ids.iter().any(|known| known == id)) else {
                continue;
            };
            let mut available = ids.to_vec();
            available.sort();
            let mut diagnostic = warning(
                "unknown-rule-set",
                format!(
                    "No rule set has the id \"{id}\", so every tool call of a conversation using this profile is blocked. Available: {}.",
                    available.join(", ")
                ),
            );
            diagnostic["pointer"] = format!("/{section}/permissionRuleSetId").into();
            found.push(Finding {
                diagnostic: Some(diagnostic),
                ..Self::profile_finding(entry)
            });
        }
        found
    }

    fn profile_finding(entry: &Value) -> Finding {
        let source = entry["source"].as_str().unwrap_or_default();
        Finding {
            kind: "agent-profile",
            id: entry["name"].as_str().unwrap_or_default().into(),
            scope: source.into(),
            path: entry["path"]
                .as_str()
                .filter(|_| source != "builtin")
                .map(str::to_owned),
            ..Finding::default()
        }
    }

    fn profile(entry: &Value, ids: &[String], shadowed_by: Option<&str>) -> Vec<Value> {
        let mut findings = vec![Self::profile_finding(entry)];
        let issues = entry["diagnostics"].as_array().into_iter().flatten();
        findings.extend(issues.map(|issue| finding(issue, false)));
        findings.extend(Self::unknown_rule_sets(entry, ids));
        let mut resources = resources_from_findings(findings);
        if let Some(resource) = resources.first_mut()
            && resource["state"] == "active"
        {
            if let Some(by) = shadowed_by {
                resource["state"] = "shadowed".into();
                resource["shadowedBy"] = by.into();
            } else if entry["enabled"] == false {
                resource["state"] = "disabled".into();
            }
        }
        resources
    }

    async fn profile_warnings(
        &self,
        context: &ResourceContext,
        ids: &[String],
    ) -> Result<Vec<Finding>> {
        let (profiles, _) = self.listing(&self.target(context)?).await?;
        Ok(profiles
            .iter()
            .filter(|entry| entry["source"] == context.scope())
            .flat_map(|entry| Self::unknown_rule_sets(entry, ids))
            .collect())
    }
}

#[async_trait]
impl ResourceProvider for AgentResources {
    fn kind(&self) -> &'static str {
        "agent-preferences"
    }

    async fn list(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let target = self.target(context)?;
        let (profiles, diagnostics) = self.listing(&target).await?;
        let ids = self.rule_set_ids().await;
        let stray = resources_from_findings(
            diagnostics
                .iter()
                .filter(|issue| own(context, issue))
                .map(|issue| finding(issue, false)),
        );
        let mut found = self.preferences(context).await?;
        // A project copy hides the user's or the built-in profile of the same name.
        let mut in_project = Vec::new();
        if let Some(id) = context
            .project_id
            .as_ref()
            .filter(|_| !context.project_scope)
        {
            let (entries, _) = self.listing(&Target::Project(id.clone())).await?;
            in_project = entries
                .into_iter()
                .filter(|entry| entry["source"] == "project")
                .map(|entry| entry["name"].clone())
                .collect();
        }
        for entry in &profiles {
            if context.project_scope {
                if entry["source"] == "project" {
                    found.extend(Self::profile(entry, &ids, None));
                }
                continue;
            }
            let by = in_project.contains(&entry["name"]).then_some("project");
            found.extend(Self::profile(entry, &ids, by));
            if entry["shadows"] == "builtin" {
                found.push(json!({
                    "kind": "agent-profile",
                    "id": entry["name"],
                    "scope": "builtin",
                    "state": "shadowed",
                    "shadowedBy": "user",
                    "diagnostics": [],
                }));
            }
        }
        found.extend(stray);
        Ok(found)
    }

    async fn check(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let target = self.target(context)?;
        let ids = self.rule_set_ids().await;
        let accept = selects_known_rule_set(ids.clone());
        let mut issues = self.service.inspect(&target, Some(accept)).await?;
        issues.extend(self.service.inspect_creation(&target).await?);
        issues.extend(self.service.profiles().inspect(&target).await?);
        let mut found: Vec<Finding> = issues
            .iter()
            .filter(|issue| own(context, issue))
            .map(|issue| finding(issue, false))
            .collect();
        found.extend(self.profile_warnings(context, &ids).await?);
        found.extend(self.untrusted(context).await?);
        Ok(resources_from_findings(found))
    }

    async fn reload(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let target = self.target(context)?;
        let ids = self.rule_set_ids().await;
        let accept = selects_known_rule_set(ids.clone());
        let agent = self.service.reload(&target, true, Some(accept)).await?;
        let creation = self.service.reload_creation(&target, true).await?;
        let agent_path = self.service.agent_path(&target)?;
        let creation_path = self.service.creation_path(&target)?;
        let of = |document, path: &std::path::Path, issues: &[DocumentIssue]| {
            issue_diagnostics(&target, document, path, issues, None)
        };
        let mut kept = of("agent", &agent_path, &agent.rejected);
        kept.extend(of(
            "conversation-defaults",
            &creation_path,
            &creation.rejected,
        ));
        kept.extend(
            self.service
                .profiles()
                .reload_catalog(&target, true)
                .await?,
        );
        // Activated although it will not work, because nothing valid was loaded.
        let concerns = of("agent", &agent_path, &agent.concerns);
        self.service.ensure_loaded(&target).await?;
        self.service.load_creation(&target).await?;
        let (profiles, diagnostics) = self.listing(&target).await?;
        let mut current = self.service.health();
        current.extend(diagnostics);
        for entry in &profiles {
            current.extend(
                entry["diagnostics"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
        }
        let mut found: Vec<Finding> = kept
            .iter()
            .filter(|issue| own(context, issue))
            .map(|issue| finding(issue, true))
            .collect();
        found.extend(
            concerns
                .iter()
                .chain(&current)
                .filter(|issue| own(context, issue))
                .map(|issue| finding(issue, false)),
        );
        found.extend(self.profile_warnings(context, &ids).await?);
        found.extend(self.missing_subagents(context).await?);
        found.extend(self.untrusted(context).await?);
        Ok(resources_from_findings(found))
    }
}
