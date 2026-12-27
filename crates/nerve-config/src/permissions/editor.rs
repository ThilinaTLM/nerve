//! The permission editor of Settings: reading the rule sets and overlays, saving and
//! deleting a rule. Port of `permission-configuration.ts` and `permission-rule-sets.ts`.

use std::path::PathBuf;

use futures::future::BoxFuture;
use nerve_contracts::{
    PermissionOverlayDocument, PermissionRule, PermissionRuleSet, TrustState, TrustedResourceKind,
    TrustedResourceStatus,
};
use serde_json::{Value, json};

use super::files::{FileContent, read_file};
use super::source::PermissionSource;
use super::write::change_overlay;
use crate::error::{ConfigError, Result};
use crate::project::{Classification, Unusable, types};
use crate::schema;
use crate::trust::bytes_digest;

/// Where an edited rule lives.
#[derive(Debug, Clone)]
pub struct RuleTarget {
    /// `user` or `project`.
    pub scope: String,
    pub project_id: Option<String>,
    pub rule_set_id: String,
}

struct ProjectOverlay {
    path: PathBuf,
    document: Value,
    trust: Value,
}

fn empty() -> Value {
    json!({"schemaVersion": 2, "overlays": []})
}

fn user_overlay(content: &FileContent) -> std::result::Result<Value, String> {
    let bytes = match content {
        FileContent::Missing => return Ok(empty()),
        FileContent::Error(message) => return Err(message.clone()),
        FileContent::Bytes(bytes) => bytes,
    };
    let value = nerve_compat::json::parse(&String::from_utf8_lossy(bytes))
        .map_err(|error| error.to_string())?;
    schema::normalize::<PermissionOverlayDocument>(&value).map_err(|error| error.to_string())
}

impl PermissionSource {
    /// Built-in rule sets and the user's valid ones; a broken file is left out.
    async fn editor_rule_sets(&self) -> Result<Vec<PermissionRuleSet>> {
        let mut values = self.built_in_rule_sets();
        for path in self.rule_set_paths().await? {
            let FileContent::Bytes(bytes) = read_file(&path).await else {
                continue;
            };
            let value = nerve_compat::json::parse(&String::from_utf8_lossy(&bytes));
            if let Some(rule_set) = value.ok().and_then(|value| schema::decode(&value).ok()) {
                values.push(rule_set);
            }
        }
        Ok(values)
    }

    /// Loading upgrades the project file.
    async fn project_overlay_state(&self, project_id: &str) -> Result<ProjectOverlay> {
        let files = self.files();
        let project = files.project(project_id)?;
        let path = project.directory.join(".nerve/config/permissions.json");
        let loaded = files
            .migrations
            .load(&project, types::permissions().as_ref())
            .await;
        let state = |document, trust| {
            Ok(ProjectOverlay {
                path: path.clone(),
                document,
                trust,
            })
        };
        if matches!(
            loaded.classification,
            Classification::Corrupted | Classification::Incompatible
        ) {
            let digest = loaded
                .source_digest
                .map_or("unavailable".to_owned(), |digest| {
                    format!("sha256:{digest}")
                });
            return state(
                empty(),
                json!({
                    "status": "invalid",
                    "digest": digest,
                    "reason": "Project permissions are invalid or incompatible; tool execution is blocked.",
                }),
            );
        }
        let bytes = match read_file(&path).await {
            FileContent::Missing => return state(empty(), json!({"status": "missing"})),
            FileContent::Error(message) => return Err(ConfigError::msg(message)),
            FileContent::Bytes(bytes) => bytes,
        };
        let digest = bytes_digest(&bytes);
        let parsed = nerve_compat::json::parse(&String::from_utf8_lossy(&bytes))
            .map_err(|error| error.to_string())
            .and_then(|value| {
                types::project_overlay(&value).map_err(|issues| Unusable::from(issues).0)
            });
        let document = match parsed {
            Ok(document) => document,
            Err(reason) => {
                let trust = json!({"status": "invalid", "digest": digest, "reason": reason});
                return state(empty(), trust);
            }
        };
        let kind = TrustedResourceKind::Permissions;
        let key = path.to_string_lossy();
        let row = files.trust.find(kind, Some(project_id), &key)?;
        let status = files.trust.state(kind, Some(project_id), &key, &digest);
        let mut trust = json!({"status": status, "digest": digest});
        match row {
            Some(row) if row.status == TrustedResourceStatus::Trusted => {
                trust["trustedDigest"] = row.content_digest.into();
                trust["trustedAt"] = row.updated_at.into();
                if status != TrustState::Trusted {
                    trust["reason"] = "The file changed after it was trusted.".into();
                }
            }
            _ if status == TrustState::Declined => {
                trust["reason"] = "The file was declined.".into();
            }
            _ => trust["reason"] = "The file has not been trusted.".into(),
        }
        state(document, trust)
    }

