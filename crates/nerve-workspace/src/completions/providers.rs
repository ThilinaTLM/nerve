//! The completion sources: repositories, GitHub items, launches, skills, tools and agents.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use futures::future::FutureExt;
use nerve_contracts::{
    AvailableSkill, CompletionItem, CompletionKind, CompletionScope, CompletionSourceStateStatus,
    GitDiscoveryResponse, GitRepoSummary, GithubIssue, GithubPr, LaunchDefinitionCatalog,
    LaunchRecord,
};
use nerve_files::search::SearchField;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::document::{
    CompletionProvider, Document, ProviderScope, Snapshot, SnapshotMeta, Toggle, blank_item,
    completion_document_id, hex,
};
use super::source_state::remote_failure;
use crate::ServiceError;

/// The cached answer of one repository.
pub struct RemoteRepo<T> {
    pub items: Vec<T>,
    pub fresh: bool,
    pub unavailable: bool,
    pub failure_code: Option<String>,
    pub refreshing: bool,
    pub updated_at: Option<String>,
}

/// The merged answer of a project's repositories.
pub struct RemoteSnapshot<T> {
    /// With the repository each item came from.
    pub items: Vec<(T, Option<String>)>,
    pub refreshing: bool,
    pub updated_at: Option<String>,
    pub failed: bool,
    pub failure_code: Option<String>,
    pub stale: bool,
}

pub type RepoDiscovery = GitDiscoveryResponse;

pub struct ChildConversation {
    pub id: String,
    pub title: String,
    pub project_id: String,
    pub parent_conversation_id: Option<String>,
    /// The wire value of the conversation status.
    pub status: String,
    pub updated_at: String,
}

/// What the other areas tell the completion sources.
#[async_trait]
pub trait CompletionSources: Send + Sync {
    async fn repositories(&self, project_id: &str) -> Result<RepoDiscovery, ServiceError>;
    /// Cached open pull requests; a read may start a refresh.
    async fn open_pull_requests(
        &self,
        project_id: &str,
        repository: &str,
    ) -> Result<RemoteRepo<GithubPr>, ServiceError>;
    async fn issues(
        &self,
        project_id: &str,
        repository: &str,
    ) -> Result<RemoteRepo<GithubIssue>, ServiceError>;
    fn launches(&self) -> Vec<LaunchRecord>;
    async fn launch_definitions(
        &self,
        project_id: &str,
    ) -> Result<LaunchDefinitionCatalog, ServiceError>;
    async fn skills(&self, scope: &CompletionScope) -> Result<Vec<AvailableSkill>, ServiceError>;
    /// `(name, description)` of every tool.
    fn tools(&self) -> Vec<(String, String)>;
    /// Sub-agents of the scope's conversation.
    fn children(&self, scope: &CompletionScope) -> Vec<ChildConversation>;
}

/// The agent settings of a scope, as far as completions read and change them.
#[derive(Clone, Debug)]
pub struct ScopeSettings {
    pub settings: Value,
    /// Pointers of referenced things that do not exist.
    pub missing: Vec<String>,
    /// Pointers a profile requirement fixes.
    pub required: Vec<String>,
    pub writable: bool,
    pub digest: String,
    pub revision: u64,
}

impl ScopeSettings {
    fn can_change(&self, pointer: &str) -> bool {
        let below = |a: &str, b: &str| a.strip_prefix(b).is_some_and(|r| r.starts_with('/'));
        self.writable
            && !self
                .required
                .iter()
                .any(|path| path == pointer || below(pointer, path) || below(path, pointer))
    }
}

pub struct ProfileEntry {
    pub name: String,
    /// `None` when the profile cannot be used.
    pub definition: Option<Value>,
    /// What the document version covers.
    pub revision: Value,
}

