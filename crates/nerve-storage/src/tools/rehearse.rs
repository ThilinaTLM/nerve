//! Prepares a throwaway slot for trying an upgrade or a recovery on real data: a copy of
//! a home whose projects point at copies of their `.nerve` folders, optionally damaged,
//! with a checksum file to compare against after a restore. No server is started.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::copy::{copy_home, copy_tree};
use super::occupied;
use crate::StorageError;
use crate::db::rusqlite::{self, Connection, OpenFlags};
use crate::lock::HomeLock;
use crate::paths;

/// Damage to inject. Which file or record is chosen is deterministic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corruption {
    Config,
    Overlay,
    Conversation,
    Message,
    RuntimeJson,
    RuntimeShape,
}

impl Corruption {
    pub const ALL: [(&str, Corruption); 6] = [
        ("config", Corruption::Config),
        ("overlay", Corruption::Overlay),
        ("conversation", Corruption::Conversation),
        ("message", Corruption::Message),
        ("runtime-json", Corruption::RuntimeJson),
        ("runtime-shape", Corruption::RuntimeShape),
    ];

    pub fn from_name(name: &str) -> Option<Corruption> {
        Self::ALL
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, preset)| *preset)
    }

    fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(_, preset)| *preset == self)
            .map_or("", |(name, _)| name)
    }
}

#[derive(Debug, Clone)]
pub struct RehearseOptions {
    pub source: PathBuf,
    /// The checkout's `local/slots` directory. Everything goes to its folder `<slot>`.
    pub slots: PathBuf,
    /// 2 to 100. Slot 1 is the everyday development home.
    pub slot: u32,
    pub corrupt: Option<Corruption>,
    /// Replace an existing slot, whose server must be stopped.
    pub force_reset: bool,
}

/// What was prepared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rehearsal {
    pub home: PathBuf,
    pub projects: PathBuf,
    /// Checksums of the slot after redirection and damage, in `sha256sum -c` format.
    pub checksums: PathBuf,
    pub corrupted: Option<PathBuf>,
}

fn refuse<T>(reason: impl Into<String>) -> Result<T, StorageError> {
    Err(StorageError::Refused(reason.into()))
}

/// `remove_sign_ins` runs on the fresh copy; if it fails, the copy is deleted.
pub fn rehearse(
    options: &RehearseOptions,
    remove_sign_ins: impl FnOnce(&Path) -> Result<(), StorageError>,
) -> Result<Rehearsal, StorageError> {
    let slot = options.slot;
    if slot == 1 {
        return refuse("Rehearsal refuses slot 1");
    }
    if !(2..=100).contains(&slot) {
        return refuse("Expected a slot from 2 to 100.");
    }
    let source = nerve_compat::path::realpath(&options.source)?;
    let slots = paths::normalize(&std::path::absolute(&options.slots)?);
    let folder = slots.join(slot.to_string());
    let home = folder.join("home");
    let projects = folder.join("projects");
    let real_directories = || {
        [&slots, &folder, &home]
            .into_iter()
            .try_for_each(|path| require_real_directory(path))
    };
    real_directories()?;
    crate::files::create_directories(&folder, Some(0o700))?;
    real_directories()?;

    let exists = occupied(&home)?;
    if exists && !options.force_reset {
        return refuse("Slot exists; use --force-reset only for a stopped disposable slot");
    }
    if [&home, &projects]
        .iter()
        .any(|target| target.starts_with(&source) || source.starts_with(target))
    {
        return refuse("Source overlaps rehearsal destination");
    }
    if occupied(&projects)? {
        if !fs::symlink_metadata(&projects)?.is_dir() {
            return refuse(format!("Unsafe project destination {}", projects.display()));
        }
        if !options.force_reset {
            return refuse(format!(
                "Project destination exists: {}; use --force-reset",
                projects.display()
            ));
        }
    }
    if options.force_reset {
        let _lock = HomeLock::try_acquire(&home)?;
        remove_tree(&home)?;
        remove_tree(&projects)?;
    }
    copy_home(&source, &home)?;
    remove_sign_ins(&home).inspect_err(|_| {
        // The removal failure is the one to report.
        let _ = fs::remove_dir_all(&home);
    })?;
    crate::files::create_directories(&projects, Some(0o700))?;
    let mut corrupted = redirect_and_damage_records(&home, &projects, options.corrupt)?;
    if let Some(preset) = options.corrupt
        && !matches!(preset, Corruption::Conversation | Corruption::Message)
    {
        corrupted = Some(damage_file(&home, preset)?);
    }
    let checksums = folder.join("baseline.sha");
    write_baseline(&home, &projects, &checksums)?;
    Ok(Rehearsal {
        home,
        projects,
        checksums,
        corrupted,
    })
}

