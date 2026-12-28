//! Which extensions there are: the built-in ones, the user's (`<home>/agent/extensions/`) and
//! a project's (`<project>/.nerve/extensions/`). Precedence is project, user, built-in.
//! Installed code runs only with the user's consent to its exact content. No file watchers:
//! `reload` reads again. Port of `extension-catalog.ts`.

pub mod consent;
mod errors;
mod installed;
mod reserved;

use crate::host::{Extension, ToolData, builtins};
use crate::personal;
use async_trait::async_trait;
pub use installed::Installed;
use installed::diagnostic;
pub use installed::{Credentials, hash_content};
use nerve_config::extensions::Definition;
use nerve_config::ports::{ExtensionCatalog, ExtensionRef, PortError, PortResult};
use nerve_contracts::TrustState;
use nerve_contracts::{Diagnostic, ExtensionCatalogEntry};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// What the user decided about one installed extension.
pub struct Review {
    pub state: TrustState,
    /// The grants the user allowed last, when the record still says trusted.
    pub approved_grants: Option<Value>,
}

/// The trusted-resource records of installed extensions. `project_id` is absent for the
/// user's own.
#[async_trait]
pub trait ExtensionTrust: Send + Sync {
    fn review(&self, project_id: Option<&str>, folder: &str, content_digest: &str) -> Review;
    /// Stores the user's consent.
    async fn trust(
        &self,
        project_id: Option<&str>,
        folder: &str,
        name: &str,
        content_digest: &str,
        grants: Value,
    ) -> Result<(), String>;
    fn project_id_of(&self, project_dir: &Path) -> Option<String>;
}

/// The extensions composed for one project.
#[derive(Default)]
pub struct Composed {
    /// Built-in ones first, then user and project ones that may run.
    pub extensions: Vec<Arc<Extension>>,
    pub entries: Vec<ExtensionCatalogEntry>,
    /// Credential code by extension id.
    pub credentials: HashMap<String, Credentials>,
    /// The code of personal extensions by id.
    pub personal: HashMap<String, Arc<personal::Code>>,
    /// Folders waiting for consent, by id and project scope.
    pending: Vec<Pending>,
}

struct Pending {
    id: String,
    project: bool,
    folder: PathBuf,
    manifest: Value,
}

struct Scanned {
    read: Installed,
    project: bool,
    state: &'static str,
    diagnostics: Vec<Diagnostic>,
    consent: Option<Value>,
    declined: bool,
    loaded: Option<(Arc<Extension>, Option<Credentials>)>,
    personal: Option<Arc<personal::Code>>,
    shadowed_by: Option<&'static str>,
}

/// Where installed extensions come from.
pub struct InstalledSources {
    /// `<home>/agent/extensions`.
    pub user_root: PathBuf,
    /// The running version of Nerve.
    pub version: String,
    pub trust: Arc<dyn ExtensionTrust>,
}

pub use errors::{AgentError, ErrorLog};

pub struct AccountSource {
    pub extension: Arc<Extension>,
    pub project_dir: Option<String>,
    pub credentials: Option<Credentials>,
}

pub struct Catalog {
    builtins: Vec<Arc<Extension>>,
    installed: Option<InstalledSources>,
    /// By project folder, `""` without a project.
    composed: RwLock<HashMap<String, Arc<Composed>>>,
    /// One composition at a time.
    composing: tokio::sync::Mutex<()>,
    generation: AtomicU64,
    pub errors: Arc<ErrorLog>,
    listeners: RwLock<Vec<Arc<dyn Fn() + Send + Sync>>>,
}

fn key_of(project_dir: Option<&Path>) -> String {
    project_dir.map_or_else(String::new, |dir| {
        dir.to_string_lossy().trim_end_matches('/').to_owned()
    })
}

impl Catalog {
    pub fn new(installed: Option<InstalledSources>) -> Result<Self, String> {
        Ok(Self {
            builtins: builtins()?,
            installed,
            composed: RwLock::default(),
            composing: tokio::sync::Mutex::default(),
            generation: AtomicU64::new(0),
            errors: Arc::default(),
            listeners: RwLock::default(),
        })
    }

    fn cached(&self, project_dir: Option<&Path>) -> Option<Arc<Composed>> {
        let composed = self.composed.read().expect("composed");
        composed.get(&key_of(project_dir)).cloned()
    }

