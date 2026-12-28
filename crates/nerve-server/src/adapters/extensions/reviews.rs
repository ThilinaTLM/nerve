//! The configuration reviews of installed extensions and MCP entries: what the user is shown
//! and how the decision is stored. Port of the `extension` and `mcp-servers` parts of
//! `configuration-review.ts` and its summarizers.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::ConfigError;
use nerve_config::ports::{ExtensionCatalog, ExtensionRef, ProjectLookup};
use nerve_config::review::{
    Line, Resolved, ReviewSource, ReviewTarget, SourceFile, code, line, source_file,
};
use nerve_config::trust::{TrustStore, to_trusted_digest};
use nerve_contracts::{TrustState, TrustedResourceKind};
use nerve_extensions::catalog::Catalog;
use nerve_extensions::mcp::config;
use nerve_extensions::mcp::service::Service;
use nerve_extensions::personal;
use serde_json::{Value, json};

use crate::adapters::facts::Facts;

type Result<T> = std::result::Result<T, ConfigError>;

const DIST_FILES: usize = 200;

fn directory_of(facts: &Facts, target: &ReviewTarget) -> Result<Option<PathBuf>> {
    let Some(id) = &target.project_id else {
        return Ok(None);
    };
    let project = facts
        .project(id)
        .ok_or_else(|| ConfigError::msg("Project not found"))?;
    Ok(Some(PathBuf::from(project.directory)))
}

fn missing(label: &str, target: &ReviewTarget) -> ConfigError {
    let place = if target.project_id.is_some() {
        "this project"
    } else {
        "your settings"
    };
    ConfigError::msg(format!(
        "There is no {} \"{}\" in {place} to review.",
        label.to_lowercase(),
        target.id
    ))
}

fn unreadable(what: &str, reason: &str) -> ConfigError {
    ConfigError::msg(format!(
        "{what} has problems and cannot be reviewed until they are fixed: {reason}"
    ))
}

#[expect(clippy::too_many_arguments, reason = "one decision, all its facts")]
async fn decision(
    trust: &TrustStore,
    kind: TrustedResourceKind,
    target: &ReviewTarget,
    key: &str,
    name: &str,
    digest: &str,
    trusted: bool,
    grants: Option<Value>,
) -> Result<()> {
    let mut decision = json!({
        "kind": kind,
        "projectId": target.project_id,
        "resourceKey": key,
        "name": name,
        "contentDigest": to_trusted_digest(digest),
        "status": if trusted { "trusted" } else { "rejected" },
    });
    if let Some(grants) = grants {
        decision["grants"] = grants;
    }
    let decision =
        serde_json::from_value(decision).map_err(|error| ConfigError::msg(error.to_string()))?;
    trust.decide(decision, None).await.map(drop)
}

/// The files of an extension's `dist/`: what the user's consent covers.
async fn dist_files(folder: &Path) -> Vec<SourceFile> {
    let mut found = Vec::new();
    let mut pending = vec![folder.join("dist")];
    // Depth first, names in order.
    while let Some(path) = pending.pop() {
        if found.len() >= DIST_FILES {
            break;
        }
        let Ok(info) = tokio::fs::symlink_metadata(&path).await else {
            continue;
        };
        if info.is_file() {
            let script = path
                .extension()
                .is_some_and(|e| e == "js" || e == "mjs" || e == "cjs");
            found.push(source_file(&path, Some(folder), script).await);
        } else if info.is_dir() {
            let mut children = Vec::new();
            if let Ok(mut entries) = tokio::fs::read_dir(&path).await {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    children.push(entry.path());
                }
            }
            children.sort();
            pending.extend(children.into_iter().rev());
        }
    }
    found
}

/// Every file of a personal extension, `index.ts` first.
async fn personal_files(folder: &Path) -> Vec<SourceFile> {
    let files = personal::files(folder).unwrap_or_default();
    let mut paths: Vec<&String> = files.keys().collect();
    paths.sort_by_key(|path| *path != personal::ENTRY);
    let mut found = Vec::new();
    for path in paths {
        let script = path.ends_with(".ts") || path.ends_with(".js");
        found.push(source_file(&folder.join(path), Some(folder), script).await);
    }
    found
}

pub struct ExtensionReview {
    pub catalog: Arc<Catalog>,
    pub facts: Arc<Facts>,
    pub trust: TrustStore,
}

