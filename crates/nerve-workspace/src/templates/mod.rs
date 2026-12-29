//! Prompt templates: text that `/name` inserts in the composer. Each one is a Markdown
//! file named after its command, whose whole content is the text. The project's win over
//! the user's, which win over the built-in ones. A project's file comes from the
//! repository, so it is used only after the user approved its exact content.

mod builtins;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nerve_compat::{text, utf16};
use nerve_config::ConfigError;
use nerve_config::review::{Resolved, ReviewTarget, clamp, line, source_file};
use nerve_config::trust::{TrustStore, bytes_digest};
use nerve_contracts::{
    FileDiagnostic, Layer, PromptTemplate, PromptTemplateDeleteParams, PromptTemplateKey,
    PromptTemplateListResult, PromptTemplateSaveParams, PromptTemplateSource, PromptTemplateState,
    TrustDecision, TrustState, TrustedResourceKind, TrustedResourceStatus,
};
use nerve_storage::files::{WriteOptions, atomic_write};
use serde_json::json;

use crate::ServiceError;
use crate::ports::{Notices, Projects};

const NAME_MAX: usize = 64;
const TEXT_MAX: usize = 100_000;
/// The text shown whole in a review, in UTF-16 units.
const REVIEW_MAX: usize = 300;

pub struct TemplateDependencies {
    /// `<home>/agent/templates`.
    pub user_directory: PathBuf,
    pub projects: Arc<dyn Projects>,
    pub trust: TrustStore,
    pub notices: Arc<dyn Notices>,
}

