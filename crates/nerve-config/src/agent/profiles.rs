//! Profile lookup: project file, then user file, then built-in; an invalid or untrusted file
//! does not fall through. Port of `profile-catalog.ts`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use indexmap::IndexMap;
use nerve_contracts::{ProfileDefinition, TrustState, TrustedResourceKind};
use nerve_storage::files::{synchronize_directory, with_path_lock};
use serde_json::{Value, json};

use super::documents::{
    Changed, Files, ProfileDocuments, ProfileTarget, Target, diagnostic, health_diagnostics,
    is_profile_name, issue_diagnostics,
};
use crate::error::{ConfigError, Result};
use crate::fence::{Counter, Fence};
use crate::project::{Mutation, types};
use crate::schema;
use crate::store::{Expected, Health, MISSING, ScopedStore, digest_bytes};
use crate::trust::to_trusted_digest;

/// The six built-ins: the exact authored bytes, which their digests bind.
pub const BUILTIN_PROFILES: [(&str, &str); 6] = [
    (
        "planning",
        include_str!("../../assets/profiles/planning.json"),
    ),
    ("coding", include_str!("../../assets/profiles/coding.json")),
    ("lead", include_str!("../../assets/profiles/lead.json")),
    ("forge", include_str!("../../assets/profiles/forge.json")),
    (
        "explore",
        include_str!("../../assets/profiles/explore.json"),
    ),
    (
        "developer",
        include_str!("../../assets/profiles/developer.json"),
    ),
];

fn builtin(name: &str) -> Option<&'static str> {
    BUILTIN_PROFILES
        .iter()
        .find(|(builtin, _)| *builtin == name)
        .map(|(_, bytes)| *bytes)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Lookup {
    Available {
        /// `builtin`, `user` or `project`.
        source: &'static str,
        digest: String,
        definition: Value,
    },
    Unavailable {
        diagnostics: Vec<Value>,
    },
}

