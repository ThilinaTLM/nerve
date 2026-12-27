//! The server names each project's conversations can switch, and the review of one entry:
//! `nerve-config`'s [`McpNames`].

use super::catalog::{Catalog, CatalogEntry, Project};
use super::config::{Scope, grant_snapshot, review_notes, sends_sentences};
use async_trait::async_trait;
use nerve_config::ports::{McpNames, McpReview, PortError, PortResult, ProjectLookup, ProjectRef};
use nerve_contracts::McpGrantSnapshot;
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

pub struct ServerNames {
    catalog: Catalog,
    projects: Arc<dyn ProjectLookup>,
    names: Mutex<HashMap<String, Vec<String>>>,
    generation: AtomicU64,
}

impl ServerNames {
    pub fn new(catalog: Catalog, projects: Arc<dyn ProjectLookup>) -> Self {
        Self {
            catalog,
            projects,
            names: Mutex::default(),
            generation: AtomicU64::new(0),
        }
    }

    fn project(&self, id: &str) -> PortResult<Project> {
        let found = self
            .projects
            .project(id)
            .ok_or_else(|| PortError(format!("Project not found: {id}")))?;
        Ok(Project {
            id: found.id,
            directory: found.directory.into(),
        })
    }

    /// The project's own entry of a name, else the user's.
    async fn find(&self, project_id: Option<&str>, name: &str) -> PortResult<Option<CatalogEntry>> {
        let project = project_id.map(|id| self.project(id)).transpose()?;
        let view = self.catalog.load(project.as_ref()).await;
        let own = view
            .project
            .iter()
            .flat_map(|f| &f.servers)
            .find(|s| s.name == name);
        if let Some(own) = own {
            return Ok(Some(self.catalog.entry(Scope::Project, project_id, own)));
        }
        let user = view.user.servers.iter().find(|s| s.name == name);
        Ok(user.map(|s| self.catalog.entry(Scope::User, None, s)))
    }

    async fn reviewed(
        &self,
        project_id: Option<&str>,
        name: &str,
    ) -> PortResult<Option<(CatalogEntry, McpGrantSnapshot)>> {
        Ok(self.find(project_id, name).await?.map(|entry| {
            let grants = grant_snapshot(&entry.server);
            (entry, grants)
        }))
    }
}

#[async_trait]
impl McpNames for ServerNames {
    async fn refresh(&self, project: &ProjectRef) -> PortResult<()> {
        let view = self
            .catalog
            .load(Some(&Project {
                id: project.id.clone(),
                directory: project.directory.clone().into(),
            }))
            .await;
        let mut names: Vec<String> = Vec::new();
        for server in view
            .user
            .servers
            .iter()
            .chain(view.project.iter().flat_map(|f| &f.servers))
        {
            if !names.contains(&server.name) {
                names.push(server.name.clone());
            }
        }
        let mut known = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        if known.get(&project.id) != Some(&names) {
            known.insert(project.id.clone(), names);
            self.generation.fetch_add(1, Ordering::Release);
        }
        Ok(())
    }

    fn names(&self, project_id: &str) -> Vec<String> {
        let known = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        known.get(project_id).cloned().unwrap_or_default()
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    async fn review(&self, project_id: Option<&str>, name: &str) -> PortResult<Option<McpReview>> {
        let Some((entry, grants)) = self.reviewed(project_id, name).await? else {
            return Ok(None);
        };
        Ok(Some(McpReview {
            review: json!({
                "name": entry.server.name,
                "scope": entry.scope.as_str(),
                "status": entry.review,
                "digest": entry.digest,
                "sends": sends_sentences(&grants),
                "notes": review_notes(&grants),
                "grants": grants,
            }),
        }))
    }

    async fn check_decision(
        &self,
        project_id: Option<&str>,
        resource_key: &str,
        content_digest: &str,
    ) -> PortResult<McpGrantSnapshot> {
        let scope = if project_id.is_some() {
            Scope::Project
        } else {
            Scope::User
        };
        let found = self.reviewed(project_id, resource_key).await?;
        let Some((entry, grants)) = found.filter(|(entry, _)| entry.scope == scope) else {
            return Err(PortError(format!(
                r#"There is no MCP server "{resource_key}" to decide on."#
            )));
        };
        if entry.digest != content_digest {
            return Err(PortError(format!(
                r#"MCP server "{resource_key}" changed since it was reviewed. Review it again."#
            )));
        }
        Ok(grants)
    }
}
