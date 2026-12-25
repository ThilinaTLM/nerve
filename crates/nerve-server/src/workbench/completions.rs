//! What the completion sources read from the rest of the server, and `completion.*`.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::capture::SkillSources;
use nerve_config::skills::discovery::{Catalogs, available_skills, skill_roots_in};
use nerve_config::trust::{TrustStore, to_trusted_digest};
use nerve_contracts::operations::{CompletionSearch, CompletionSelect, CompletionSlashList};
use nerve_contracts::{
    AvailableSkill, CompletionScope, GithubCacheStatus, GithubIssueSummary, GithubPr,
    LaunchDefinitionCatalog, LaunchRecord, Project, TrustedResourceKind,
};
use nerve_core::store::{conversations, events};
use nerve_git::lanes::GitCtx;
use nerve_protocol::ports::{OperationRegistry, Register};
use nerve_storage::db::Db;
use nerve_workspace::ServiceError;
use nerve_workspace::completions::{
    AgentServiceConfiguration, CapabilityTrust, ChildConversation, CompletionConfiguration,
    CompletionDependencies, CompletionService, CompletionSources, ConversationHistory,
    ConversationMeta, FileEntry, ProfileEntry, RemoteRepo, RepoDiscovery, ScopeSettings,
    create_providers,
};
use nerve_workspace::files::search::PathIndexes;
use nerve_workspace::git::GitService;
use nerve_workspace::git::pr_sync::PrSyncService;
use nerve_workspace::launches::{LaunchDefinitions, Launches};
use nerve_workspace::ports::Projects;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::adapters::facts::Facts;

use super::{Dependencies, failed, found_project, internal, launches, read, shaped};

const MAX_HISTORY: usize = 64;

struct Sources {
    home: PathBuf,
    db: Db,
    projects: Arc<dyn Projects>,
    indexes: PathIndexes,
    git: GitService,
    pr_sync: PrSyncService,
    launches: Launches,
    definitions: LaunchDefinitions,
    skills: SkillSources,
    trust: TrustStore,
    tools: Vec<(String, String)>,
}

#[async_trait]
impl CompletionSources for Sources {
    fn project(&self, project_id: &str) -> Option<Project> {
        self.projects.get(project_id)
    }

    async fn files(&self, project: &Project) -> Result<Vec<FileEntry>, ServiceError> {
        let found = self
            .indexes
            .entries(project.id.clone(), PathBuf::from(&project.directory))
            .await?;
        Ok(found
            .into_iter()
            .map(|(relative_path, kind)| FileEntry {
                relative_path,
                directory: kind.as_str() == "directory",
            })
            .collect())
    }

    async fn repositories(&self, project_id: &str) -> Result<RepoDiscovery, ServiceError> {
        let ctx = GitCtx::new(CancellationToken::new());
        let found = self.git.discover_repos(&ctx, project_id, false).await;
        found.map_err(|error| error.into_service())
    }

    async fn open_pull_requests(
        &self,
        project_id: &str,
        repository: &str,
    ) -> Result<RemoteRepo<GithubPr>, ServiceError> {
        let found = self.pr_sync.cached_open_prs(project_id, repository, false);
        Ok(RemoteRepo {
            fresh: found.status == "fresh",
            unavailable: found.status == "unavailable",
            failure_code: found.failure_code.map(str::to_owned),
            refreshing: found.refreshing,
            updated_at: found.snapshot.updated_at,
            items: found.snapshot.prs,
        })
    }

    async fn issues(
        &self,
        project_id: &str,
        repository: &str,
    ) -> Result<RemoteRepo<GithubIssueSummary>, ServiceError> {
        let found = self
            .git
            .list_issues(project_id, repository, false)
            .await
            .map_err(|error| error.into_service())?;
        Ok(RemoteRepo {
            fresh: found.status == GithubCacheStatus::Fresh,
            unavailable: found.status == GithubCacheStatus::Unavailable,
            failure_code: None,
            refreshing: found.refreshing,
            updated_at: found.updated_at,
            items: found.issues,
        })
    }