fn extension_lines(consent: &Value) -> Vec<Line> {
    consent["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| {
            let short = match item["kind"].as_str() {
                Some("network") => Some("Reaches the network"),
                Some("account") => Some("Uses your accounts"),
                Some("model") => Some("Uses your models"),
                Some("frame") => Some("Shows web content"),
                Some("tools") => Some("Adds agent tools"),
                Some("namespace") => Some("Adds commands for agents"),
                Some("ui") => Some("Changes the workbench"),
                Some("code") => Some("Its code changed"),
                _ => None,
            };
            let text = item["text"].as_str().unwrap_or_default();
            line(text.to_owned(), item["broad"] == true, short)
        })
        .collect()
}

#[async_trait]
impl ReviewSource for ExtensionReview {
    fn kind(&self) -> &'static str {
        "extension"
    }

    fn label(&self) -> &'static str {
        "Extension"
    }

    async fn resolve(&self, target: &ReviewTarget) -> Result<Resolved> {
        let directory = directory_of(&self.facts, target)?;
        let scope = if directory.is_some() {
            "project"
        } else {
            "user"
        };
        let entries = self
            .catalog
            .entries(directory.as_deref())
            .await
            .map_err(|error| ConfigError::msg(error.0))?;
        let entry = entries
            .iter()
            .filter_map(|entry| serde_json::to_value(entry).ok())
            .find(|entry| entry["id"] == target.id.as_str() && entry["source"] == scope);
        let entry = entry.filter(|entry| entry["path"].as_str().is_some_and(|p| !p.is_empty()));
        let entry = entry.ok_or_else(|| missing(self.label(), target))?;
        let what = format!("The extension {}", target.id);
        if entry["state"] == "invalid" || entry["state"] == "incompatible" {
            let reasons: Vec<&str> = entry["diagnostics"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| item["message"].as_str())
                .collect();
            let reasons = reasons.join("; ");
            let reasons = if reasons.is_empty() {
                "it is not valid"
            } else {
                &reasons
            };
            return Err(unreadable(&what, reasons));
        }
        let folder = PathBuf::from(entry["path"].as_str().unwrap_or_default());
        let pending = entry["state"] == "pending_consent";
        let project_id = target.project_id.as_deref();
        let (manifest, hash, consent) = self
            .catalog
            .consent_of(&folder, project_id, pending)
            .ok_or_else(|| unreadable(&what, "its manifest is not valid"))?;
        let key = folder.to_string_lossy().into_owned();
        let row = self
            .trust
            .find(TrustedResourceKind::Extension, project_id, &key)?;
        let changed = row.is_some_and(|row| row.content_digest != to_trusted_digest(&hash));
        let sources = if personal::is_personal(&folder) {
            personal_files(&folder).await
        } else {
            dist_files(&folder).await
        };
        let name = manifest["name"].as_str().unwrap_or(&target.id).to_owned();
        let mut resolved = Resolved::new(
            name,
            extension_lines(&consent),
            sources,
            hash,
            TrustedResourceKind::Extension,
            key,
        );
        resolved.state = Some(if pending {
            serde_json::from_value(entry["trustState"].clone()).unwrap_or(TrustState::NeedsReview)
        } else {
            TrustState::Trusted
        });
        resolved.changed_since_decision = Some(changed);
        // An update lists only what is new, so all of it is.
        let update =
            consent["update"].as_bool().unwrap_or_default() || consent["update"].is_object();
        resolved.approved = update.then(Vec::new);
        Ok(resolved)
    }

    async fn decide(
        &self,
        target: &ReviewTarget,
        resolved: &Resolved,
        trusted: bool,
    ) -> Result<bool> {
        let directory = directory_of(&self.facts, target)?;
        if trusted {
            let outcome = self
                .catalog
                .grant_consent(
                    ExtensionRef {
                        id: &target.id,
                        project_dir: directory.as_deref(),
                    },
                    &resolved.digest,
                )
                .await
                .map_err(|error| ConfigError::msg(error.0))?;
            if outcome != "granted" {
                return Err(ConfigError::msg(format!(
                    "{} changed since you reviewed it. Review it again.",
                    resolved.name
                )));
            }
        } else {
            decision(
                &self.trust,
                TrustedResourceKind::Extension,
                target,
                &resolved.resource_key,
                &resolved.name,
                &resolved.digest,
                false,
                None,
            )
            .await?;
            self.catalog
                .reload(Some(&target.id))
                .await
                .map_err(|error| ConfigError::msg(error.0))?;
        }
        Ok(true)
    }
}

