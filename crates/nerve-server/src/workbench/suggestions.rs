//! What prompt suggestions read from the git, project and conversation services, and
//! `promptSuggestion.*`.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::agent::service::{AgentService, Effective};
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
            number: pr["number"].as_u64().unwrap_or_default(),
            url: pr["url"].as_str().unwrap_or_default().to_owned(),
            is_draft: pr["isDraft"] == true,
            checks: pr["checks"]["status"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            checks_running: pr["checks"]["pending"].as_u64().is_some_and(|n| n > 0),
            review_requested: pr["reviewRequested"] == true,
        }))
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
        user_directory: dependencies.home.join("agent").join("suggestions"),
        config_directory: dependencies.home.join("config"),
        facts: Arc::new(facts),
        trust: dependencies.trust.clone(),
        projects: dependencies.projects_migration.clone(),
        notices: dependencies.notices.clone(),
    });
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
