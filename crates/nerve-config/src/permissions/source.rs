//! The permission policy of a conversation and the admission of its tool calls. Files are
//! cached until a save by the application or an explicit reload. Port of
//! `scoped-permission-source.ts` and `execution-admission/admission.ts`.
//!
//! The policy decides while the admission is prepared (it may block); [`Admission::check`]
//! then only asks whether everything that decision was built from is unchanged.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use async_trait::async_trait;
use indexmap::IndexMap;
use nerve_contracts::{
    ConfigurationBlockedRequest, PermissionOverlay, PermissionOverlayDocument, PermissionRuleSet,
    Supervision, SupervisionDecision, ToolAdmissionEvidence, TrustState, TrustedResourceKind,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::files::{
    FileContent, FileReport, Identity, Parsed, file_id, identify, parse, read_file, rule_set_dir,
};
use super::warnings::{WarningContext, file_warnings};
use crate::agent::creation::ChildPermission;
use crate::agent::documents::Files;
use crate::agent::service::{AgentService, Effective};
use crate::error::{ConfigError, Result};
use crate::fence::{Counter, Fence};
use crate::ports::{
    BuiltinTools, ConversationFacts, PolicyCall, PolicyEngine, PolicyLayers, PolicyRoots,
    ScriptScan, ScriptScanner,
};
use crate::project::{Classification, Project, types};
use crate::trust::bytes_digest;

const SUBAGENT_TOOLS: [&str; 3] = ["subagent_prompt", "subagent_status", "subagent_stop"];
const CHILD_BAN: &str =
    "Child agents cannot ask users, present plans, or delegate/manage sub-agents.";

/// A tool call to admit.
#[derive(Debug, Clone)]
pub struct AdmissionRequest {
    pub tool_call_id: String,
    pub conversation_id: String,
    pub tool_name: String,
    pub args: Value,
    pub cwd: String,
    /// The prepared, non-secret target.
    pub target: Value,
    pub capture_id: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Decision {
    /// Something changed since preparation: prepare again.
    Stale,
    Blocked(ConfigurationBlockedRequest),
    Policy {
        supervision: Box<Supervision>,
        evidence: Box<ToolAdmissionEvidence>,
    },
}

/// A prepared admission.
#[derive(Debug, Clone)]
pub struct Admission {
    decision: Decision,
    fence: Fence,
}

impl Admission {
    /// Reads memory only.
    pub fn check(&self) -> Decision {
        if self.fence.is_current() {
            self.decision.clone()
        } else {
            Decision::Stale
        }
    }
}

/// The generations of the request a call came from.
pub type RequestGenerations = Arc<dyn Fn(&str) -> Option<IndexMap<String, u64>> + Send + Sync>;

struct Catalog {
    values: Vec<PermissionRuleSet>,
    invalid: Vec<PathBuf>,
    pending: Vec<PathBuf>,
}

pub struct PermissionDependencies {
    pub files: Files,
    pub agents: AgentService,
    pub conversations: Arc<dyn ConversationFacts>,
    pub engine: Arc<dyn PolicyEngine>,
    pub scanner: Arc<dyn ScriptScanner>,
    pub tools: Arc<dyn BuiltinTools>,
    pub request_generations: RequestGenerations,
}

struct Inner {
    deps: PermissionDependencies,
    home: PathBuf,
    /// Raised by every invalidation.
    epoch: Counter,
    cache: Mutex<HashMap<PathBuf, Arc<FileContent>>>,
    /// The last trusted version of each user file this process held.
    last_trusted: Mutex<HashMap<PathBuf, Arc<FileContent>>>,
    /// Rule sets, with the trust generation they were read at.
    catalog: Mutex<Option<(u64, u64, Arc<Catalog>)>>,
    /// Project id to the health signature and path last published.
    health: Mutex<HashMap<String, (String, PathBuf)>>,
}

#[derive(Clone)]
pub struct PermissionSource {
    inner: Arc<Inner>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Canonical JSON with sorted keys, hashed.
pub fn canonical_digest(value: &Value) -> String {
    let text = nerve_compat::json::canonical_by_code_units(value);
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Names the SDK operations of a script, so the approval shows what it does.
fn with_operations(reason: Option<String>, operations: &[String]) -> Option<String> {
    let reason = reason.unwrap_or_default();
    if operations.is_empty() {
        return Some(reason);
    }
    Some(format!(
        "{reason} Script operations: {}.",
        operations.join(", ")
    ))
}

/// Why no policy could be built.
enum Unusable {
    Invalid(PathBuf),
    Pending(PathBuf),
}

impl PermissionSource {
    pub fn new(deps: PermissionDependencies) -> Self {
        let home = deps.files.paths.home.clone();
        let inner = Arc::new(Inner {
            deps,
            home,
            epoch: Counter::default(),
            cache: Mutex::default(),
            last_trusted: Mutex::default(),
            catalog: Mutex::default(),
            health: Mutex::default(),
        });
        let weak = Arc::downgrade(&inner);
        inner
            .deps
            .files
            .migrations
            .on_health_changed(move |project, health| project_health(&weak, project, &health));
        Self { inner }
    }

    /// The policy engine this source decides with.
    pub fn engine(&self) -> Arc<dyn PolicyEngine> {
        self.inner.deps.engine.clone()
    }

    pub(crate) fn built_in_rule_sets(&self) -> Vec<PermissionRuleSet> {
        self.inner.deps.engine.built_in_rule_sets()
    }

    pub(crate) fn files(&self) -> &Files {
        &self.inner.deps.files
    }

    pub(crate) async fn project_of(&self, conversation_id: &str) -> Result<Project> {
        let deps = &self.inner.deps;
        let conversation = deps
            .conversations
            .conversation(conversation_id)
            .await
            .map_err(|error| ConfigError::msg(error.0))?
            .ok_or_else(|| ConfigError::msg("Conversation context not found"))?;
        deps.files.project(&conversation.project_id)
    }

    /// Makes every prepared admission stale. Call after a save or a trust decision, before
    /// acknowledging it.
    pub fn invalidate(&self) {
        self.inner.epoch.bump();
    }

    async fn read(&self, path: &Path) -> Arc<FileContent> {
        if let Some(content) = lock(&self.inner.cache).get(path) {
            return content.clone();
        }
        let content = Arc::new(read_file(path).await);
        lock(&self.inner.cache)
            .entry(path.to_path_buf())
            .or_insert(content)
            .clone()
    }

    fn identify(&self, path: &Path) -> Identity {
        identify(&self.inner.home, path)
    }

    fn parse(&self, path: &Path, content: &FileContent) -> std::result::Result<Parsed, Vec<Value>> {
        parse(&self.identify(path), content)
    }

    fn user_kind(&self, path: &Path) -> TrustedResourceKind {
        if self.identify(path).kind == "rule-set" {
            TrustedResourceKind::PermissionRuleSet
        } else {
            TrustedResourceKind::Permissions
        }
    }

    fn user_trust(&self, path: &Path, content: &FileContent) -> TrustState {
        match content {
            FileContent::Bytes(bytes) => self.inner.deps.files.trust.state(
                self.user_kind(path),
                None,
                &path.to_string_lossy(),
                &bytes_digest(bytes),
            ),
            _ => TrustState::Trusted,
        }
    }

    /// The version of a user file in effect, and whether another one waits for review.
    async fn effective_user(&self, path: &Path) -> (Option<Arc<FileContent>>, bool) {
        let mut content = self.read(path).await;
        let mut state = self.user_trust(path, &content);
        if state != TrustState::Trusted && matches!(*content, FileContent::Bytes(_)) {
            // The user may have trusted a version that is not the loaded one.
            let fresh = Arc::new(read_file(path).await);
            if fresh != content
                && self.user_trust(path, &fresh) == TrustState::Trusted
                && self.parse(path, &fresh).is_ok()
            {
                lock(&self.inner.cache).insert(path.to_path_buf(), fresh.clone());
                content = fresh;
                state = TrustState::Trusted;
            }
        }
        if state == TrustState::Trusted {
            // "No file" is trusted too: a file that appears later waits for review.
            lock(&self.inner.last_trusted).insert(path.to_path_buf(), content.clone());
            return (Some(content), false);
        }
        // An invalid file has nothing to review; it is reported as invalid.
        if matches!(*content, FileContent::Bytes(_)) && self.parse(path, &content).is_err() {
            return (Some(content), false);
        }
        (lock(&self.inner.last_trusted).get(path).cloned(), true)
    }

    /// Rule-set files on disk; an unreadable folder is an error.
    pub(super) async fn rule_set_paths(&self) -> std::io::Result<Vec<PathBuf>> {
        let mut entries = match tokio::fs::read_dir(rule_set_dir(&self.inner.home)).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut paths = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "json")
            {
                paths.push(path);
            }
        }
        paths.sort();
        Ok(paths)
    }

    async fn rules(&self) -> std::io::Result<Arc<Catalog>> {
        let trust = self.inner.deps.files.trust.generation().get();
        let epoch = self.inner.epoch.get();
        if let Some((seen_trust, seen_epoch, catalog)) = &*lock(&self.inner.catalog)
            && (*seen_trust, *seen_epoch) == (trust, epoch)
        {
            return Ok(catalog.clone());
        }
        let mut catalog = Catalog {
            values: self.inner.deps.engine.built_in_rule_sets(),
            invalid: Vec::new(),
            pending: Vec::new(),
        };
        for path in self.rule_set_paths().await? {
            let (content, _) = self.effective_user(&path).await;
            let Some(content) = content else {
                catalog.pending.push(path);
                continue;
            };
            match self.parse(&path, &content) {
                Ok(Parsed {
                    rule_set: Some(rule_set),
                    ..
                }) => catalog.values.push(rule_set),
                _ => catalog.invalid.push(path),
            }
        }
        let catalog = Arc::new(catalog);
        *lock(&self.inner.catalog) = Some((trust, epoch, catalog.clone()));
        Ok(catalog)
    }

    /// The loaded rule sets a conversation can select.
    pub async fn selectable_rule_set_ids(&self) -> Vec<String> {
        let values = match self.rules().await {
            Ok(catalog) => catalog.values.clone(),
            Err(_) => self.inner.deps.engine.built_in_rule_sets(),
        };
        values
            .into_iter()
            .filter(|rule_set| rule_set.enabled)
            .map(|rule_set| rule_set.id)
            .collect()
    }

    fn examine(&self, path: &Path, content: &FileContent) -> (FileReport, Option<Parsed>) {
        let identity = self.identify(path);
        let (parsed, diagnostics) = match parse(&identity, content) {
            Ok(parsed) => (Some(parsed), Vec::new()),
            Err(diagnostics) => (None, diagnostics),
        };
        let waiting = identity.scope == "user"
            && matches!(content, FileContent::Bytes(_))
            && self.user_trust(path, content) != TrustState::Trusted
            && lock(&self.inner.last_trusted).contains_key(path);
        let report = FileReport {
            path: path.to_path_buf(),
            identity,
            diagnostics,
            content_digest: match content {
                FileContent::Bytes(bytes) => Some(bytes_digest(bytes)),
                _ => None,
            },
            exists: *content != FileContent::Missing,
            rule_set: parsed
                .as_ref()
                .and_then(|parsed| parsed.rule_set.as_ref())
                .map(|rules| json!({"id": rules.id, "enabled": rules.enabled})),
            previous_version_active: waiting,
        };
        (report, parsed)
    }

    /// Adds the warnings of the files that parsed.
    async fn with_warnings(&self, examined: Vec<(FileReport, Option<Parsed>)>) -> Vec<FileReport> {
        let deps = &self.inner.deps;
        let builtin: HashSet<String> = deps
            .engine
            .built_in_rule_sets()
            .into_iter()
            .map(|rule_set| rule_set.id)
            .collect();
        let mut ids: BTreeSet<String> = match self.rules().await {
            Ok(catalog) => catalog.values.iter().map(|r| r.id.clone()).collect(),
            Err(_) => builtin.iter().cloned().collect(),
        };
        for (_, parsed) in &examined {
            if let Some(rule_set) = parsed.as_ref().and_then(|p| p.rule_set.as_ref()) {
                ids.insert(rule_set.id.clone());
            }
        }
        let context = WarningContext {
            tool_names: deps
                .tools
                .known_tools(None)
                .into_iter()
                .map(|tool| tool.name)
                .collect(),
            rule_set_ids: ids,
            builtin_rule_set_ids: builtin,
        };
        examined
            .into_iter()
            .map(|(mut report, parsed)| {
                if let Some(parsed) = parsed {
                    report.diagnostics = file_warnings(&report.path, &parsed, &context);
                }
                report
            })
            .collect()
    }

    fn user_overlay_path(&self) -> PathBuf {
        self.inner.home.join("config").join("permissions.json")
    }

    /// The user overlay and every rule set; an unreadable folder is reported on itself.
    async fn user_paths(&self) -> (Vec<PathBuf>, Option<FileReport>) {
        let mut paths = vec![self.user_overlay_path()];
        match self.rule_set_paths().await {
            Ok(rule_sets) => {
                paths.extend(rule_sets);
                (paths, None)
            }
            Err(error) => {
                let folder = FileReport {
                    path: rule_set_dir(&self.inner.home),
                    identity: Identity {
                        scope: "user",
                        document: "rule-sets".into(),
                        kind: "rule-set",
                    },
                    diagnostics: vec![json!({
                        "level": "error",
                        "code": "io-error",
                        "message": format!("The rule-set folder could not be read: {error}"),
                    })],
                    content_digest: None,
                    exists: false,
                    rule_set: None,
                    previous_version_active: false,
                };
                (paths, Some(folder))
            }
        }
    }

    async fn inspect(&self, paths: Option<&[PathBuf]>, cached: bool) -> Vec<FileReport> {
        let (paths, folder) = match paths {
            Some(paths) => (paths.to_vec(), None),
            None => self.user_paths().await,
        };
        let mut examined = Vec::new();
        for path in paths {
            let content = if cached {
                self.read(&path).await
            } else {
                Arc::new(read_file(&path).await)
            };
            examined.push(self.examine(&path, &content));
        }
        let mut reports = self.with_warnings(examined).await;
        reports.extend(folder);
        reports
    }

    /// Validates the files on disk and changes nothing. Without `paths`: the user overlay
    /// and every rule set.
    pub async fn check(&self, paths: Option<&[PathBuf]>) -> Vec<FileReport> {
        self.inspect(paths, false).await
    }

    /// The same reports for the versions that are loaded.
    pub async fn loaded(&self, paths: Option<&[PathBuf]>) -> Vec<FileReport> {
        self.inspect(paths, true).await
    }

    /// Publishes the files on disk; an invalid one never replaces a valid loaded version.
    /// Without `paths`: the user overlay, every rule set and every file loaded so far.
    pub async fn reload(&self, paths: Option<&[PathBuf]>) -> Vec<FileReport> {
        let (targets, folder) = match paths {
            Some(paths) => (paths.iter().cloned().collect::<BTreeSet<_>>(), None),
            None => {
                let (user, folder) = self.user_paths().await;
                let mut targets: BTreeSet<PathBuf> = user.into_iter().collect();
                targets.extend(lock(&self.inner.cache).keys().cloned());
                (targets, folder)
            }
        };
        let mut examined = Vec::new();
        for path in targets {
            let candidate = Arc::new(read_file(&path).await);
            let (mut report, parsed) = self.examine(&path, &candidate);
            let loaded = lock(&self.inner.cache).get(&path).cloned();
            if parsed.is_none() && loaded.is_some_and(|loaded| self.parse(&path, &loaded).is_ok()) {
                report.previous_version_active = true;
            } else {
                lock(&self.inner.cache).insert(path, candidate);
            }
            examined.push((report, parsed));
        }
        *lock(&self.inner.catalog) = None;
        self.invalidate();
        let mut reports = self.with_warnings(examined).await;
        reports.extend(folder);
        reports
    }

    async fn documents(
        &self,
        paths: [(&'static str, &Path); 3],
        project_id: &str,
    ) -> std::result::Result<[Option<PermissionOverlayDocument>; 3], Unusable> {
        let trust = &self.inner.deps.files.trust;
        let mut documents = [None, None, None];
        for (at, (origin, path)) in paths.into_iter().enumerate() {
            let mut content = self.read(path).await;
            if origin == "user" {
                let (effective, _) = self.effective_user(path).await;
                content = effective.ok_or_else(|| Unusable::Pending(path.to_path_buf()))?;
            }
            if origin == "project" {
                // Only the exact trusted bytes apply; a missing file has none to compare.
                let key = path.to_string_lossy();
                let row = trust
                    .find(TrustedResourceKind::Permissions, Some(project_id), &key)
                    .ok()
                    .flatten();
                let digest = match &*content {
                    FileContent::Bytes(bytes) => Some(bytes_digest(bytes)),
                    _ => row.map(|row| row.content_digest),
                };
                let trusted = digest.is_some_and(|digest| {
                    trust.is_trusted(
                        TrustedResourceKind::Permissions,
                        Some(project_id),
                        &key,
                        &digest,
                    )
                });
                if !trusted {
                    continue;
                }
            }
            let parsed = self
                .parse(path, &content)
                .map_err(|_| Unusable::Invalid(path.to_path_buf()))?;
            documents[at] = parsed.overlay;
        }
        Ok(documents)
    }

    fn blocked(&self, path: &Path, code: &str, conversation_id: &str) -> Result<Decision> {
        let home = &self.inner.home;
        let scope = if path.starts_with(home.join("config")) {
            "user"
        } else if path.starts_with(home.join("data").join("conversations")) {
            "conversation"
        } else {
            "project"
        };
        let choices: &[&str] = if code == "needs-review" {
            &["retry"]
        } else {
            &["retry", "reload", "repair"]
        };
        let mut diagnostic = json!({
            "scope": scope,
            "document": path.file_name().map(|n| n.to_string_lossy()),
            "path": path.to_string_lossy(),
            "code": code,
            "pointer": "",
            "affectedCapability": "tool-execution",
            "recoveryChoices": choices,
        });
        if scope == "conversation" {
            diagnostic["scopeId"] = conversation_id.into();
        }
        blocked_by(vec![diagnostic])
    }

    /// Loads what the decision depends on and decides the call.
    pub async fn prepare(&self, request: AdmissionRequest) -> Result<Admission> {
        let deps = &self.inner.deps;
        let missing = || ConfigError::msg("Conversation context not found");
        let conversation = deps
            .conversations
            .conversation(&request.conversation_id)
            .await
            .map_err(|error| ConfigError::msg(error.0))?
            .ok_or_else(missing)?;
        let project = deps.files.project(&conversation.project_id)?;
        let child = conversation.parent_id.is_some();
        let nested = nested_operation(&request);
        let scan = if request.tool_name == "quick_script" && nested.is_none() {
            let scan = deps.scanner.scan(&request.args, &project.directory).await;
            Some(scan.map_err(|error| ConfigError::msg(error.0))?)
        } else {
            None
        };
        let args = match nested {
            Some(mut operation) => {
                let name = operation["operation"].as_str().unwrap_or_default();
                let namespace = name.split('.').next().unwrap_or_default();
                let owner = deps
                    .scanner
                    .extension_of(namespace, &project.directory)
                    .await;
                if let Some(owner) = owner {
                    operation["extensionId"] = owner.into();
                }
                Some(operation)
            }
            None => None,
        };
        let roots = PolicyRoots {
            project: project.directory.clone(),
            nerve_home: self.inner.home.clone(),
            nerve_data: self.inner.home.join("data"),
            plans: self.inner.home.join("data").join("plans"),
        };
        // As in the reference, derivation errors come before any word about the policy.
        // A script is derived with its scan.
        if scan.is_none() {
            let engine = deps.engine.clone();
            let (call, args, roots) = (request.clone(), args.clone(), roots.clone());
            let (project_id, project_dir) = (project.id.clone(), project.directory.clone());
            tokio::task::spawn_blocking(move || {
                engine.check(PolicyCall {
                    tool_name: &call.tool_name,
                    args: args.as_ref().unwrap_or(&call.args),
                    nested_operation: args.is_some(),
                    roots: &roots,
                    cwd: &call.cwd,
                    project_id: &project_id,
                    conversation_id: &call.conversation_id,
                    project_dir: &project_dir,
                    script: None,
                })
            })
            .await
            .map_err(|error| ConfigError::msg(error.to_string()))?
            .map_err(|error| ConfigError::msg(error.0))?;
        }

        for _ in 0..16 {
            let mut fence = Fence::new();
            fence.watch(&self.inner.epoch);
            fence.watch(deps.files.trust.generation());
            let trust_version = deps.files.trust.generation().get();
            let epoch = self.inner.epoch.get();
            let captured = deps
                .agents
                .capture_effective(&request.conversation_id)
                .await?;
            fence.include(&captured.fence);
            let Effective::Available {
                resolution,
                sources,
                ..
            } = &captured.view
            else {
                let decision = blocked_by(captured.view.diagnostics().to_vec())?;
                if !fence.is_current() {
                    continue;
                }
                return Ok(Admission { decision, fence });
            };
            let config = |base: &Path| base.join("permissions.json");
            let user = self.user_overlay_path();
            let shared = config(&project.directory.join(".nerve").join("config"));
            let own = config(
                &deps
                    .files
                    .paths
                    .conversation_config_dir(&request.conversation_id)?,
            );
            let overlay = deps
                .files
                .migrations
                .load(&project, types::permissions().as_ref())
                .await;
            if overlay.classification == Classification::Migrated {
                lock(&self.inner.cache).remove(&shared);
            }
            // Read whether or not it is trusted, so a later invalid edit has a version to
            // fall back to.
            let project_file = self.read(&shared).await;
            let key = shared.to_string_lossy().into_owned();
            let row =
                deps.files
                    .trust
                    .find(TrustedResourceKind::Permissions, Some(&project.id), &key)?;
            let trust_digest = canonical_digest(&json!(row));
            let selected_id = resolution.settings["permissionRuleSetId"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let unusable_on_disk = matches!(
                overlay.classification,
                Classification::Corrupted | Classification::Incompatible
            ) && self.parse(&shared, &project_file).is_err();

            let built = if unusable_on_disk {
                Err(Unusable::Invalid(shared.clone()))
            } else {
                match self.rules().await {
                    Err(_) => Err(Unusable::Invalid(rule_set_dir(&self.inner.home))),
                    Ok(catalog) => {
                        let selected = catalog
                            .values
                            .iter()
                            .find(|rules| rules.id == selected_id && rules.enabled)
                            .cloned();
                        let named = |paths: &[PathBuf]| {
                            paths.iter().find(|p| file_id(p) == selected_id).cloned()
                        };
                        let invalid = named(&catalog.invalid);
                        match selected {
                            None if named(&catalog.pending).is_some() => Err(Unusable::Pending(
                                named(&catalog.pending).unwrap_or_default(),
                            )),
                            selected => match (invalid, selected) {
                                (None, Some(selected)) => {
                                    let paths = [
                                        ("user", user.as_path()),
                                        ("project", shared.as_path()),
                                        ("conversation", own.as_path()),
                                    ];
                                    self.documents(paths, &project.id)
                                        .await
                                        .map(|documents| (selected, documents))
                                }
                                (invalid, _) => {
                                    let path = invalid.unwrap_or_else(|| {
                                        rule_set_dir(&self.inner.home)
                                            .join(format!("{selected_id}.json"))
                                    });
                                    let decision = self.blocked(
                                        &path,
                                        "invalid-selected-ruleset",
                                        &request.conversation_id,
                                    )?;
                                    if !fence.is_current() {
                                        continue;
                                    }
                                    return Ok(Admission { decision, fence });
                                }
                            },
                        }
                    }
                }
            };
            let (selected, documents) = match built {
                Ok(built) => built,
                Err(unusable) => {
                    let (path, code) = match unusable {
                        Unusable::Invalid(path) => (path, "invalid-policy"),
                        Unusable::Pending(path) => (path, "needs-review"),
                    };
                    let decision = self.blocked(&path, code, &request.conversation_id)?;
                    if !fence.is_current() {
                        continue;
                    }
                    return Ok(Admission { decision, fence });
                }
            };
            let [user, shared, own] = &documents;
            let chosen = |document: &'_ Option<PermissionOverlayDocument>| {
                document.as_ref().and_then(|document| {
                    document
                        .overlays
                        .iter()
                        .find(|overlay| overlay.rule_set_id == selected_id)
                        .cloned()
                })
            };
            let layers: [Option<PermissionOverlay>; 3] =
                [chosen(user), chosen(shared), chosen(own)];
            let policy = deps.engine.compose(PolicyLayers {
                selected: &selected,
                user: layers[0].as_ref(),
                project: layers[1].as_ref(),
                conversation: layers[2].as_ref(),
            });
            let policy = match policy {
                Ok(policy) => policy,
                Err(_) => {
                    let path = rule_set_dir(&self.inner.home);
                    let decision =
                        self.blocked(&path, "invalid-policy", &request.conversation_id)?;
                    return Ok(Admission { decision, fence });
                }
            };

            let child_banned = child
                && (request.tool_name == "ask_user"
                    || request.tool_name == "plan_present"
                    || SUBAGENT_TOOLS.contains(&request.tool_name.as_str()));
            let supervision = if child_banned {
                Supervision {
                    decision: SupervisionDecision::Deny,
                    approval: None,
                    reason: Some(CHILD_BAN.to_owned()),
                    effective_risk: None,
                    matched_rule: None,
                    suggested_rules: Vec::new(),
                    operations: None,
                    authority: json!({}),
                }
            } else {
                let (policy, call, scan) = (policy.clone(), request.clone(), scan.clone());
                let roots = roots.clone();
                let (args, project_id) = (args.clone(), project.id.clone());
                let project_dir = project.directory.clone();
                let selected_rules = selected.id.clone();
                // Path facts are read from disk.
                let decided = tokio::task::spawn_blocking(move || {
                    decide(
                        &*policy,
                        &call,
                        args,
                        scan,
                        &roots,
                        &project_id,
                        &project_dir,
                    )
                })
                .await
                .map_err(|error| ConfigError::msg(error.to_string()))??;
                let mut supervision = decided;
                supervision.authority = json!({"ruleSetId": selected_rules});
                supervision
            };
            let mut supervision = supervision;
            if !child_banned {
                supervision.authority["policySnapshotHash"] = policy.snapshot_hash().into();
            }

            let mut generations = Map::new();
            generations.insert("policy".into(), epoch.into());
            generations.insert("trust".into(), trust_version.into());
            for layer in sources {
                generations.insert(format!("agent:{}", layer.path), layer.generation.into());
            }
            let requested = request
                .capture_id
                .as_deref()
                .and_then(|id| (deps.request_generations)(id))
                .unwrap_or_default();
            let authority = json!({
                "authority": {
                    "ruleSetId": selected.id,
                    "policySnapshotHash": policy.snapshot_hash(),
                    "trust": trust_digest,
                },
                "child": child,
            });
            let evidence = json!({
                "binding": {
                    "toolCallId": request.tool_call_id,
                    "toolName": request.tool_name,
                    "argumentsDigest": canonical_digest(&request.args),
                    "executionTargetDigest": canonical_digest(
                        &json!({"target": request.target, "cwd": request.cwd}),
                    ),
                    "policyAuthorityDigest": canonical_digest(&authority),
                },
                "requestGenerations": requested,
                "policyGenerations": generations,
            });
            let evidence = serde_json::from_value(evidence)
                .map_err(|error| ConfigError::msg(error.to_string()))?;
            if !fence.is_current() {
                continue;
            }
            let decision = Decision::Policy {
                supervision: Box::new(supervision),
                evidence: Box::new(evidence),
            };
            return Ok(Admission { decision, fence });
        }
        Err(ConfigError::msg(
            "Permission configuration keeps changing; retry the call",
        ))
    }

    /// Drops the cached copy of a project's permission file after it was repaired.
    pub async fn project_resolved(&self, project_directory: &Path) {
        let path = project_directory
            .join(".nerve")
            .join("config")
            .join("permissions.json");
        self.reload(Some(&[path])).await;
    }
}

fn project_health(inner: &Weak<Inner>, project_id: &str, health: &Value) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    let kind = types::permissions();
    let issue = health["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|issue| issue["type"] == kind.id());
    let signature = issue.map_or_else(String::new, |issue| {
        json!([issue["path"], issue["classification"]]).to_string()
    });
    let mut published = lock(&inner.health);
    let previous = published.get(project_id);
    if previous.map_or("", |(signature, _)| signature.as_str()) == signature {
        return;
    }
    let path = issue
        .and_then(|issue| issue["path"].as_str().map(PathBuf::from))
        .or_else(|| previous.map(|(_, path)| path.clone()));
    let Some(path) = path else {
        return;
    };
    published.insert(project_id.to_owned(), (signature, path.clone()));
    // A file that turned unusable keeps the version loaded before it.
    let unusable = issue.is_some_and(|issue| {
        matches!(
            issue["classification"].as_str(),
            Some("corrupted" | "incompatible")
        )
    });
    if !unusable {
        lock(&inner.cache).remove(&path);
    }
    inner.epoch.bump();
}

fn blocked_by(diagnostics: Vec<Value>) -> Result<Decision> {
    let request = serde_json::from_value(json!({"diagnostics": diagnostics}))
        .map_err(|error| ConfigError::msg(error.to_string()))?;
    Ok(Decision::Blocked(request))
}

/// The SDK operation a `quick_script` broker check names: `{operation, targets, risk}`.
fn nested_operation(request: &AdmissionRequest) -> Option<Value> {
    let nested = request.tool_name == "quick_script"
        && request.target["kind"] == "quick_script_nested"
        && request.args["operation"].is_string();
    nested.then(|| {
        let targets = request.args.get("targets").cloned().unwrap_or(json!([]));
        json!({
            "operation": request.args["operation"],
            "targets": targets,
            "risk": request.args["risk"],
        })
    })
}

fn decide(
    policy: &dyn crate::ports::ComposedPolicy,
    request: &AdmissionRequest,
    operation: Option<Value>,
    scan: Option<ScriptScan>,
    roots: &PolicyRoots,
    project_id: &str,
    project_dir: &Path,
) -> Result<Supervision> {
    let mut supervision = policy
        .decide(PolicyCall {
            tool_name: &request.tool_name,
            args: operation.as_ref().unwrap_or(&request.args),
            nested_operation: operation.is_some(),
            roots,
            cwd: &request.cwd,
            project_id,
            conversation_id: &request.conversation_id,
            project_dir,
            script: scan.as_ref(),
        })
        .map_err(|error| ConfigError::msg(error.0))?;
    if let Some(scan) = scan
        && supervision.decision != SupervisionDecision::Allow
    {
        supervision.reason = with_operations(supervision.reason.take(), &scan.operations);
    }
    Ok(supervision)
}

#[async_trait]
impl ChildPermission for PermissionSource {
    async fn validate(&self, id: &str) -> Result<()> {
        let catalog = self.rules().await?;
        let safe = catalog
            .values
            .iter()
            .find(|rules| rules.id == id && rules.enabled)
            .is_some_and(|rules| {
                let value = serde_json::to_value(rules).unwrap_or_default();
                !value["rules"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|rule| rule["enabled"] == true && rule["decision"] == "prompt")
            });
        if safe {
            return Ok(());
        }
        Err(ConfigError::msg(format!(
            "A sub-agent cannot use the permission rule set \"{id}\": it is unavailable, or it asks for approval"
        )))
    }
}

#[cfg(test)]
#[path = "tests/source.rs"]
pub(crate) mod tests;
