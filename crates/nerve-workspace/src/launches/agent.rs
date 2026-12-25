//! The `launches.*` script namespace for one project and conversation. The launch
//! definition service writes the catalog (lock, ids, timestamps, order), so the agent
//! never edits `definitions.json`. Entries are named by the labels the user sees; ids
//! settle ambiguous names. Failures say what to fix.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use futures::future::FutureExt;
use nerve_contracts::{
    CreateLaunchDefinitionRequest, LaunchCatalogEntryRef, LaunchDefinition,
    LaunchDefinitionCatalog, LaunchFolder, LaunchRecord, Project, UpdateLaunchDefinitionRequest,
};
use nerve_extensions::quick::{HostErrorCode, SdkError};
use nerve_extensions::runtime::ports::{
    LaunchSelector, LaunchesAgent, PreparedStart, PreparedStop,
};
use serde_json::{Map, Value, json};

use super::LaunchDefinitions;
use super::runs::{LaunchCaller, LaunchRuns, StartTarget, definition_name, launch_run, run_name};
use crate::ServiceError;

type Answer = Result<Value, SdkError>;

pub struct LaunchAgent {
    pub definitions: Arc<LaunchDefinitions>,
    pub project: Project,
    pub runs: Arc<LaunchRuns>,
    pub caller: LaunchCaller,
    /// The shell launches run in; `None` when none is usable.
    pub shell_path: Option<String>,
}

fn failure(message: impl Into<String>) -> SdkError {
    SdkError::new(HostErrorCode::ServerError, message)
}

fn hint(code: &str) -> &'static str {
    match code {
        "LAUNCH_CATALOG_ENTRY_NOT_FOUND" => {
            "No definition or folder has this name. Call launches.list() for the names."
        }
        "LAUNCH_FOLDER_NOT_FOUND" => {
            "No folder has this name. Call launches.list() for the names, or create it with launches.folders.create()."
        }
        "LAUNCH_FOLDER_NAME_CONFLICT" => "Pick another folder name.",
        "LAUNCH_FOLDER_INVALID_NAME" => "Give the folder a name.",
        "LAUNCH_CATALOG_INVALID_MOVE" => "Move it into a folder that is not inside it.",
        "LAUNCH_CATALOG_INVALID_ANCHOR" => {
            "`before` must be a sibling in the destination `folder`; check launches.list()."
        }
        "LAUNCH_CATALOG_CONFLICT" => "The catalog changed meanwhile. Call it again.",
        "LAUNCH_CATALOG_BUSY" => "Another change is in progress. Call it again.",
        _ => "",
    }
}

fn reword(error: ServiceError) -> SdkError {
    let code = match error.status {
        400 | 422 => HostErrorCode::BadRequest,
        403 => HostErrorCode::Forbidden,
        404 => HostErrorCode::NotFound,
        409 => HostErrorCode::Conflict,
        429 => HostErrorCode::RateLimited,
        _ => HostErrorCode::ServerError,
    };
    let message = format!("{} {}", error.message, hint(&error.code));
    SdkError::new(code, nerve_compat::text::trim(&message))
}

fn request<T>(value: &Value) -> Result<T, SdkError>
where
    T: nerve_contracts::Contract + serde::de::DeserializeOwned,
{
    nerve_contracts::decode::<T>(value).map_err(|issues| {
        let list: Vec<String> = issues
            .0
            .iter()
            .map(|issue| {
                let path: Vec<String> = issue
                    .path
                    .iter()
                    .map(|part| {
                        part.as_str()
                            .map_or_else(|| part.to_string(), str::to_owned)
                    })
                    .collect();
                let path = if path.is_empty() {
                    "input".to_owned()
                } else {
                    path.join(".")
                };
                format!("{path}: {}", issue.message)
            })
            .collect();
        SdkError::new(
            HostErrorCode::BadRequest,
            format!("Invalid launch definition: {}.", list.join("; ")),
        )
    })
}

fn quoted(value: &str) -> String {
    nerve_compat::json::quote(value)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Launch,
    Folder,
    Entry,
}