    /// The extensions that run in a project.
    pub async fn compose(&self, project_dir: Option<&Path>) -> Arc<Composed> {
        if let Some(found) = self.cached(project_dir) {
            return found;
        }
        let _one = self.composing.lock().await;
        if let Some(found) = self.cached(project_dir) {
            return found;
        }
        let composed = Arc::new(self.build(project_dir).await);
        let mut all = self.composed.write().expect("composed");
        all.insert(key_of(project_dir), composed.clone());
        composed
    }

    /// Raised by consent, reload and switch changes.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Call after a switch change.
    pub fn changed(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// The extensions that may define account kinds, over every composition so far. The
    /// folder is set for the ones a project holds itself.
    pub fn account_sources(&self) -> Vec<AccountSource> {
        let composed = self.composed.read().expect("composed");
        let builtins = self.builtins.iter().map(|extension| AccountSource {
            extension: extension.clone(),
            project_dir: None,
            credentials: None,
        });
        let mut all: Vec<AccountSource> = builtins.collect();
        let mut seen = HashSet::new();
        for (dir, composition) in composed.iter() {
            for extension in &composition.extensions {
                if extension.source == "builtin" {
                    continue;
                }
                let project_dir = (extension.source == "project").then(|| dir.clone());
                if seen.insert((extension.id.clone(), project_dir.clone())) {
                    all.push(AccountSource {
                        credentials: composition.credentials.get(&extension.id).cloned(),
                        extension: extension.clone(),
                        project_dir,
                    });
                }
            }
        }
        all
    }

    /// What the review of an installed folder shows: its manifest, content hash and what the
    /// consent asks. `pending` compares with what the user allowed before.
    pub fn consent_of(
        &self,
        folder: &Path,
        project_id: Option<&str>,
        pending: bool,
    ) -> Option<(Value, String, Value)> {
        let sources = self.installed.as_ref()?;
        let name = folder.file_name()?.to_string_lossy();
        let manifest = installed::read_folder(&name, folder, &sources.version).manifest?;
        let hash = hash_content(folder);
        let previous = pending
            .then(|| {
                let digest = format!("sha256:{hash}");
                let folder = folder.to_string_lossy();
                sources.trust.review(project_id, &folder, &digest)
            })
            .and_then(|review| review.approved_grants);
        let consent = consent::consent(&manifest, &hash, previous.as_ref());
        Some((manifest, hash, consent))
    }

    /// The extension folders under `root` as they are now; nothing in them runs.
    pub fn on_disk(&self, root: &Path) -> Vec<Installed> {
        let Some(sources) = &self.installed else {
            return Vec::new();
        };
        installed::folders(root)
            .into_iter()
            .map(|(name, folder)| installed::read_folder(&name, &folder, &sources.version))
            .collect()
    }

    /// Every extension of every composition so far, built-in ones first.
    pub fn known(&self) -> Vec<Arc<Extension>> {
        let mut seen = HashSet::new();
        let composed = self.composed.read().expect("composed");
        self.builtins
            .iter()
            .chain(composed.values().flat_map(|c| c.extensions.iter()))
            .filter(|e| seen.insert(e.id.clone()))
            .cloned()
            .collect()
    }

    async fn scan(
        &self,
        sources: &InstalledSources,
        root: &Path,
        project_dir: Option<&Path>,
    ) -> Vec<Scanned> {
        let mut all = Vec::new();
        for (name, folder) in installed::folders(root) {
            let read = installed::read_folder(&name, &folder, &sources.version);
            all.push(self.evaluate(sources, read, project_dir).await);
        }
        all
    }

    async fn evaluate(
        &self,
        sources: &InstalledSources,
        read: Installed,
        project_dir: Option<&Path>,
    ) -> Scanned {
        let project = project_dir.is_some();
        let mut scanned = Scanned {
            diagnostics: read.diagnostics.clone(),
            project,
            state: "invalid",
            consent: None,
            declined: false,
            loaded: None,
            personal: None,
            shadowed_by: None,
            read,
        };
        if let Some(problem) = &scanned.read.incompatible {
            scanned.state = "incompatible";
            scanned.diagnostics = vec![diagnostic("error", "incompatible", problem)];
            return scanned;
        }
        let Some(manifest) = scanned.read.manifest.clone() else {
            return scanned;
        };
        let hash = hash_content(&scanned.read.folder);
        let folder = scanned.read.folder.to_string_lossy().into_owned();
        let project_id = project_dir.and_then(|dir| sources.trust.project_id_of(dir));
        let review = (!project || project_id.is_some()).then(|| {
            let digest = format!("sha256:{hash}");
            sources
                .trust
                .review(project_id.as_deref(), &folder, &digest)
        });
        let state = review.as_ref().map(|r| r.state);
        if state != Some(TrustState::Trusted) {
            let previous = review.as_ref().and_then(|r| r.approved_grants.as_ref());
            scanned.state = "pending_consent";
            scanned.consent = Some(consent::consent(&manifest, &hash, previous));
            scanned.declined = state == Some(TrustState::Declined);
            scanned.diagnostics.push(if scanned.declined {
                diagnostic(
                    "warning",
                    "declined",
                    "The user declined this extension, so its code is not opened. Mention it only if it matters for the task; do not ask the user to reverse it.",
                )
            } else {
                diagnostic(
                    "warning",
                    "needs-review",
                    "Waiting for the user's consent: the extension is listed, but its code is not opened until the user consents in Settings → Extensions. You cannot consent; tell the user if it matters for the task.",
                )
            });
            return scanned;
        }
        let source = if project { "project" } else { "user" };
        if manifest["personal"] == true {
            let loaded = personal::load(&scanned.read.folder, &hash).await;
            let loaded = loaded.and_then(|code| {
                let data = manifest.to_string();
                Extension::from_data(&data, source, "".into(), Default::default())
                    .map(|extension| (extension, code))
            });
            match loaded {
                Ok((extension, code)) => {
                    scanned.state = "loadable";
                    scanned.loaded = Some((Arc::new(extension), None));
                    scanned.personal = Some(Arc::new(code));
                }
                Err(error) => {
                    let problem = diagnostic("error", "code-invalid", error);
                    scanned.diagnostics.push(problem);
                }
            }
            return scanned;
        }
        let loaded = installed::load(&scanned.read, &manifest, source).await;
        let (extension, credentials) = match loaded {
            Ok(loaded) => loaded,
            Err(error) => {
                scanned
                    .diagnostics
                    .push(diagnostic("error", "backend-invalid", error));
                return scanned;
            }
        };
        let extension = Arc::new(extension);
        if let Some(problem) = validate_alone(&extension) {
            scanned
                .diagnostics
                .push(diagnostic("error", "definition-invalid", problem));
            return scanned;
        }
        scanned.state = "loadable";
        scanned.loaded = Some((extension, credentials));
        scanned
    }

    async fn build(&self, project_dir: Option<&Path>) -> Composed {
        let mut composed = Composed {
            extensions: self.builtins.clone(),
            entries: self
                .builtins
                .iter()
                .filter_map(|e| {
                    entry(json!({
                        "id": e.id,
                        "source": "builtin",
                        "state": "enabled",
                        "name": e.name,
                        "description": e.description,
                        "diagnostics": [],
                    }))
                })
                .collect(),
            ..Composed::default()
        };
        let Some(sources) = &self.installed else {
            return composed;
        };
        let mut user = self.scan(sources, &sources.user_root, None).await;
        let project = match project_dir {
            Some(dir) => {
                let root = dir.join(".nerve").join("extensions");
                self.scan(sources, &root, project_dir).await
            }
            None => Vec::new(),
        };
        let users = user.len();
        user.extend(project);
        let mut scanned = user;
        claim_ids(&self.builtins, &mut scanned, users);
        claim_names(&self.builtins, &mut scanned);
        for one in scanned {
            let manifest = one.read.manifest.as_ref();
            let folder_id = one.read.folder_name.clone();
            let id = manifest
                .and_then(|m| m["id"].as_str())
                .map_or(folder_id, str::to_owned);
            let state = match one.state {
                "loadable" => "enabled",
                other => other,
            };
            let mut value = json!({
                "id": id,
                "source": if one.project { "project" } else { "user" },
                "state": state,
                "path": one.read.folder.to_string_lossy(),
                "diagnostics": one.diagnostics,
            });
            if let Some(manifest) = manifest {
                for key in ["name", "description", "version", "sdkVersion"] {
                    // A personal extension has no versions.
                    if !manifest[key].is_null() {
                        value[key] = manifest[key].clone();
                    }
                }
                let grants = consent::grant_snapshot(manifest);
                value["adds"] = consent::consent_items(&grants, manifest).into();
            } else if let Some(sdk) = &one.read.sdk_version {
                value["sdkVersion"] = sdk.clone().into();
            }
            if let Some(owner) = one.shadowed_by {
                value["shadowedBy"] = owner.into();
            }
            if state == "pending_consent" {
                if let Some(consent) = &one.consent {
                    value["consent"] = consent.clone();
                }
                value["trustState"] = if one.declined {
                    "declined".into()
                } else {
                    "needs_review".into()
                };
                if let Some(manifest) = manifest {
                    composed.pending.push(Pending {
                        id: id.clone(),
                        project: one.project,
                        folder: one.read.folder.clone(),
                        manifest: manifest.clone(),
                    });
                }
            }
            composed.entries.extend(entry(value));
            if state == "enabled"
                && let Some((extension, credentials)) = one.loaded
            {
                if let Some(credentials) = credentials {
                    composed
                        .credentials
                        .insert(extension.id.clone(), credentials);
                }
                if let Some(code) = one.personal {
                    composed.personal.insert(extension.id.clone(), code);
                }
                composed.extensions.push(extension);
            }
        }
        composed
    }

    /// Reads installed extensions again. A reload never grants consent.
    pub fn reload_all(&self) {
        self.composed.write().expect("composed").clear();
        self.changed();
        let listeners = self.listeners.read().expect("listeners").clone();
        for listener in listeners {
            listener();
        }
    }

    /// Called after every reload and consent.
    pub fn subscribe(&self, listener: Arc<dyn Fn() + Send + Sync>) {
        self.listeners.write().expect("listeners").push(listener);
    }
}

fn entry(value: Value) -> Option<ExtensionCatalogEntry> {
    nerve_contracts::decode(&value).ok()
}

/// Why an installed extension cannot run on its own.
fn validate_alone(extension: &Extension) -> Option<String> {
    for namespace in &extension.namespaces {
        if reserved::RESERVED.contains(&namespace.id.as_str()) {
            return Some(format!(
                "The namespace '{}' is reserved by the runtime. Rename it.",
                namespace.id
            ));
        }
    }
    for tool in &extension.tools {
        if let Some(method) = &tool.method {
            let known = method.split_once('.').is_some_and(|(id, path)| {
                extension
                    .namespace(id)
                    .is_some_and(|n| n.methods.contains_key(path))
            });
            if !known {
                return Some(format!(
                    "The tool '{}' is bound to '{method}', which is not a method of this extension.",
                    tool.name
                ));
            }
        }
        if let Err(error) = crate::host::tool_definition(extension, tool) {
            return Some(error);
        }
        if let Some(problem) = view_problem(tool) {
            return Some(format!("Tool {}: view {problem}.", tool.name));
        }
    }
    None
}

/// A tool's view names its own arguments, unique section ids, and streams only into text.
fn view_problem(tool: &ToolData) -> Option<String> {
    let view = tool.view.as_ref().filter(|view| view.is_object())?;
    let sections = view["sections"].as_array().map_or(&[][..], Vec::as_slice);
    if sections.is_empty() {
        return Some("declares no sections".into());
    }
    let meta = view["meta"].as_array().map_or(&[][..], Vec::as_slice);
    let named = view["header"]["argument"].as_str().into_iter();
    for argument in named.chain(meta.iter().filter_map(Value::as_str)) {
        if tool.parameters["properties"].get(argument).is_none() {
            return Some(format!("names unknown argument '{argument}'"));
        }
    }
    if meta.len() > 3 {
        return Some("lists more than 3 meta arguments".into());
    }
    let identifier = |id: &str| {
        id.len() <= 32
            && id.starts_with(|c: char| c.is_ascii_lowercase())
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    };
    let mut ids = HashSet::new();
    for section in sections {
        let id = section["id"].as_str().unwrap_or_default();
        if !identifier(id) {
            return Some(format!("section id '{id}' is not a lower-case identifier"));
        }
        if !ids.insert(id) {
            return Some(format!("repeats section '{id}'"));
        }
        let live = !matches!(&section["live"], Value::Null | Value::Bool(false));
        if live && !matches!(section["type"].as_str(), Some("text" | "markdown")) {
            return Some(format!("section '{id}' is live but not text or markdown"));
        }
    }
    None
}

/// The first id wins: project, then user; a built-in id cannot be taken. The first `users`
/// entries are the user's.
fn claim_ids(builtins: &[Arc<Extension>], scanned: &mut [Scanned], users: usize) {
    let mut claimed: HashMap<String, &'static str> =
        builtins.iter().map(|e| (e.id.clone(), "builtin")).collect();
    let order = (users..scanned.len()).chain(0..users);
    for index in order {
        let one = &mut scanned[index];
        let id = match (&one.read.manifest, one.state) {
            (Some(manifest), _) => manifest["id"].as_str().map(str::to_owned),
            (None, "incompatible") => Some(one.read.folder_name.clone()),
            _ => None,
        };
        let Some(id) = id else {
            continue;
        };
        match claimed.get(&id) {
            Some(&"builtin") => {
                one.state = "invalid";
                one.diagnostics.push(diagnostic(
                    "error",
                    "id-taken",
                    format!("The id '{id}' belongs to a built-in extension; an installed extension cannot take it. Choose another id."),
                ));
            }
            Some(&owner) => {
                one.state = "shadowed";
                one.shadowed_by = Some(owner);
                one.diagnostics.push(diagnostic(
                    "warning",
                    "shadowed",
                    format!("Shadowed by the {owner} extension with the same id."),
                ));
            }
            None => {
                claimed.insert(id, if one.project { "project" } else { "user" });
            }
        }
    }
}

/// Account kinds, namespaces and tool names are unique across extensions.
fn claim_names(builtins: &[Arc<Extension>], scanned: &mut [Scanned]) {
    let mut kinds = HashSet::new();
    let mut namespaces = HashSet::new();
    let mut tools = HashSet::new();
    let mut claim = |e: &Extension, take: bool| {
        let mut problems = Vec::new();
        for kind in &e.accounts {
            if kinds.contains(&kind.kind) {
                problems.push(format!(
                    "The account kind '{}' is already defined by another extension.",
                    kind.kind
                ));
            }
        }
        for namespace in &e.namespaces {
            if namespaces.contains(&namespace.id) {
                problems.push(format!(
                    "The namespace '{}' is already defined by another extension.",
                    namespace.id
                ));
            }
        }
        let core = nerve_tools::catalog::Catalog::new().ok();
        for tool in &e.tools {
            let known = core
                .as_ref()
                .is_some_and(|c| c.definition(&tool.name, None).is_some());
            if known || tools.contains(&tool.name) {
                problems.push(format!(
                    "The tool name '{}' is already used by a core tool or another extension.",
                    tool.name
                ));
            }
        }
        if problems.is_empty() || !take {
            kinds.extend(e.accounts.iter().map(|k| k.kind.clone()));
            namespaces.extend(e.namespaces.iter().map(|n| n.id.clone()));
            tools.extend(e.tools.iter().map(|t| t.name.clone()));
        }
        problems
    };
    for extension in builtins {
        claim(extension, false);
    }
    for one in scanned {
        let Some((extension, _)) = &one.loaded else {
            continue;
        };
        if one.state != "loadable" {
            continue;
        }
        let problems = claim(extension, true);
        if !problems.is_empty() {
            one.state = "invalid";
            for message in problems {
                one.diagnostics
                    .push(diagnostic("error", "name-taken", message));
            }
        }
    }
}

#[async_trait]
impl ExtensionCatalog for Catalog {
    fn definitions(&self, project_dir: Option<&Path>) -> Vec<Definition> {
        let extensions = match project_dir {
            Some(_) => self
                .cached(project_dir)
                .or_else(|| self.cached(None))
                .map_or_else(|| self.builtins.clone(), |c| c.extensions.clone()),
            None => self.known(),
        };
        extensions.iter().map(|e| e.definition()).collect()
    }

