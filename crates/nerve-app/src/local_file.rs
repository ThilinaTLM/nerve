//! Files of this machine that the user attaches to a prompt. A browser has its
//! own (`browser/local_file.rs`).

use std::path::PathBuf;

use anyhow::{Result, bail};
use futures::FutureExt as _;
use gpui::{App, AsyncApp, PathPromptOptions};

use crate::files::local::daemon_is_local;

pub struct LocalFile(PathBuf);

impl LocalFile {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn name(&self) -> String {
        self.0
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Where the daemon finds this file, when it runs on this machine.
    pub fn daemon_path(&self) -> Option<PathBuf> {
        daemon_is_local().then(|| self.0.clone())
    }

    /// The type and bytes. The daemon goes by the name's extension.
    pub async fn read(self, max_bytes: usize, cx: &AsyncApp) -> Result<(String, Vec<u8>)> {
        let read = move || {
            let info = std::fs::metadata(&self.0)?;
            if info.is_dir() {
                bail!("Folders cannot be attached.");
            }
            if info.len() > max_bytes as u64 {
                bail!("{}", too_large(max_bytes));
            }
            Ok(("application/octet-stream".into(), std::fs::read(&self.0)?))
        };
        cx.background_executor().spawn(async move { read() }).await
    }
}

/// The Android picker hands over a copy in the app's cache, in a folder of its
/// own, which nobody else removes.
#[cfg(target_os = "android")]
impl Drop for LocalFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        if let Some(folder) = self.0.parent() {
            let _ = std::fs::remove_dir(folder);
        }
    }
}

pub fn too_large(max_bytes: usize) -> String {
    format!("Files must be {} MiB or smaller.", max_bytes / 1024 / 1024)
}

/// Lets the user choose files; none when they cancel.
pub fn pick(cx: &App) -> impl Future<Output = Result<Vec<LocalFile>>> + use<> {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: true,
        prompt: Some("Attach".into()),
    });
    paths.map(|paths| {
        let paths = paths.unwrap_or(Ok(None))?.unwrap_or_default();
        Ok(paths.into_iter().map(LocalFile).collect())
    })
}

#[cfg(test)]
#[path = "tests/local_file.rs"]
mod tests;
