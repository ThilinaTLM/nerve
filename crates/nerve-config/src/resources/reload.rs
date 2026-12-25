//! Explicit disk activation, never an approval. Port of `configuration-reload.ts`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::Value;

use crate::agent::documents::{DocumentTarget, Target};
use crate::agent::service::AgentService;
use crate::error::Result;
use crate::permissions::{PermissionSource, rule_set_dir};

/// Reloads one document and returns the diagnostics of its scope.
pub async fn reload_target(service: &AgentService, input: &DocumentTarget) -> Result<Vec<Value>> {
    let scope = match input {
        DocumentTarget::Agent(scope) => {
            service.reload(scope, false, None).await?;
            scope
        }
        DocumentTarget::Profile(scope, name) => {
            service.profiles().reload(scope, name).await?;
            scope
        }
        DocumentTarget::ConversationDefaults(scope) => {
            service.reload_creation(scope, false).await?;
            scope
        }
    };
    let id = match scope {
        Target::User => None,
        Target::Project(id) | Target::Conversation { id, .. } => Some(id.as_str()),
    };
    let mut diagnostics = service.health();
    diagnostics.retain(|issue| {
        issue["scope"] == scope.name() && id.is_none_or(|id| issue["scopeId"] == id)
    });
    Ok(diagnostics)
}

/// Before a blocked call is retried: reloads exactly the documents its diagnostics name.
pub async fn reload_blocked(
    service: &AgentService,
    permissions: &PermissionSource,
    conversation_id: &str,
    diagnostics: &[Value],
) -> Result<()> {
    let mut targets: Vec<DocumentTarget> = Vec::new();
    let mut policies: BTreeSet<PathBuf> = BTreeSet::new();
    let owner = service.target(conversation_id).await?;
    let project = match &owner {
        Target::Conversation { project_id, .. } => project_id.clone(),
        _ => String::new(),
    };
    for issue in diagnostics {
        let id = issue["scopeId"].as_str();
        let scope = match issue["scope"].as_str() {
            Some("user") => Target::User,
            Some("project") => Target::Project(id.unwrap_or(&project).to_owned()),
            _ => service.target(id.unwrap_or(conversation_id)).await?,
        };
        let shared = !matches!(scope, Target::Conversation { .. });
        let document = issue["document"].as_str().unwrap_or_default();
        let target = match document {
            "agent" => Some(DocumentTarget::Agent(scope.clone())),
            "conversation-defaults" if shared => {
                Some(DocumentTarget::ConversationDefaults(scope.clone()))
            }
            "permissions.json" => {
                let path = service.agent_path(&scope)?;
                policies.insert(path.with_file_name("permissions.json"));
                None
            }
            _ => match document.strip_prefix("profile:").filter(|_| shared) {
                Some(name) => Some(DocumentTarget::Profile(scope.clone(), name.to_owned())),
                None => {
                    let rules = rule_set_dir(&service.files().paths.home);
                    let path = PathBuf::from(issue["path"].as_str().unwrap_or_default());
                    if path == rules || path.parent() == Some(&rules) {
                        policies.insert(path);
                    }
                    None
                }
            },
        };
        if let Some(target) = target
            && !targets.contains(&target)
        {
            targets.push(target);
        }
    }
    for target in &targets {
        reload_target(service, target).await?;
    }
    if !policies.is_empty() {
        let paths: Vec<PathBuf> = policies.into_iter().collect();
        permissions.reload(Some(&paths)).await;
    }
    Ok(())
}