#[derive(Clone, Copy)]
enum Entry<'a> {
    Definition(&'a LaunchDefinition),
    Folder(&'a LaunchFolder),
}

impl Entry<'_> {
    fn id(&self) -> &str {
        match self {
            Self::Definition(item) => &item.id,
            Self::Folder(item) => &item.id,
        }
    }

    fn parent(&self) -> Option<&str> {
        match self {
            Self::Definition(item) => item.parent_folder_id.as_deref(),
            Self::Folder(item) => item.parent_folder_id.as_deref(),
        }
    }

    fn name(&self) -> String {
        match self {
            Self::Definition(item) => definition_name(item),
            Self::Folder(item) => nerve_compat::text::trim(&item.label).to_owned(),
        }
    }

    fn reference(&self) -> LaunchCatalogEntryRef {
        let id = self.id().to_owned();
        match self {
            Self::Definition(_) => LaunchCatalogEntryRef::Definition { id },
            Self::Folder(_) => LaunchCatalogEntryRef::Folder { id },
        }
    }
}

/// `NotFound` is separate so that a run of no definition can still take the name.
enum Lookup {
    NotFound(String),
    Refused(String),
}

impl From<Lookup> for SdkError {
    fn from(lookup: Lookup) -> Self {
        match lookup {
            Lookup::NotFound(message) | Lookup::Refused(message) => failure(message),
        }
    }
}

fn place(catalog: &LaunchDefinitionCatalog, folder: Option<&str>) -> String {
    match catalog
        .folders
        .iter()
        .find(|item| Some(item.id.as_str()) == folder)
    {
        Some(folder) => format!("in folder {}", quoted(&folder.label)),
        None => "at the top level".to_owned(),
    }
}

fn unknown_name(catalog: &LaunchDefinitionCatalog, name: &str, kind: Kind) -> String {
    let definitions = catalog
        .definitions
        .iter()
        .filter(|_| kind != Kind::Folder)
        .map(definition_name);
    let folders = catalog
        .folders
        .iter()
        .filter(|_| kind != Kind::Launch)
        .map(|folder| folder.label.clone());
    let mut names: Vec<String> = Vec::new();
    for known in definitions.chain(folders) {
        if !names.contains(&known) {
            names.push(known);
        }
    }
    let what = match kind {
        Kind::Launch => "launch",
        Kind::Folder => "folder",
        Kind::Entry => "launch or folder",
    };
    let known = if names.is_empty() {
        "The project has none; call launches.list().".to_owned()
    } else {
        let list: Vec<String> = names.iter().take(30).map(|name| quoted(name)).collect();
        format!("Names: {}.", list.join(", "))
    };
    format!("No {what} is named {}. {known}", quoted(name))
}

/// A definition or folder by id, or by the name the user sees (exact, after trimming).
fn find_entry<'a>(
    catalog: &'a LaunchDefinitionCatalog,
    name: &str,
    kind: Kind,
    among: impl Fn(&Entry<'_>) -> bool,
) -> Result<Entry<'a>, Lookup> {
    let value = nerve_compat::text::trim(name);
    let definitions = catalog
        .definitions
        .iter()
        .filter(|_| kind != Kind::Folder)
        .map(Entry::Definition);
    let folders = catalog
        .folders
        .iter()
        .filter(|_| kind != Kind::Launch)
        .map(Entry::Folder);
    let entries: Vec<Entry<'a>> = definitions.chain(folders).collect();
    if let Some(entry) = entries.iter().find(|entry| entry.id() == value) {
        return Ok(*entry);
    }
    if value.starts_with("launchfolder_") && kind == Kind::Launch {
        return Err(Lookup::Refused(format!(
            "{} is a folder; this call takes a launch definition.",
            quoted(value)
        )));
    }
    let matches: Vec<Entry<'a>> = entries
        .into_iter()
        .filter(|entry| among(entry) && entry.name() == value)
        .collect();
    if matches.len() > 1 {
        let listed: Vec<String> = matches
            .iter()
            .map(|entry| format!("{} ({})", entry.id(), place(catalog, entry.parent())))
            .collect();
        return Err(Lookup::Refused(format!(
            "{} entries are named {}: {}. Pass the id instead, or ask the user to rename one so the names differ.",
            matches.len(),
            quoted(value),
            listed.join(", ")
        )));
    }
    matches.first().copied().ok_or_else(|| {
        let id = value.starts_with("launchdef_") || value.starts_with("launchfolder_");
        Lookup::NotFound(if id {
            format!(
                "No {} has the id {}. Call launches.list() for the names and ids.",
                if kind == Kind::Folder {
                    "folder"
                } else {
                    "entry"
                },
                quoted(value)
            )
        } else {
            unknown_name(catalog, value, kind)
        })
    })
}