struct Inner {
    dependencies: TemplateDependencies,
    /// Files are checked and changed one at a time.
    writes: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
pub struct PromptTemplates(Arc<Inner>);

/// The folder of a scope and the project it belongs to.
struct Folder {
    directory: PathBuf,
    project_id: Option<String>,
}

impl Folder {
    fn file(&self, name: &str) -> PathBuf {
        self.directory.join(format!("{name}.md"))
    }
}

fn internal(error: impl std::fmt::Display) -> ServiceError {
    ServiceError::internal(error.to_string())
}

fn invalid(message: impl Into<String>) -> ServiceError {
    ServiceError::new(400, "INVALID_REQUEST", message)
}

fn valid_name(name: &str) -> bool {
    (1..=NAME_MAX).contains(&name.len())
        && name.split('-').all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

fn problem(path: &Path, code: &str, message: &str) -> Option<FileDiagnostic> {
    let path = path.to_string_lossy();
    serde_json::from_value(
        json!({ "level": "error", "code": code, "message": message, "path": path }),
    )
    .ok()
}

/// The text of a template file.
fn parse(bytes: &[u8]) -> Result<String, &'static str> {
    let raw = std::str::from_utf8(bytes).map_err(|_| "The file is not UTF-8 text.")?;
    let raw = raw.replace("\r\n", "\n");
    let text = text::trim(&raw);
    if text.is_empty() {
        return Err("The template is empty.");
    }
    if utf16::len(text) > TEXT_MAX {
        return Err("The template is longer than 100,000 characters.");
    }
    Ok(text.to_owned())
}

/// The bytes of a regular file. A link could lead a repository's template to any file of
/// the user, so it is not followed.
async fn regular_file(path: &Path) -> Result<Option<Vec<u8>>, ServiceError> {
    match tokio::fs::symlink_metadata(path).await {
        Ok(found) if found.is_file() => tokio::fs::read(path).await.map(Some).map_err(internal),
        Ok(_) => Err(invalid(format!("{} is not a file.", path.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(internal(error)),
    }
}

impl PromptTemplates {
    pub fn new(dependencies: TemplateDependencies) -> Self {
        Self(Arc::new(Inner {
            dependencies,
            writes: tokio::sync::Mutex::default(),
        }))
    }

    pub fn user_directory(&self) -> &Path {
        &self.0.dependencies.user_directory
    }

    fn folder(&self, scope: Layer, project_id: Option<&str>) -> Result<Folder, ServiceError> {
        if scope == Layer::User {
            return Ok(Folder {
                directory: self.user_directory().to_owned(),
                project_id: None,
            });
        }
        let id = project_id.ok_or_else(|| invalid("A project template needs a project."))?;
        let project = self.0.dependencies.projects.get(id);
        let project = project.ok_or_else(|| internal(format!("Project not found: {id}")))?;
        Ok(Folder {
            directory: Path::new(&project.directory)
                .join(".nerve")
                .join("templates"),
            project_id: Some(project.id),
        })
    }

    fn state(&self, folder: &Folder, path: &Path, bytes: &[u8]) -> PromptTemplateState {
        let Some(project) = &folder.project_id else {
            return PromptTemplateState::Active;
        };
        let state = self.0.dependencies.trust.state(
            TrustedResourceKind::PromptTemplate,
            Some(project),
            &path.to_string_lossy(),
            &bytes_digest(bytes),
        );
        match state {
            TrustState::Trusted => PromptTemplateState::Active,
            TrustState::Declined => PromptTemplateState::Declined,
            TrustState::NeedsReview => PromptTemplateState::NeedsReview,
        }
    }

    /// Adds the templates of one folder, by name.
    async fn load(&self, folder: &Folder, listed: &mut PromptTemplateListResult) {
        let mut entries = match tokio::fs::read_dir(&folder.directory).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(error) => {
                let found = problem(&folder.directory, "list-failed", &error.to_string());
                listed.diagnostics.extend(found);
                return;
            }
        };
        let mut names = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let file = entry.file_name().to_string_lossy().into_owned();
            if let Some(name) = file.strip_suffix(".md").filter(|_| !file.starts_with('.')) {
                names.push(name.to_owned());
            }
        }
        names.sort();
        for name in names {
            let path = folder.file(&name);
            if !valid_name(&name) {
                let message = "The file name is the command: use lowercase letters, numbers and single hyphens.";
                listed
                    .diagnostics
                    .extend(problem(&path, "invalid-name", message));
                continue;
            }
            let bytes = match regular_file(&path).await {
                Ok(Some(bytes)) => bytes,
                Ok(None) => continue,
                Err(error) => {
                    let found = problem(&path, "read-failed", &error.message);
                    listed.diagnostics.extend(found);
                    continue;
                }
            };
            match parse(&bytes) {
                Ok(text) => listed.templates.push(PromptTemplate {
                    name,
                    text,
                    source: match folder.project_id {
                        Some(_) => PromptTemplateSource::Project,
                        None => PromptTemplateSource::User,
                    },
                    state: self.state(folder, &path, &bytes),
                    overridden: false,
                }),
                Err(message) => {
                    let found = problem(&path, "invalid-template", message);
                    listed.diagnostics.extend(found);
                }
            }
        }
    }

    pub async fn list(
        &self,
        project_id: Option<&str>,
    ) -> Result<PromptTemplateListResult, ServiceError> {
        let mut listed = PromptTemplateListResult::default();
        if project_id.is_some() {
            let folder = self.folder(Layer::Project, project_id)?;
            self.load(&folder, &mut listed).await;
        }
        self.load(&self.folder(Layer::User, None)?, &mut listed)
            .await;
        listed
            .templates
            .extend(builtins::BUILTINS.map(|(name, text)| PromptTemplate {
                name: name.to_owned(),
                text: text.to_owned(),
                source: PromptTemplateSource::Builtin,
                state: PromptTemplateState::Active,
                overridden: false,
            }));
        // They are in order of precedence. One that waits for a review replaces nothing.
        let mut used = std::collections::HashSet::new();
        for template in &mut listed.templates {
            template.overridden = used.contains(&template.name);
            if template.state == PromptTemplateState::Active {
                used.insert(template.name.clone());
            }
        }
        Ok(listed)
    }

    fn changed(&self, folder: &Folder) {
        let data = match &folder.project_id {
            Some(id) => json!({ "projectId": id }),
            None => json!({}),
        };
        let notices = &self.0.dependencies.notices;
        notices.publish("promptTemplates.changed", data);
    }

    /// Removes a file and what was decided about it.
    async fn remove(&self, folder: &Folder, name: &str) -> Result<(), ServiceError> {
        let path = folder.file(name);
        match tokio::fs::remove_file(&path).await {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(internal(error));
            }
            _ => {}
        }
        if let Some(project) = &folder.project_id {
            self.0
                .dependencies
                .trust
                .revoke(
                    TrustedResourceKind::PromptTemplate,
                    Some(project.clone()),
                    vec![path.to_string_lossy().into_owned()],
                )
                .await
                .map_err(internal)?;
        }
        Ok(())
    }

    /// Creates a template, or changes, renames or moves `original`. The user wrote or read
    /// the text in the dialog, so a project template saved here is approved.
    pub async fn save(&self, request: PromptTemplateSaveParams) -> Result<(), ServiceError> {
        let project_id = request.project_id.as_deref();
        if !valid_name(&request.name) {
            return Err(invalid("The command is not valid."));
        }
        let text = format!("{}\n", text::trim(&request.text));
        parse(text.as_bytes()).map_err(invalid)?;
        let folder = self.folder(request.scope, project_id)?;
        let same = |old: &PromptTemplateKey| old.scope == request.scope && old.name == request.name;
        let in_place = request.original.as_ref().is_some_and(same);
        let original = match request.original.filter(|_| !in_place) {
            Some(old) if valid_name(&old.name) => {
                Some((self.folder(old.scope, project_id)?, old.name))
            }
            Some(_) => return Err(invalid("The template being edited is not valid.")),
            None => None,
        };
        let _turn = self.0.writes.lock().await;
        let path = folder.file(&request.name);
        let exists = regular_file(&path).await?.is_some();
        if exists && !in_place {
            return Err(ServiceError::new(
                409,
                "CONFLICT",
                format!("/{} already exists", request.name),
            ));
        }
        let options = match folder.project_id {
            Some(_) => WriteOptions::default(),
            None => WriteOptions::private(),
        };
        let digest = bytes_digest(text.as_bytes());
        atomic_write(&path, text.into_bytes(), options)
            .await
            .map_err(internal)?;
        if let Some(project) = folder
            .project_id
            .clone()
            .filter(|_| request.unreviewed != Some(true))
        {
            let decision = TrustDecision {
                kind: TrustedResourceKind::PromptTemplate,
                project_id: Some(project),
                resource_key: path.to_string_lossy().into_owned(),
                name: Some(request.name),
                content_digest: digest,
                status: TrustedResourceStatus::Trusted,
                grants: None,
            };
            let trust = &self.0.dependencies.trust;
            trust.decide(decision, None).await.map_err(internal)?;
        }
        if let Some((old, name)) = original {
            self.remove(&old, &name).await?;
            if old.project_id != folder.project_id {
                self.changed(&old);
            }
        }
        self.changed(&folder);
        Ok(())
    }

    pub async fn delete(&self, request: PromptTemplateDeleteParams) -> Result<(), ServiceError> {
        if !valid_name(&request.name) {
            return Err(invalid("The command is not valid."));
        }
        let folder = self.folder(request.scope, request.project_id.as_deref())?;
        let _turn = self.0.writes.lock().await;
        self.remove(&folder, &request.name).await?;
        self.changed(&folder);
        Ok(())
    }

    /// What the review of a project's template shows.
    pub async fn review(&self, target: &ReviewTarget) -> Result<Resolved, ConfigError> {
        let missing = || {
            ConfigError::msg(format!(
                "There is no prompt template \"{}\" in this project to review.",
                target.id
            ))
        };
        let project = target.project_id.as_deref().ok_or_else(missing)?;
        let folder = self
            .folder(Layer::Project, Some(project))
            .map_err(|error| ConfigError::msg(error.message))?;
        if !valid_name(&target.id) {
            return Err(missing());
        }
        let path = folder.file(&target.id);
        let bytes = regular_file(&path)
            .await
            .map_err(|error| ConfigError::msg(error.message))?
            .ok_or_else(missing)?;
        let text = parse(&bytes).map_err(ConfigError::msg)?;
        let shown = text.split_whitespace().collect::<Vec<_>>().join(" ");
        Ok(Resolved::new(
            format!("/{}", target.id),
            vec![line(
                format!("Inserts in your prompt: {}", clamp(&shown, REVIEW_MAX)),
                false,
                Some("Inserts text in your prompt"),
            )],
            vec![source_file(&path, None, false).await],
            bytes_digest(&bytes),
            TrustedResourceKind::PromptTemplate,
            path.to_string_lossy(),
        ))
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
