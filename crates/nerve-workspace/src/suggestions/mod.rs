//! Prompt suggestions: files of the project and the user plus Nerve's own, the user's
//! trust and enable choices, and which of them fit the situation.

mod builtins;
mod document;
mod evaluator;
mod review;
mod types;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use nerve_compat::order::locale_compare;
use nerve_config::project::{
    Classification, Mutation, Project, ProjectMigration, ProjectType as _,
};
use nerve_config::trust::{TrustStore, bytes_digest, to_trusted_digest};
use nerve_contracts::{
    FileDiagnostic, GitRepoSummary, Layer, PromptSuggestionCreateParams,
    PromptSuggestionEnabledUpdateParams, PromptSuggestionListForProjectResult,
    PromptSuggestionProjectFile, PromptSuggestionSourceKind as Kind, PromptSuggestionStatus,
    TrustDecision, TrustState, TrustedResource, TrustedResourceKind, TrustedResourceStatus,
};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use self::document::{Source, SuggestionFile, diagnostic, parse_suggestion, serialize_new, sha256};
use self::types::Definition;
pub use self::types::{
    GitContext, Github, Repo, Situation, SuggestionConversation, SuggestionProject,
    SuggestionPullRequest,
};
use crate::ServiceError;
use crate::ports::Notices;

const CHOICES_NAME: &str = "prompt-suggestions.json";

pub struct Discovery {
    pub project_is_repo: bool,
    pub repos: Vec<GitRepoSummary>,
}

/// What suggestions read from the git, project and conversation services.
#[async_trait]
pub trait SuggestionFacts: Send + Sync {
    fn project(&self, project_id: &str) -> Result<SuggestionProject, ServiceError>;
    fn projects(&self) -> Vec<SuggestionProject>;
    /// Fails for a conversation of another project.
    async fn conversation(
        &self,
        project_id: &str,
        conversation_id: &str,
    ) -> Result<SuggestionConversation, ServiceError>;
    async fn repositories(&self, project_id: &str) -> Option<Discovery>;
    async fn github_status(&self, project_id: &str, repo: &str) -> Option<Github>;
    /// Reads the cache only, never calling `gh`. `None` is unknown.
    fn open_pull_request(
        &self,
        project_id: &str,
        repo: &str,
        branch: &str,
    ) -> Option<Option<SuggestionPullRequest>>;
}

pub struct SuggestionDependencies {
    /// `<home>/agent/suggestions`.
    pub user_directory: PathBuf,
    /// `<home>/config`.
    pub config_directory: PathBuf,
    pub facts: Arc<dyn SuggestionFacts>,
    pub trust: TrustStore,
    pub projects: ProjectMigration,
    pub notices: Arc<dyn Notices>,
}

struct Inner {
    dependencies: SuggestionDependencies,
    /// Choice files are read, changed and written one at a time.
    writes: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
pub struct PromptSuggestions(Arc<Inner>);

struct Loaded {
    definitions: Vec<Definition>,
    diagnostics: Vec<FileDiagnostic>,
}

type Choices = HashMap<String, bool>;

struct ProjectChoices {
    path: PathBuf,
    digest: Option<String>,
    status: &'static str,
    /// Empty unless the file is trusted: other bytes are ignored.
    choices: Choices,
}

fn internal(error: impl std::fmt::Display) -> ServiceError {
    ServiceError::internal(error.to_string())
}

fn project_choices_path(directory: &str) -> PathBuf {
    Path::new(directory)
        .join(".nerve")
        .join("config")
        .join(CHOICES_NAME)
}

fn parse_choices(bytes: &[u8]) -> Result<Choices, String> {
    let value = nerve_compat::json::parse(&nerve_compat::text::decode_utf8(bytes))
        .map_err(|error| error.to_string())?;
    if value["version"] != 1 {
        return Err("Invalid prompt suggestion settings".to_owned());
    }
    serde_json::from_value(value["enabled"].clone()).map_err(|error| error.to_string())
}

async fn read_choices(path: &Path) -> Result<Choices, ServiceError> {
    match tokio::fs::read(path).await {
        Ok(bytes) => parse_choices(&bytes).map_err(internal),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Choices::new()),
        Err(error) => Err(internal(error)),
    }
}