fn as_definition(definition: &LaunchDefinition) -> Value {
    let mut entry = json!({
        "id": definition.id,
        "name": definition_name(definition),
        "command": definition.command,
        "runPolicy": definition.run_policy,
        "folder": definition.parent_folder_id,
        "order": definition.order,
    });
    if let Some(label) = &definition.label {
        entry["label"] = json!(label);
    }
    if let Some(cwd) = &definition.cwd {
        entry["cwd"] = json!(cwd);
    }
    if let Some(port) = definition.port {
        entry["port"] = json!(port);
    }
    entry
}

fn as_folder(folder: &LaunchFolder) -> Value {
    json!({
        "id": folder.id,
        "label": folder.label,
        "folder": folder.parent_folder_id,
        "order": folder.order,
    })
}

fn text<'a>(input: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
}

/// `folder` and `before` of a placement.
fn destination(
    catalog: &LaunchDefinitionCatalog,
    placement: &Map<String, Value>,
) -> Result<(Option<String>, Option<LaunchCatalogEntryRef>), SdkError> {
    let parent = match placement.get("folder").and_then(Value::as_str) {
        Some(folder) => Some(
            find_entry(catalog, folder, Kind::Folder, |_| true)?
                .id()
                .to_owned(),
        ),
        None => None,
    };
    let before = match text(placement, "before") {
        Some(before) => Some(
            find_entry(catalog, before, Kind::Entry, |item| {
                item.parent() == parent.as_deref()
            })?
            .reference(),
        ),
        None => None,
    };
    Ok((parent, before))
}

struct Selection {
    name: String,
    definition: Option<LaunchDefinition>,
    run: Option<LaunchRecord>,
}

impl LaunchAgent {
    fn project_id(&self) -> &str {
        &self.project.id
    }

    fn records(&self) -> Vec<LaunchRecord> {
        self.runs.launches().list(Some(self.project_id()), None)
    }

    async fn problem(&self) -> Result<Option<String>, SdkError> {
        let found = self
            .definitions
            .problem(self.project_id())
            .await
            .map_err(reword)?;
        Ok(found.map(|found| format!("{} is invalid ({})", found.path, found.reason)))
    }

    async fn catalog(&self) -> Result<LaunchDefinitionCatalog, SdkError> {
        self.definitions
            .catalog(self.project_id())
            .await
            .map_err(reword)
    }

    /// An invalid file reads as an empty catalog: refuse instead of writing over it.
    async fn writable_catalog(&self) -> Result<LaunchDefinitionCatalog, SdkError> {
        if let Some(found) = self.problem().await? {
            return Err(failure(format!(
                "{found}, so the project has no launch definitions and changes are refused. Fix the file (JSON Schema in the configure-nerve skill), then check it with configuration.check(\"project\")."
            )));
        }
        self.catalog().await
    }

