//! Opening a path as a file tab: the entry point of links (transcript
//! Markdown, tool cards) and of the Files panel. The workspace installs the
//! opener; without one (previews, tests) a path opens in the system's
//! default app.

use std::path::Path;
use std::rc::Rc;

use gpui::{App, AppContext as _, Global};

use super::paths::is_windows_drive_root;
use crate::capabilities::capabilities;

type Opener = Rc<dyn Fn(&str, Option<u32>, &mut App)>;

/// Opens `(path, line)` in a file tab of the selected project.
pub struct FileOpener(pub Opener);

impl Global for FileOpener {}

/// Opens a local absolute (or project-relative) path at `line` in a file
/// tab.
pub fn open_path(path: &str, line: Option<u32>, cx: &mut App) {
    match cx.try_global::<FileOpener>().map(|o| o.0.clone()) {
        Some(opener) => opener(path, line, cx),
        None => crate::files::local::open_with_default_app(Path::new(path), cx),
    }
}

/// Installs the opener: absolute paths inside the selected project's
/// directory open by their project-relative name.
pub fn install_opener(hub: &gpui::Entity<crate::hub::Hub>, cx: &mut App) {
    let hub = hub.downgrade();
    cx.set_global(FileOpener(Rc::new(move |path, line, cx| {
        let _ = hub.update(cx, |hub, cx| {
            let directory = hub
                .selected_project(cx)
                .and_then(|id| hub.project(id, cx))
                .map(|p| p.directory.clone());
            let path = match directory {
                Some(directory) => project_path(&directory, path),
                None => path.to_string(),
            };
            hub.open_file(&path, line, cx);
        });
    })));
}

/// In a browser the file is shown or offered by the browser itself.
///
/// Remote daemon: downloads the file through the daemon (text through the
/// file route, media and PDFs through the media route) into this session's
/// temporary directory and opens that copy. Edits to a copy do not reach
/// the project.
pub fn open_copy(
    target: nerve_client::DaemonTarget,
    project_id: String,
    path: String,
    cx: &mut App,
) {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_string();
    cx.spawn(async move |cx| {
        let bytes = cx
            .background_spawn(async move { download(&target, &project_id, &path).await })
            .await;
        cx.update(|cx| match bytes {
            Ok((bytes, content_type)) => {
                if !capabilities().local_files {
                    if let Err(e) = crate::viewer::present(&name, &content_type, &bytes) {
                        tracing::error!("showing {name}: {e}");
                    }
                } else if let Err(e) = crate::files::local::open_copy(&name, &bytes, cx) {
                    tracing::error!("opening a copy of {name}: {e}");
                }
            }
            Err(e) => tracing::error!("downloading {name}: {e:#}"),
        });
    })
    .detach();
}

async fn download(
    target: &nerve_client::DaemonTarget,
    project_id: &str,
    path: &str,
) -> anyhow::Result<(Vec<u8>, String)> {
    if super::kind::media_kind(path).is_some() {
        let reply =
            nerve_client::media(target, project_id, path, &Default::default(), |_, _| {}).await?;
        let content_type = reply
            .content_type
            .unwrap_or_else(|| "application/octet-stream".into());
        return Ok((reply.bytes, content_type));
    }
    let file = nerve_client::file_content(
        target,
        &nerve_client::contracts::FilesystemFileQuery {
            line: None,
            path: path.to_string(),
            project_id: project_id.to_string(),
        },
    )
    .await?;
    match file.text {
        // Never a type the browser would run in the app's origin.
        Some(text) if !file.truncated => Ok((text.into_bytes(), "application/octet-stream".into())),
        _ => anyhow::bail!("{path} can't be downloaded"),
    }
}

/// The name the daemon expects for `path` in a project at `directory`:
/// project-relative when it is inside, unchanged otherwise (absolute outside
/// paths are read-only tabs). Windows paths differ in case without meaning it.
pub fn project_path(directory: &str, path: &str) -> String {
    let norm = |s: &str| s.replace('\\', "/");
    let (dir, path) = (norm(directory), norm(path));
    let dir = dir.trim_end_matches('/');
    if dir.is_empty() {
        return path;
    }
    let windows = is_windows_drive_root(&format!("{dir}/")) || dir.starts_with("//");
    let inside = path
        .get(..dir.len())
        .is_some_and(|start| start == dir || windows && start.to_lowercase() == dir.to_lowercase());
    match inside.then(|| &path[dir.len()..]) {
        Some("") => String::new(),
        Some(rest) if rest.starts_with('/') => rest.trim_start_matches('/').to_string(),
        _ => path,
    }
}

#[cfg(test)]
#[path = "tests/open.rs"]
mod tests;
