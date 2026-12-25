//! The operations of Settings → MCP servers. The agent has no way here: it cannot save,
//! approve, store a secret or test a server. Port of `mcp-service.ts`.

use super::catalog::{Block, CatalogEntry, CatalogView, Enablement, Project, block, block_message};
use super::config::{self, Audience, Entry, Scope};
use super::file;
use super::hub::{Hub, scope_of};
use async_trait::async_trait;
use nerve_contracts::McpGrantSnapshot;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What the operations need from the rest of the server.
#[async_trait]
pub trait ServiceHost: Send + Sync {
    fn project_directory(&self, project_id: &str) -> Option<PathBuf>;
    /// The switches of the target's settings; `None` when they cannot be resolved.
    async fn enablement(&self, project_id: Option<&str>) -> Option<Enablement>;
    /// Records the approval of a saved entry.
    async fn approve(
        &self,
        project_id: Option<&str>,
        name: &str,
        digest: &str,
        grants: McpGrantSnapshot,
    ) -> Result<(), String>;
    /// Removes the decision on an entry, when there is one.
    async fn forget(&self, project_id: Option<&str>, name: &str) -> Result<(), String>;
    /// Eligible names and resolved settings changed; also tells the clients.
    fn changed(&self, project_id: Option<&str>);
}

pub struct Service {
    pub hub: Arc<Hub>,
    pub host: Arc<dyn ServiceHost>,
    pub home: PathBuf,
    saving: tokio::sync::Mutex<()>,
}

struct Found {
    entry: CatalogEntry,
    project: Option<Project>,
}

/// The entry as the form edits it: `streamable-http` is the `http` transport.
fn written_entry(config: &Map<String, Value>) -> Value {
    let mut entry = config.clone();
    if let Some(kind) = entry.get("type") {
        let kind = if kind == "stdio" { "stdio" } else { "http" };
        entry.insert("type".into(), kind.into());
    }
    Value::Object(entry)
}

fn parse_entry(path: &Path, name: &str, entry: &Value) -> config::ConfigFile {
    let document = json!({ "mcpServers": { name: entry } });
    config::parse(path, &document.to_string())
}

fn home_directory() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

impl Service {
    pub fn new(hub: Arc<Hub>, host: Arc<dyn ServiceHost>, home: PathBuf) -> Self {
        Self {
            hub,
            host,
            home,
            saving: tokio::sync::Mutex::default(),
        }
    }

    fn project(&self, project_id: Option<&str>) -> Result<Option<Project>, String> {
        let Some(id) = project_id else {
            return Ok(None);
        };
        let directory = self.host.project_directory(id);
        let directory = directory.ok_or("Project not found")?;
        Ok(Some(Project {
            id: id.to_owned(),
            directory,
        }))
    }

    fn path(&self, project: Option<&Project>) -> PathBuf {
        match project {
            Some(project) => config::project_path(&project.directory),
            None => config::user_path(&self.home),
        }
    }

    fn entry_of(&self, scope: Scope, project: Option<&Project>, server: &Entry) -> CatalogEntry {
        let id = project.map(|p| p.id.as_str());
        self.hub.catalog.entry(scope, id, server)
    }

    /// `McpServersListResult`.
    pub async fn list(&self, project_id: Option<&str>) -> Result<Value, String> {
        let project = self.project(project_id)?;
        let view = self.hub.catalog.load(project.as_ref()).await;
        let enablement = self.host.enablement(project_id).await;
        let mut entries: Vec<(CatalogEntry, bool, bool)> = Vec::new();
        if project.is_some() {
            let own = view.project.iter().flat_map(|file| &file.servers);
            for server in own {
                let entry = self.entry_of(Scope::Project, project.as_ref(), server);
                entries.push((entry, false, false));
            }
            for server in &view.user.servers {
                let shadowed = view.shadowed.iter().any(|e| e.server.name == server.name);
                let entry = self.entry_of(Scope::User, None, server);
                entries.push((entry, true, shadowed));
            }
        } else {
            for server in &view.user.servers {
                let entry = self.entry_of(Scope::User, None, server);
                entries.push((entry, false, false));
            }
        }
        let user_names: HashSet<&str> =
            view.user.servers.iter().map(|s| s.name.as_str()).collect();
        let directory = project
            .as_ref()
            .map_or_else(home_directory, |p| p.directory.clone());
        let mut servers = Vec::new();
        for (entry, inherited, shadowed) in &entries {
            let replaces = entry.scope == Scope::Project
                && user_names.contains(entry.server.name.as_str());
            let mut row = self
                .row(entry, enablement.as_ref(), &directory)
                .await;
            row.insert("inherited".into(), (*inherited).into());
            row.insert("replacesUser".into(), replaces.into());
            row.insert("shadowed".into(), (*shadowed).into());
            servers.push(Value::Object(row));
        }
        Ok(json!({ "servers": servers, "file": self.file_of(&view, project.as_ref()) }))
    }