    /// The launch a selector names and the run it picks (the latest when no runId).
    async fn select(&self, selector: &LaunchSelector) -> Result<Selection, SdkError> {
        let records = self.records();
        let unreadable = self.problem().await?;
        let catalog = if unreadable.is_some() {
            None
        } else {
            Some(self.catalog().await?)
        };
        let definitions: &[LaunchDefinition] = catalog
            .as_ref()
            .map_or(&[], |catalog| catalog.definitions.as_slice());
        let run_id = selector.run_id.as_deref().filter(|id| !id.is_empty());
        let by_id = run_id.and_then(|id| {
            let id = nerve_compat::text::trim(id);
            records.iter().find(|record| record.id == id)
        });
        if let Some(id) = run_id
            && by_id.is_none()
        {
            return Err(failure(format!(
                "This project has no run {}. Call launches.list() for run ids.",
                quoted(id)
            )));
        }
        let Some(name) = selector.name.as_deref().filter(|name| !name.is_empty()) else {
            let run = by_id.ok_or_else(|| failure("Pass a name or a runId."))?;
            let definition = definitions
                .iter()
                .find(|item| Some(&item.id) == run.definition_id.as_ref());
            return Ok(Selection {
                name: definition.map_or_else(|| run_name(run), definition_name),
                definition: definition.cloned(),
                run: Some(run.clone()),
            });
        };
        let name = nerve_compat::text::trim(name);
        let standalone: Vec<&LaunchRecord> = records
            .iter()
            .filter(|record| {
                record
                    .definition_id
                    .as_ref()
                    .is_none_or(|id| !definitions.iter().any(|item| &item.id == id))
                    && run_name(record) == name
            })
            .collect();
        let empty = LaunchDefinitionCatalog {
            project_id: self.project.id.clone(),
            revision: String::new(),
            folders: Vec::new(),
            definitions: Vec::new(),
        };
        let searched = catalog.as_ref().unwrap_or(&empty);
        let definition = match find_entry(searched, name, Kind::Launch, |_| true) {
            Ok(entry) => definitions.iter().find(|item| item.id == entry.id()),
            // Only a name no definition has falls back to runs of no definition.
            Err(Lookup::NotFound(_)) if !standalone.is_empty() => None,
            Err(Lookup::NotFound(message)) => {
                return Err(failure(match &unreadable {
                    Some(reason) => format!(
                        "{message} The project's launch definitions cannot be read: {reason}. Fix the file, then retry."
                    ),
                    None => message,
                }));
            }
            Err(refused) => return Err(refused.into()),
        };
        let matching: Vec<&LaunchRecord> = match definition {
            Some(definition) => records
                .iter()
                .filter(|record| record.definition_id.as_ref() == Some(&definition.id))
                .collect(),
            None => standalone,
        };
        if let Some(run) = by_id
            && !matching.iter().any(|record| record.id == run.id)
        {
            return Err(failure(format!(
                "Run {} is not a run of {}; it ran {}. Call launches.list() for each launch's runs.",
                run.id,
                quoted(name),
                quoted(&run.command)
            )));
        }
        let lineages: std::collections::HashSet<&String> = matching
            .iter()
            .map(|record| record.restart_root_launch_id.as_ref().unwrap_or(&record.id))
            .collect();
        if definition.is_none() && by_id.is_none() && lineages.len() > 1 {
            let listed: Vec<String> = matching
                .iter()
                .map(|record| format!("{} ({})", record.id, quoted(&record.command)))
                .collect();
            return Err(failure(format!(
                "Several runs are named {}: {}. Pass the runId.",
                quoted(name),
                listed.join(", ")
            )));
        }
        Ok(Selection {
            name: definition.map_or_else(|| name.to_owned(), definition_name),
            run: by_id.or_else(|| matching.first().copied()).cloned(),
            definition: definition.cloned(),
        })
    }

    /// The `cwd` as a bash call names it: relative to the project, absent at its root,
    /// absolute outside it.
    fn process_cwd(&self, cwd: &str) -> Option<String> {
        let relative = Path::new(cwd).strip_prefix(&self.project.directory);
        match relative {
            Ok(relative) if relative.as_os_str().is_empty() => None,
            Ok(relative) => Some(relative.to_string_lossy().replace('\\', "/")),
            Err(_) => Some(cwd.to_owned()),
        }
    }
}