    fn generation(&self) -> u64 {
        Self::generation(self)
    }

    async fn entries(&self, project_dir: Option<&Path>) -> PortResult<Vec<ExtensionCatalogEntry>> {
        Ok(self.compose(project_dir).await.entries.clone())
    }

    async fn grant_consent(
        &self,
        target: ExtensionRef<'_>,
        content_hash: &str,
    ) -> PortResult<String> {
        let composed = self.compose(target.project_dir).await;
        let project = target.project_dir.is_some();
        let found = composed
            .pending
            .iter()
            .find(|p| p.id == target.id && p.project == project);
        let (Some(found), Some(sources)) = (found, &self.installed) else {
            return Ok("not_found".into());
        };
        let project_id = target
            .project_dir
            .and_then(|dir| sources.trust.project_id_of(dir));
        if project && project_id.is_none() {
            return Ok("changed".into());
        }
        if hash_content(&found.folder) != content_hash {
            return Ok("changed".into());
        }
        sources
            .trust
            .trust(
                project_id.as_deref(),
                &found.folder.to_string_lossy(),
                &found.id,
                &format!("sha256:{content_hash}"),
                consent::grant_snapshot(&found.manifest),
            )
            .await
            .map_err(PortError)?;
        self.reload_all();
        Ok("granted".into())
    }

    async fn reload(&self, id: Option<&str>) -> PortResult<()> {
        self.errors.clear(id);
        self.reload_all();
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
