//! The OS trash of the machine running the server.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use nerve_compat::url::encode_uri_component;

use crate::ServiceError;

const TIMEOUT: Duration = Duration::from_secs(120);

/// Paths travel in an environment variable so no quoting rule applies to them.
const WINDOWS_SCRIPT: &str = "$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName Microsoft.VisualBasic
foreach ($p in (ConvertFrom-Json $env:NERVE_TRASH_PATHS)) {
  if (Test-Path -LiteralPath $p -PathType Container) {
    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($p, 'OnlyErrorDialogs', 'SendToRecycleBin')
  } else {
    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p, 'OnlyErrorDialogs', 'SendToRecycleBin')
  }
}";

struct TrashCommand {
    command: &'static str,
    args: Vec<String>,
    env: Option<(&'static str, String)>,
}

/// The program that does it, where one does. `os` is a [`std::env::consts::OS`] value.
fn trash_command(os: &str, paths: &[String]) -> Option<TrashCommand> {
    let (command, mut args, env) = match os {
        "windows" => (
            "powershell.exe",
            ["-NoProfile", "-NonInteractive", "-Command", WINDOWS_SCRIPT]
                .map(String::from)
                .to_vec(),
            Some((
                "NERVE_TRASH_PATHS",
                serde_json::Value::from(paths.to_vec()).to_string(),
            )),
        ),
        "linux" => ("gio", vec!["trash".to_string(), "--".to_string()], None),
        _ => return None,
    };
    if os != "windows" {
        args.extend_from_slice(paths);
    }
    Some(TrashCommand { command, args, env })
}

fn failed(detail: &str) -> ServiceError {
    ServiceError::new(
        500,
        "TRASH_FAILED",
        format!("Could not move to trash: {detail}"),
    )
}

/// Moves absolute paths into the trash. Without `gio`, Linux uses the home trash
/// directory of the freedesktop specification.
pub async fn move_to_trash(paths: &[String]) -> Result<(), ServiceError> {
    let os = std::env::consts::OS;
    let Some(trash) = trash_command(os, paths) else {
        return native_trash(os, paths).await;
    };
    let mut command = tokio::process::Command::new(trash.command);
    command
        .args(&trash.args)
        .envs(trash.env)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let line = || {
        format!(
            "Command failed: {} {}\n",
            trash.command,
            trash.args.join(" ")
        )
    };
    match tokio::time::timeout(TIMEOUT, command.output()).await {
        Err(_) => Err(failed(&line())),
        Ok(Err(error)) if os == "linux" && error.kind() == io::ErrorKind::NotFound => {
            let paths = paths.to_vec();
            tokio::task::spawn_blocking(move || {
                move_into_xdg(&paths, &xdg_trash_directory(), SystemTime::now())
            })
            .await
            .map_err(|error| failed(&error.to_string()))?
            .map_err(|error| failed(&error.to_string()))
        }
        Ok(Err(error)) => Err(failed(&error.to_string())),
        Ok(Ok(output)) if output.status.success() => Ok(()),
        Ok(Ok(output)) if output.stderr.is_empty() => Err(failed(&line())),
        Ok(Ok(output)) => Err(failed(nerve_compat::text::trim(&String::from_utf8_lossy(
            &output.stderr,
        )))),
    }
}

/// macOS has a system call for it, which moves a link itself and needs no
/// permission to control Finder.
#[cfg(target_os = "macos")]
async fn native_trash(_os: &str, paths: &[String]) -> Result<(), ServiceError> {
    let paths = paths.to_vec();
    tokio::task::spawn_blocking(move || macos::trash(&paths))
        .await
        .map_err(|error| failed(&error.to_string()))?
        .map_err(|error| failed(&error.to_string()))
}

#[cfg(not(target_os = "macos"))]
async fn native_trash(os: &str, _paths: &[String]) -> Result<(), ServiceError> {
    Err(ServiceError::new(
        501,
        "TRASH_UNSUPPORTED",
        format!("Moving to trash is not supported on {os}."),
    ))
}

fn xdg_trash_directory() -> PathBuf {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.to_string_lossy().starts_with('/'))
        .unwrap_or_else(|| {
            std::env::home_dir()
                .unwrap_or_default()
                .join(".local")
                .join("share")
        });
    data_home.join("Trash")
}

/// `YYYY-MM-DDThh:mm:ss` in local time, as the freedesktop trash spec asks.
#[cfg(unix)]
fn deletion_date(time: SystemTime) -> io::Result<String> {
    let seconds = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    let seconds = libc::time_t::try_from(seconds).map_err(io::Error::other)?;
    // SAFETY: `tm` is plain data, and localtime_r writes only into it.
    let tm = unsafe {
        let mut tm = std::mem::zeroed::<libc::tm>();
        if libc::localtime_r(&seconds, &mut tm).is_null() {
            return Err(io::Error::last_os_error());
        }
        tm
    };
    Ok(format!(
        "{}-{:02}-{:02}T{:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    ))
}

/// Never reached: only Linux falls back to the home trash.
#[cfg(not(unix))]
fn deletion_date(_time: SystemTime) -> io::Result<String> {
    Err(io::ErrorKind::Unsupported.into())
}

fn private_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// Writes the `.trashinfo` file exclusively, which reserves the trashed name.
fn reserve(info: &Path, name: &str) -> io::Result<(String, PathBuf, fs::File)> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut attempt = 0_u32;
    loop {
        let candidate = match attempt {
            0 => name.to_string(),
            _ => format!("{name}.{}", attempt + 1),
        };
        let path = info.join(format!("{candidate}.trashinfo"));
        match options.open(&path) {
            Ok(file) => return Ok((candidate, path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
            Err(error) => return Err(error),
        }
    }
}

/// Copies without following links and without replacing anything.
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(from)?;
    if metadata.is_symlink() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(fs::read_link(from)?, to);
        #[cfg(not(unix))]
        return Err(io::ErrorKind::Unsupported.into());
    }
    if metadata.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        return fs::set_permissions(to, metadata.permissions());
    }
    if !metadata.is_file() {
        return Err(io::Error::other("cannot copy a special file"));
    }
    if fs::symlink_metadata(to).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::copy(from, to).map(drop)
}

fn move_entry(path: &Path, target: &Path) -> io::Result<()> {
    match fs::rename(path, target) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy_tree(path, target)?;
            if fs::symlink_metadata(path)?.is_dir() {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            }
        }
        result => result,
    }
}

fn move_into_xdg(paths: &[String], trash: &Path, now: SystemTime) -> io::Result<()> {
    let files = trash.join("files");
    let info = trash.join("info");
    private_directory(&files)?;
    private_directory(&info)?;
    let date = deletion_date(now)?;
    for path in paths {
        let name = Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let (candidate, info_path, mut file) = reserve(&info, name)?;
        let encoded: Vec<String> = path.split('/').map(encode_uri_component).collect();
        let body = format!(
            "[Trash Info]\nPath={}\nDeletionDate={date}\n",
            encoded.join("/")
        );
        file.write_all(body.as_bytes())?;
        drop(file);
        if let Err(error) = move_entry(Path::new(path), &files.join(candidate)) {
            let _ = fs::remove_file(info_path);
            return Err(error);
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[path = "trash_macos.rs"]
mod macos;

#[cfg(test)]
#[path = "tests/trash.rs"]
mod tests;