#[async_trait]
impl LaunchesAgent for LaunchAgent {
    async fn list(&self) -> Answer {
        let catalog = self.writable_catalog().await?;
        let records = self.records();
        let definitions: Vec<Value> = catalog
            .definitions
            .iter()
            .map(|definition| {
                let name = definition_name(definition);
                let mut entry = as_definition(definition);
                entry["runs"] = records
                    .iter()
                    .filter(|record| record.definition_id.as_ref() == Some(&definition.id))
                    .map(|record| launch_run(record, Some(&name)))
                    .collect();
                entry
            })
            .collect();
        let runs: Vec<Value> = records
            .iter()
            .filter(|record| {
                record
                    .definition_id
                    .as_ref()
                    .is_none_or(|id| !catalog.definitions.iter().any(|item| &item.id == id))
            })
            .map(|record| launch_run(record, None))
            .collect();
        Ok(json!({
            "definitions": definitions,
            "folders": catalog.folders.iter().map(as_folder).collect::<Vec<_>>(),
            "runs": runs,
        }))
    }

    async fn create(&self, input: Map<String, Value>) -> Answer {
        let catalog = self.writable_catalog().await?;
        let (parent, before) = destination(&catalog, &input)?;
        let mut body = Map::new();
        for key in ["label", "command", "cwd", "port", "runPolicy"] {
            if let Some(value) = input.get(key).filter(|value| !value.is_null()) {
                body.insert(key.to_owned(), value.clone());
            }
        }
        body.insert("parentFolderId".to_owned(), json!(parent));
        body.insert("beforeSibling".to_owned(), json!(before));
        let body: CreateLaunchDefinitionRequest = request(&Value::Object(body))?;
        let (definition, _) = self
            .definitions
            .create(self.project_id(), body, &catalog.revision)
            .await
            .map_err(reword)?;
        Ok(as_definition(&definition))
    }

    async fn update(&self, name: &str, input: Map<String, Value>) -> Answer {
        let catalog = self.writable_catalog().await?;
        let entry = find_entry(&catalog, name, Kind::Launch, |_| true)?;
        let id = entry.id().to_owned();
        let Entry::Definition(current) = entry else {
            return Err(failure("This call takes a launch definition."));
        };
        let current = as_definition(current);
        let mut body = Map::new();
        for key in ["label", "cwd", "port", "command", "runPolicy"] {
            // `null` clears an optional field; absent keeps it.
            let kept = matches!(key, "command" | "runPolicy");
            let value = match input.get(key) {
                Some(value) if !(value.is_null() && kept) => Some(value),
                _ => current.get(key),
            };
            if let Some(value) = value.filter(|value| !value.is_null()) {
                body.insert(key.to_owned(), value.clone());
            }
        }
        let body: UpdateLaunchDefinitionRequest = request(&Value::Object(body))?;
        let (definition, _) = self
            .definitions
            .update(self.project_id(), &id, body, &catalog.revision)
            .await
            .map_err(reword)?;
        Ok(as_definition(&definition))
    }

    async fn remove(&self, name: &str) -> Answer {
        let catalog = self.writable_catalog().await?;
        let id = match find_entry(&catalog, name, Kind::Launch, |_| true) {
            Ok(entry) => entry.id().to_owned(),
            Err(Lookup::NotFound(message)) => {
                let value = nerve_compat::text::trim(name);
                let folder = catalog
                    .folders
                    .iter()
                    .any(|item| item.id == value || nerve_compat::text::trim(&item.label) == value);
                return Err(failure(if folder {
                    format!(
                        "{} is a folder; launches.remove deletes definitions. Move its entries out and ask the user to delete the folder.",
                        quoted(name)
                    )
                } else {
                    message
                }));
            }
            Err(refused) => return Err(refused.into()),
        };
        self.definitions
            .remove(self.project_id(), &id, &catalog.revision)
            .await
            .map_err(reword)?;
        Ok(json!({ "ok": true }))
    }

    async fn create_folder(&self, input: Map<String, Value>) -> Answer {
        let catalog = self.writable_catalog().await?;
        let (parent, before) = destination(&catalog, &input)?;
        let label = input.get("label").and_then(Value::as_str).unwrap_or("");
        let (folder, _) = self
            .definitions
            .create_folder(self.project_id(), label, parent, before, &catalog.revision)
            .await
            .map_err(reword)?;
        Ok(as_folder(&folder))
    }