#[async_trait]
pub trait CompletionConfiguration: Send + Sync {
    async fn settings(&self, scope: &CompletionScope) -> Result<ScopeSettings, ServiceError>;
    /// Saves preference changes over the state `settings` returned.
    async fn save(
        &self,
        scope: &CompletionScope,
        base: &ScopeSettings,
        changes: Value,
    ) -> Result<(), ServiceError>;
    async fn child_profiles(&self, project_id: &str) -> Result<Vec<ProfileEntry>, ServiceError>;
}

type Sources = Arc<dyn CompletionSources>;
type Config = Arc<dyn CompletionConfiguration>;

/// All sources, in the order their states are reported.
pub fn create_providers(sources: Sources, config: Config) -> Vec<Arc<dyn CompletionProvider>> {
    vec![
        Arc::new(RepositoryFolders(sources.clone())),
        Arc::new(PullRequests(sources.clone())),
        Arc::new(Issues(sources.clone())),
        Arc::new(Launches(sources.clone())),
        Arc::new(Definitions(sources.clone())),
        Arc::new(Skills(sources.clone(), config.clone())),
        Arc::new(Tools(sources.clone(), config.clone())),
        Arc::new(Profiles(config)),
        Arc::new(Subagents(sources)),
    ]
}

fn fields(values: &[(&str, &str)]) -> Vec<SearchField> {
    values
        .iter()
        .map(|(key, text)| SearchField {
            key: (*key).to_owned(),
            text: (*text).to_owned(),
        })
        .collect()
}

/// The item as its version covers it: without the kind, members in this order.
fn hashed_item(item: &CompletionItem) -> Value {
    let mut members = match json!(item) {
        Value::Object(members) => members,
        _ => Default::default(),
    };
    let ordered = [
        "label",
        "displayLabel",
        "status",
        "detail",
        "info",
        "enabled",
        "available",
        "canDisable",
        "unavailableReason",
    ];
    Value::Object(
        ordered
            .into_iter()
            .filter_map(|key| Some((key.to_owned(), members.remove(key)?)))
            .collect(),
    )
}

/// A document whose version covers its item, its searched text and `version`.
fn document(
    scope: &CompletionScope,
    identity: &str,
    item: CompletionItem,
    fields: Vec<SearchField>,
    version: &Value,
) -> Document {
    let kind = item.kind;
    let text: Vec<Value> = fields
        .iter()
        .map(|field| json!({"key": field.key, "text": field.text}))
        .collect();
    let hashed = nerve_compat::json::stringify_value(&json!([hashed_item(&item), text, version]));
    Document {
        id: completion_document_id(kind.as_str(), identity),
        kind,
        project_id: scope.project_id.clone(),
        conversation_id: None,
        fields,
        version: hex(&Sha256::digest(hashed.as_bytes())),
        state_boost: 0.0,
        display_fields: vec![(0, 0)],
        detail_fields: Vec::new(),
        item,
        set_enabled: None,
    }
}

fn units(text: &str) -> u32 {
    u32::try_from(nerve_compat::utf16::len(text)).unwrap_or(u32::MAX)
}

fn lower(text: &str) -> String {
    nerve_compat::text::to_lower_case(text)
}

fn pointer_segment(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}

struct RepositoryFolders(Sources);

#[async_trait]
impl CompletionProvider for RepositoryFolders {
    fn id(&self) -> &'static str {
        "repositories"
    }
    /// Discovery also reads the status of every repository, which can take seconds.
    fn remote(&self) -> bool {
        true
    }
    fn ttl_ms(&self) -> u64 {
        30_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        let discovery = self.0.repositories(&scope.project_id).await?;
        Ok(discovery
            .repos
            .iter()
            .map(|repo| repository_folder(scope, repo))
            .collect::<Vec<_>>()
            .into())
    }
}

