//! Skills of the user, the project and Nerve itself. They are read from disk for every
//! run, so reload equals check. Port of `skill-provider.ts`.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use futures::future::BoxFuture;
use nerve_contracts::TrustState;
use serde_json::{Value, json};

use super::findings::{Approval, warning};
use super::{ResourceContext, ResourceProvider};
use crate::error::{ConfigError, Result};
use crate::skills::discovery::{deduplicate, load_groups, review_skill, skill_roots_in};
use crate::skills::{Level, Skill};
use crate::trust::TrustStore;

pub struct SkillResources {
    pub home: std::path::PathBuf,
    pub user_home: std::path::PathBuf,
    /// Skills that ship with Nerve or a browser CLI.
    pub builtin: Arc<dyn Fn() -> BoxFuture<'static, Vec<Skill>> + Send + Sync>,
    pub trust: TrustStore,
}

fn shadowed(by: &str) -> Value {
    warning(
        "skill-shadowed",
        format!(
            "Another skill with this name is found first ({by}), so this one is never used. Rename it (folder and `name`) or remove one of the two."
        ),
    )
}

/// Blocking file work.
fn scan(
    home: &std::path::Path,
    user_home: &std::path::Path,
    trust: &TrustStore,
    builtin: &[Skill],
    context: &ResourceContext,
) -> Result<Vec<Value>> {
    let roots = skill_roots_in(context.project_directory.as_deref(), home, user_home);
    let (project, user) = load_groups(&roots);
    let scope = context.scope();
    // Precedence: project files, then user files, then built-ins; the first name wins.
    let mut taken: HashMap<String, String> = HashMap::new();
    if !context.project_scope {
        for skill in &project.skills {
            taken.insert(skill.name.clone(), "in the project".into());
        }
    }
    let group = if context.project_scope { project } else { user };
    let resource = |taken: &mut HashMap<String, String>, skill: &Skill, origin: &str| {
        let path = skill.file_path.to_string_lossy().into_owned();
        let by = taken.get(&skill.name).cloned();
        if by.is_none() {
            taken.insert(skill.name.clone(), path.clone());
        }
        let mut entry = json!({"kind": "skill", "id": skill.name, "scope": origin});
        if origin != "builtin" {
            entry["path"] = path.into();
        }
        entry["state"] = if by.is_some() { "shadowed" } else { "active" }.into();
        entry["diagnostics"] = json!([]);
        if let Some(by) = by {
            entry["shadowedBy"] = if by == "in the project" {
                "project"
            } else if origin == "builtin" {
                "user"
            } else {
                scope
            }
            .into();
            if origin != "builtin" {
                entry["diagnostics"] = json!([shadowed(&by)]);
            }
        }
        entry
    };
    let approval = Approval::trust(if context.project_scope {
        "Settings → Skills, project column"
    } else {
        "Settings → Skills"
    });
    let project_id = match context.project_scope {
        true => Some(context.project()?),
        false => None,
    };
    let mut found = Vec::new();
    for skill in &group.skills {
        let mut entry = resource(&mut taken, skill, scope);
        if entry["state"] == "active" {
            let status = review_skill(trust, project_id, skill)?;
            if status.trust_state != TrustState::Trusted {
                let declined = status.trust_state == TrustState::Declined;
                let diagnostic = if declined {
                    approval.declined()
                } else if status.changed_since_decision {
                    warning(
                        "approval-outdated",
                        format!(
                            "Its files changed since the user approved it, so it is not used until they approve it again in {}. You cannot approve it; tell the user.",
                            approval.place
                        ),
                    )
                } else {
                    approval.waiting()
                };
                entry["state"] = if declined { "declined" } else { "needs_review" }.into();
                entry["approval"] = json!({"kind": approval.kind, "where": approval.place});
                entry["diagnostics"] = json!([diagnostic]);
            }
        }
        found.push(entry);
    }
    // Loader diagnostics name a file; the folder is the skill.
    for diagnostic in &group.diagnostics {
        let path = diagnostic.path.to_string_lossy().into_owned();
        let at = found
            .iter()
            .position(|entry| entry["path"] == path.as_str());
        let at = at.unwrap_or_else(|| {
            let folder = diagnostic
                .path
                .file_name()
                .is_some_and(|name| name == "SKILL.md")
                .then(|| diagnostic.path.parent()?.file_name())
                .flatten()
                .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
            found.push(json!({
                "kind": "skill", "id": folder, "scope": scope, "path": path,
                "state": "invalid", "diagnostics": [],
            }));
            found.len() - 1
        });
        let level = match diagnostic.level {
            Level::Error => "error",
            _ => "warning",
        };
        if let Some(all) = found[at]["diagnostics"].as_array_mut() {
            all.push(
                json!({"level": level, "code": diagnostic.code, "message": diagnostic.message}),
            );
        }
    }
    if !context.project_scope {
        for skill in deduplicate(builtin.to_vec()) {
            found.push(resource(&mut taken, &skill, "builtin"));
        }
    }
    Ok(found)
}

#[async_trait]
impl ResourceProvider for SkillResources {
    fn kind(&self) -> &'static str {
        "skill"
    }

    async fn list(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let (home, user_home) = (self.home.clone(), self.user_home.clone());
        let trust = self.trust.clone();
        let (builtin, context) = ((self.builtin)().await, context.clone());
        tokio::task::spawn_blocking(move || scan(&home, &user_home, &trust, &builtin, &context))
            .await
            .map_err(|error| ConfigError::msg(error.to_string()))?
    }

    async fn check(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let mut found = self.list(context).await?;
        found.retain(|entry| {
            entry["diagnostics"]
                .as_array()
                .is_some_and(|d| !d.is_empty())
        });
        Ok(found)
    }

    async fn reload(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        self.check(context).await
    }
}
