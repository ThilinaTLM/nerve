use std::path::{Component, Path, PathBuf, Prefix};

use nerve_contracts::{StaticToolRisk, ToolRisk};
use nerve_process::shell::Platform;
use serde_json::{Value, json};

use super::PolicyError;
use crate::catalog::{Catalog, PermissionMetadata, argument_errors, normalize_arguments};
use crate::compat_js::PolicyHost;
use crate::exec::path::{existing_realpath, resolve, resolve_read_path, resolve_tool_path};

/// The directories path targets are named after.
#[derive(Debug, Clone)]
pub struct PermissionRoots {
    pub project: PathBuf,
    pub nerve_home: PathBuf,
    pub nerve_data: PathBuf,
    pub plans: PathBuf,
}

/// A `quick_script` SDK operation checked by name (`jira.issues.create`).
#[derive(Debug, Clone)]
pub struct Operation {
    pub namespace: String,
    /// The extension that contributes the namespace; its id is a second permission group.
    pub extension_id: Option<String>,
    pub base_risk: StaticToolRisk,
}

#[derive(Debug, Clone)]
pub struct PermissionRequest {
    pub tool_name: String,
    pub args: Value,
    pub primary_argument: Option<Value>,
    /// Targets as their contract JSON, the primary one first.
    pub targets: Vec<Value>,
    pub project_id: Option<String>,
    pub conversation_id: String,
    pub operation: Option<Operation>,
    /// What rules can filter the tool on, as the catalog had it when the call arrived.
    pub metadata: PermissionMetadata,
    /// The risk of this call's arguments, for tools whose rules match on it.
    pub argument_risk: Option<ToolRisk>,
    /// A path target may name a file that path rules know under another spelling.
    pub ambiguous_path: bool,
}

impl PermissionRequest {
    /// Tools whose rules match on the risk of the call, not on a fixed category.
    pub(super) fn base_risk(&self) -> StaticToolRisk {
        if let Some(operation) = &self.operation {
            return operation.base_risk;
        }
        if !matches!(self.tool_name.as_str(), "async_bash" | "quick_script") {
            return self.metadata.base_risk;
        }
        match self.argument_risk {
            Some(ToolRisk::Read) => StaticToolRisk::Read,
            Some(ToolRisk::ExternalRead) => StaticToolRisk::ExternalRead,
            Some(ToolRisk::WorkspaceWrite) => StaticToolRisk::Write,
            Some(ToolRisk::ExternalWrite) => StaticToolRisk::ExternalWrite,
            Some(ToolRisk::Destructive) => StaticToolRisk::Destructive,
            _ => StaticToolRisk::Unknown,
        }
    }

    pub(super) fn groups(&self) -> Vec<&str> {
        match &self.operation {
            Some(operation) => {
                let mut groups = vec![operation.namespace.as_str()];
                groups.extend(
                    operation
                        .extension_id
                        .as_deref()
                        .filter(|id| *id != operation.namespace),
                );
                groups
            }
            None => self.metadata.groups.iter().map(String::as_str).collect(),
        }
    }
}

pub struct NormalizeInput<'a> {
    pub tool_name: &'a str,
    pub args: Value,
    pub roots: &'a PermissionRoots,
    /// Defaults to the project root.
    pub cwd: Option<&'a Path>,
    pub project_id: Option<String>,
    pub conversation_id: String,
    /// The project directory whose extension tools the call may name.
    pub tool_scope: Option<&'a str>,
    /// Required for `quick_script`, which its owner classifies.
    pub argument_risk: Option<ToolRisk>,
}

