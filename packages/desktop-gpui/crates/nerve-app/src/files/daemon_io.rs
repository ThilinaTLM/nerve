//! The [`ResourceLoader`] for the images of a rendered Markdown file. It reads
//! `/api/filesystem/media` through `nerve-client`, which holds the token, so a
//! remote daemon works the same.

use std::sync::Arc;

use gpui::{App, AppContext as _, Task};
use nerve_client::DaemonTarget;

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
            let reply =
                nerve_client::media(&target, &project, &path, &Default::default(), |_, _| {})
                    .await?;
            Ok(Arc::from(reply.bytes))
        })
    }
}