/// `@repo:<path>` or `@worktree:<path>`, relative to the project. The project's own
/// folder is `./`: a final `.` would read as the end of a sentence.
fn repository_folder(scope: &CompletionScope, repo: &GitRepoSummary) -> Document {
    let path = match repo.relative_path.as_str() {
        "" | "." => "./",
        path => path,
    };
    let folder = repo
        .abs_dir
        .split(['/', '\\'])
        .rfind(|segment| !segment.is_empty())
        .unwrap_or(&repo.name);
    let branch = repo.current_branch.as_deref().unwrap_or("detached");
    // A worktree is known by its folder, and its repository tells whose it is.
    let (kind, scheme, name, detail) = if repo.primary_worktree {
        let detail = if path == "./" || path == repo.name {
            branch.to_owned()
        } else {
            format!("{branch} · {path}")
        };
        (CompletionKind::Repository, "repo", &*repo.name, detail)
    } else {
        let detail = format!("{branch} · {}", repo.name);
        (CompletionKind::Worktree, "worktree", folder, detail)
    };
    let mention = format!("@{scheme}:{path}");
    let mut item = blank_item(kind, mention.clone());
    if path.contains(char::is_whitespace) {
        item.apply = Some(format!("\"{}\"", mention.replace('"', "\\\"")));
    }
    item.display_label = Some(name.to_owned());
    item.detail = Some(detail);
    item.info = Some(path.to_owned());
    let mut result = document(
        scope,
        path,
        item,
        fields(&[
            ("name", name),
            ("description", branch),
            ("path", path),
            ("description", &repo.name),
        ]),
        &Value::Null,
    );
    result.detail_fields = vec![(1, 0)];
    result
}

struct Repositories {
    paths: Vec<String>,
    stale: bool,
    failure_code: Option<&'static str>,
}