    /// `PermissionPolicyConfiguration`.
    pub async fn configuration(&self, project_id: Option<&str>) -> Result<Value> {
        let mut diagnostics = Vec::new();
        let catalog = self.editor_rule_sets().await?;
        let user_path = self
            .files()
            .paths
            .user_config_dir()
            .join("permissions.json");
        let user = user_overlay(&read_file(&user_path).await).unwrap_or_else(|error| {
            diagnostics.push(format!("User permissions file is invalid: {error}"));
            empty()
        });
        let project = match project_id {
            Some(id) => Some(self.project_overlay_state(id).await?),
            None => None,
        };
        if let Some(project) = &project
            && project.trust["status"] == "invalid"
        {
            let reason = project.trust["reason"].as_str().unwrap_or_default();
            diagnostics.push(format!("Project permissions file is invalid: {reason}"));
        }
        let rule_sets: Vec<Value> = catalog
            .into_iter()
            .map(|rule_set| {
                let full = serde_json::to_value(rule_set).unwrap_or_default();
                let mut entry = serde_json::Map::new();
                for key in ["id", "name", "description", "source", "enabled"] {
                    if let Some(value) = full.get(key) {
                        entry.insert(key.into(), value.clone());
                    }
                }
                entry.insert("available".into(), true.into());
                entry.insert("rules".into(), full["rules"].clone());
                entry.into()
            })
            .collect();
        let (document, trust) = match project {
            Some(project) => (project.document, project.trust),
            None => (empty(), json!({"status": "missing"})),
        };
        Ok(json!({
            "ruleSets": rule_sets,
            "userOverlays": user,
            "projectOverlays": document,
            "projectTrust": trust,
            "diagnostics": diagnostics,
        }))
    }

    /// The file an edit goes to, when it may be edited.
    async fn writable(&self, target: &RuleTarget) -> Result<PathBuf> {
        let catalog = self.editor_rule_sets().await?;
        if !catalog.iter().any(|set| set.id == target.rule_set_id) {
            return Err(ConfigError::msg(format!(
                "Unknown permission rule set: {}",
                target.rule_set_id
            )));
        }
        if target.scope == "user" {
            return Ok(self
                .files()
                .paths
                .user_config_dir()
                .join("permissions.json"));
        }
        let id = target.project_id.as_deref().ok_or_else(|| {
            ConfigError::msg("A project is required to edit project permissions.")
        })?;
        let project = self.project_overlay_state(id).await?;
        if matches!(
            project.trust["status"].as_str(),
            Some("needs_review" | "declined" | "invalid")
        ) {
            return Err(ConfigError::msg(
                "Project permissions are not trusted. Review the file and trust it before editing.",
            ));
        }
        Ok(project.path)
    }

    async fn edit(
        &self,
        target: &RuleTarget,
        mutate: impl FnOnce(&mut Value) -> Result<()> + Send + 'static,
    ) -> Result<Value> {
        let path = self.writable(target).await?;
        let files = self.files();
        if target.scope == "project" {
            let project = files.project(target.project_id.as_deref().unwrap_or_default())?;
            files
                .migrations
                .transact(
                    &project,
                    types::permissions().as_ref(),
                    move |mut document| {
                        Box::pin(async move {
                            mutate(&mut document)?;
                            Ok(((), crate::project::Mutation::Write(document)))
                        })
                            as BoxFuture<'static, Result<((), crate::project::Mutation)>>
                    },
                    true,
                )
                .await?;
        } else {
            change_overlay(&files.trust, "user", &path, mutate).await?;
        }
        self.reload(Some(&[path])).await;
        self.configuration(target.project_id.as_deref()).await
    }

    /// `permissionRuleSet.list`: the built-ins and every readable rule set file.
    pub async fn rule_set_list(&self) -> Result<Value> {
        Ok(json!({"ruleSets": self.editor_rule_sets().await?}))
    }

    /// Adds a rule, or replaces `previous_id` in place.
    pub async fn save_rule(
        &self,
        target: &RuleTarget,
        previous_id: Option<String>,
        rule: &Value,
    ) -> Result<Value> {
        let rule = schema::normalize::<PermissionRule>(rule)?;
        let rule_set_id = target.rule_set_id.clone();
        self.edit(target, move |document| {
            let overlays = document["overlays"].as_array_mut();
            let overlays = overlays.ok_or_else(|| ConfigError::msg("Invalid overlay"))?;
            let at = overlays
                .iter()
                .position(|o| o["ruleSetId"] == rule_set_id.as_str());
            let at = at.unwrap_or_else(|| {
                overlays.push(json!({"ruleSetId": rule_set_id, "rules": []}));
                overlays.len() - 1
            });
            let rules = overlays[at]["rules"].as_array_mut();
            let rules = rules.ok_or_else(|| ConfigError::msg("Invalid overlay"))?;
            let id = rule["id"].as_str().unwrap_or_default().to_owned();
            match previous_id {
                None => {
                    if rules.iter().any(|r| r["id"] == rule["id"]) {
                        return Err(ConfigError::msg(format!(
                            "A rule with ID \"{id}\" already exists."
                        )));
                    }
                    rules.push(rule);
                }
                Some(previous) => {
                    let found = rules.iter_mut().find(|r| r["id"] == previous.as_str());
                    let found = found.ok_or_else(|| {
                        ConfigError::msg(format!("Rule \"{previous}\" no longer exists."))
                    })?;
                    *found = rule;
                }
            }
            Ok(())
        })
        .await
    }

    /// Removes a rule, and its overlay when it was the last one.
    pub async fn delete_rule(&self, target: &RuleTarget, rule_id: String) -> Result<Value> {
        let rule_set_id = target.rule_set_id.clone();
        self.edit(target, move |document| {
            let missing = || ConfigError::msg(format!("Rule \"{rule_id}\" no longer exists."));
            let overlays = document["overlays"].as_array_mut().ok_or_else(missing)?;
            let at = overlays
                .iter()
                .position(|o| o["ruleSetId"] == rule_set_id.as_str())
                .ok_or_else(missing)?;
            let rules = overlays[at]["rules"].as_array_mut().ok_or_else(missing)?;
            let before = rules.len();
            rules.retain(|rule| rule["id"] != rule_id.as_str());
            if rules.len() == before {
                return Err(missing());
            }
            if rules.is_empty() {
                overlays.remove(at);
            }
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
#[path = "tests/editor.rs"]
mod tests;