    fn file_of(&self, view: &CatalogView, project: Option<&Project>) -> Value {
        let file = if project.is_some() {
            view.project.as_ref()
        } else {
            Some(&view.user)
        };
        let path = file.map_or_else(|| self.path(project), |f| f.path.clone());
        json!({
            "path": path.to_string_lossy(),
            "exists": file.is_some_and(|f| f.exists),
            "problems": file.map(|f| f.problems.clone()).unwrap_or_default(),
        })
    }

    async fn row(
        &self,
        entry: &CatalogEntry,
        enablement: Option<&Enablement>,
        directory: &Path,
    ) -> Map<String, Value> {
        // Unresolved settings switch nothing off.
        let none = Enablement::default();
        let switches = enablement.unwrap_or(&none);
        let reason = block(entry, switches);
        let status = match reason {
            None | Some(Block::Disabled) => Some(self.hub.status(entry, directory).await),
            _ => None,
        };
        let state = match reason {
            Some(Block::Disabled) => "disabled",
            Some(Block::NeedsReview) => "needs_review",
            Some(Block::Declined) => "declined",
            None => status.as_ref().map_or("idle", |s| s.state),
        };
        let error = match reason {
            Some(reason) => Some(block_message(entry, reason, switches, Audience::User)),
            None => status.as_ref().and_then(|s| {
                let unset = s.unset.as_ref().map(|u| u.describe(Audience::User));
                unset.or_else(|| s.error.clone())
            }),
        };
        let mut row = Map::new();
        row.insert("name".into(), entry.server.name.clone().into());
        row.insert("scope".into(), entry.scope.as_str().into());
        let transport = if entry.server.http { "http" } else { "stdio" };
        row.insert("transport".into(), transport.into());
        let description = entry.server.config.get("description").and_then(Value::as_str);
        if let Some(text) = description.filter(|text| !text.is_empty()) {
            row.insert("description".into(), text.into());
        }
        row.insert("entry".into(), written_entry(&entry.server.config));
        row.insert("state".into(), state.into());
        if let Some(error) = error.filter(|error| !error.is_empty()) {
            row.insert("error".into(), error.into());
        }
        row.insert(
            "review".into(),
            serde_json::to_value(entry.review).unwrap_or_default(),
        );
        row.insert("enabled".into(), (reason != Some(Block::Disabled)).into());
        if let Some(status) = status {
            if let Some(server) = status.server {
                row.insert("server".into(), server);
            }
            if let Some(count) = status.tool_count {
                row.insert("toolCount".into(), count.into());
            }
        }
        let mut secrets = Vec::new();
        for name in config::secret_names(&entry.server) {
            let values = self
                .hub
                .secrets()
                .values(
                    entry.scope,
                    entry.project_id.as_deref(),
                    std::slice::from_ref(&name),
                )
                .await;
            let set = values.is_ok_and(|values| values.contains_key(&name));
            secrets.push(json!({ "name": name, "set": set }));
        }
        row.insert("secrets".into(), secrets.into());
        row
    }

