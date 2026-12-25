//! Extensions and MCP servers as `configuration.*` and the Settings pages see them: what is
//! in effect and what is wrong. Ports of `extension-provider.ts` and `mcp-provider.ts`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::ConfigError;
use nerve_config::ports::ExtensionCatalog;
use nerve_config::resources::{ResourceContext, ResourceProvider};
use nerve_contracts::TrustState;
use nerve_extensions::catalog::{Catalog, Installed};
use nerve_extensions::mcp::catalog::{CatalogEntry, Project};
use nerve_extensions::mcp::config::{ConfigFile, Scope};
use nerve_extensions::mcp::hub::Hub;
use serde_json::{Value, json};

type Result<T> = std::result::Result<T, ConfigError>;

const CONSENT: &str = "Settings → Extensions";

fn needs_review(place: &str) -> Value {
    json!({
        "level": "warning",
        "code": "needs-review",
        "message": format!(
            "Valid, but not used until the user approves it in {place}. You cannot approve it; tell the user."
        ),
    })
}

fn declined(place: &str) -> Value {
    json!({
        "level": "warning",
        "code": "declined",
        "message": format!(
            "The user declined this, so it is not used. Mention it only if it matters for the task; do not ask the user to reverse it. They can change it in {place}."
        ),
    })
}

fn has_diagnostics(resource: &Value) -> bool {
    resource["diagnostics"]
        .as_array()
        .is_some_and(|all| !all.is_empty())
}

/// Extensions as a summary; `extensions.status(id)` has the detail.
pub struct ExtensionResources {
    pub catalog: Arc<Catalog>,
    pub home: PathBuf,
}

impl ExtensionResources {
    async fn all(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let directory = context.project_directory.as_deref();
        let entries = self.catalog.entries(directory).await;
        let entries = entries.map_err(|error| ConfigError::msg(error.0))?;
        let scope = context.scope();
        Ok(entries
            .iter()
            .filter_map(|entry| serde_json::to_value(entry).ok())
            .filter(|entry| {
                entry["source"] == scope || (scope == "user" && entry["source"] == "builtin")
            })
            .map(|entry| {
                let state = match entry["state"].as_str() {
                    _ if entry["trustState"] == "declined" => "declined",
                    Some("enabled") => "active",
                    Some("pending_consent") => "needs_review",
                    Some(other) => other,
                    None => "invalid",
                };
                let mut resource = json!({
                    "kind": "extension",
                    "id": entry["id"],
                    "scope": entry["source"],
                });
                if entry["path"].is_string() {
                    resource["path"] = entry["path"].clone();
                }
                resource["state"] = state.into();
                if entry["state"] == "pending_consent" {
                    resource["approval"] = json!({ "kind": "consent", "where": CONSENT });
                }
                if entry["shadowedBy"].is_string() {
                    resource["shadowedBy"] = entry["shadowedBy"].clone();
                }
                resource["diagnostics"] = entry["diagnostics"].clone();
                resource
            })
            .collect())
    }

    /// One folder as it is on disk now against what is loaded; `None` when there is
    /// nothing to say.
    fn checked(read: &Installed, scope: &str, loaded: &[Value]) -> Option<Value> {
        let path = read.folder.to_string_lossy();
        let before = loaded
            .iter()
            .find(|entry| entry["scope"] == scope && entry["path"] == path.as_ref());
        let id = read
            .manifest
            .as_ref()
            .and_then(|manifest| manifest["id"].as_str())
            .unwrap_or(&read.folder_name);
        let resource = |state: &str, diagnostics: Value| {
            json!({
                "kind": "extension",
                "id": id,
                "scope": scope,
                "path": path,
                "state": state,
                "diagnostics": diagnostics,
            })
        };
        if let Some(problem) = &read.incompatible {
            let found = json!([{ "level": "error", "code": "incompatible", "message": problem }]);
            return Some(resource("incompatible", found));
        }
        let mut diagnostics: Vec<Value> = read
            .diagnostics
            .iter()
            .filter_map(|one| serde_json::to_value(one).ok())
            .collect();
        if diagnostics.iter().any(|one| one["level"] == "error") {
            return Some(resource("invalid", diagnostics.into()));
        }
        match before {
            Some(before) if before["state"] != "invalid" && before["state"] != "incompatible" => {
                has_diagnostics(before).then(|| before.clone())
            }
            _ => {
                // Valid on disk but not what is loaded: stale until a reload.
                diagnostics.push(json!({
                    "level": "warning",
                    "code": "reload-needed",
                    "message": "The folder on disk is valid now; the diagnostics of the loaded version are out of date. Run `extensions.reload(\"<id>\")` to load it.",
                }));
                let state = before.and_then(|before| before["state"].as_str());
                Some(resource(state.unwrap_or("invalid"), diagnostics.into()))
            }
        }
    }
}

