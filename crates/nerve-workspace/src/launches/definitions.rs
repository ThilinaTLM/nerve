//! The launch definitions of a project, one versioned file in the repository. Every
//! write names the revision it was made against.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_compat::{json, text};
use nerve_contracts::{
    CreateLaunchDefinitionRequest, LaunchCatalogEntryRef, LaunchDefinition,
    LaunchDefinitionCatalog, LaunchDefinitionFile, LaunchFolder, PersistedLaunchDefinition,
    UpdateLaunchDefinitionRequest,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::logs::now_iso;
use super::{LaunchInput, LaunchOutcome, Launches, resolve_launch_working_directory};
use crate::ServiceError;
use crate::ports::{Notices, Projects};

/// `<project>/.nerve/`, relative.
pub const DEFINITIONS_PATH: &str = "launches/definitions.json";
pub const DEFINITIONS_LEGACY_PATH: &str = "tasks/definitions.json";
pub const DEFINITIONS_VERSION: u64 = 2;

/// Why a definitions file cannot be used; it then reads as an empty catalog.
#[derive(Clone, Debug, PartialEq)]
pub struct FileProblem {
    pub path: String,
    pub reason: String,
}

pub type FileChange =
    Box<dyn FnOnce(&mut LaunchDefinitionFile) -> Result<bool, ServiceError> + Send>;

/// The project configuration service (`nerve-config`), for the definitions file.
#[async_trait]
pub trait DefinitionFiles: Send + Sync {
    async fn load(&self, project_id: &str) -> Result<LaunchDefinitionFile, ServiceError>;

    /// Runs `change` on the current file under its lock and writes it when `change`
    /// returns true. A held lock is `PROJECT_CONFIGURATION_BUSY`.
    async fn transact(&self, project_id: &str, change: FileChange) -> Result<(), ServiceError>;

    async fn problem(&self, project_id: &str) -> Result<Option<FileProblem>, ServiceError>;
}

/// Version 1 had neither folders nor order.
pub fn migrate_v1(mut value: Value) -> Result<Value, ServiceError> {
    let invalid = || ServiceError::internal("Invalid version 1 launch definitions");
    if value.get("version").is_some_and(|version| *version != 1) {
        return Err(invalid());
    }
    let definitions = value
        .get_mut("definitions")
        .and_then(Value::as_array_mut)
        .map(std::mem::take)
        .ok_or_else(invalid)?;
    let definitions = definitions
        .into_iter()
        .enumerate()
        .map(|(order, mut definition)| {
            let fields = definition.as_object_mut().ok_or_else(invalid)?;
            fields.insert("scope".to_owned(), json!({ "kind": "project" }));
            fields.entry("runPolicy").or_insert_with(|| json!("single"));
            fields.insert("parentFolderId".to_owned(), Value::Null);
            fields.insert("order".to_owned(), json!(order));
            Ok(definition)
        })
        .collect::<Result<Vec<_>, ServiceError>>()?;
    Ok(json!({ "version": 2, "folders": [], "definitions": definitions }))
}

pub fn empty_file() -> LaunchDefinitionFile {
    LaunchDefinitionFile {
        version: Default::default(),
        folders: Vec::new(),
        definitions: Vec::new(),
    }
}

/// SHA-256 of the canonical JSON with entries sorted by id.
pub fn catalog_revision(file: &LaunchDefinitionFile) -> Result<String, ServiceError> {
    let mut file = file.clone();
    file.folders
        .sort_by(|a, b| a.id.encode_utf16().cmp(b.id.encode_utf16()));
    file.definitions
        .sort_by(|a, b| a.id.encode_utf16().cmp(b.id.encode_utf16()));
    let value =
        serde_json::to_value(&file).map_err(|error| ServiceError::internal(error.to_string()))?;
    let digest = Sha256::digest(json::canonical_by_code_units(&value).as_bytes());
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The fields of a definition a user edits.
struct Fields {
    label: Option<String>,
    command: String,
    cwd: Option<String>,
    port: Option<u64>,
    run_policy: &'static str,
}

fn convert<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, ServiceError> {
    serde_json::from_value(value).map_err(|error| ServiceError::internal(error.to_string()))
}

fn scoped(
    definition: &PersistedLaunchDefinition,
    project_id: &str,
) -> Result<LaunchDefinition, ServiceError> {
    let mut value = serde_json::to_value(definition)
        .map_err(|error| ServiceError::internal(error.to_string()))?;
    value["scope"] = json!({ "kind": "project", "projectId": project_id });
    convert(value)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    folder: bool,
    id: String,
}

impl From<&LaunchCatalogEntryRef> for Key {
    fn from(entry: &LaunchCatalogEntryRef) -> Self {
        match entry {
            LaunchCatalogEntryRef::Folder { id } => Self {
                folder: true,
                id: id.clone(),
            },
            LaunchCatalogEntryRef::Definition { id } => Self {
                folder: false,
                id: id.clone(),
            },
        }
    }
}

/// Folders first, then definitions, as the file lists them.
fn entries(file: &LaunchDefinitionFile) -> Vec<(Key, Option<String>, u64)> {
    let folders = file.folders.iter().map(|folder| {
        let key = Key {
            folder: true,
            id: folder.id.clone(),
        };
        (key, folder.parent_folder_id.clone(), folder.order)
    });
    let definitions = file.definitions.iter().map(|definition| {
        let key = Key {
            folder: false,
            id: definition.id.clone(),
        };
        (key, definition.parent_folder_id.clone(), definition.order)
    });
    folders.chain(definitions).collect()
}

fn set_place(file: &mut LaunchDefinitionFile, key: &Key, parent: Option<&str>, order: u64) {
    if key.folder {
        if let Some(folder) = file.folders.iter_mut().find(|folder| folder.id == key.id) {
            folder.parent_folder_id = parent.map(str::to_owned);
            folder.order = order;
        }
    } else if let Some(definition) = file
        .definitions
        .iter_mut()
        .find(|definition| definition.id == key.id)
    {
        definition.parent_folder_id = parent.map(str::to_owned);
        definition.order = order;
    }
}

/// The keys under `parent`, in order, without `except`.
fn siblings(file: &LaunchDefinitionFile, parent: Option<&str>, except: Option<&Key>) -> Vec<Key> {
    let mut found: Vec<_> = entries(file)
        .into_iter()
        .filter(|(key, at, _)| at.as_deref() == parent && Some(key) != except)
        .collect();
    found.sort_by_key(|(.., order)| *order);
    found.into_iter().map(|(key, ..)| key).collect()
}

fn number(file: &mut LaunchDefinitionFile, parent: Option<&str>, keys: &[Key]) {
    for (order, key) in keys.iter().enumerate() {
        set_place(file, key, parent, order as u64);
    }
}

fn entry_not_found() -> ServiceError {
    ServiceError::new(
        404,
        "LAUNCH_CATALOG_ENTRY_NOT_FOUND",
        "Launch catalog entry not found.",
    )
}

/// The parent of an existing entry.
fn parent_of(file: &LaunchDefinitionFile, key: &Key) -> Result<Option<String>, ServiceError> {
    entries(file)
        .into_iter()
        .find(|(other, ..)| other == key)
        .map(|(_, parent, _)| parent)
        .ok_or_else(entry_not_found)
}

fn assert_folder_name(
    file: &LaunchDefinitionFile,
    id: &str,
    label: &str,
    parent: Option<&str>,
) -> Result<(), ServiceError> {
    let name = |label: &str| text::to_lower_case(text::trim(label));
    if text::trim(label).is_empty() {
        return Err(ServiceError::new(
            400,
            "LAUNCH_FOLDER_INVALID_NAME",
            "Folder name must be nonblank.",
        ));
    }
    if file.folders.iter().any(|folder| {
        folder.id != id
            && folder.parent_folder_id.as_deref() == parent
            && name(&folder.label) == name(label)
    }) {
        return Err(ServiceError::new(
            409,
            "LAUNCH_FOLDER_NAME_CONFLICT",
            "A folder with this name already exists at the destination.",
        ));
    }
    Ok(())
}

/// Moves an entry under `parent`, before an anchor or last, and renumbers.
fn place(
    file: &mut LaunchDefinitionFile,
    key: &Key,
    parent: Option<&str>,
    before: Option<&LaunchCatalogEntryRef>,
) -> Result<(), ServiceError> {
    let old_parent = parent_of(file, key)?;
    if key.folder {
        let label = file
            .folders
            .iter()
            .find(|folder| folder.id == key.id)
            .map(|folder| folder.label.clone())
            .unwrap_or_default();
        assert_folder_name(file, &key.id, &label, parent)?;
    }
    let folder = |id: &str| file.folders.iter().find(|folder| folder.id == id);
    if parent.is_some_and(|parent| folder(parent).is_none()) {
        return Err(ServiceError::new(
            404,
            "LAUNCH_FOLDER_NOT_FOUND",
            "Destination folder not found.",
        ));
    }
    if key.folder {
        let mut ancestor = parent;
        // Bounded: a file edited by hand may already hold a cycle.
        for _ in 0..=file.folders.len() {
            let Some(id) = ancestor else { break };
            if id == key.id {
                return Err(ServiceError::new(
                    400,
                    "LAUNCH_CATALOG_INVALID_MOVE",
                    "Cannot move a folder into itself or a descendant (folder cycle).",
                ));
            }
            ancestor = folder(id).and_then(|folder| folder.parent_folder_id.as_deref());
        }
    }
    let anchor = before.map(Key::from);
    if let Some(anchor) = &anchor {
        let anchor_parent = parent_of(file, anchor)?;
        if anchor.id == key.id || anchor_parent.as_deref() != parent {
            return Err(ServiceError::new(
                400,
                "LAUNCH_CATALOG_INVALID_ANCHOR",
                "Invalid insertion anchor.",
            ));
        }
    }
    let mut ordered = siblings(file, parent, Some(key));
    let at = anchor
        .and_then(|anchor| ordered.iter().position(|other| *other == anchor))
        .unwrap_or(ordered.len());
    ordered.insert(at, key.clone());
    number(file, parent, &ordered);
    if old_parent.as_deref() != parent {
        let left = siblings(file, old_parent.as_deref(), None);
        number(file, old_parent.as_deref(), &left);
    }
    Ok(())
}

fn folder_not_found() -> ServiceError {
    ServiceError::new(404, "LAUNCH_FOLDER_NOT_FOUND", "Folder not found.")
}

fn new_id(prefix: &str) -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    nerve_contracts::ids::create(prefix, millis, uuid::Uuid::new_v4().into_bytes())
}

#[derive(Clone)]
pub struct LaunchDefinitions {
    files: Arc<dyn DefinitionFiles>,
    projects: Arc<dyn Projects>,
    notices: Arc<dyn Notices>,
}

impl LaunchDefinitions {
    pub fn new(
        files: Arc<dyn DefinitionFiles>,
        projects: Arc<dyn Projects>,
        notices: Arc<dyn Notices>,
    ) -> Self {
        Self {
            files,
            projects,
            notices,
        }
    }

    fn directory(&self, project_id: &str) -> Result<String, ServiceError> {
        self.projects
            .get(project_id)
            .map(|project| project.directory)
            .ok_or_else(|| ServiceError::new(404, "PROJECT_NOT_FOUND", "Project not found."))
    }

    pub async fn catalog(&self, project_id: &str) -> Result<LaunchDefinitionCatalog, ServiceError> {
        self.directory(project_id)?;
        let file = self.files.load(project_id).await?;
        Ok(LaunchDefinitionCatalog {
            project_id: project_id.to_owned(),
            revision: catalog_revision(&file)?,
            definitions: file
                .definitions
                .iter()
                .map(|definition| scoped(definition, project_id))
                .collect::<Result<_, _>>()?,
            folders: file.folders,
        })
    }

    pub async fn problem(&self, project_id: &str) -> Result<Option<FileProblem>, ServiceError> {
        self.directory(project_id)?;
        self.files.problem(project_id).await
    }

    pub async fn get(
        &self,
        project_id: &str,
        definition_id: &str,
    ) -> Result<LaunchDefinition, ServiceError> {
        let catalog = self.catalog(project_id).await?;
        catalog
            .definitions
            .into_iter()
            .find(|definition| definition.id == definition_id)
            .ok_or_else(|| {
                ServiceError::new(
                    404,
                    "TASK_DEFINITION_NOT_FOUND",
                    "Launch definition not found.",
                )
            })
    }

    /// Applies `action` to the file the caller saw, and tells clients when it changed.
    async fn mutate<T: Send + 'static>(
        &self,
        project_id: &str,
        expected_revision: &str,
        action: impl FnOnce(&mut LaunchDefinitionFile) -> Result<T, ServiceError> + Send + 'static,
    ) -> Result<(T, String), ServiceError> {
        self.directory(project_id)?;
        let expected = expected_revision.to_owned();
        let (report, committed) = tokio::sync::oneshot::channel();
        let change: FileChange = Box::new(move |file| {
            let previous = catalog_revision(file)?;
            if expected != previous {
                return Err(ServiceError::new(
                    409,
                    "LAUNCH_CATALOG_CONFLICT",
                    "Launch catalog changed; refresh before retrying.",
                ));
            }
            let result = action(file)?;
            let revision = catalog_revision(file)?;
            let changed = revision != previous;
            let _ = report.send((result, revision, changed));
            Ok(changed)
        });
        self.files
            .transact(project_id, change)
            .await
            .map_err(|error| {
                if error.code == "PROJECT_CONFIGURATION_BUSY" {
                    ServiceError::new(409, "LAUNCH_CATALOG_BUSY", error.message)
                        .with_details(json!({ "retryable": true }))
                } else {
                    error
                }
            })?;
        let (result, revision, changed) = committed
            .await
            .map_err(|_| ServiceError::internal("The launch catalog was not written"))?;
        if changed {
            self.notices.publish(
                "launchCatalog.changed",
                json!({ "projectId": project_id, "revision": revision }),
            );
        }
        Ok((result, revision))
    }

    pub async fn create(
        &self,
        project_id: &str,
        request: CreateLaunchDefinitionRequest,
        expected_revision: &str,
    ) -> Result<(LaunchDefinition, String), ServiceError> {
        let project = project_id.to_owned();
        self.mutate(project_id, expected_revision, move |file| {
            let now = now_iso();
            let id = new_id("launchdef");
            let fields = Fields {
                label: request.label,
                command: request.command,
                cwd: request.cwd,
                port: request.port,
                run_policy: request.run_policy.as_str(),
            };
            let mut value = json!({
                "id": id,
                "scope": { "kind": "project" },
                "createdAt": now,
                "updatedAt": now,
                "parentFolderId": null,
                "order": 0,
                "command": fields.command,
                "runPolicy": fields.run_policy,
            });
            if let Some(label) = fields.label {
                value["label"] = json!(label);
            }
            if let Some(cwd) = fields.cwd {
                value["cwd"] = json!(cwd);
            }
            if let Some(port) = fields.port {
                value["port"] = json!(port);
            }
            file.definitions.push(convert(value)?);
            let key = Key {
                folder: false,
                id: id.clone(),
            };
            place(
                file,
                &key,
                request.parent_folder_id.as_deref(),
                request.before_sibling.as_ref(),
            )?;
            let created = file.definitions.iter().find(|item| item.id == id);
            scoped(created.ok_or_else(entry_not_found)?, &project)
        })
        .await
    }

    pub async fn update(
        &self,
        project_id: &str,
        definition_id: &str,
        request: UpdateLaunchDefinitionRequest,
        expected_revision: &str,
    ) -> Result<(LaunchDefinition, String), ServiceError> {
        let project = project_id.to_owned();
        let id = definition_id.to_owned();
        self.mutate(project_id, expected_revision, move |file| {
            let current = file
                .definitions
                .iter_mut()
                .find(|definition| definition.id == id)
                .ok_or_else(entry_not_found)?;
            let run_policy = convert(json!(request.run_policy))?;
            // An unchanged definition keeps its `updatedAt`.
            if current.label != request.label
                || current.command != request.command
                || current.cwd != request.cwd
                || current.port != request.port
                || current.run_policy != run_policy
            {
                current.label = request.label;
                current.command = request.command;
                current.cwd = request.cwd;
                current.port = request.port;
                current.run_policy = run_policy;
                current.updated_at = now_iso();
            }
            scoped(current, &project)
        })
        .await
    }

    pub async fn remove(
        &self,
        project_id: &str,
        definition_id: &str,
        expected_revision: &str,
    ) -> Result<String, ServiceError> {
        let key = Key {
            folder: false,
            id: definition_id.to_owned(),
        };
        let ((), revision) = self
            .mutate(project_id, expected_revision, move |file| {
                let parent = parent_of(file, &key)?;
                file.definitions
                    .retain(|definition| definition.id != key.id);
                let left = siblings(file, parent.as_deref(), None);
                number(file, parent.as_deref(), &left);
                Ok(())
            })
            .await?;
        Ok(revision)
    }

    pub async fn create_folder(
        &self,
        project_id: &str,
        label: &str,
        parent_folder_id: Option<String>,
        before_sibling: Option<LaunchCatalogEntryRef>,
        expected_revision: &str,
    ) -> Result<(LaunchFolder, String), ServiceError> {
        let label = text::trim(label).to_owned();
        self.mutate(project_id, expected_revision, move |file| {
            let id = new_id("launchfolder");
            file.folders.push(convert(json!({
                "id": id,
                "label": label,
                "parentFolderId": null,
                "order": 0,
            }))?);
            let key = Key {
                folder: true,
                id: id.clone(),
            };
            place(
                file,
                &key,
                parent_folder_id.as_deref(),
                before_sibling.as_ref(),
            )?;
            let created = file.folders.iter().find(|folder| folder.id == id);
            created.cloned().ok_or_else(folder_not_found)
        })
        .await
    }

    pub async fn rename_folder(
        &self,
        project_id: &str,
        folder_id: &str,
        label: &str,
        expected_revision: &str,
    ) -> Result<(LaunchFolder, String), ServiceError> {
        let id = folder_id.to_owned();
        let label = label.to_owned();
        self.mutate(project_id, expected_revision, move |file| {
            let parent = file
                .folders
                .iter()
                .find(|folder| folder.id == id)
                .ok_or_else(folder_not_found)?
                .parent_folder_id
                .clone();
            assert_folder_name(file, &id, &label, parent.as_deref())?;
            let folder = file.folders.iter_mut().find(|folder| folder.id == id);
            let folder = folder.ok_or_else(folder_not_found)?;
            folder.label = text::trim(&label).to_owned();
            Ok(folder.clone())
        })
        .await
    }

    pub async fn delete_folder(
        &self,
        project_id: &str,
        folder_id: &str,
        expected_revision: &str,
    ) -> Result<String, ServiceError> {
        let key = Key {
            folder: true,
            id: folder_id.to_owned(),
        };
        let ((), revision) = self
            .mutate(project_id, expected_revision, move |file| {
                let parent = parent_of(file, &key)?;
                if !siblings(file, Some(&key.id), None).is_empty() {
                    return Err(ServiceError::new(
                        409,
                        "LAUNCH_FOLDER_NOT_EMPTY",
                        "Folder is not empty.",
                    ));
                }
                file.folders.retain(|folder| folder.id != key.id);
                let left = siblings(file, parent.as_deref(), None);
                number(file, parent.as_deref(), &left);
                Ok(())
            })
            .await?;
        Ok(revision)
    }

    /// Returns the new revision.
    pub async fn move_entry(
        &self,
        project_id: &str,
        entry: LaunchCatalogEntryRef,
        destination_folder_id: Option<String>,
        before_sibling: Option<LaunchCatalogEntryRef>,
        expected_revision: &str,
    ) -> Result<String, ServiceError> {
        let ((), revision) = self
            .mutate(project_id, expected_revision, move |file| {
                place(
                    file,
                    &Key::from(&entry),
                    destination_folder_id.as_deref(),
                    before_sibling.as_ref(),
                )
            })
            .await?;
        Ok(revision)
    }

    /// `create`, then tags the running launch the definition was made from. When the
    /// tagging fails, the definition is removed again.
    pub async fn create_from_launch(
        &self,
        launches: &Launches,
        project_id: &str,
        request: CreateLaunchDefinitionRequest,
        expected_revision: &str,
    ) -> Result<(LaunchDefinition, String), ServiceError> {
        let source = request.source_launch_id.clone();
        if let Some(source) = &source
            && launches.require(source)?.project_id.as_deref() != Some(project_id)
        {
            return Err(ServiceError::internal(
                "Source launch does not belong to this project.",
            ));
        }
        let (definition, revision) = self.create(project_id, request, expected_revision).await?;
        let Some(source) = source else {
            return Ok((definition, revision));
        };
        if let Err(error) = launches.associate_definition(&source, &definition.id) {
            // Only at the new revision: others' changes must not be undone.
            if let Err(failure) = self.remove(project_id, &definition.id, &revision).await {
                tracing::error!(
                    "Could not undo launch definition {}: {failure}",
                    definition.id
                );
            }
            return Err(error);
        }
        Ok((definition, revision))
    }

    /// Starts a definition of a project.
    pub async fn launch(
        &self,
        launches: &Launches,
        project_id: &str,
        definition_id: &str,
        terminate_listeners: Option<Vec<nerve_contracts::LaunchPortConflictListener>>,
    ) -> Result<LaunchOutcome, ServiceError> {
        let directory = self.directory(project_id)?;
        let definition = self.get(project_id, definition_id).await?;
        let cwd = resolve_launch_working_directory(
            definition.cwd.as_deref().unwrap_or(&directory),
            Some(&directory),
        )?;
        let input = LaunchInput {
            definition_id: Some(definition.id),
            project_id: Some(project_id.to_owned()),
            cwd,
            display_name: Some(
                definition
                    .label
                    .unwrap_or_else(|| definition.command.clone()),
            ),
            command: definition.command,
            ..Default::default()
        };
        launches
            .launch_definition(
                input,
                definition.run_policy,
                definition.port.and_then(|port| u16::try_from(port).ok()),
                terminate_listeners,
            )
            .await
    }
}

#[cfg(test)]
#[path = "tests/definitions.rs"]
mod tests;
