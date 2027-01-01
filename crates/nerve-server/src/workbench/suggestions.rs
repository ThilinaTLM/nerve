//! What prompt suggestions read from the git, project and conversation services, and
//! `promptSuggestion.*`.

use nerve_compat::json::WholeNumber as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use nerve_config::ConfigError;
use nerve_config::agent::service::{AgentService, Effective};
use nerve_config::resources::{Approval, ResourceContext, ResourceProvider};
use nerve_config::review::{Resolved, ReviewSource, ReviewTarget};
use nerve_contracts::operations::*;
use nerve_core::store::conversations;
use nerve_git::lanes::GitCtx;
use nerve_protocol::ports::{OperationRegistry, Register};
use nerve_storage::db::Db;
use nerve_workspace::ServiceError;
use nerve_workspace::git::GitService;
use nerve_workspace::git::pr_sync::PrSyncService;
use nerve_workspace::ports::Projects;
use nerve_workspace::suggestions::{
    Discovery, Github, PromptSuggestions, SuggestionConversation, SuggestionDependencies,
    SuggestionFacts, SuggestionProject, SuggestionPullRequest,
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{Dependencies, Registered, failed, found_project, internal, ok, read, shaped};

/// Stands for an image in a conversation title.
const TITLE_IMAGE_MARKER: char = '\u{e002}';

struct Facts {
    db: Db,
    projects: Arc<dyn Projects>,
    git: GitService,
    pr_sync: PrSyncService,
    agents: AgentService,
}

fn suggestion_project(project: nerve_contracts::Project) -> SuggestionProject {
    SuggestionProject {
        id: project.id,
        name: project.name,
        dir: project.directory,
    }
}

fn git_ctx() -> GitCtx {
    GitCtx::new(CancellationToken::new())
}

#[async_trait]
impl SuggestionFacts for Facts {
    fn project(&self, project_id: &str) -> Result<SuggestionProject, ServiceError> {
        found_project(self.projects.as_ref(), project_id).map(suggestion_project)
    }

    fn projects(&self) -> Vec<SuggestionProject> {
        let projects = self.projects.list();
        projects.into_iter().map(suggestion_project).collect()
    }

    async fn conversation(
        &self,
        project_id: &str,
        conversation_id: &str,
    ) -> Result<SuggestionConversation, ServiceError> {
        let id = conversation_id.to_owned();
        let row = read(&self.db, move |session| {
            let found = conversations::get(session.conn(), &id).map_err(internal)?;
            let found = found
                .ok_or_else(|| ServiceError::internal(format!("Conversation not found: {id}")))?;
            serde_json::to_value(found).map_err(internal)
        })?;
        if row["projectId"] != project_id {
            return Err(ServiceError::internal(
                "Conversation does not belong to this project.",
            ));
        }
        let unavailable =
            || ServiceError::internal("Agent configuration unavailable for prompt suggestions");
        let effective = self.agents.effective(conversation_id).await;
        let Effective::Available { resolution, .. } = effective.map_err(internal)? else {
            return Err(unavailable());
        };
        let setting = |name: &str| {
            resolution.settings[name]
                .as_str()
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .ok_or_else(unavailable)
        };
        let text = |name: &str| row[name].as_str().unwrap_or_default().to_owned();
        Ok(SuggestionConversation {
            id: text("id"),
            title: text("title").replace(TITLE_IMAGE_MARKER, "(image)"),
            permission_rule_set_id: setting("permissionRuleSetId")?,
            reasoning_level: setting("reasoningLevel")?,
            status: text("status"),
        })
    }

    async fn repositories(&self, project_id: &str) -> Option<Discovery> {
        let found = self.git.discover_repos(&git_ctx(), project_id, false).await;
        found.ok().map(|found| Discovery {
            project_is_repo: found.project_is_repo,
            repos: found.repos,
        })
    }

    async fn github_status(&self, project_id: &str, repo: &str) -> Option<Github> {
        let status = self.git.github_status(&git_ctx(), project_id, repo).await;
        status.ok().map(|status| Github {
            available: status.available,
            authenticated: status.authenticated,
        })
    }

    fn open_pull_request(
        &self,
        project_id: &str,
        repo: &str,
        branch: &str,
    ) -> Option<Option<SuggestionPullRequest>> {
        let snapshot = self.pr_sync.snapshot(project_id, repo);
        let status = serde_json::to_value(snapshot.status).ok()?;
        if snapshot.updated_at.is_none() || status == "unavailable" || status == "unauthenticated" {
            return None;
        }
        let newest = snapshot
            .prs
            .into_iter()
            .filter(|pr| pr.state == "OPEN" && pr.head_ref_name == branch)
            .max_by(|a, b| a.updated_at.cmp(&b.updated_at));
        let Some(pr) = newest else {
            return Some(None);
        };
        let pr: Value = serde_json::to_value(pr).ok()?;
        Some(Some(SuggestionPullRequest {
            number: pr["number"].whole_u64().unwrap_or_default(),
            url: pr["url"].as_str().unwrap_or_default().to_owned(),
            is_draft: pr["isDraft"] == true,
            checks: pr["checks"]["status"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            checks_running: pr["checks"]["pending"].whole_u64().is_some_and(|n| n > 0),
            review_requested: pr["reviewRequested"] == true,
        }))
    }
}

const APPROVAL_PLACE: &str = "Settings → Suggestions";

/// Prompt suggestions in the configuration review. They are read from disk at every use,
/// so reload equals check. The service comes later than the registry that asks.
#[derive(Clone)]
pub struct SuggestionResources {
    service: Arc<OnceLock<PromptSuggestions>>,
    /// A diagnostic outside this folder belongs to the project.
    user_directory: PathBuf,
}

impl SuggestionResources {
    pub fn new(home: &Path) -> Self {
        Self {
            service: Arc::default(),
            user_directory: user_directory(home),
        }
    }
}

#[async_trait]
impl ReviewSource for SuggestionResources {
    fn kind(&self) -> &'static str {
        "prompt-suggestion"
    }

    fn label(&self) -> &'static str {
        "Prompt suggestion"
    }

    async fn resolve(&self, target: &ReviewTarget) -> Result<Resolved, ConfigError> {
        let Some(service) = self.service.get() else {
            return Err(ConfigError::msg("Nerve is still starting. Try again."));
        };
        service.review(target).await
    }
}