pub fn normalize_request(
    catalog: &Catalog,
    host: &PolicyHost,
    input: NormalizeInput<'_>,
) -> Result<PermissionRequest, PolicyError> {
    let name = input.tool_name;
    let definition = catalog.require(name, input.tool_scope)?;
    let metadata = definition.permission_metadata.clone();
    let args = normalize_arguments(&definition, input.args);
    if let Some(errors) = argument_errors(host, &definition, &args)? {
        return Err(PolicyError::Request(errors));
    }
    let primary_argument = metadata
        .primary_arguments
        .iter()
        .find_map(|key| args.get(key))
        .cloned();
    let cwd = input.cwd.unwrap_or(&input.roots.project);
    let (targets, ambiguous_path) = targets(name, &args, input.roots, cwd)?;
    let needs_target = metadata
        .target_kinds
        .iter()
        .any(|kind| kind.as_str() != "whole_tool");
    if needs_target && targets.is_empty() {
        return Err(PolicyError::Request(format!(
            "Required permission targets could not be derived for {name}."
        )));
    }
    let argument_risk = match name {
        "async_bash" => Some(catalog.classify_risk(host, &definition, &args)),
        "quick_script" => Some(input.argument_risk.ok_or_else(|| {
            PolicyError::Request(format!(
                "{name}: the request needs argumentRisk (classifyToolRiskAsync) before evaluation."
            ))
        })?),
        _ => None,
    };
    Ok(PermissionRequest {
        tool_name: name.to_owned(),
        args,
        primary_argument,
        targets,
        project_id: input.project_id,
        conversation_id: input.conversation_id,
        operation: None,
        metadata,
        argument_risk,
        ambiguous_path,
    })
}

fn targets(
    tool: &str,
    args: &Value,
    roots: &PermissionRoots,
    cwd: &Path,
) -> Result<(Vec<Value>, bool), PolicyError> {
    let argument = |key: &str| args.get(key);
    let paths = |values: Option<&Value>, access, scope, cwd: &Path| {
        let values = match values {
            Some(Value::Array(values)) => values.iter().collect(),
            Some(value) => vec![value],
            None => Vec::new(),
        };
        let written = values
            .iter()
            .filter_map(|value| value.as_str())
            .filter(|path| !nerve_compat::text::trim(path).is_empty())
            .map(|path| resolve_tool_path(cwd, path))
            .collect();
        path_targets(written, access, scope, roots)
    };
    match tool {
        // `read` opens the first spelling that exists, so the rules judge that one.
        "read" => match argument("path").and_then(|path| resolve_read_path(cwd, path).ok()) {
            Some(found) => path_targets(vec![found], "read", "exact", roots),
            None => paths(argument("path"), "read", "exact", cwd),
        },
        "edit" | "write" => paths(argument("path"), "write", "exact", cwd),
        "grep" if argument("paths").is_some() => paths(argument("paths"), "read", "tree", cwd),
        "grep" | "find" | "ls" => {
            let here = json!(".");
            let value = match argument("path") {
                None => &here,
                Some(Value::String(path)) if nerve_compat::text::trim(path).is_empty() => &here,
                Some(value) => value,
            };
            paths(Some(value), "read", "tree", cwd)
        }
        "plan_present" => paths(argument("file_path"), "read", "exact", &roots.plans),
        "web_fetch" if argument("url").is_some_and(Value::is_string) => {
            let url = args["url"].as_str().unwrap_or_default();
            let url = nerve_net::Url::parse(url)
                .map_err(|_| PolicyError::Request("Invalid URL".to_owned()))?;
            let target = json!({ "kind": "url", "normalizedUrl": url.as_str(), "access": "read" });
            Ok((vec![target], false))
        }
        _ => Ok((vec![json!({ "kind": "whole_tool" })], false)),
    }
}

fn io_error(path: &Path, error: std::io::Error) -> PolicyError {
    let path = path.to_string_lossy();
    PolicyError::Request(nerve_compat::fs_error::node_fs_error(
        &error,
        "realpath",
        Some(&path),
        None,
    ))
}

fn real(path: &Path) -> Result<PathBuf, PolicyError> {
    existing_realpath(path).map_err(|error| io_error(path, error))
}