#[async_trait]
impl ResourceProvider for ExtensionResources {
    fn kind(&self) -> &'static str {
        "extension"
    }

    async fn list(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        self.all(context).await
    }

    async fn check(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let root = if context.project_scope {
            let Some(directory) = &context.project_directory else {
                return Ok(Vec::new());
            };
            directory.join(".nerve").join("extensions")
        } else {
            self.home.join("agent").join("extensions")
        };
        let loaded = self.all(context).await?;
        Ok(self
            .catalog
            .on_disk(&root)
            .iter()
            .filter_map(|read| Self::checked(read, context.scope(), &loaded))
            .collect())
    }

    async fn reload(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        self.catalog.reload_all();
        let mut all = self.all(context).await?;
        all.retain(has_diagnostics);
        Ok(all)
    }
}

/// The `mcp.json` of the user and of a project, and each server in it. Files are read on
/// every use, so reload equals check.
pub struct McpServerResources(pub Arc<Hub>);

fn place(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "Settings → MCP servers, User column",
        Scope::Project => "Settings → MCP servers, project column",
    }
}

fn file_problems(scope: &str, source: &ConfigFile) -> Option<Value> {
    if source.problems.is_empty() {
        return None;
    }
    let working = !source.servers.is_empty();
    let diagnostics: Vec<Value> = source
        .problems
        .iter()
        .map(|problem| {
            let message = if working {
                format!("{problem}. This entry is ignored; the other servers work.")
            } else {
                format!("{problem}.")
            };
            json!({ "level": "error", "code": "invalid-value", "message": message })
        })
        .collect();
    Some(json!({
        "kind": "mcp-servers",
        "id": "mcp.json",
        "scope": scope,
        "path": source.path.to_string_lossy(),
        "state": if working { "active" } else { "invalid" },
        "diagnostics": diagnostics,
    }))
}

fn server(entry: &CatalogEntry, path: &Path) -> Value {
    let place = place(entry.scope);
    let mut resource = json!({
        "kind": "mcp-servers",
        "id": entry.server.name,
        "scope": entry.scope.as_str(),
        "path": path.to_string_lossy(),
    });
    let approval = json!({ "kind": "consent", "where": place });
    match entry.review {
        TrustState::NeedsReview => {
            resource["state"] = "needs_review".into();
            resource["approval"] = approval;
            resource["diagnostics"] = json!([needs_review(place)]);
        }
        TrustState::Declined => {
            resource["state"] = "declined".into();
            resource["approval"] = approval;
            resource["diagnostics"] = json!([declined(place)]);
        }
        _ => {
            resource["state"] = "active".into();
            resource["diagnostics"] = json!([]);
        }
    }
    resource
}

impl McpServerResources {
    async fn resources(&self, context: &ResourceContext) -> Vec<Value> {
        let project = context
            .project_scope
            .then(|| {
                Some(Project {
                    id: context.project_id.clone()?,
                    directory: context.project_directory.clone()?,
                })
            })
            .flatten();
        let view = self.0.catalog.load(project.as_ref()).await;
        let source = if context.project_scope {
            view.project.as_ref()
        } else {
            Some(&view.user)
        };
        let Some(source) = source else {
            return Vec::new();
        };
        let scope = context.scope();
        // A project page lists the user's entries under the user scope.
        let entries = view
            .active
            .iter()
            .chain(&view.waiting)
            .filter(|entry| entry.scope.as_str() == scope)
            .map(|entry| server(entry, &source.path));
        file_problems(scope, source)
            .into_iter()
            .chain(entries)
            .collect()
    }

    async fn problems(&self, context: &ResourceContext) -> Vec<Value> {
        let mut all = self.resources(context).await;
        all.retain(|resource| resource["state"] != "active" || has_diagnostics(resource));
        all
    }
}

#[async_trait]
impl ResourceProvider for McpServerResources {
    fn kind(&self) -> &'static str {
        "mcp-servers"
    }

    async fn list(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        Ok(self.resources(context).await)
    }

    async fn check(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        Ok(self.problems(context).await)
    }

    async fn reload(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        Ok(self.problems(context).await)
    }
}
