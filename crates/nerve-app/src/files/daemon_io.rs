//! The [`ResourceLoader`] for the images of a rendered Markdown file. It reads
//! `/api/filesystem/media`, `/api/filesystem/file` and `/api/badge` through `nerve-client`, which holds the token, so a
//! remote daemon works the same.

use std::sync::Arc;

use gpui::{App, AppContext as _, Task};
use nerve_client::DaemonTarget;
use nerve_client::contracts::FilesystemFileQuery;

use super::previews::ResourceLoader;

pub struct DaemonLoader {
    pub target: DaemonTarget,
    pub project_id: String,
}

impl ResourceLoader for DaemonLoader {
    fn load(&self, path: &str, cx: &mut App) -> Task<anyhow::Result<Arc<[u8]>>> {
        let (target, project, path) = (
            self.target.clone(),
            self.project_id.clone(),
            path.to_string(),
        );
        cx.background_spawn(async move {
            // The media route has no SVG: a browser would run its scripts as
            // the daemon's page. It is text, so it comes as that.
            if path.to_ascii_lowercase().ends_with(".svg") {
                let query = FilesystemFileQuery {
                    line: None,
                    path,
                    project_id: project,
                };
                let file = nerve_client::file_content(&target, &query).await?;
                return match file.text {
                    Some(text) if !file.truncated => Ok(Arc::from(text.into_bytes())),
                    _ => anyhow::bail!("the SVG is too large"),
                };
            }
            let reply =
                nerve_client::media(&target, &project, &path, &Default::default(), |_, _| {})
                    .await?;
            Ok(Arc::from(reply.bytes))
        })
    }

    fn load_badge(&self, address: &str, cx: &mut App) -> Task<anyhow::Result<Arc<[u8]>>> {
        let (target, address) = (self.target.clone(), address.to_string());
        cx.background_spawn(async move {
            let bytes = nerve_client::get_badge(&target, &address).await?;
            Ok(Arc::from(bytes))
        })
    }
}