fn user_directory(home: &Path) -> PathBuf {
    home.join("agent").join("suggestions")
}

/// The resource of a suggestion, from its status in the wire form.
pub(super) fn resource(status: &Value) -> Value {
    let source = status["sourceKind"].as_str().unwrap_or_default();
    let overridden = status["overriddenBy"].as_str();
    let requires_trust = status["requiresTrust"] == true;
    let pending =
        requires_trust && matches!(status["status"].as_str(), Some("needs_review" | "stale"));
    let declined = requires_trust && status["status"] == "declined" && overridden.is_none();
    let state = if overridden.is_some() {
        "shadowed"
    } else if pending {
        "needs_review"
    } else if declined {
        "declined"
    } else if status["enabled"] != true {
        "disabled"
    } else {
        "active"
    };
    let mut resource = json!({
        "kind": "prompt-suggestion",
        "id": status["name"],
        "scope": source,
    });
    if source != "builtin" {
        resource["path"] = status["path"].clone();
    }
    resource["state"] = state.into();
    if let Some(by) = overridden.filter(|by| *by != "builtin") {
        resource["shadowedBy"] = by.into();
    }
    let waiting = pending && overridden.is_none();
    if waiting || declined {
        let approval = Approval::trust(APPROVAL_PLACE);
        resource["approval"] = json!({ "kind": approval.kind, "where": approval.place });
    }
    resource["diagnostics"] = if waiting {
        json!([Approval::trust(APPROVAL_PLACE).waiting()])
    } else if declined {
        json!([Approval::trust(APPROVAL_PLACE).declined()])
    } else {
        json!([])
    };
    resource
}

/// The resources of one scope, with the problems of the files that have them.
pub(super) fn resources(
    scope: &str,
    user_directory: &str,
    statuses: &[Value],
    diagnostics: &[Value],
) -> Vec<Value> {
    let mut found: Vec<Value> = statuses
        .iter()
        .filter(|status| {
            status["sourceKind"] == scope || (scope == "user" && status["sourceKind"] == "builtin")
        })
        .map(resource)
        .collect();
    for diagnostic in diagnostics {
        let mut diagnostic = diagnostic.clone();
        let path = diagnostic
            .as_object_mut()
            .and_then(|fields| fields.shift_remove("path"));
        let Some(path) = path.as_ref().and_then(Value::as_str) else {
            continue;
        };
        let owner = if Path::new(path).starts_with(user_directory) {
            "user"
        } else {
            "project"
        };
        if owner != scope {
            continue;
        }
        let at = found.iter().position(|entry| entry["path"] == path);
        let at = at.unwrap_or_else(|| {
            let name = Path::new(path).file_name().unwrap_or_default();
            let name = name.to_string_lossy();
            found.push(json!({
                "kind": "prompt-suggestion",
                "id": name.strip_suffix(".md").unwrap_or(&name),
                "scope": owner,
                "path": path,
                "state": "invalid",
                "diagnostics": [],
            }));
            found.len() - 1
        });
        if let Some(all) = found[at]["diagnostics"].as_array_mut() {
            all.push(diagnostic);
        }
    }
    found
}

