//! Confinement under `<project>/.nerve`, exact-byte backups and the never-stolen lock.

use std::path::{Component, Path, PathBuf};

use nerve_storage::files::synchronize_directory;
use nerve_storage::paths::normalize;

use crate::error::{ConfigError, Result};
use crate::store::digest_bytes;

pub async fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn assert_within(root: &Path, target: &Path) -> Result<()> {
    if target.starts_with(root) {
        return Ok(());
    }
    Err(ConfigError::msg(
        "Symlinked configuration path escapes its owning root; remove the link manually and reload",
    ))
}

/// `realpath` of the longest existing part, with the missing rest appended.
async fn resolve_existing(path: &Path) -> Result<PathBuf> {
    let mut missing = Vec::new();
    let mut current = path.to_path_buf();
    loop {
        match tokio::fs::canonicalize(&current)
            .await
            .map(nerve_compat::path::plain)
        {
            Ok(mut resolved) => {
                resolved.extend(missing.iter().rev());
                return Ok(resolved);
            }
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            Err(error) => {
                let link = tokio::fs::symlink_metadata(&current).await;
                if link.is_ok_and(|data| data.file_type().is_symlink()) {
                    return Err(ConfigError::msg(
                        "Dangling configuration link; remove it manually and reload",
                    ));
                }
                let Some(name) = current.file_name() else {
                    return Err(error.into());
                };
                missing.push(name.to_owned());
                current.pop();
            }
        }
    }
}

/// The real path of `<directory>/.nerve/<path>`, which must stay under `.nerve` after
/// resolving links.
pub async fn project_path(directory: &Path, path: &Path) -> Result<PathBuf> {
    let directory = std::path::absolute(directory)?;
    let directory = normalize(&directory);
    let root = directory.join(".nerve");
    let target = normalize(&root.join(path));
    let inside = target.strip_prefix(&root).is_ok_and(|local| {
        local.components().next().is_some()
            && !local.components().any(|part| part == Component::ParentDir)
    });
    if !inside {
        return Err(ConfigError::msg(
            "Configuration path must be under project .nerve",
        ));
    }
    let actual_project = resolve_existing(&directory).await?;
    let actual_root = resolve_existing(&root).await?;
    assert_within(&actual_project, &actual_root)?;
    let actual_target = resolve_existing(&target).await?;
    assert_within(&actual_root, &actual_target)?;
    Ok(actual_target)
}

/// Where `<directory>/.nerve/<local>` is when nothing below `directory` is a link: what
/// [`project_path`] returns for such a file, also for a directory that is reached through a
/// link or typed in another letter case.
pub async fn link_free_path(directory: &Path, local: &Path) -> Result<PathBuf> {
    let directory = normalize(&std::path::absolute(directory)?);
    let mut path = resolve_existing(&directory).await?;
    path.push(".nerve");
    path.extend(local.components());
    Ok(path)
}

/// Keeps the original bytes outside the project before they are replaced or removed.
pub async fn quarantine(home: &Path, project_id: &str, path: &Path, source: &[u8]) -> Result<()> {
    let target = home
        .join("quarantine")
        .join("project-configuration")
        .join(digest_bytes(project_id.as_bytes()))
        .join(digest_bytes(path.to_string_lossy().as_bytes()))
        .join(format!("{}.original", digest_bytes(source)));
    let source = source.to_vec();
    tokio::task::spawn_blocking(move || write_exclusive(&target, &source))
        .await
        .map_err(|error| ConfigError::msg(error.to_string()))?
}

fn write_exclusive(target: &Path, source: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = target.parent().unwrap_or(target);
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(parent)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = match options.open(target) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            if std::fs::read(target)? != source {
                return Err(ConfigError::msg("Quarantine original differs from source"));
            }
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    };
    file.write_all(source)?;
    file.sync_all()?;
    synchronize_directory(target)?;
    Ok(())
}

/// `<file>.lock`, created exclusively and never stolen. Dropping releases it, only if it is
/// still the file this holder created.
#[derive(Debug)]
pub struct FileLock {
    path: PathBuf,
    file: std::fs::File,
}

impl FileLock {
    pub async fn acquire(target: &Path) -> Result<Self> {
        let mut lock = target.as_os_str().to_owned();
        lock.push(".lock");
        let lock = PathBuf::from(lock);
        if let Some(parent) = target.parent() {
            let mut builder = tokio::fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            builder.mode(0o700);
            builder.create(parent).await?;
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(&lock) {
            Ok(file) => Ok(Self { path: lock, file }),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(ConfigError::Coded {
                    status: 409,
                    code: "PROJECT_CONFIGURATION_BUSY",
                    message: format!(
                        "Cannot exclusively lock project configuration {}: another writer may be active. Refresh and retry. A leftover crash lock requires quiescing all writers before manually removing {}; locks are never automatically stolen.",
                        target.display(),
                        lock.display()
                    ),
                    retryable: true,
                })
            }
            Err(error) => Err(error.into()),
        }
    }

    fn is_own(&self) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            match (self.file.metadata(), std::fs::symlink_metadata(&self.path)) {
                (Ok(held), Ok(current)) => {
                    held.dev() == current.dev() && held.ino() == current.ino()
                }
                _ => false,
            }
        }
        // An open file cannot be replaced by another process here.
        #[cfg(not(unix))]
        {
            let _ = &self.file;
            true
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        if self.is_own() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