pub struct McpServerReview {
    pub service: Arc<Service>,
    pub facts: Arc<Facts>,
    pub trust: TrustStore,
}

fn mcp_lines(grants: &nerve_contracts::McpGrantSnapshot) -> Vec<Line> {
    let value = serde_json::to_value(grants).unwrap_or_default();
    let mut lines = Vec::new();
    let text = |key: &str| value[key].as_str();
    if value["transport"] == "stdio" {
        let args = value["args"].as_array().into_iter().flatten();
        let command: Vec<&str> = text("command")
            .into_iter()
            .chain(args.filter_map(Value::as_str))
            .collect();
        let text = format!("Runs {} on this computer", code(&command.join(" ")));
        lines.push(line(text, false, Some("Runs a program")));
    } else if let Some(url) = text("url").filter(|url| !url.is_empty()) {
        let text = format!("Connects to {}", code(url));
        lines.push(line(text, false, Some("Connects to a server")));
    }
    if value["inheritsEnvironment"] == true {
        let text = "Starts with all of Nerve's environment variables".to_owned();
        lines.push(line(text, true, Some("Gets all your variables")));
    }
    let without_period = |text: &str| text.strip_suffix('.').unwrap_or(text).to_owned();
    for note in config::review_notes(grants) {
        // The whole-environment note is the line above.
        if !note.starts_with("Starts ") {
            lines.push(line(without_period(&note), true, Some("Changes what runs")));
        }
    }
    for sentence in config::sends_sentences(grants) {
        lines.push(line(
            without_period(&sentence),
            false,
            Some("Sends a value out"),
        ));
    }
    lines
}

#[async_trait]
impl ReviewSource for McpServerReview {
    fn kind(&self) -> &'static str {
        "mcp-servers"
    }

    fn label(&self) -> &'static str {
        "MCP server"
    }

    async fn resolve(&self, target: &ReviewTarget) -> Result<Resolved> {
        let directory = directory_of(&self.facts, target)?;
        let project_id = target.project_id.as_deref();
        let review = self
            .service
            .review(project_id, &target.id)
            .await
            .map_err(ConfigError::msg)?;
        // A project page also shows the user's servers; those are reviewed at user scope.
        let scope = if project_id.is_some() {
            "project"
        } else {
            "user"
        };
        if review["scope"] != scope {
            return Err(missing(self.label(), target));
        }
        let invalid = |error: serde_json::Error| ConfigError::msg(error.to_string());
        let grants = serde_json::from_value(review["grants"].clone()).map_err(invalid)?;
        let previous = self
            .trust
            .find(TrustedResourceKind::McpServer, project_id, &target.id)?
            .and_then(|row| serde_json::to_value(row.grants).ok())
            .and_then(|grants| serde_json::from_value(grants).ok());
        let path = match &directory {
            Some(directory) => config::project_path(directory),
            None => config::user_path(&self.service.home),
        };
        let file = source_file(&path, None, false).await;
        let mut resolved = Resolved::new(
            review["name"].as_str().unwrap_or(&target.id),
            mcp_lines(&grants),
            vec![file],
            review["digest"].as_str().unwrap_or_default().to_owned(),
            TrustedResourceKind::McpServer,
            target.id.clone(),
        );
        resolved.state = serde_json::from_value(review["status"].clone()).ok();
        resolved.approved = previous.map(|previous| {
            let lines = mcp_lines(&previous);
            lines.into_iter().map(|line| line.text).collect()
        });
        Ok(resolved)
    }

    async fn decide(
        &self,
        target: &ReviewTarget,
        resolved: &Resolved,
        trusted: bool,
    ) -> Result<bool> {
        let review = self
            .service
            .review(target.project_id.as_deref(), &target.id)
            .await
            .map_err(ConfigError::msg)?;
        if review["digest"] != resolved.digest.as_str() {
            return Err(ConfigError::msg(format!(
                "MCP server \"{}\" changed since it was reviewed. Review it again.",
                target.id
            )));
        }
        decision(
            &self.trust,
            TrustedResourceKind::McpServer,
            target,
            &target.id,
            &target.id,
            &resolved.digest,
            trusted,
            Some(review["grants"].clone()),
        )
        .await?;
        self.service.changed(target.project_id.as_deref()).await;
        Ok(true)
    }
}
