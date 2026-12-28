//! Personal extensions: a folder with an `index.ts` that the user's own agent wrote. There is
//! no build and no manifest. The user approves the exact files; then the code runs in a
//! runtime that lives as long as it is used ([`Panels`]).

mod panels;
mod runtime;

pub use panels::{PanelPorts, PanelScope, Panels};

use nerve_sandbox::{ModuleSources, strip_types};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

pub const ENTRY: &str = "index.ts";
const MAX_FILES: usize = 500;
const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// A panel as `nerve.panel` declared it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Panel {
    pub id: String,
    pub title: String,
    pub icon: Option<String>,
}

/// The code of an extension the user allowed.
#[derive(Clone, Debug)]
pub struct Code {
    pub hash: String,
    pub modules: ModuleSources,
    pub panels: Vec<Panel>,
}

pub fn is_personal(folder: &Path) -> bool {
    folder.join(ENTRY).is_file()
}

/// Every file the approval covers, by `/`-separated path. Hidden files, `node_modules` and
/// links are left out, and cannot be imported either, because modules come from here.
pub fn files(folder: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    fn walk(
        dir: &Path,
        prefix: &str,
        found: &mut BTreeMap<String, Vec<u8>>,
        bytes: &mut u64,
    ) -> Result<(), String> {
        let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let path = format!("{prefix}{name}");
            if kind.is_dir() {
                walk(&entry.path(), &format!("{path}/"), found, bytes)?;
            } else if kind.is_file() {
                *bytes += entry.metadata().map_or(0, |info| info.len());
                if *bytes > MAX_BYTES || found.len() >= MAX_FILES {
                    return Err(format!(
                        "The folder has more than {MAX_FILES} files or {} MB. Remove what the extension does not need.",
                        MAX_BYTES / (1024 * 1024)
                    ));
                }
                let content = std::fs::read(entry.path()).map_err(|e| format!("{path}: {e}"))?;
                found.insert(path, content);
            }
        }
        Ok(())
    }
    let mut found = BTreeMap::new();
    walk(folder, "", &mut found, &mut 0)?;
    Ok(found)
}

/// Hash of paths and contents.
pub fn hash(files: &BTreeMap<String, Vec<u8>>) -> String {
    let mut hash = Sha256::new();
    for (path, content) in files {
        hash.update(format!("{path}\0{}\0", content.len()));
        hash.update(content);
        hash.update(b"\0");
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn is_module(path: &str) -> bool {
    (path.ends_with(".ts") && !path.ends_with(".d.ts")) || path.ends_with(".js")
}

/// The JavaScript of every module.
fn modules(files: &BTreeMap<String, Vec<u8>>) -> Result<ModuleSources, String> {
    let mut modules = BTreeMap::new();
    for (path, content) in files.iter().filter(|(path, _)| is_module(path)) {
        let source = String::from_utf8_lossy(content);
        let source = if path.ends_with(".ts") {
            strip_types(&source).map_err(|error| {
                let line = error.line.map_or(String::new(), |line| format!(":{line}"));
                format!("{path}{line}: {}", error.message)
            })?
        } else {
            source.into_owned()
        };
        modules.insert(path.clone(), source);
    }
    Ok(Arc::new(modules))
}

/// Whether the code can be read at all. It is not run, so the user is not asked to approve
/// what cannot work.
pub fn check(folder: &Path) -> Result<(), String> {
    modules(&files(folder)?).map(|_| ())
}

/// The first line of the comment `index.ts` starts with.
fn description(source: &str) -> Option<String> {
    let source = source.trim_start_matches('\u{feff}').trim_start();
    let line = if let Some(block) = source.strip_prefix("/*") {
        let block = block.split("*/").next()?;
        let lines = block
            .lines()
            .map(|l| l.trim().trim_start_matches('*').trim());
        lines.into_iter().find(|line| !line.is_empty())?
    } else {
        source.strip_prefix("//")?.lines().next()?.trim()
    };
    (!line.is_empty()).then(|| nerve_compat::utf16::truncate(line, 200).to_string())
}

/// `my-tool` as "My tool".
fn name_of(id: &str) -> String {
    let words = id.replace('-', " ");
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => words,
    }
}

/// The definition the catalog lists, made without running any code.
pub fn definition(id: &str, folder: &Path) -> Result<Value, String> {
    let source =
        std::fs::read_to_string(folder.join(ENTRY)).map_err(|e| format!("{ENTRY}: {e}"))?;
    Ok(json!({
        "id": id,
        "name": name_of(id),
        "description": description(&source).unwrap_or_else(|| "A personal extension.".into()),
        "icon": "blocks",
        "enabledByDefault": true,
        "settings": { "version": 1, "fields": {} },
        "namespaces": [],
        "personal": true,
    }))
}

/// Reads and tries the code of an allowed extension. `approved`: the hash the user allowed.
pub async fn load(folder: &Path, approved: &str) -> Result<Code, String> {
    let files = files(folder)?;
    let hash = hash(&files);
    if hash != approved {
        return Err("The files changed while Nerve read them. Reload the extensions.".into());
    }
    let modules = modules(&files)?;
    let panels = runtime::describe(modules.clone()).await?;
    Ok(Code {
        hash,
        modules,
        panels,
    })
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