/// The targets of resolved paths, and whether one of them is ambiguous.
fn path_targets(
    paths: Vec<PathBuf>,
    access: &str,
    scope: &str,
    roots: &PermissionRoots,
) -> Result<(Vec<Value>, bool), PolicyError> {
    let mut targets = Vec::new();
    let mut ambiguous = false;
    for written in paths {
        let absolute = real(&written)?;
        let found = rooted(&absolute, roots)?;
        ambiguous |= [&written, &absolute].iter().any(|path| {
            let path = path.to_string_lossy();
            ambiguous_spelling(&path, found.is_some(), Platform::current())
        });
        targets.push(match found {
            Some((root, relative)) => json!({
                "kind": "path", "access": access, "scope": scope,
                "root": root, "relativePath": relative,
            }),
            None => json!({
                "kind": "path", "access": access, "scope": scope,
                "absolutePath": absolute.to_string_lossy(),
            }),
        });
    }
    Ok((targets, ambiguous))
}

/// Whether the absolute `path` can reach a file under a name that path rules do not see:
/// an NTFS stream, a name Windows strips, or a second route to the disk outside every
/// root (`rooted` is false).
pub(super) fn ambiguous_spelling(path: &str, rooted: bool, platform: Platform) -> bool {
    match platform {
        Platform::Linux => false,
        Platform::MacOs => {
            let lower = path.to_lowercase();
            !rooted && (lower.starts_with("/system/volumes/data/") || lower.starts_with("/.vol/"))
        }
        Platform::Windows => {
            let path = path.replace('/', "\\");
            let (share, rest) = if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
                (true, rest)
            } else if let Some(rest) = path.strip_prefix(r"\\?\") {
                (false, rest)
            } else if path.starts_with(r"\\.\") {
                return true;
            } else if let Some(rest) = path.strip_prefix(r"\\") {
                (true, rest)
            } else {
                (false, path.as_str())
            };
            let rest = if share {
                rest
            } else {
                match rest.as_bytes() {
                    [drive, b':', ..] if drive.is_ascii_alphabetic() => &rest[2..],
                    // A volume by its id.
                    _ => return true,
                }
            };
            // A share can be this machine's own disk (`\\localhost\C$`).
            (share && !rooted)
                || rest
                    .split('\\')
                    .any(|name| name.contains(':') || name.ends_with(['.', ' ']))
        }
    }
}

/// The most specific root that contains `path`, and the rest of the path with `/`.
fn rooted(
    path: &Path,
    roots: &PermissionRoots,
) -> Result<Option<(&'static str, String)>, PolicyError> {
    let mut candidates = Vec::new();
    for (name, root) in [
        ("project", &roots.project),
        ("nerve_home", &roots.nerve_home),
        ("nerve_data", &roots.nerve_data),
        ("plans", &roots.plans),
    ] {
        candidates.push((name, real(&resolve(root, ""))?));
    }
    candidates.sort_by_key(|(_, root)| {
        std::cmp::Reverse(nerve_compat::utf16::len(&root.to_string_lossy()))
    });
    Ok(candidates.into_iter().find_map(|(name, root)| {
        let rest = strip_root(path, &root)?;
        Some((name, rest))
    }))
}

fn strip_root(path: &Path, root: &Path) -> Option<String> {
    let mut rest = path.components();
    for expected in root.components() {
        let found = rest.next()?;
        if !same_component(found, expected) {
            return None;
        }
    }
    let parts: Vec<_> = rest.map(|c| c.as_os_str().to_string_lossy()).collect();
    Some(parts.join("/"))
}

/// Windows paths compare without case, as `path.win32.relative` does, and `\\?\C:` is the
/// drive `C:`: a path too long for the plain form keeps that prefix.
fn same_component(found: Component<'_>, expected: Component<'_>) -> bool {
    if found == expected {
        return true;
    }
    if !cfg!(windows) {
        return false;
    }
    let text = |component: Component<'_>| {
        let name = match component {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                    format!("{}:", char::from(drive))
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
                    "\\\\{}\\{}",
                    server.to_string_lossy(),
                    share.to_string_lossy()
                ),
                _ => component.as_os_str().to_string_lossy().into_owned(),
            },
            other => other.as_os_str().to_string_lossy().into_owned(),
        };
        name.to_lowercase()
    };
    text(found) == text(expected)
}
