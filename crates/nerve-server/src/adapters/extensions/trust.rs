//! The trusted-resource records as installed extensions read and write them.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::ports::ProjectLookup;
use nerve_config::trust::TrustStore;
use nerve_contracts::{TrustDecision, TrustState, TrustedResourceKind, TrustedResourceStatus};
use nerve_extensions::catalog::{ExtensionTrust, Review};
use serde_json::{Value, json};

use crate::adapters::facts::Facts;

pub struct Trust {
    pub store: TrustStore,
    pub facts: Arc<Facts>,
}

#[async_trait]
impl ExtensionTrust for Trust {
    fn review(&self, project_id: Option<&str>, folder: &str, content_digest: &str) -> Review {
        let kind = TrustedResourceKind::Extension;
        let state: TrustState = self.store.state(kind, project_id, folder, content_digest);
        let approved_grants = self
            .store
            .find(kind, project_id, folder)
            .ok()
            .flatten()
            .filter(|row| row.status == TrustedResourceStatus::Trusted)
            .and_then(|row| row.grants)
            .and_then(|grants| serde_json::to_value(grants).ok());
        Review {
            state,
            approved_grants,
        }
    }

    async fn trust(
        &self,
        project_id: Option<&str>,
        folder: &str,
        name: &str,
        content_digest: &str,
        grants: Value,
    ) -> Result<(), String> {
        let decision: TrustDecision = serde_json::from_value(json!({
            "kind": "extension",
            "projectId": project_id,
            "resourceKey": folder,
            "name": name,
            "contentDigest": content_digest,
            "status": "trusted",
            "grants": grants,
        }))
        .map_err(|error| error.to_string())?;
        self.store
            .decide(decision, None)
            .await
            .map(drop)
            .map_err(|error| error.to_string())
    }

    fn project_id_of(&self, project_dir: &Path) -> Option<String> {
        let wanted = project_dir.to_string_lossy();
        let wanted = wanted.trim_end_matches('/');
        self.facts
            .projects()
            .into_iter()
            .find(|project| project.directory.trim_end_matches('/') == wanted)
            .map(|project| project.id)
    }
}