/// Skips known non-GitHub repositories but keeps uncertain discovery and error paths.
async fn repository_paths(
    sources: &Sources,
    project_id: &str,
) -> Result<Repositories, ServiceError> {
    let discovery = sources.repositories(project_id).await?;
    let mut paths: Vec<String> = Vec::new();
    let found = discovery
        .repos
        .iter()
        .filter(|repo| repo.has_github_remote)
        .map(|repo| &repo.relative_path);
    let failed = discovery.errors.iter().flatten().map(|error| &error.repo);
    for path in found.chain(failed) {
        if !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    let stale = discovery.stale == Some(true);
    let failure_code = (!stale && paths.is_empty()).then(|| {
        if !discovery.repos.is_empty() && !discovery.repos.iter().any(|repo| repo.has_remote) {
            "GH_NO_REMOTE"
        } else {
            "GH_NO_GITHUB_REMOTE"
        }
    });
    Ok(Repositories {
        paths,
        stale,
        failure_code,
    })
}

fn parse_time(text: Option<&str>) -> Option<i64> {
    match text.and_then(nerve_compat::date::parse)? {
        nerve_compat::date::Parsed::Utc(ms) | nerve_compat::date::Parsed::Local(ms) => Some(ms),
    }
}

/// One snapshot of several repositories; a repository that cannot be read counts as failed.
pub(super) fn merge<T>(
    reads: Vec<(String, Result<RemoteRepo<T>, ServiceError>)>,
    now: i64,
) -> RemoteSnapshot<T> {
    let mut merged = RemoteSnapshot {
        items: Vec::new(),
        refreshing: false,
        updated_at: None,
        failed: false,
        failure_code: None,
        stale: false,
    };
    let empty = reads.is_empty();
    let mut oldest: Option<i64> = None;
    for (repository, read) in reads {
        let Ok(read) = read else {
            merged.failed = true;
            merged.stale = true;
            continue;
        };
        let time = parse_time(read.updated_at.as_deref());
        oldest = match (oldest, time) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let failed = read.unavailable || read.failure_code.is_some();
        merged.failed |= failed;
        merged.stale |= failed || time.is_none() || !read.fresh;
        merged.refreshing |= read.refreshing;
        merged.failure_code = merged.failure_code.or(read.failure_code);
        merged.items.extend(
            read.items
                .into_iter()
                .map(|item| (item, Some(repository.clone()))),
        );
    }
    merged.updated_at = oldest
        .or(empty.then_some(now))
        .and_then(nerve_compat::date::to_iso_string);
    merged
}

fn failed_snapshot<T>(code: &str) -> RemoteSnapshot<T> {
    RemoteSnapshot {
        items: Vec::new(),
        refreshing: false,
        updated_at: None,
        failed: true,
        failure_code: Some(code.to_owned()),
        stale: true,
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

pub(super) fn remote_snapshot<T>(
    documents: Vec<Document>,
    snapshot: &RemoteSnapshot<T>,
) -> Snapshot {
    use CompletionSourceStateStatus as Status;
    let updated_at = parse_time(snapshot.updated_at.as_deref());
    let cached = updated_at.is_some() || !documents.is_empty();
    let stale = snapshot.failed || snapshot.stale;
    let status = if snapshot.refreshing {
        if cached {
            Status::Stale
        } else {
            Status::Loading
        }
    } else if !cached {
        Status::Unavailable
    } else if stale {
        Status::Stale
    } else {
        Status::Fresh
    };
    let failure =
        (snapshot.failure_code.is_some() || snapshot.failed || (!cached && !snapshot.refreshing))
            .then(|| remote_failure(snapshot.failure_code.as_deref(), cached));
    let (reason, action) = match failure {
        Some((reason, action)) => (Some(reason), action),
        None => (None, None),
    };
    Snapshot {
        documents,
        meta: Some(SnapshotMeta {
            status,
            refreshing: snapshot.refreshing,
            reason,
            action,
            updated_at: updated_at.map(|ms| ms as f64),
        }),
    }
}

/// The last occurrence of a URL wins, at the place of the first.
fn unique_by_url<T>(
    items: &[(T, Option<String>)],
    url: impl Fn(&T) -> &str,
) -> Vec<&(T, Option<String>)> {
    let mut unique: Vec<&(T, Option<String>)> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for entry in items {
        match places.get(url(&entry.0)) {
            Some(&at) => unique[at] = entry,
            None => {
                places.insert(url(&entry.0), unique.len());
                unique.push(entry);
            }
        }
    }
    unique
}

struct PullRequests(Sources);

#[async_trait]
impl CompletionProvider for PullRequests {
    fn id(&self) -> &'static str {
        "pull_requests"
    }
    fn remote(&self) -> bool {
        true
    }
    fn ttl_ms(&self) -> u64 {
        30_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        let repos = repository_paths(&self.0, &scope.project_id).await?;
        let snapshot = match repos.failure_code {
            Some(code) => failed_snapshot(code),
            None => {
                let mut reads = Vec::new();
                for path in repos.paths {
                    let read = self.0.open_pull_requests(&scope.project_id, &path).await;
                    reads.push((path, read));
                }
                let mut merged = merge(reads, now_ms());
                merged.stale |= repos.stale;
                merged
            }
        };
        let documents = unique_by_url(&snapshot.items, |pr: &GithubPr| &pr.url)
            .into_iter()
            .map(|(pr, repository)| pull_request(scope, pr, repository.as_deref()))
            .collect();
        Ok(remote_snapshot(documents, &snapshot))
    }
}

fn pull_request(scope: &CompletionScope, pr: &GithubPr, repository: Option<&str>) -> Document {
    let repository = repository.filter(|r| !r.is_empty());
    let author = pr.author.as_deref().filter(|a| !a.is_empty());
    let suffix = |value: Option<&str>| value.map(|v| format!(" · {v}")).unwrap_or_default();
    let mut item = blank_item(CompletionKind::PullRequest, pr.url.clone());
    item.display_label = Some(format!("#{} {}", pr.number, pr.title));
    item.status = Some(if pr.is_draft {
        "draft".to_owned()
    } else {
        lower(&pr.state)
    });
    item.detail = Some(format!(
        "{}{}{}",
        pr.head_ref_name,
        suffix(author),
        suffix(repository)
    ));
    item.info = Some(pr.url.clone());
    let number = pr.number.to_string();
    let author_at = units(&format!("{} · ", pr.head_ref_name));
    let repository_at = units(&format!("{}{} · ", pr.head_ref_name, suffix(author)));
    let mut result = document(
        scope,
        &pr.url,
        item,
        fields(&[
            ("title", &pr.title),
            ("identifier", &number),
            ("name", &pr.head_ref_name),
            ("description", pr.author.as_deref().unwrap_or("")),
            ("name", repository.unwrap_or("")),
        ]),
        &json!(pr.updated_at),
    );
    result.state_boost = if lower(&pr.state) == "open" {
        40.0
    } else {
        0.0
    };
    result.display_fields = vec![(0, units(&number) + 2), (1, 1)];
    result.detail_fields = vec![(2, 0), (3, author_at), (4, repository_at)];
    result
}

struct Issues(Sources);

#[async_trait]
impl CompletionProvider for Issues {
    fn id(&self) -> &'static str {
        "issues"
    }
    fn remote(&self) -> bool {
        true
    }
    fn ttl_ms(&self) -> u64 {
        30_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        let repos = repository_paths(&self.0, &scope.project_id).await?;
        let snapshot = match repos.failure_code {
            Some(code) => failed_snapshot(code),
            None => {
                let mut reads = Vec::new();
                for path in repos.paths {
                    let read = self.0.issues(&scope.project_id, &path).await;
                    reads.push((path, read));
                }
                let mut merged = merge(reads, now_ms());
                merged.stale |= repos.stale;
                merged
            }
        };
        let documents = unique_by_url(&snapshot.items, |issue: &GithubIssue| &issue.url)
            .into_iter()
            .map(|(issue, repository)| issue_document(scope, issue, repository.as_deref()))
            .collect();
        Ok(remote_snapshot(documents, &snapshot))
    }
}

fn issue_document(
    scope: &CompletionScope,
    issue: &GithubIssue,
    repository: Option<&str>,
) -> Document {
    let repository = repository.filter(|r| !r.is_empty());
    let author = issue.author.as_deref().filter(|a| !a.is_empty());
    let state = lower(&issue.state);
    let mut item = blank_item(CompletionKind::Issue, issue.url.clone());
    item.display_label = Some(format!("#{} {}", issue.number, issue.title));
    item.status = Some(state.clone());
    item.detail = Some(
        [author, repository]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · "),
    );
    item.info = Some(issue.url.clone());
    let number = issue.number.to_string();
    let mut result = document(
        scope,
        &issue.url,
        item,
        fields(&[
            ("title", &issue.title),
            ("identifier", &number),
            ("description", issue.author.as_deref().unwrap_or("")),
            ("name", repository.unwrap_or("")),
        ]),
        &json!(issue.updated_at),
    );
    result.state_boost = if state == "open" { 40.0 } else { 0.0 };
    result.display_fields = vec![(0, units(&number) + 2), (1, 1)];
    result.detail_fields = vec![(2, 0), (3, author.map_or(0, |a| units(&format!("{a} · "))))];
    result
}

struct Launches(Sources);

#[async_trait]
impl CompletionProvider for Launches {
    fn id(&self) -> &'static str {
        "launches"
    }
    fn ttl_ms(&self) -> u64 {
        2_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        Ok(self
            .0
            .launches()
            .into_iter()
            .filter(|launch| {
                launch.project_id.as_deref() == Some(&scope.project_id)
                    && ["starting", "running", "ready", "stopping"]
                        .contains(&launch.status.as_str())
            })
            .map(|launch| {
                let name = launch
                    .display_name
                    .clone()
                    .or_else(|| launch.name.clone())
                    .unwrap_or_else(|| launch.id.clone());
                // A reference to a launch, never a command to run.
                let mut item = blank_item(CompletionKind::Launch, launch.id.clone());
                item.display_label = Some(name.clone());
                item.status = Some(lower(launch.status.as_str()));
                item.detail = Some(launch.id.clone());
                let mut result = document(
                    scope,
                    &launch.id,
                    item,
                    fields(&[("name", &name), ("identifier", &launch.id)]),
                    &json!(launch.updated_at),
                );
                result.state_boost = 80.0;
                result.detail_fields = vec![(1, 0)];
                result
            })
            .collect::<Vec<_>>()
            .into())
    }
}