/// Never create or delete storage through a redirected directory.
fn require_real_directory(path: &Path) -> Result<(), StorageError> {
    if !occupied(path)? {
        return Ok(());
    }
    if !fs::symlink_metadata(path)?.is_dir() {
        return refuse(format!(
            "Development path must be a real directory: {}",
            path.display()
        ));
    }
    Ok(())
}

fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn sql(error: rusqlite::Error) -> StorageError {
    StorageError::Refused(error.to_string())
}

/// Points every project document at a folder below `projects`. These are the documents of
/// homes from before the upgrade steps, which is what a rehearsal upgrades.
fn redirect_and_damage_records(
    home: &Path,
    projects: &Path,
    corrupt: Option<Corruption>,
) -> Result<Option<PathBuf>, StorageError> {
    let database = home.join("data/nerve.sqlite");
    let db =
        Connection::open_with_flags(&database, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(sql)?;
    let documents: Vec<(i64, Vec<u8>)> = db
        .prepare(
            "SELECT rowid, data FROM domain_documents WHERE namespace = 'project' ORDER BY rowid",
        )
        .and_then(|mut query| {
            query
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect()
        })
        .map_err(sql)?;
    let mut used: HashMap<PathBuf, String> = HashMap::new();
    for (rowid, bytes) in documents {
        let mut document = nerve_compat::json::parse(&nerve_compat::text::decode_utf8(&bytes))
            .map_err(|error| StorageError::Refused(error.to_string()))?;
        let (source, destination) = redirect(&mut document, projects)?;
        match used.get(&destination) {
            Some(previous) if *previous != source => {
                return refuse("Project basename collision; refusing ambiguous redirect");
            }
            Some(_) => {}
            None => {
                copy_project_configuration(Path::new(&source), &destination)?;
                used.insert(destination, source);
            }
        }
        db.execute(
            "UPDATE domain_documents SET data = ?1 WHERE rowid = ?2",
            rusqlite::params![
                nerve_compat::json::stringify_value(&document).into_bytes(),
                rowid
            ],
        )
        .map_err(sql)?;
    }
    let table = match corrupt {
        Some(Corruption::Conversation) => ("domain_documents", "namespace = 'conversation'"),
        Some(Corruption::Message) => ("conversation_records", "kind = 'message'"),
        _ => return Ok(None),
    };
    let (table, condition) = table;
    let changes = db
        .execute(
            &format!(
                "UPDATE {table} SET data = ?1 WHERE rowid = \
                 (SELECT rowid FROM {table} WHERE {condition} ORDER BY rowid LIMIT 1)"
            ),
            [b"garbage".as_slice()],
        )
        .map_err(sql)?;
    if changes == 0 {
        return refuse(format!(
            "No input for preset {}",
            corrupt.map_or("", Corruption::name)
        ));
    }
    Ok(Some(database))
}

/// The old and the new directory of a project document, which is changed in place.
fn redirect(document: &mut Value, projects: &Path) -> Result<(String, PathBuf), StorageError> {
    let source = ["dir", "directory"]
        .iter()
        .find_map(|key| document.get(*key).filter(|value| !value.is_null()))
        .and_then(Value::as_str)
        .filter(|source| !source.is_empty())
        .map(str::to_owned);
    let Some(source) = source else {
        return refuse("Project has no directory");
    };
    let absolute = paths::normalize(&std::path::absolute(&source)?);
    let destination = match absolute.file_name() {
        Some(name) => projects.join(name),
        None => projects.to_path_buf(),
    };
    let text = destination.to_string_lossy().into_owned();
    if let Some(object) = document.as_object_mut() {
        for key in ["dir", "directory"] {
            if let Some(value) = object.get_mut(key) {
                *value = Value::String(text.clone());
            }
        }
    }
    Ok((source, destination))
}

/// Only `.nerve`, never the working tree. A linked entry is refused before anything of it
/// is copied.
fn copy_project_configuration(source: &Path, destination: &Path) -> Result<(), StorageError> {
    crate::files::create_directories(destination, Some(0o700))?;
    let configuration = source.join(".nerve");
    if !occupied(&configuration)? {
        return Ok(());
    }
    if !fs::symlink_metadata(&configuration)?.is_dir() {
        return refuse(format!(
            "Unsafe project configuration {}",
            configuration.display()
        ));
    }
    files_below(&configuration)?;
    copy_tree(&configuration, &destination.join(".nerve"))
}

/// Every file below `directory`, depth first in name order.
fn files_below(directory: &Path) -> Result<Vec<PathBuf>, StorageError> {
    let mut entries = fs::read_dir(directory)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let mut files = Vec::new();
    for entry in entries {
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files.append(&mut files_below(&entry.path())?);
        } else if kind.is_file() {
            files.push(entry.path());
        } else {
            return refuse(format!(
                "Refusing linked or special input {}",
                entry.path().display()
            ));
        }
    }
    Ok(files)
}

