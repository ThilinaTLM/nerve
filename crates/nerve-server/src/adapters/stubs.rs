//! Neighbours of the engine that are not wired yet: git remotes (area 09) and titles.

use async_trait::async_trait;
use nerve_core::ports::{
    GitRemotes,
    TitleSettings, TitleSettingsSource,
};

pub struct Stubs;

#[async_trait]
impl GitRemotes for Stubs {
    async fn remotes(&self, _project_id: &str) -> Vec<String> {
        Vec::new()
    }
}

impl TitleSettingsSource for Stubs {
    fn title_settings(&self) -> TitleSettings {
        TitleSettings::default()
    }
}
