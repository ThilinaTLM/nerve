//! Old project files are only listed; they are never decoded or used as configuration.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nerve_storage::paths::normalize;

use super::files::project_path;
use crate::error::{ConfigError, Result};

/// `*` matches any run of characters; everything else is literal.
fn matches(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

fn ignorable(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied
    )
}

/// The files under `<directory>/.nerve` that match the patterns, sorted.
pub async fn find_legacy_files(directory: &Path, patterns: &[String]) -> Result<Vec<PathBuf>> {
    let root = normalize(&std::path::absolute(directory)?).join(".nerve");
    let mut files = BTreeSet::new();
    for pattern in patterns {
        let target = normalize(&root.join(pattern));
        if target == root || !target.starts_with(&root) {
            return Err(ConfigError::msg(
                "Legacy filenames must be under project .nerve",
            ));
        }
        // Only a filename wildcard is supported; a project is never scanned recursively.
        let relative = Path::new(pattern);
        let parent = relative.parent().unwrap_or(Path::new(""));
        if parent.to_string_lossy().contains('*') || pattern.contains(['?', '[', ']']) {
            return Err(ConfigError::msg("Unsupported legacy filename pattern"));
        }
        // An escaping directory link is never followed, also for discovery.
        if project_path(directory, &parent.join(".legacy-check"))
            .await
            .is_err()
        {
            continue;
        }
        let Some(folder) = target.parent() else {
            continue;
        };
        let name = target
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut names = Vec::new();
        if name.contains('*') {
            match tokio::fs::read_dir(folder).await {
                Ok(mut entries) => {
                    while let Some(entry) = entries.next_entry().await? {
                        names.push(entry.file_name().to_string_lossy().into_owned());
                    }
                }
                Err(error) if ignorable(&error) => {}
                Err(error) => return Err(error.into()),
            }
        } else {
            names.push(name.clone());
        }
        for entry in names.into_iter().filter(|entry| matches(&name, entry)) {
            let file = folder.join(entry);
            match tokio::fs::symlink_metadata(&file).await {
                Ok(data) if data.is_file() || data.file_type().is_symlink() => {
                    files.insert(file);
                }
                Ok(_) => {}
                Err(error) if ignorable(&error) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(files.into_iter().collect())
}