struct Definitions(Sources);

#[async_trait]
impl CompletionProvider for Definitions {
    fn id(&self) -> &'static str {
        "launch_definitions"
    }
    fn ttl_ms(&self) -> u64 {
        30_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        let catalog = self.0.launch_definitions(&scope.project_id).await?;
        if catalog.project_id != scope.project_id {
            return Err(ServiceError::internal("Wrong project launch catalog"));
        }
        Ok(catalog
            .definitions
            .iter()
            .filter(|definition| definition.scope.project_id == scope.project_id)
            .map(|definition| {
                let name = definition
                    .label
                    .clone()
                    .unwrap_or_else(|| definition.command.clone());
                let mut item = blank_item(
                    CompletionKind::LaunchDefinition,
                    format!("@launch:{}", definition.id),
                );
                item.display_label = Some(name.clone());
                item.detail = Some(definition.command.clone());
                item.info = Some(definition.command.clone());
                let mut result = document(
                    scope,
                    &definition.id,
                    item,
                    fields(&[
                        ("name", &name),
                        ("identifier", &definition.id),
                        ("description", &definition.command),
                    ]),
                    &json!(catalog.revision),
                );
                result.detail_fields = vec![(2, 0)];
                result
            })
            .collect::<Vec<_>>()
            .into())
    }
}

