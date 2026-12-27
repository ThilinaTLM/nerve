//! Effective configuration as a client sees it (`ConfigurationDocumentSource` and
//! `EffectiveAgentView`).

use serde_json::{Value, json};

use super::service::{AgentService, Effective, Layer};
use crate::error::Result;

pub fn document_source(layer: &Layer) -> Value {
    let scope = match &layer.target {
        super::documents::Target::User => json!({"scope": "user"}),
        super::documents::Target::Project(id) => json!({"scope": "project", "projectId": id}),
        super::documents::Target::Conversation { id, .. } => {
            json!({"scope": "conversation", "conversationId": id})
        }
    };
    json!({
        "scope": scope,
        "path": layer.path,
        "generation": layer.generation,
        "revision": layer.revision,
        "digest": layer.digest,
    })
}

impl AgentService {
    pub async fn effective_view(&self, conversation_id: &str) -> Result<Value> {
        Ok(match self.effective(conversation_id).await? {
            Effective::Unavailable {
                conversation_id,
                diagnostics,
            } => json!({
                "status": "unavailable",
                "conversationId": conversation_id,
                "diagnostics": diagnostics,
            }),
            Effective::Available {
                conversation_id,
                child,
                resolution,
                diagnostics,
                sources,
            } => {
                let applied = sources
                    .iter()
                    .find(|layer| layer.target.name() == "conversation")
                    .and_then(|layer| layer.document.get("appliedProfile"));
                json!({
                    "status": "available",
                    "conversationId": conversation_id,
                    "role": if child { "child" } else { "lead" },
                    "appliedProfile": applied,
                    "resolution": resolution.to_json(),
                    "diagnostics": diagnostics,
                    "sources": sources.iter().map(document_source).collect::<Vec<_>>(),
                })
            }
        })
    }
}
