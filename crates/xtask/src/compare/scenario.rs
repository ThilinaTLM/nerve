//! Scenario files: what to set up, what the model answers, what to do and which
//! differences are approved.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::fake_provider::script::Rule;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scenario {
    #[serde(skip)]
    pub name: String,
    /// Other files merged in before this one: their rules, steps and lists come first.
    #[serde(default)]
    pub include: Vec<String>,
    /// Operations and routes needed besides those the steps call.
    #[serde(default)]
    pub needs: Vec<String>,
    /// Run once on the reference to build the fixture home.
    #[serde(default)]
    pub setup: Vec<Value>,
    #[serde(default)]
    pub provider: Vec<Rule>,
    #[serde(default)]
    pub steps: Vec<Value>,
    #[serde(default)]
    pub approved: Vec<Approval>,
    #[serde(default)]
    pub normalize: Vec<Normalize>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Approval {
    /// `surface/segment/…`; `*` is one segment, `**` the rest.
    pub at: String,
    pub kind: String,
    pub reason: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub approved_by: Option<String>,
}

/// A replacement that needs a reason, for values that differ from run to run.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Normalize {
    /// Same selector as [`Approval::at`].
    pub at: String,
    /// `ignore` (the value becomes `<ignored>`), `unordered` (a list is
    /// sorted), `lastOnly` (a list keeps its last item), `join` (pieces of one
    /// live text become one notice) or `drop` (removed).
    pub rule: String,
    /// Required, for the reader of the file.
    #[allow(dead_code)]
    pub reason: String,
}

fn read(path: &Path) -> Result<Scenario, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    json5::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Loads a scenario and what it includes. Paths are relative to the file.
pub fn load(path: &Path, root: &Path) -> Result<Scenario, String> {
    let mut merged = Scenario::default();
    merge(path, &mut merged, 0)?;
    merged.name = path
        .strip_prefix(root)
        .unwrap_or(path)
        .with_extension("")
        .to_string_lossy()
        .replace('\\', "/");
    for approval in &merged.approved {
        check_approval(approval).map_err(|e| format!("{}: {e}", merged.name))?;
    }
    Ok(merged)
}

fn merge(path: &Path, into: &mut Scenario, depth: usize) -> Result<(), String> {
    if depth > 4 {
        return Err(format!("{}: includes nest too deeply", path.display()));
    }
    let scenario = read(path)?;
    let directory = path.parent().unwrap_or(Path::new("."));
    for include in &scenario.include {
        merge(&directory.join(include), into, depth + 1)?;
    }
    into.needs.extend(scenario.needs);
    into.setup.extend(scenario.setup);
    // The including file's rules win: they are tried first.
    let mut rules = scenario.provider;
    rules.append(&mut into.provider);
    into.provider = rules;
    into.steps.extend(scenario.steps);
    into.approved.extend(scenario.approved);
    into.normalize.extend(scenario.normalize);
    Ok(())
}

fn check_approval(approval: &Approval) -> Result<(), String> {
    let at = &approval.at;
    if at
        .split('/')
        .filter(|s| !s.is_empty() && *s != "**")
        .count()
        < 2
    {
        return Err(format!("approval `{at}` covers a whole surface"));
    }
    if approval.reason.trim().is_empty() || approval.reference.trim().is_empty() {
        return Err(format!("approval `{at}` needs a reason and a ref"));
    }
    if approval.kind == "drop" && approval.approved_by.is_none() {
        return Err(format!(
            "approval `{at}` drops behaviour: approvedBy is missing"
        ));
    }
    Ok(())
}

/// Every `.json5` below `root` that is a scenario: names starting with `_` are
/// only included by others.
pub fn all(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                pending.push(path);
            } else if name.ends_with(".json5") && !name.starts_with('_') {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The operations the steps call, nested ones included.
pub fn operations(steps: &[Value], into: &mut Vec<String>) {
    for step in steps {
        if let Some(method) = step["rpc"]["method"].as_str() {
            into.push(method.to_owned());
        }
        if let Some(nested) = step["do"].as_array() {
            operations(nested, into);
        }
    }
}

#[cfg(test)]
#[path = "tests/scenario.rs"]
mod tests;