impl Lookup {
    pub fn definition(&self) -> Option<&Value> {
        match self {
            Self::Available { definition, .. } => Some(definition),
            Self::Unavailable { .. } => None,
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Available {
                source,
                digest,
                definition,
            } => json!({
                "status": "available", "source": source, "digest": digest,
                "definition": definition, "diagnostics": [],
            }),
            Self::Unavailable { diagnostics } => {
                json!({"status": "unavailable", "diagnostics": diagnostics})
            }
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Listing {
    pub profiles: IndexMap<String, Lookup>,
    pub diagnostics: Vec<Value>,
}

type Names = (Vec<String>, Vec<Value>);

fn usable(definition: &Value, child: bool) -> bool {
    definition["usableBy"] != if child { "lead" } else { "subagent" }
}

fn missing(health: &Health) -> bool {
    matches!(health, Health::Unavailable { issues, .. }
        if issues.iter().all(|issue| issue.code == "missing-required"))
}

struct Inner {
    files: Files,
    store: ScopedStore<ProfileDocuments>,
    /// Folder listings, kept until a reload or save.
    listings: Mutex<HashMap<std::path::PathBuf, Names>>,
    loaded: Mutex<BTreeSet<(Option<String>, String)>>,
    epoch: Counter,
}

#[derive(Clone)]
pub struct ProfileCatalog {
    inner: Arc<Inner>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ProfileCatalog {
    pub fn new(files: Files, changed: Changed) -> Self {
        let epoch = Counter::default();
        let bumped = epoch.clone();
        let store = ScopedStore::new(ProfileDocuments {
            files: files.clone(),
            changed: Arc::new(move |target| {
                bumped.bump();
                changed(target);
            }),
        });
        Self {
            inner: Arc::new(Inner {
                files,
                store,
                listings: Mutex::default(),
                loaded: Mutex::default(),
                epoch,
            }),
        }
    }

    /// Raised on every change of a loaded profile.
    pub fn epoch(&self) -> &Counter {
        &self.inner.epoch
    }

    fn target(scope: &Target, name: &str) -> ProfileTarget {
        ProfileTarget {
            scope: scope.clone(),
            name: name.to_owned(),
        }
    }

    fn track(&self, target: &ProfileTarget) {
        lock(&self.inner.loaded)
            .insert((target.scope.id().map(str::to_owned), target.name.clone()));
    }

    async fn read(&self, target: &ProfileTarget) -> Result<Health> {
        self.track(target);
        self.inner.store.ensure_loaded(target).await
    }

    fn scopes(project: Option<&str>) -> Vec<Target> {
        match project {
            Some(id) => vec![Target::Project(id.to_owned()), Target::User],
            None => vec![Target::User],
        }
    }

    fn trust_state(&self, scope: &Target, path: &std::path::Path, digest: &str) -> TrustState {
        self.inner.files.trust.state(
            TrustedResourceKind::AgentProfile,
            scope.id(),
            &path.to_string_lossy(),
            &to_trusted_digest(digest),
        )
    }

    fn available(
        definition: Value,
        source: &'static str,
        digest: String,
        child: bool,
        scope: &Target,
        path: &str,
        mut diagnostics: Vec<Value>,
    ) -> Lookup {
        if !usable(&definition, child) {
            let name = definition["name"].as_str().unwrap_or_default();
            diagnostics.push(diagnostic(
                scope,
                &format!("profile:{name}"),
                path,
                "inapplicable-profile",
                "",
                None,
            ));
        }
        if diagnostics.is_empty() {
            Lookup::Available {
                source,
                digest,
                definition,
            }
        } else {
            Lookup::Unavailable { diagnostics }
        }
    }

    pub async fn get(&self, name: &str, project: Option<&str>, child: bool) -> Result<Lookup> {
        if !is_profile_name(name) {
            return Err(ConfigError::msg(format!("Invalid profile name: {name}")));
        }
        let document = format!("profile:{name}");
        for scope in Self::scopes(project) {
            let health = self.read(&Self::target(&scope, name)).await?;
            let Some(value) = health.loaded() else {
                if missing(&health) {
                    continue;
                }
                return Ok(Lookup::Unavailable {
                    diagnostics: health_diagnostics(&scope, &document, &health),
                });
            };
            let path = value.path.to_string_lossy().into_owned();
            let mut diagnostics = Vec::new();
            let state = self.trust_state(&scope, &value.path, &value.digest);
            if state != TrustState::Trusted {
                let code = if state == TrustState::Declined {
                    "declined"
                } else {
                    "needs-review"
                };
                diagnostics.push(diagnostic(&scope, &document, &path, code, "", None));
            }
            let source = scope.name();
            return Ok(Self::available(
                value.document.clone(),
                source,
                value.digest.clone(),
                child,
                &scope,
                &path,
                diagnostics,
            ));
        }
        let file = format!("builtin:{name}");
        let failed = |code: &str| Lookup::Unavailable {
            diagnostics: vec![diagnostic(&Target::User, &document, &file, code, "", None)],
        };
        let Some(bytes) = builtin(name) else {
            return Ok(failed("missing-profile"));
        };
        let definition = serde_json::from_str::<Value>(bytes)
            .ok()
            .and_then(|input| schema::normalize::<ProfileDefinition>(&input).ok());
        Ok(match definition {
            Some(definition) => Self::available(
                definition,
                "builtin",
                digest_bytes(bytes.as_bytes()),
                child,
                &Target::User,
                &file,
                Vec::new(),
            ),
            None => failed("invalid-value"),
        })
    }

    /// The profile files of a scope as they are on disk now.
    fn list_directory(&self, scope: &Target) -> Result<Names> {
        let directory = self.inner.store.documents().directory(scope)?;
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok((Vec::new(), Vec::new()));
            }
            Err(_) => {
                let path = directory.to_string_lossy();
                let issue = diagnostic(scope, "profile:catalog", &path, "io-error", "", None);
                return Ok((Vec::new(), vec![issue]));
            }
        };
        let mut names = Vec::new();
        let mut diagnostics = Vec::new();
        for entry in entries {
            let file = entry?.file_name().to_string_lossy().into_owned();
            let Some(name) = file.strip_suffix(".json") else {
                continue;
            };
            if is_profile_name(name) {
                names.push(name.to_owned());
            } else {
                let path = directory.join(&file);
                diagnostics.push(diagnostic(
                    scope,
                    &format!("profile:{name}"),
                    &path.to_string_lossy(),
                    "invalid-value",
                    "/name",
                    None,
                ));
            }
        }
        names.sort();
        Ok((names, diagnostics))
    }

    fn names(&self, scope: &Target) -> Result<Names> {
        let directory = self.inner.store.documents().directory(scope)?;
        if let Some(cached) = lock(&self.inner.listings).get(&directory) {
            return Ok(cached.clone());
        }
        let listing = self.list_directory(scope)?;
        lock(&self.inner.listings).insert(directory, listing.clone());
        Ok(listing)
    }

    fn forget_listing(&self, scope: &Target) -> Result<()> {
        let directory = self.inner.store.documents().directory(scope)?;
        lock(&self.inner.listings).remove(&directory);
        Ok(())
    }

    /// Old projects get the catalog upgrade or a health item; the content is unused.
    async fn load_project_catalog(&self, project: &str) -> Result<()> {
        let project = self.inner.files.project(project)?;
        let kind = types::subagent_catalog();
        self.inner.files.migrations.register(kind.clone());
        self.inner
            .files
            .migrations
            .load(&project, kind.as_ref())
            .await;
        Ok(())
    }

    fn all_names(&self, project: Option<&str>) -> Result<(BTreeSet<String>, Vec<Value>)> {
        let (user, mut diagnostics) = self.names(&Target::User)?;
        let mut names: BTreeSet<String> = BUILTIN_PROFILES
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .chain(user)
            .collect();
        if let Some(id) = project {
            let (found, issues) = self.names(&Target::Project(id.to_owned()))?;
            names.extend(found);
            diagnostics.extend(issues);
        }
        Ok((names, diagnostics))
    }

    pub async fn list(&self, project: Option<&str>, child: bool) -> Result<Listing> {
        let (names, diagnostics) = self.all_names(project)?;
        if let Some(id) = project {
            self.load_project_catalog(id).await?;
        }
        let mut profiles = IndexMap::new();
        for name in names {
            let lookup = self.get(&name, project, child).await?;
            profiles.insert(name, lookup);
        }
        Ok(Listing {
            profiles,
            diagnostics,
        })
    }

    /// A `ProfileCatalogEntry` and the digest of the scope's own file. Editing can inspect
    /// untrusted definitions, but never bypasses application checks.
    pub async fn read_for_editing(
        &self,
        scope: &Target,
        name: &str,
        child: bool,
    ) -> Result<(Value, String)> {
        let project = match scope {
            Target::Project(id) => Some(id.as_str()),
            _ => None,
        };
        let scopes = Self::scopes(project);
        let mut local_digest = MISSING.to_owned();
        for (index, current) in scopes.iter().enumerate() {
            let health = self.read(&Self::target(current, name)).await?;
            let digest = match &health {
                Health::Unavailable { source_digest, .. } => {
                    source_digest.clone().unwrap_or_else(|| MISSING.to_owned())
                }
                Health::Ready(loaded) | Health::MissingOptional(loaded) => loaded.digest.clone(),
            };
            if index == 0 {
                local_digest.clone_from(&digest);
            }
            if missing(&health) {
                continue;
            }
            let definition = health.loaded().map(|loaded| loaded.document.clone());
            let path = self.inner.store.documents().directory(current)?;
            let path = path.join(format!("{name}.json"));
            let state = self.trust_state(current, &path, &digest);
            let shadows = if index == 0 {
                self.lower_source(&scopes[1..], name).await?
            } else {
                None
            };
            let document = format!("profile:{name}");
            let mut diagnostics = health_diagnostics(current, &document, &health);
            let path = path.to_string_lossy().into_owned();
            if state != TrustState::Trusted {
                let code = if state == TrustState::Declined {
                    "declined"
                } else {
                    "needs-review"
                };
                diagnostics.push(diagnostic(current, &document, &path, code, "", None));
            }
            let mut entry = json!({
                "name": name,
                "source": current.name(),
                "path": path,
                "digest": digest,
                "definition": definition,
                "trustState": state,
                "applicable": definition.as_ref().is_some_and(|d| usable(d, child)),
                "enabled": definition.as_ref().is_none_or(|d| d["enabled"] != false),
                "local": index == 0,
            });
            if let Some(shadows) = shadows {
                entry["shadows"] = shadows.into();
            }
            entry["diagnostics"] = diagnostics.into();
            return Ok((entry, local_digest));
        }
        let bytes = builtin(name).ok_or_else(|| ConfigError::msg("Profile not found"))?;
        let definition = schema::normalize::<ProfileDefinition>(
            &serde_json::from_str(bytes)
                .map_err(|error: serde_json::Error| ConfigError::msg(error.to_string()))?,
        )?;
        let entry = json!({
            "name": name,
            "source": "builtin",
            "path": format!("builtin:{name}"),
            "digest": digest_bytes(bytes.as_bytes()),
            "definition": definition,
            "trustState": "trusted",
            "applicable": usable(&definition, child),
            "enabled": definition["enabled"] != false,
            "local": false,
            "diagnostics": [],
        });
        Ok((entry, local_digest))
    }

    async fn lower_source(&self, scopes: &[Target], name: &str) -> Result<Option<&'static str>> {
        for scope in scopes {
            if !missing(&self.read(&Self::target(scope, name)).await?) {
                return Ok((*scope == Target::User).then_some("user"));
            }
        }
        Ok(builtin(name).map(|_| "builtin"))
    }

    pub async fn list_for_editing(&self, scope: &Target, child: bool) -> Result<Value> {
        let project = match scope {
            Target::Project(id) => Some(id.as_str()),
            _ => None,
        };
        let (names, diagnostics) = self.all_names(project)?;
        if let Some(id) = project {
            self.load_project_catalog(id).await?;
        }
        let mut profiles = Vec::new();
        for name in names {
            profiles.push(self.read_for_editing(scope, &name, child).await?.0);
        }
        Ok(json!({"profiles": profiles, "diagnostics": diagnostics}))
    }

    /// Creates or replaces one file; returns its digest and definition.
    pub async fn save(
        &self,
        scope: &Target,
        name: &str,
        expected_digest: &str,
        input: Value,
    ) -> Result<(String, Value)> {
        let target = Self::target(scope, name);
        self.track(&target);
        let saved = if expected_digest == MISSING {
            self.inner.store.create(&target, input).await?
        } else {
            let expected = Expected {
                revision: 0,
                digest: expected_digest.to_owned(),
            };
            let change = Box::new(move |_| {
                Box::pin(async move { Ok(input) })
                    as futures::future::BoxFuture<'static, Result<Value>>
            });
            self.inner.store.save(&target, expected, change).await?
        };
        self.forget_listing(scope)?;
        Ok((saved.value.digest.clone(), saved.value.document.clone()))
    }

    pub async fn delete(&self, scope: &Target, name: &str, expected_digest: &str) -> Result<()> {
        let target = Self::target(scope, name);
        self.track(&target);
        let directory = self.inner.store.documents().directory(scope)?;
        let path = directory.join(format!("{name}.json"));
        let current = |path: std::path::PathBuf| async move {
            match tokio::fs::read(path).await {
                Ok(bytes) => Ok(digest_bytes(&bytes)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    Ok(MISSING.to_owned())
                }
                Err(error) => Err(ConfigError::from(error)),
            }
        };
        let expected = expected_digest.to_owned();
        if let Target::Project(id) = scope {
            let project = self.inner.files.project(id)?;
            let kind = types::profile(name).map_err(|error| ConfigError::msg(error.0))?;
            self.inner.files.migrations.register(kind.clone());
            let file = path.clone();
            self.inner
                .files
                .migrations
                .transact(
                    &project,
                    kind.as_ref(),
                    move |_| {
                        Box::pin(async move {
                            if current(file).await? != expected {
                                return Err(ConfigError::Conflict);
                            }
                            let mutation = if expected == MISSING {
                                Mutation::Keep
                            } else {
                                Mutation::Remove
                            };
                            Ok(((), mutation))
                        })
                    },
                    true,
                )
                .await?;
        } else {
            let trust = self.inner.files.trust.clone();
            let file = path.clone();
            with_path_lock(&path, async move {
                if current(file.clone()).await? != expected {
                    return Err(ConfigError::Conflict);
                }
                if expected == MISSING {
                    return Ok(());
                }
                // Invalid content goes through repair with a backup, not through a delete.
                let bytes = tokio::fs::read(&file).await?;
                serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .and_then(|value| schema::normalize::<ProfileDefinition>(&value).ok())
                    .ok_or(ConfigError::Unavailable)?;
                tokio::fs::remove_file(&file).await?;
                let paths = vec![file.to_string_lossy().into_owned()];
                trust
                    .revoke(TrustedResourceKind::AgentProfile, None, paths)
                    .await?;
                synchronize_directory(&file)?;
                Ok(())
            })
            .await?;
        }
        self.reload(scope, name).await?;
        Ok(())
    }

    pub async fn reload(&self, scope: &Target, name: &str) -> Result<Health> {
        let target = Self::target(scope, name);
        self.track(&target);
        self.forget_listing(scope)?;
        self.inner.store.reload(&target).await
    }

    /// Rereads every loaded profile of the scope and the folder listing. With `keep`, an
    /// invalid file never replaces a valid loaded profile; its diagnostics are returned.
    pub async fn reload_catalog(&self, scope: &Target, keep: bool) -> Result<Vec<Value>> {
        self.forget_listing(scope)?;
        let known: Vec<ProfileTarget> = lock(&self.inner.loaded)
            .iter()
            .filter(|(project, _)| project.as_deref() == scope.id())
            .map(|(_, name)| Self::target(scope, name))
            .collect();
        let mut rejected = Vec::new();
        for target in known {
            if !keep {
                self.inner.store.reload(&target).await?;
                continue;
            }
            let result = self
                .inner
                .store
                .reload_keeping_loaded(&target, None)
                .await?;
            if result.rejected.is_empty() {
                continue;
            }
            // A deleted file is not an invalid edit: unload it.
            if result
                .rejected
                .iter()
                .all(|issue| issue.code == "missing-required")
            {
                self.inner.store.reload(&target).await?;
                continue;
            }
            let path = self.inner.store.documents().directory(scope)?;
            rejected.extend(issue_diagnostics(
                scope,
                &format!("profile:{}", target.name),
                &path.join(format!("{}.json", target.name)),
                &result.rejected,
                None,
            ));
        }
        self.names(scope)?;
        Ok(rejected)
    }

    /// Diagnostics of the scope's files as they are on disk; activates nothing.
    pub async fn inspect(&self, scope: &Target) -> Result<Vec<Value>> {
        let (names, mut diagnostics) = self.list_directory(scope)?;
        for name in names {
            let target = Self::target(scope, &name);
            let issues = self.inner.store.inspect(&target, None).await?;
            let path = self.inner.store.documents().directory(scope)?;
            diagnostics.extend(issue_diagnostics(
                scope,
                &format!("profile:{name}"),
                &path.join(format!("{name}.json")),
                &issues,
                None,
            ));
        }
        Ok(diagnostics)
    }

    /// Diagnostics of the loaded files and folder listings.
    pub fn health(&self) -> Vec<Value> {
        let mut diagnostics: Vec<Value> = lock(&self.inner.listings)
            .iter()
            .collect::<BTreeMap<_, _>>()
            .into_values()
            .flat_map(|(_, issues)| issues.clone())
            .collect();
        let loaded: Vec<_> = lock(&self.inner.loaded).iter().cloned().collect();
        for (project, name) in loaded {
            let scope = project.map_or(Target::User, Target::Project);
            let target = Self::target(&scope, &name);
            if let Some(health) = self.inner.store.peek(&target)
                && !missing(&health)
            {
                let document = format!("profile:{name}");
                diagnostics.extend(health_diagnostics(&scope, &document, &health));
            }
        }
        diagnostics
    }

    /// The fence of the loaded catalog.
    pub fn fence(&self) -> Fence {
        let mut fence = Fence::new();
        fence.watch(&self.inner.epoch);
        fence
    }
}

#[cfg(test)]
#[path = "tests/profiles.rs"]
mod tests;