/// A toggle that saves `changes(value)` over the settings the document was built from.
fn toggle(
    config: &Config,
    scope: &CompletionScope,
    base: &ScopeSettings,
    changes: impl Fn(bool) -> Value + Send + Sync + 'static,
) -> Toggle {
    let (config, scope, base) = (config.clone(), scope.clone(), base.clone());
    Arc::new(move |value| {
        let (config, scope, base) = (config.clone(), scope.clone(), base.clone());
        let changes = changes(value);
        async move { config.save(&scope, &base, changes).await }.boxed()
    })
}

fn skill_bucket(skill: &AvailableSkill) -> &'static str {
    match skill.source.as_str() {
        "nerve" => "nerve",
        "agentBrowser" => "agentBrowser",
        "browserValet" => "browserValet",
        _ => "file",
    }
}

fn bucket_priority(bucket: &str) -> u8 {
    match bucket {
        "file" => 0,
        "nerve" => 1,
        "agentBrowser" => 2,
        _ => 3,
    }
}

const REVIEW: &str = "Review agent settings, requirements and project trust before enabling";

struct Skills(Sources, Config);

#[async_trait]
impl CompletionProvider for Skills {
    fn id(&self) -> &'static str {
        "skills"
    }
    fn scope(&self) -> ProviderScope {
        ProviderScope::Conversation
    }
    fn access_sensitive(&self) -> bool {
        true
    }
    fn ttl_ms(&self) -> u64 {
        30_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        let (catalog, config) = tokio::try_join!(self.0.skills(scope), self.1.settings(scope))?;
        // File copies share one owning toggle; builtin buckets remain distinct.
        let mut seen = std::collections::HashSet::new();
        let skills: Vec<AvailableSkill> = catalog
            .into_iter()
            .filter(|skill| seen.insert((skill_bucket(skill), skill.name.clone())))
            .collect();
        let enabled_skill = |skill: &AvailableSkill| {
            let bucket = skill_bucket(skill);
            let settings = &config.settings["skills"];
            settings[bucket][&skill.name]
                .as_bool()
                .or_else(|| settings["defaults"][bucket].as_bool())
                .unwrap_or(bucket == "file")
        };
        let mut best: HashMap<&str, u8> = HashMap::new();
        for skill in &skills {
            if enabled_skill(skill) {
                let priority = bucket_priority(skill_bucket(skill));
                let entry = best.entry(&skill.name).or_insert(priority);
                *entry = (*entry).min(priority);
            }
        }
        let version = json!([config.digest, config.settings]);
        Ok(skills
            .iter()
            .map(|skill| {
                let bucket = skill_bucket(skill);
                let write =
                    config.can_change(&format!("/skills/{bucket}/{}", pointer_segment(&skill.name)));
                let enabled = enabled_skill(skill);
                let shadowed = best
                    .get(skill.name.as_str())
                    .is_some_and(|&priority| priority < bucket_priority(bucket));
                let mut item = blank_item(CompletionKind::Skill, format!("@skill:{}", skill.name));
                item.display_label = Some(skill.name.clone());
                item.detail = Some(skill.description.clone());
                item.info = Some(skill.source.as_str().to_owned());
                item.enabled = Some(enabled);
                item.available = Some(!shadowed && (enabled || write));
                item.can_disable = Some(write);
                item.unavailable_reason = if shadowed {
                    Some("An enabled same-name skill takes precedence; change skill settings to select this source".to_owned())
                } else {
                    (!enabled && !write).then(|| REVIEW.to_owned())
                };
                let mut result = document(
                    scope,
                    &format!("{bucket}:{}", skill.name),
                    item,
                    fields(&[("name", &skill.name), ("description", &skill.description)]),
                    &version,
                );
                result.detail_fields = vec![(1, 0)];
                let name = skill.name.clone();
                result.set_enabled = write.then(|| {
                    toggle(&self.1, scope, &config, move |value| {
                        json!({"skills": {bucket: {name.clone(): value}}})
                    })
                });
                result
            })
            .collect::<Vec<_>>()
            .into())
    }
}