    /// `McpServersSaveResult`. `entry` is the written entry, `secrets` the new values.
    pub async fn save(
        &self,
        project_id: Option<&str>,
        name: &str,
        entry: &Map<String, Value>,
        previous_name: Option<&str>,
        secrets: &Map<String, Value>,
        replace_invalid: bool,
    ) -> Result<Value, String> {
        let _one = self.saving.lock().await;
        let project = self.project(project_id)?;
        let path = self.path(project.as_ref());
        let written: Map<String, Value> = entry
            .iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let parsed = parse_entry(&path, name, &written.into());
        let Some(server) = parsed.servers.into_iter().next() else {
            return Ok(json!({ "status": "invalid", "problems": parsed.problems }));
        };
        let referenced = config::secret_names(&server);
        let unreferenced: Vec<String> = secrets
            .keys()
            .filter(|secret| !referenced.contains(secret))
            .map(|secret| {
                format!(
                    "secret \"{secret}\" is not referenced by the entry (use ${{secret:{secret}}})"
                )
            })
            .collect();
        if !unreferenced.is_empty() {
            return Ok(json!({ "status": "invalid", "problems": unreferenced }));
        }
        let (document, problems) = file::read(&path).await;
        if !problems.is_empty() && !replace_invalid {
            return Ok(json!({ "status": "file_invalid", "problems": problems }));
        }
        let previous = if problems.is_empty() {
            document.servers
        } else {
            Map::new()
        };
        let renamed = previous_name.filter(|previous| *previous != name);
        if renamed.is_some() && previous.contains_key(name) {
            let problem = format!(
                "server \"{name}\": the name is already used by another entry"
            );
            return Ok(json!({ "status": "invalid", "problems": [problem] }));
        }
        let servers = file::with_entry(&previous, name, server.config.clone().into(), renamed);
        let written = file::Document {
            schema: problems.is_empty().then_some(document.schema).flatten(),
            servers: servers.clone(),
        };
        file::write(&path, &written)
            .await
            .map_err(|error| error.to_string())?;
        let scope = scope_of(project.as_ref());
        let id = project.as_ref().map(|p| p.id.as_str());
        for (secret, value) in secrets {
            let value = value.as_str().unwrap_or_default();
            self.hub
                .secrets()
                .set(scope, id, secret, value)
                .await
                .map_err(|error| error.to_string())?;
        }
        let digest = config::digest(scope, &server);
        self.host
            .approve(id, name, &digest, config::grant_snapshot(&server))
            .await?;
        if let Some(previous_name) = renamed {
            self.host.forget(id, previous_name).await?;
        }
        let old_name = previous_name.unwrap_or(name);
        if let Some(old) = previous.get(old_name)
            && let Some(old) = parse_entry(&path, old_name, old).servers.first()
        {
            self.delete_unused_secrets(scope, id, &config::secret_names(old), &servers)
                .await?;
        }
        self.changed(id).await;
        let list = self.list(project_id).await?;
        let row = list["servers"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|row| row["name"] == name && row["inherited"] == false)
            .ok_or("The saved entry is missing from its file")?;
        Ok(json!({ "status": "saved", "server": row }))
    }

    pub async fn remove(&self, project_id: Option<&str>, name: &str) -> Result<bool, String> {
        let _one = self.saving.lock().await;
        let project = self.project(project_id)?;
        let path = self.path(project.as_ref());
        let (mut document, problems) = file::read(&path).await;
        if !problems.is_empty() {
            return Err(format!(
                "{} is invalid and cannot be edited here: {}",
                path.display(),
                problems.join("; ")
            ));
        }
        let old = document.servers.get(name).cloned();
        let servers = file::without_entry(&document.servers, name);
        document.servers = servers.clone();
        if old.is_some() {
            file::write(&path, &document)
                .await
                .map_err(|error| error.to_string())?;
        }
        let scope = scope_of(project.as_ref());
        let id = project.as_ref().map(|p| p.id.as_str());
        self.host.forget(id, name).await?;
        if let Some(value) = &old
            && let Some(entry) = parse_entry(&path, name, value).servers.first()
        {
            self.delete_unused_secrets(scope, id, &config::secret_names(entry), &servers)
                .await?;
        }
        self.changed(id).await;
        Ok(old.is_some())
    }

    async fn delete_unused_secrets(
        &self,
        scope: Scope,
        project_id: Option<&str>,
        candidates: &[String],
        remaining: &Map<String, Value>,
    ) -> Result<(), String> {
        let document = json!({ "mcpServers": remaining });
        let used: HashSet<String> = config::parse(Path::new(""), &document.to_string())
            .servers
            .iter()
            .flat_map(config::secret_names)
            .collect();
        let unused: Vec<String> = candidates
            .iter()
            .filter(|name| !used.contains(*name))
            .cloned()
            .collect();
        self.hub
            .secrets()
            .delete(scope, project_id, &unused)
            .await
            .map_err(|error| error.to_string())
    }