impl SuggestionResources {
    async fn all(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        // Suggestions are listed for a project; with none open there is nothing to report.
        let (Some(service), Some(project_id)) = (self.service.get(), &context.project_id) else {
            return Ok(Vec::new());
        };
        let listing = service
            .list_for_project(project_id, None)
            .await
            .map_err(|error| ConfigError::msg(error.message))?;
        let listing =
            serde_json::to_value(listing).map_err(|error| ConfigError::msg(error.to_string()))?;
        let members = |name: &str| listing[name].as_array().cloned().unwrap_or_default();
        Ok(resources(
            context.scope(),
            &self.user_directory.to_string_lossy(),
            &members("statuses"),
            &members("diagnostics"),
        ))
    }

    async fn problems(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        let mut found = self.all(context).await?;
        found.retain(|entry| {
            entry["diagnostics"]
                .as_array()
                .is_some_and(|all| !all.is_empty())
        });
        Ok(found)
    }
}

#[async_trait]
impl ResourceProvider for SuggestionResources {
    fn kind(&self) -> &'static str {
        "prompt-suggestion"
    }

    async fn list(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        self.all(context).await
    }

    async fn check(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        self.problems(context).await
    }

    async fn reload(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        self.problems(context).await
    }
}

pub(super) fn register(
    registry: &mut dyn OperationRegistry,
    dependencies: &Dependencies<'_>,
) -> Registered {
    let facts = Facts {
        db: dependencies.db.clone(),
        projects: dependencies.projects.clone(),
        git: dependencies.git.clone(),
        pr_sync: dependencies.pr_sync.clone(),
        agents: dependencies.agents.clone(),
    };
    let service = PromptSuggestions::new(SuggestionDependencies {
        user_directory: user_directory(&dependencies.home),
        config_directory: dependencies.home.join("config"),
        facts: Arc::new(facts),
        trust: dependencies.trust.clone(),
        projects: dependencies.projects_migration.clone(),
        notices: dependencies.notices.clone(),
    });
    let _ = dependencies
        .suggestion_resources
        .service
        .set(service.clone());
    let held = service.clone();
    registry.handle::<PromptSuggestionListForProject, _, _>(move |_, params| {
        let suggestions = held.clone();
        async move {
            let conversation = params.conversation_id.as_deref();
            let listed = suggestions.list_for_project(&params.project_id, conversation);
            shaped(listed.await.map_err(failed)?)
        }
    })?;
    let held = service.clone();
    registry.handle::<PromptSuggestionStatusesList, _, _>(move |_, params| {
        let suggestions = held.clone();
        async move {
            let params = serde_json::to_value(params).unwrap_or_default();
            let project = params["projectId"].as_str().filter(|id| !id.is_empty());
            let statuses = suggestions.list_statuses(project).await.map_err(failed)?;
            let mut answer = json!({ "statuses": statuses });
            if let Some(id) = project {
                answer["projectFile"] = json!(suggestions.project_file(id).await.map_err(failed)?);
            }
            shaped(answer)
        }
    })?;
    let held = service.clone();
    registry.handle::<PromptSuggestionProjectFileTrust, _, _>(move |_, params| {
        let suggestions = held.clone();
        async move {
            let params = serde_json::to_value(params).unwrap_or_default();
            let saved = suggestions
                .decide_project_file(
                    params["projectId"].as_str().unwrap_or_default(),
                    params["expectedDigest"].as_str().unwrap_or_default(),
                    params["trusted"] == true,
                )
                .await
                .map_err(failed)?;
            shaped(json!({ "status": if saved { "saved" } else { "conflict" } }))
        }
    })?;
    let held = service.clone();
    registry.handle::<PromptSuggestionCreate, _, _>(move |_, params| {
        let suggestions = held.clone();
        async move {
            let created = suggestions.create(params).await.map_err(failed)?;
            shaped(json!({ "suggestion": created }))
        }
    })?;
    registry.handle::<PromptSuggestionEnabledUpdate, _, _>(move |_, params| {
        let suggestions = service.clone();
        async move {
            suggestions.update_enabled(params).await.map_err(failed)?;
            shaped(ok())
        }
    })?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/suggestions.rs"]
mod tests;