    fn launches(&self) -> Vec<LaunchRecord> {
        self.launches.list(None, None)
    }

    async fn launch_definitions(
        &self,
        project_id: &str,
    ) -> Result<LaunchDefinitionCatalog, ServiceError> {
        self.definitions.catalog(project_id).await
    }

    async fn skills(&self, scope: &CompletionScope) -> Result<Vec<AvailableSkill>, ServiceError> {
        let project = found_project(self.projects.as_ref(), &scope.project_id)?;
        let (sources, trust) = (self.skills.clone(), self.trust.clone());
        let home = self.home.clone();
        let found = tokio::task::spawn_blocking(move || {
            let user_home = nerve_storage::paths::user_home();
            let directory = std::path::Path::new(&project.directory);
            let roots = skill_roots_in(Some(directory), &home, &user_home);
            let agent_browser = sources.agent_browser.skills();
            let browser_valet = sources.browser_valet.skills();
            let catalogs = Catalogs {
                nerve: &sources.nerve,
                agent_browser: &agent_browser,
                browser_valet: &browser_valet,
            };
            available_skills(&roots, Some((&trust, project.id.as_str())), catalogs)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
        found
            .into_iter()
            .map(|skill| serde_json::from_value(skill).map_err(internal))
            .collect()
    }

    fn tools(&self) -> Vec<(String, String)> {
        self.tools.clone()
    }

    fn children(&self, scope: &CompletionScope) -> Vec<ChildConversation> {
        let Some(parent) = scope.conversation_id.clone() else {
            return Vec::new();
        };
        let project = scope.project_id.clone();
        let found = read(&self.db, move |session| {
            let (children, _) =
                conversations::list(session.conn(), &project, Some(&parent)).map_err(internal)?;
            serde_json::to_value(children).map_err(internal)
        });
        let Ok(Value::Array(children)) = found else {
            tracing::warn!("sub-agents cannot be read for completions");
            return Vec::new();
        };
        children
            .iter()
            .map(|child| {
                let text = |name: &str| child[name].as_str().unwrap_or_default().to_owned();
                ChildConversation {
                    id: text("id"),
                    title: text("title"),
                    project_id: text("projectId"),
                    parent_conversation_id: child["parentConversationId"]
                        .as_str()
                        .map(str::to_owned),
                    status: text("status"),
                    updated_at: text("updatedAt"),
                }
            })
            .collect()
    }
}

struct History {
    db: Db,
    projects: Arc<dyn Projects>,
}

impl ConversationHistory for History {
    fn metadata(&self, conversation_id: &str) -> Result<ConversationMeta, ServiceError> {
        let id = conversation_id.to_owned();
        read(&self.db, move |session| {
            let conversation = conversations::get(session.conn(), &id)
                .map_err(internal)?
                .ok_or_else(|| ServiceError::internal("Conversation not found"))?;
            Ok(ConversationMeta {
                project_id: conversation.project_id,
                last_sequence: events::last_sequence(session.conn(), &id).map_err(internal)?,
            })
        })
    }

    fn history(&self, conversation_id: &str, limit: usize) -> Result<Vec<Value>, ServiceError> {
        let id = conversation_id.to_owned();
        let limit = limit.clamp(1, MAX_HISTORY);
        read(&self.db, move |session| {
            let page = nerve_core::HistoryPage {
                head_event_id: None,
                before_event_id: None,
                limit: i64::try_from(limit).ok(),
            };
            let events = events::history_page(session.conn(), &id, &page).map_err(internal)?;
            events
                .iter()
                .map(|event| serde_json::to_value(event).map_err(internal))
                .collect()
        })
    }

    fn project_directory(&self, project_id: &str) -> Result<PathBuf, ServiceError> {
        let project = found_project(self.projects.as_ref(), project_id)?;
        Ok(PathBuf::from(project.directory))
    }
}

struct Trust(TrustStore);

impl CapabilityTrust for Trust {
    fn is_trusted(&self, project_id: &str, path: &std::path::Path, digest: &str) -> bool {
        self.0.is_trusted(
            TrustedResourceKind::Capabilities,
            Some(project_id),
            &path.to_string_lossy(),
            &to_trusted_digest(digest),
        )
    }
}

fn slash_items() -> Value {
    let item = |label: &str, detail: &str, info: &str| json!({ "label": label, "detail": detail, "info": info, "kind": "slash" });
    json!([
        item(
            "/plan",
            "Switch to the Planning profile",
            "Changes the active composer to the Planning profile without sending a prompt.",
        ),
        item(
            "/profile <name>",
            "Switch agent profile",
            "Switches the active composer to the named agent profile without sending a prompt.",
        ),
        item(
            "/compact",
            "Compact conversation context",
            "Summarizes earlier messages to reduce context usage.",
        ),
        item(
            "/abort",
            "Stop the active run",
            "Cancels the active agent run."
        ),
        item(
            "/new",
            "Start a new conversation",
            "Opens a new conversation in the active project.",
        ),
    ])
}

/// The configuration service knows projects from a copy that admissions refresh; a
/// search may come first for a new project.
struct Refreshed {
    facts: Arc<Facts>,
    inner: AgentServiceConfiguration,
}

impl Refreshed {
    async fn refresh(&self) -> Result<(), ServiceError> {
        self.facts
            .refresh()
            .await
            .map_err(|error| internal(error.0))
    }
}

#[async_trait]
impl CompletionConfiguration for Refreshed {
    async fn settings(&self, scope: &CompletionScope) -> Result<ScopeSettings, ServiceError> {
        self.refresh().await?;
        self.inner.settings(scope).await
    }

    async fn save(
        &self,
        scope: &CompletionScope,
        base: &ScopeSettings,
        changes: Value,
    ) -> Result<(), ServiceError> {
        self.refresh().await?;
        self.inner.save(scope, base, changes).await
    }

    async fn child_profiles(&self, project_id: &str) -> Result<Vec<ProfileEntry>, ServiceError> {
        self.refresh().await?;
        self.inner.child_profiles(project_id).await
    }
}

pub(super) fn start(
    registry: &mut dyn OperationRegistry,
    dependencies: &Dependencies<'_>,
    launched: &launches::Started,
) -> anyhow::Result<CompletionService> {
    let sources = Sources {
        home: dependencies.home.clone(),
        db: dependencies.db.clone(),
        projects: dependencies.projects.clone(),
        indexes: dependencies.causes.indexes.clone(),
        git: dependencies.git.clone(),
        pr_sync: dependencies.pr_sync.clone(),
        launches: launched.launches().clone(),
        definitions: launched.definitions.clone(),
        skills: dependencies.skills.clone(),
        trust: dependencies.trust.clone(),
        tools: dependencies.tools.clone(),
    };
    let configuration = Refreshed {
        facts: dependencies.facts.clone(),
        inner: AgentServiceConfiguration {
            service: dependencies.agents.clone(),
            trust: Arc::new(Trust(dependencies.trust.clone())),
        },
    };
    let history = History {
        db: dependencies.db.clone(),
        projects: dependencies.projects.clone(),
    };
    let service = CompletionService::new(CompletionDependencies::new(
        dependencies.home.clone(),
        create_providers(Arc::new(sources), Arc::new(configuration)),
        Arc::new(history),
        dependencies.notices.clone(),
    ))
    .map_err(|error| anyhow::anyhow!(error.message))?;
    let held = service.clone();
    registry.handle::<CompletionSearch, _, _>(move |_, params| {
        let completions = held.clone();
        async move { shaped(completions.search(params).await.map_err(failed)?) }
    })?;
    let held = service.clone();
    registry.handle::<CompletionSelect, _, _>(move |_, params| {
        let completions = held.clone();
        async move { shaped(completions.select(params).await.map_err(failed)?) }
    })?;
    registry.handle::<CompletionSlashList, _, _>(move |_, _| async move {
        shaped(json!({ "items": slash_items() }))
    })?;
    Ok(service)
}