fn damage_file(home: &Path, preset: Corruption) -> Result<PathBuf, StorageError> {
    const RUNTIME: [&str; 6] = [
        "daemon",
        "harness",
        "ui",
        "permissions",
        "providers",
        "integrations",
    ];
    let matches = |file: &Path| {
        let Ok(relative) = file.strip_prefix(home) else {
            return false;
        };
        let name = relative.to_string_lossy().replace('\\', "/");
        let document = name
            .strip_prefix("config/")
            .and_then(|name| name.strip_suffix(".json"));
        let runtime = document.is_some_and(|document| RUNTIME.contains(&document));
        match preset {
            Corruption::Overlay => {
                name.starts_with("data/conversations/")
                    && (name.ends_with("/capabilities.json") || name.ends_with("/permissions.json"))
            }
            Corruption::RuntimeJson | Corruption::RuntimeShape => runtime,
            _ => document.is_some() && !runtime,
        }
    };
    let Some(target) = files_below(home)?.into_iter().find(|file| matches(file)) else {
        return refuse(format!("No input for preset {}", preset.name()));
    };
    let damage: &[u8] = if preset == Corruption::RuntimeShape {
        b"[]"
    } else {
        b"{\""
    };
    fs::write(&target, damage)?;
    Ok(target)
}

/// Writes `sha256sum` lines for every file of both folders. Only a complete file appears.
pub fn write_baseline(home: &Path, projects: &Path, output: &Path) -> Result<(), StorageError> {
    let temporary = output.with_extension(format!("sha.{}.tmp", crate::random::uuid()));
    let result = write_lines(&[home, projects], &temporary)
        .and_then(|()| Ok(fs::rename(&temporary, output)?));
    if result.is_err() {
        // The first failure is the one to report.
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// `path` as `sha256sum` reads it back: with `/`, also on Windows. `None` for a name it
/// would have to escape.
fn checksum_name(path: &str, separator: char) -> Option<String> {
    let name = path.replace(separator, "/");
    (!name.contains(['\n', '\r', '\\'])).then_some(name)
}

fn write_lines(roots: &[&Path], output: &Path) -> Result<(), StorageError> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut out = options.open(output)?;
    let mut buffer = vec![0; 64 * 1024];
    for root in roots {
        if !fs::symlink_metadata(root)?.is_dir() {
            return refuse(format!("Unsafe baseline directory {}", root.display()));
        }
        for file in files_below(root)? {
            let name = std::path::absolute(&file)?;
            let Some(name) = name
                .to_str()
                .and_then(|name| checksum_name(name, std::path::MAIN_SEPARATOR))
            else {
                return refuse("Unsupported checksum path");
            };
            let mut hash = Sha256::new();
            let mut input = fs::File::open(&file)?;
            loop {
                let read = input.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                hash.update(&buffer[..read]);
            }
            let digest: String = hash
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            writeln!(out, "{digest}  {name}")?;
        }
    }
    out.sync_all()?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/rehearse.rs"]
mod tests;