/// The settings key that switches a tool; `None` for tools without one.
fn capability_name(tool: &str) -> Option<&str> {
    let name = if ["subagent_prompt", "subagent_status", "subagent_stop"].contains(&tool) {
        "subagents"
    } else {
        tool
    };
    serde_json::from_value::<nerve_contracts::CapabilityToolName>(name.into())
        .ok()
        .map(|_| name)
}

struct Tools(Sources, Config);

#[async_trait]
impl CompletionProvider for Tools {
    fn id(&self) -> &'static str {
        "tools"
    }
    fn scope(&self) -> ProviderScope {
        ProviderScope::Conversation
    }
    fn access_sensitive(&self) -> bool {
        true
    }
    fn ttl_ms(&self) -> u64 {
        30_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        let config = self.1.settings(scope).await?;
        let version = json!([config.digest, config.settings]);
        Ok(self
            .0
            .tools()
            .into_iter()
            .map(|(tool, description)| {
                let name = capability_name(&tool).map(str::to_owned);
                let write = name
                    .as_ref()
                    .is_some_and(|name| config.can_change(&format!("/tools/{name}/enabled")));
                let enabled = name.as_ref().is_none_or(|name| {
                    name == "bash" || config.settings["tools"][name]["enabled"] == true
                });
                let missing = name.as_ref().is_some_and(|name| {
                    let prefix = format!("/tools/{name}/");
                    config.missing.iter().any(|p| p.starts_with(&prefix))
                });
                let available = !missing && (enabled || write);
                let switchable = name.filter(|name| name != "bash" && write);
                let mut item = blank_item(CompletionKind::Tool, format!("@tool:{tool}"));
                item.display_label = Some(tool.clone());
                item.detail = Some(description.clone());
                item.enabled = Some(enabled);
                item.available = Some(available);
                item.can_disable = Some(switchable.is_some());
                item.unavailable_reason = (!available).then(|| {
                    if missing {
                        "Choose an integration account in agent tool settings".to_owned()
                    } else {
                        REVIEW.to_owned()
                    }
                });
                let mut result = document(
                    scope,
                    &tool,
                    item,
                    fields(&[("name", &tool), ("description", &description)]),
                    &version,
                );
                result.detail_fields = vec![(1, 0)];
                result.set_enabled = switchable.map(|name| {
                    toggle(
                        &self.1,
                        scope,
                        &config,
                        move |value| json!({"tools": {name.clone(): {"enabled": value}}}),
                    )
                });
                result
            })
            .collect::<Vec<_>>()
            .into())
    }
}

