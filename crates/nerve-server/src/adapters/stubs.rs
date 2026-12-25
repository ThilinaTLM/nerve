//! Neighbours of the engine that do not exist yet: sub-agents (area 04),
//! background processes (area 10), git remotes (area 09) and titles.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_core::ports::{
    BackgroundProcess, Delegation, GitRemotes, PortError, PortResult, Processes, ResolvedProfile,
    TitleSettings, TitleSettingsSource,
};

pub struct Stubs;

#[async_trait]
impl Delegation for Stubs {
    async fn usable_profiles(&self, _parent: &str) -> PortResult<Vec<String>> {
        Ok(Vec::new())
    }

    async fn resolve_profile(&self, _parent: &str, _profile: &str) -> PortResult<ResolvedProfile> {
        Err(PortError::new(
            "Sub-agents are not available in this build.",
        ))
    }
}

#[async_trait]
impl Processes for Stubs {
    async fn reattach(&self, _process: &str) -> PortResult<Option<Arc<dyn BackgroundProcess>>> {
        Ok(None)
    }
}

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