    async fn move_entry(&self, name: &str, placement: Map<String, Value>) -> Answer {
        let catalog = self.writable_catalog().await?;
        let (parent, before) = destination(&catalog, &placement)?;
        let entry = find_entry(&catalog, name, Kind::Entry, |_| true)?.reference();
        self.definitions
            .move_entry(self.project_id(), entry, parent, before, &catalog.revision)
            .await
            .map_err(reword)?;
        Ok(json!({ "ok": true }))
    }

    async fn prepare_start(
        &self,
        selector: LaunchSelector,
        restart: bool,
    ) -> Result<PreparedStart, SdkError> {
        let selection = self.select(&selector).await?;
        let target = match (selection.definition, selection.run) {
            (Some(definition), run) => {
                StartTarget::Definition(Box::new(definition), run.map(Box::new))
            }
            (None, Some(run)) => StartTarget::Run(Box::new(run)),
            (None, None) => return Err(failure("Internal error: a selection without a launch.")),
        };
        let Some(shell) = &self.shell_path else {
            return Err(failure(
                "No usable shell is configured, so launches cannot start. Ask the user to set a shell path in Settings → Tools → bash.",
            ));
        };
        let prepared = self
            .runs
            .prepare_start(&self.project, target, restart, shell)
            .await
            .map_err(reword)?;
        let name = prepared.name.clone();
        let process = prepared
            .input
            .as_ref()
            .map(|input| (input.command.clone(), self.process_cwd(&input.cwd)));
        let (runs, caller) = (self.runs.clone(), self.caller.clone());
        let start = async move { runs.start(prepared, caller).await.map_err(reword) }.boxed();
        Ok(PreparedStart {
            name,
            process,
            start,
        })
    }

    async fn prepare_stop(&self, selector: LaunchSelector) -> Result<PreparedStop, SdkError> {
        let Selection {
            name,
            definition,
            run,
        } = self.select(&selector).await?;
        let target = match (&definition, &run) {
            (Some(definition), _) => format!("launches:launch/{}", definition.id),
            (None, Some(run)) => format!(
                "launches:run/{}",
                run.restart_root_launch_id.as_ref().unwrap_or(&run.id)
            ),
            (None, None) => return Err(failure("Internal error: a selection without a launch.")),
        };
        let (runs, named) = (self.runs.clone(), name.clone());
        let stop =
            async move { runs.stop(run.as_ref(), Some(&named)).await.map_err(reword) }.boxed();
        Ok(PreparedStop { name, target, stop })
    }

    async fn logs(
        &self,
        selector: LaunchSelector,
        offset: Option<u64>,
        limit: Option<u64>,
    ) -> Answer {
        let selection = self.select(&selector).await?;
        let Some(run) = selection.run else {
            return Err(failure(format!(
                "Launch {} has not run yet, so it has no output. Start it with launches.start().",
                quoted(&selection.name)
            )));
        };
        self.runs
            .logs(&run, offset, limit, Some(&selection.name))
            .await
            .map_err(reword)
    }

    async fn read_output(&self, run_id: &str) -> Result<(Value, String), SdkError> {
        let selector = LaunchSelector {
            name: None,
            run_id: Some(run_id.to_owned()),
        };
        let selection = self.select(&selector).await?;
        let run = selection.run.ok_or_else(|| failure("Pass a runId."))?;
        let files = super::runs::output_files(&run);
        let load = |path: Option<std::path::PathBuf>| async move {
            match path {
                Some(path) => tokio::fs::read(path)
                    .await
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .unwrap_or_default(),
                None => String::new(),
            }
        };
        let text = if files.combined.is_some() {
            load(files.combined).await
        } else {
            let mut parts = vec![load(files.stdout).await, load(files.stderr).await];
            parts.retain(|part| !part.is_empty());
            parts.join("\n")
        };
        Ok((launch_run(&run, Some(&selection.name)), text))
    }
}