/// Returns the bytes now on disk, so that trust follows exactly them.
async fn write_choices(path: &Path, choices: &Choices) -> Result<Vec<u8>, ServiceError> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(internal)?;
    }
    let sorted: std::collections::BTreeMap<_, _> = choices.iter().collect();
    let value = json!({ "version": 1, "enabled": sorted });
    let mut text = nerve_compat::json::stringify_pretty(&value).map_err(internal)?;
    text.push('\n');
    nerve_storage::files::atomic_write_json(path, &value, Some(0o600))
        .await
        .map_err(internal)?;
    Ok(text.into_bytes())
}

fn already_exists(name: &str) -> ServiceError {
    internal(format!(
        "A prompt suggestion named \"{name}\" already exists in this scope."
    ))
}

/// The first definition of each name; one waiting for review never hides a trusted one.
fn effective(definitions: &[Definition], trusted: impl Fn(&Definition) -> bool) -> Vec<Definition> {
    let usable = |d: &Definition| !d.requires_trust() || trusted(d);
    let mut order: Vec<&str> = Vec::new();
    let mut by_name: HashMap<&str, &Definition> = HashMap::new();
    for definition in definitions {
        match by_name.get(definition.name.as_str()) {
            None => order.push(&definition.name),
            Some(first) if !usable(first) && usable(definition) => {}
            Some(_) => continue,
        }
        by_name.insert(&definition.name, definition);
    }
    order
        .iter()
        .filter_map(|name| by_name.get(name).copied().cloned())
        .collect()
}

fn source_order(kind: Kind) -> u8 {
    match kind {
        Kind::Builtin => 0,
        Kind::User => 1,
        Kind::Project => 2,
    }
}

impl PromptSuggestions {
    pub fn new(dependencies: SuggestionDependencies) -> Self {
        Self(Arc::new(Inner {
            dependencies,
            writes: tokio::sync::Mutex::default(),
        }))
    }

    /// The state of a file's decision; a decline stays whatever the file says now.
    fn trust_state(&self, definition: &Definition) -> TrustState {
        let Some(hash) = definition
            .predicate_hash
            .as_ref()
            .filter(|_| definition.requires_trust())
        else {
            return TrustState::NeedsReview;
        };
        self.0.dependencies.trust.state(
            TrustedResourceKind::PromptSuggestion,
            definition.project_id.as_deref(),
            &definition.path,
            &to_trusted_digest(hash),
        )
    }

