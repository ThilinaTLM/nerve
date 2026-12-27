//! Finding the git directory and the common directory of a working directory,
//! without `gix`: only `.git` and `commondir` are read.

use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use nerve_compat::text::trim_end;

const METADATA_MAX_BYTES: u64 = 8 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitIdentity {
    pub git_dir: PathBuf,
    /// Shared by linked worktrees, which share refs and object locks.
    pub common_dir: PathBuf,
}

/// `.` and `..` applied by name, as Node's `path.resolve` does.
pub(crate) fn resolve(base: &Path, path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in base.join(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

fn entry(path: &Path) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Never reads a device or FIFO: the open does not block, and the open file is
/// checked again, with the read itself capped.
fn read_metadata(path: &Path) -> Result<String, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|error| error.to_string())?;
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > METADATA_MAX_BYTES {
        return Err(
            "Git directory metadata must be a non-empty regular file of at most 8192 bytes"
                .to_string(),
        );
    }
    let mut bytes = Vec::new();
    file.take(METADATA_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.is_empty() || bytes.len() as u64 > METADATA_MAX_BYTES {
        return Err("Git directory metadata exceeds its byte limit or is empty".to_string());
    }
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    nerve_compat::path::realpath(path).map_err(|error| error.to_string())
}

pub fn canonical_git_identity(cwd: &Path) -> Result<GitIdentity, String> {
    let mut directory = canonical(cwd)?;
    loop {
        let marker = directory.join(".git");
        if let Some(found) = entry(&marker)? {
            let info = if found.is_symlink() {
                fs::metadata(&marker).map_err(|error| error.to_string())?
            } else {
                found
            };
            let mut git_dir = marker.clone();
            if !info.is_dir() {
                if !info.is_file() {
                    return Err(
                        "Git directory marker must be a directory or regular file".to_string()
                    );
                }
                let text = read_metadata(&marker)?;
                git_dir = match trim_end(&text).strip_prefix("gitdir: ") {
                    Some(target) if !target.is_empty() && !target.contains('\0') => {
                        resolve(&directory, Path::new(target))
                    }
                    _ => return Err("Invalid Git directory marker".to_string()),
                };
            }
            let git_dir = canonical(&git_dir)?;
            let common_file = git_dir.join("commondir");
            let common_dir = if entry(&common_file)?.is_some() {
                let text = read_metadata(&common_file)?;
                let common = trim_end(&text);
                if common.is_empty() || common.contains('\0') {
                    return Err("Invalid common Git directory marker".to_string());
                }
                canonical(&resolve(&git_dir, Path::new(common)))?
            } else {
                git_dir.clone()
            };
            return Ok(GitIdentity {
                git_dir,
                common_dir,
            });
        }
        if !directory.pop() {
            return Err("Not a Git repository".to_string());
        }
    }
}