    /// The entry a target's page shows under this name: its own file's, else an inherited
    /// user entry.
    async fn find(&self, project_id: Option<&str>, name: &str) -> Result<Option<Found>, String> {
        let project = self.project(project_id)?;
        let view = self.hub.catalog.load(project.as_ref()).await;
        let own = if project.is_some() {
            view.project
                .as_ref()
                .and_then(|file| file.servers.iter().find(|s| s.name == name))
        } else {
            view.user.servers.iter().find(|s| s.name == name)
        };
        let entry = match own {
            Some(own) => Some(self.entry_of(scope_of(project.as_ref()), project.as_ref(), own)),
            None => view
                .user
                .servers
                .iter()
                .find(|s| s.name == name)
                .map(|s| self.entry_of(Scope::User, None, s)),
        };
        Ok(entry.map(|entry| Found { entry, project }))
    }

    /// `McpReview`, or `null`.
    pub async fn review(&self, project_id: Option<&str>, name: &str) -> Result<Value, String> {
        let Some(found) = self.find(project_id, name).await? else {
            return Ok(Value::Null);
        };
        let grants = config::grant_snapshot(&found.entry.server);
        Ok(json!({
            "name": found.entry.server.name,
            "scope": found.entry.scope.as_str(),
            "status": found.entry.review,
            "digest": found.entry.digest,
            "sends": config::sends_sentences(&grants),
            "notes": config::review_notes(&grants),
            "grants": grants,
        }))
    }

    /// `McpServersTestResult`.
    pub async fn test(&self, project_id: Option<&str>, name: &str) -> Result<Value, String> {
        let Some(found) = self.find(project_id, name).await? else {
            return Ok(json!({
                "status": "refused",
                "state": "not_found",
                "reason": format!("No MCP server \"{name}\" in this scope."),
            }));
        };
        let none = Enablement {
            defaults: Some(true),
            ..Enablement::default()
        };
        if let Some(reason) = block(&found.entry, &none) {
            return Ok(json!({
                "status": "refused",
                "state": found.entry.review,
                "reason": block_message(&found.entry, reason, &none, Audience::User),
            }));
        }
        let directory = found
            .project
            .map_or_else(home_directory, |project| project.directory);
        let inspection = match self.hub.inspect(&found.entry, &directory).await {
            Ok(inspection) => inspection,
            Err(error) => return Ok(json!({ "status": "failed", "error": error })),
        };
        let only = |items: &[Value], keys: &[&str]| -> Vec<Value> {
            items
                .iter()
                .map(|item| {
                    let kept: Map<String, Value> = keys
                        .iter()
                        .filter_map(|key| Some(((*key).to_owned(), item.get(*key)?.clone())))
                        .collect();
                    Value::Object(kept)
                })
                .collect()
        };
        let mut out = Map::new();
        out.insert("status".into(), "ok".into());
        if let Some(server) = inspection.server {
            out.insert("server".into(), server);
        }
        if let Some(instructions) = inspection.instructions {
            out.insert("instructions".into(), instructions.into());
        }
        let tools = only(
            &inspection.tools,
            &["name", "title", "description", "inputSchema"],
        );
        out.insert("tools".into(), tools.into());
        let resources = only(
            &inspection.resources,
            &["uri", "name", "description", "mimeType"],
        );
        out.insert("resources".into(), resources.into());
        Ok(Value::Object(out))
    }

    pub async fn disconnect(&self, project_id: Option<&str>, name: &str) -> Result<bool, String> {
        let Some(found) = self.find(project_id, name).await? else {
            return Ok(false);
        };
        let disconnected = self.hub.disconnect(&found.entry);
        if disconnected {
            self.host.changed(project_id);
        }
        Ok(disconnected)
    }

    /// After files or approvals changed, also by `configuration.decide`: connections of
    /// entries that changed or lost approval close.
    pub async fn changed(&self, project_id: Option<&str>) {
        self.hub.reconcile().await;
        self.host.changed(project_id);
    }
}