    async fn load_file(&self, project: Option<&SuggestionProject>, path: &Path) -> Loaded {
        let text_path = path.to_string_lossy().into_owned();
        let source = Source {
            kind: if project.is_some() {
                Kind::Project
            } else {
                Kind::User
            },
            project_id: project.map(|p| p.id.as_str()),
        };
        let failed = |code: &str, message: String| Loaded {
            definitions: Vec::new(),
            diagnostics: diagnostic("error", code, message, &text_path)
                .into_iter()
                .collect(),
        };
        let parsed = |raw: &str, digest: String| {
            let (definition, diagnostics) =
                parse_suggestion(&source, &text_path, raw, Some(digest));
            Loaded {
                definitions: definition.into_iter().collect(),
                diagnostics,
            }
        };
        let Some(project) = project else {
            return match tokio::fs::read(path).await {
                Ok(bytes) => parsed(&String::from_utf8_lossy(&bytes), sha256(&bytes)),
                Err(error) => failed("read-failed", error.to_string()),
            };
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let kind = match SuggestionFile::new(&name.unwrap_or_default()) {
            Ok(kind) => Arc::new(kind),
            Err(error) => return failed("read-failed", error.0),
        };
        let migrations = &self.0.dependencies.projects;
        migrations.register(kind.clone());
        let owner = Project {
            id: project.id.clone(),
            directory: PathBuf::from(&project.dir),
        };
        let loaded = migrations.load(&owner, kind.as_ref()).await;
        let usable = matches!(
            loaded.classification,
            Classification::Healthy | Classification::Migrated
        );
        let raw = usable
            .then(|| kind.encode(&loaded.value).ok())
            .flatten()
            .filter(|_| !loaded.value.is_null());
        let Some(raw) = raw else {
            return failed(
                "invalid-metadata",
                "Suggestion is invalid or incompatible; fix it and reload.".to_owned(),
            );
        };
        // Trust names the bytes on disk, which a migration may have just rewritten.
        match tokio::fs::read(path).await {
            Ok(bytes) => parsed(&raw, sha256(&bytes)),
            Err(error) => failed("read-failed", error.to_string()),
        }
    }

    /// The files of one folder, by name.
    async fn load_folder(&self, project: Option<&SuggestionProject>) -> Loaded {
        let directory = match project {
            Some(project) => Path::new(&project.dir).join(".nerve").join("suggestions"),
            None => self.0.dependencies.user_directory.clone(),
        };
        let mut loaded = Loaded {
            definitions: Vec::new(),
            diagnostics: Vec::new(),
        };
        let mut entries = match tokio::fs::read_dir(&directory).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return loaded,
            Err(error) => {
                let path = directory.to_string_lossy();
                loaded.diagnostics.extend(diagnostic(
                    "error",
                    "list-failed",
                    error.to_string(),
                    &path,
                ));
                return loaded;
            }
        };
        let mut names = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            let file = entry.file_type().await.is_ok_and(|kind| kind.is_file());
            if file && !name.starts_with('.') && name.to_lowercase().ends_with(".md") {
                names.push(name);
            }
        }
        names.sort_by(|a, b| locale_compare(a, b));
        for name in names {
            let found = self.load_file(project, &directory.join(name)).await;
            loaded.definitions.extend(found.definitions);
            loaded.diagnostics.extend(found.diagnostics);
        }
        loaded
    }

    /// Project files, then the user's, then the built-ins.
    async fn discover(&self, project: Option<&SuggestionProject>) -> Loaded {
        let mut loaded = match project {
            Some(project) => self.load_folder(Some(project)).await,
            None => Loaded {
                definitions: Vec::new(),
                diagnostics: Vec::new(),
            },
        };
        let user = self.load_folder(None).await;
        loaded.definitions.extend(user.definitions);
        loaded.diagnostics.extend(user.diagnostics);
        loaded.definitions.extend(builtins::definitions());
        loaded
    }

    fn user_choices_path(&self) -> PathBuf {
        self.0.dependencies.config_directory.join(CHOICES_NAME)
    }

    async fn project_choices(&self, project: &SuggestionProject) -> ProjectChoices {
        let path = project_choices_path(&project.dir);
        let mut file = ProjectChoices {
            path,
            digest: None,
            status: "missing",
            choices: Choices::new(),
        };
        let Ok(bytes) = tokio::fs::read(&file.path).await else {
            return file;
        };
        file.digest = Some(sha256(&bytes));
        let Ok(choices) = parse_choices(&bytes) else {
            file.status = "invalid";
            return file;
        };
        let state = self.0.dependencies.trust.state(
            TrustedResourceKind::Capabilities,
            Some(&project.id),
            &file.path.to_string_lossy(),
            &bytes_digest(&bytes),
        );
        file.status = match state {
            TrustState::Trusted => {
                file.choices = choices;
                "trusted"
            }
            TrustState::Declined => "declined",
            TrustState::NeedsReview => "needs_review",
        };
        file
    }

    async fn apply_choices(
        &self,
        definitions: &mut [Definition],
        project: Option<&SuggestionProject>,
    ) -> Result<(), ServiceError> {
        let user = read_choices(&self.user_choices_path()).await?;
        let own = match project {
            Some(project) => self.project_choices(project).await.choices,
            None => Choices::new(),
        };
        for definition in definitions {
            definition.user_enabled = user.get(&definition.definition_key).copied();
            definition.project_enabled = own.get(&definition.definition_key).copied();
            definition.enabled = definition
                .project_enabled
                .or(definition.user_enabled)
                .unwrap_or(definition.default_enabled);
        }
        Ok(())
    }

    fn decisions(&self, project_id: Option<&str>) -> Result<Vec<TrustedResource>, ServiceError> {
        let trust = &self.0.dependencies.trust;
        let kind = Some(TrustedResourceKind::PromptSuggestion);
        let mut decisions = trust.list(None, kind).map_err(internal)?;
        if project_id.is_some() {
            decisions.extend(trust.list(project_id, kind).map_err(internal)?);
        }
        Ok(decisions)
    }

    /// The statuses of the loaded files, and of decisions whose file is gone.
    fn statuses(
        &self,
        definitions: &[Definition],
        project_id: Option<&str>,
    ) -> Result<Vec<PromptSuggestionStatus>, ServiceError> {
        let trust = |d: &Definition| self.trust_state(d);
        let mut winners: HashMap<&str, &Definition> = HashMap::new();
        for definition in definitions {
            winners.entry(&definition.name).or_insert(definition);
        }
        let mut statuses: Vec<PromptSuggestionStatus> = definitions
            .iter()
            .filter_map(|definition| {
                let winner = winners
                    .get(definition.name.as_str())
                    .copied()
                    .filter(|w| w.definition_key != definition.definition_key);
                evaluator::status(definition, &trust, winner)
            })
            .collect();
        // A decision is per file: stale only when no definition of that file is left.
        let paths: HashSet<&str> = definitions.iter().map(|d| d.path.as_str()).collect();
        for record in self.decisions(project_id)? {
            if paths.contains(record.resource_key.as_str()) {
                continue;
            }
            let kind = if record.project_id.is_some() {
                "project"
            } else {
                "user"
            };
            let name = record.name.as_deref().unwrap_or(&record.resource_key);
            let digest = &record.content_digest;
            let trust_id = sha256(
                format!(
                    "{kind}\0{}\0{}\0{digest}",
                    record.resource_key,
                    record.name.as_deref().unwrap_or("null")
                )
                .as_bytes(),
            );
            let value = json!({
                "trustId": trust_id,
                "definitionKey": format!("stale:{trust_id}"),
                "name": name,
                "label": name,
                "path": record.resource_key,
                "sourceKind": kind,
                "requiresTrust": true,
                "status": "stale",
                "enabled": false,
                "defaultEnabled": false,
                "predicateHash": digest.strip_prefix("sha256:").unwrap_or(digest),
                "stale": true,
            });
            statuses.extend(serde_json::from_value::<PromptSuggestionStatus>(value).ok());
        }
        statuses.sort_by(|a, b| {
            source_order(a.source_kind)
                .cmp(&source_order(b.source_kind))
                .then_with(|| locale_compare(&a.label, &b.label))
                .then_with(|| locale_compare(&a.path, &b.path))
        });
        Ok(statuses)
    }

    /// Whether the project is a repository and what state its repositories are in.
    async fn git_context(&self, project_id: &str) -> GitContext {
        let facts = &self.0.dependencies.facts;
        let Some(discovery) = facts.repositories(project_id).await else {
            return GitContext::default();
        };
        let remote = discovery
            .repos
            .iter()
            .find(|repo| repo.has_remote && repo.has_github_remote);
        let github = match remote {
            Some(repo) => facts.github_status(project_id, &repo.relative_path).await,
            None => None,
        };
        let ready = github.is_some_and(|g| g.available && g.authenticated);
        let repos = discovery
            .repos
            .into_iter()
            .map(|summary| {
                let branch = summary.current_branch.as_deref().filter(|b| !b.is_empty());
                let pull_request = match branch {
                    Some(branch) if ready && summary.has_github_remote => {
                        facts.open_pull_request(project_id, &summary.relative_path, branch)
                    }
                    _ => None,
                };
                Repo {
                    summary,
                    pull_request,
                }
            })
            .collect();
        GitContext {
            project_is_repo: discovery.project_is_repo,
            repos,
            github,
        }
    }

    pub async fn list_for_project(
        &self,
        project_id: &str,
        conversation_id: Option<&str>,
    ) -> Result<PromptSuggestionListForProjectResult, ServiceError> {
        let facts = &self.0.dependencies.facts;
        let project = facts.project(project_id)?;
        let mut loaded = self.discover(Some(&project)).await;
        self.apply_choices(&mut loaded.definitions, Some(&project))
            .await?;
        let trusted = |d: &Definition| self.trust_state(d) == TrustState::Trusted;
        let chosen = effective(&loaded.definitions, trusted);
        let git = self.git_context(project_id).await;
        let conversation = match conversation_id {
            Some(id) => Some(facts.conversation(project_id, id).await?),
            None => None,
        };
        let situation = Situation {
            project,
            conversation,
            git,
        };
        let this = self.clone();
        let evaluated = tokio::task::spawn_blocking(move || {
            evaluator::evaluate(&situation, &chosen, &|d| this.trust_state(d))
        })
        .await
        .map_err(internal)?;
        let mut suggestions = evaluated.suggestions;
        suggestions.sort_by(|a, b| {
            a.order
                .total_cmp(&b.order)
                .then_with(|| locale_compare(&a.label, &b.label))
                .then_with(|| locale_compare(&a.source.path, &b.source.path))
        });
        let mut diagnostics = loaded.diagnostics;
        diagnostics.extend(evaluated.diagnostics);
        Ok(PromptSuggestionListForProjectResult {
            suggestions,
            trust_requests: evaluated.trust_requests,
            statuses: self.statuses(&loaded.definitions, Some(project_id))?,
            diagnostics: Some(diagnostics),
        })
    }

    pub async fn list_statuses(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<PromptSuggestionStatus>, ServiceError> {
        let project = project_id
            .map(|id| self.0.dependencies.facts.project(id))
            .transpose()?;
        let mut loaded = self.discover(project.as_ref()).await;
        self.apply_choices(&mut loaded.definitions, project.as_ref())
            .await?;
        self.statuses(&loaded.definitions, project_id)
    }

    /// The project's choices file and whether its exact content is trusted.
    pub async fn project_file(
        &self,
        project_id: &str,
    ) -> Result<PromptSuggestionProjectFile, ServiceError> {
        let project = self.0.dependencies.facts.project(project_id)?;
        let file = self.project_choices(&project).await;
        let mut value = json!({ "path": file.path.to_string_lossy(), "status": file.status });
        if let Some(digest) = file.digest {
            value["digest"] = json!(digest);
        }
        serde_json::from_value(value).map_err(internal)
    }

    /// Trusts or rejects the bytes the user reviewed; false when the file changed since.
    pub async fn decide_project_file(
        &self,
        project_id: &str,
        expected_digest: &str,
        trusted: bool,
    ) -> Result<bool, ServiceError> {
        let project = self.0.dependencies.facts.project(project_id)?;
        let file = self.project_choices(&project).await;
        if file.digest.as_deref() != Some(expected_digest) {
            return Ok(false);
        }
        let decision = TrustDecision {
            kind: TrustedResourceKind::Capabilities,
            project_id: Some(project.id),
            resource_key: file.path.to_string_lossy().into_owned(),
            name: Some("Prompt suggestion settings".to_owned()),
            content_digest: to_trusted_digest(expected_digest),
            status: if trusted {
                TrustedResourceStatus::Trusted
            } else {
                TrustedResourceStatus::Rejected
            },
            grants: None,
        };
        self.0
            .dependencies
            .trust
            .decide(decision, None)
            .await
            .map_err(internal)?;
        Ok(true)
    }

    async fn set_choice(
        &self,
        path: &Path,
        key: &str,
        enabled: Option<bool>,
        project_id: Option<&str>,
    ) -> Result<(), ServiceError> {
        let _turn = self.0.writes.lock().await;
        let mut choices = read_choices(path).await?;
        match enabled {
            Some(enabled) => choices.insert(key.to_owned(), enabled),
            None => choices.remove(key),
        };
        let Some(project) = project_id else {
            write_choices(path, &choices).await?;
            return Ok(());
        };
        // A trusted file stays trusted and a new one is trusted; one that needs review
        // or was declined stays as it is.
        let before = tokio::fs::read(path).await.ok();
        let carry = self
            .0
            .dependencies
            .trust
            .capture(
                TrustedResourceKind::Capabilities,
                Some(project),
                path,
                before.as_deref(),
            )
            .map_err(internal)?;
        let written = write_choices(path, &choices).await?;
        if let Some(carry) = carry {
            carry.commit(path, &written).await.map_err(internal)?;
        }
        Ok(())
    }

    pub async fn update_enabled(
        &self,
        request: PromptSuggestionEnabledUpdateParams,
    ) -> Result<(), ServiceError> {
        let key = request.definition_key.as_str();
        if nerve_compat::text::trim(key).is_empty() {
            return Err(internal("A suggestion definition key is required"));
        }
        let facts = &self.0.dependencies.facts;
        let mut definitions = self.discover(None).await.definitions;
        for project in facts.projects() {
            definitions.extend(self.load_folder(Some(&project)).await.definitions);
        }
        if !definitions.iter().any(|d| d.definition_key == key) {
            return Err(internal("Prompt suggestion was not found."));
        }
        if request.scope == Some(Layer::Project) {
            let id = request.project_id.as_deref().unwrap_or_default();
            let project = facts.project(id)?;
            let path = project_choices_path(&project.dir);
            self.set_choice(&path, key, request.enabled, Some(&project.id))
                .await?;
        } else {
            let path = self.user_choices_path();
            self.set_choice(&path, key, request.enabled, None).await?;
        }
        self.0
            .dependencies
            .notices
            .publish("prompt_suggestions.enabled_updated", json!(request));
        Ok(())
    }

    async fn create_project_file(
        &self,
        project: &SuggestionProject,
        request: &PromptSuggestionCreateParams,
    ) -> Result<(), ServiceError> {
        let kind = SuggestionFile::new(&format!("{}.md", request.name))
            .map_err(|error| internal(error.0))?;
        let kind = Arc::new(kind);
        let migrations = &self.0.dependencies.projects;
        migrations.register(kind.clone());
        let candidate = kind
            .decode(&serialize_new(request))
            .and_then(|value| kind.validate(&value))
            .map_err(|error| internal(error.0))?;
        let owner = Project {
            id: project.id.clone(),
            directory: PathBuf::from(&project.dir),
        };
        let name = request.name.clone();
        let created = migrations
            .transact(
                &owner,
                kind.as_ref(),
                |current| {
                    Box::pin(async move {
                        Ok(match current {
                            Value::Null => (true, Mutation::Write(candidate)),
                            _ => (false, Mutation::Keep),
                        })
                    })
                },
                true,
            )
            .await
            .map_err(internal)?;
        if !created {
            return Err(already_exists(&name));
        }
        Ok(())
    }

    /// A file Nerve creates is trusted, unless its path was declined.
    async fn create_user_file(
        &self,
        request: &PromptSuggestionCreateParams,
    ) -> Result<(), ServiceError> {
        let directory = &self.0.dependencies.user_directory;
        let mut builder = tokio::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        builder.mode(0o700);
        builder.create(directory).await.map_err(internal)?;
        let path = directory.join(format!("{}.md", request.name));
        let commit = self
            .0
            .dependencies
            .trust
            .capture(TrustedResourceKind::PromptSuggestion, None, &path, None)
            .map_err(internal)?;
        let mut options = tokio::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options
            .open(&path)
            .await
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::AlreadyExists => already_exists(&request.name),
                _ => internal(error),
            })?;
        let text = serialize_new(request);
        file.write_all(text.as_bytes()).await.map_err(internal)?;
        file.flush().await.map_err(internal)?;
        if let Some(commit) = commit {
            commit
                .commit(&path, text.as_bytes())
                .await
                .map_err(internal)?;
        }
        Ok(())
    }

    pub async fn create(
        &self,
        request: PromptSuggestionCreateParams,
    ) -> Result<PromptSuggestionStatus, ServiceError> {
        let project = match request.scope {
            Layer::Project => {
                let id = request.project_id.as_deref().unwrap_or_default();
                Some(self.0.dependencies.facts.project(id)?)
            }
            Layer::User => None,
        };
        match &project {
            Some(project) => self.create_project_file(project, &request).await?,
            None => self.create_user_file(&request).await?,
        }
        let loaded = self.load_folder(project.as_ref()).await;
        let definition = loaded
            .definitions
            .iter()
            .find(|d| d.name == request.name)
            .ok_or_else(|| {
                internal("The prompt suggestion file was created but could not be loaded.")
            })?;
        let status = evaluator::status(definition, &|d| self.trust_state(d), None)
            .ok_or_else(|| internal("Invalid prompt suggestion"))?;
        let mut event = json!({
            "definitionKey": definition.definition_key,
            "name": definition.name,
            "sourceKind": definition.kind,
        });
        if let Some(id) = &definition.project_id {
            event["projectId"] = json!(id);
        }
        self.0
            .dependencies
            .notices
            .publish("prompt_suggestions.created", event);
        Ok(status)
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