struct Profiles(Config);

#[async_trait]
impl CompletionProvider for Profiles {
    fn id(&self) -> &'static str {
        "profiles"
    }
    fn scope(&self) -> ProviderScope {
        ProviderScope::Conversation
    }
    fn access_sensitive(&self) -> bool {
        true
    }
    fn ttl_ms(&self) -> u64 {
        30_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        let (config, profiles) = tokio::try_join!(
            self.0.settings(scope),
            self.0.child_profiles(&scope.project_id)
        )?;
        Ok(profiles
            .into_iter()
            .map(|profile| {
                let name = profile.name;
                let text = |key: &str| {
                    profile
                        .definition
                        .as_ref()
                        .and_then(|d| d[key].as_str())
                        .map(str::to_owned)
                };
                let selection = &config.settings["subagents"][&name];
                let enabled = !selection.is_null() && selection["enabled"] != false;
                let blocked = profile.definition.is_none();
                let write =
                    config.can_change(&format!("/subagents/{}/enabled", pointer_segment(&name)));
                let label = text("label");
                let when = text("whenToUse");
                let mut item = blank_item(CompletionKind::AgentProfile, format!("@agent:{name}"));
                item.display_label = Some(label.clone().unwrap_or_else(|| name.clone()));
                item.detail = when.clone();
                item.enabled = Some(enabled);
                item.available = Some(!blocked && (enabled || write));
                item.can_disable = Some(!blocked && write);
                item.unavailable_reason = blocked.then(|| {
                    "Review profile configuration and trust in agent settings.".to_owned()
                });
                let mut result = document(
                    scope,
                    &name,
                    item,
                    fields(&[
                        ("name", label.as_deref().unwrap_or(&name)),
                        ("identifier", &name),
                        ("description", when.as_deref().unwrap_or("")),
                    ]),
                    &json!([config.digest, profile.revision]),
                );
                result.detail_fields = vec![(2, 0)];
                result.set_enabled = (!blocked && write).then(|| {
                    let name = name.clone();
                    toggle(
                        &self.0,
                        scope,
                        &config,
                        move |value| json!({"subagents": {name.clone(): {"enabled": value}}}),
                    )
                });
                result
            })
            .collect::<Vec<_>>()
            .into())
    }
}

struct Subagents(Sources);

#[async_trait]
impl CompletionProvider for Subagents {
    fn id(&self) -> &'static str {
        "subagents"
    }
    fn scope(&self) -> ProviderScope {
        ProviderScope::Conversation
    }
    fn ttl_ms(&self) -> u64 {
        1_000
    }
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError> {
        let Some(conversation) = &scope.conversation_id else {
            return Ok(Vec::new().into());
        };
        Ok(self
            .0
            .children(scope)
            .into_iter()
            .filter(|child| {
                child.project_id == scope.project_id
                    && child.parent_conversation_id.as_deref() == Some(conversation)
                    && ["running", "queued", "waiting", "stopping"].contains(&child.status.as_str())
            })
            .map(|child| {
                let mut item = blank_item(CompletionKind::Subagent, format!("@agent:{}", child.id));
                item.display_label = Some(child.title.clone());
                item.status = Some(lower(&child.status));
                item.detail = Some(child.id.clone());
                let mut result = document(
                    scope,
                    &child.id,
                    item,
                    fields(&[("name", &child.title), ("identifier", &child.id)]),
                    &json!(child.updated_at),
                );
                result.conversation_id = Some(conversation.clone());
                result.state_boost = 80.0;
                result.detail_fields = vec![(1, 0)];
                result
            })
            .collect::<Vec<_>>()
            .into())
    }
}
