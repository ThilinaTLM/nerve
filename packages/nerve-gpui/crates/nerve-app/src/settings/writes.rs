//! Saves of `agent.json` that have to happen in order, or that directly follow
//! a change to a resource the file depends on.

use gpui::{App, Entity, Task};
use serde_json::Value;

use super::documents::AgentDocuments;
use super::layered::Layer;

/// One save of one layer's agent settings.
pub struct Write {
    pub layer: Layer,
    pub changes: Value,
    pub resets: Vec<String>,
}

/// Saves one after the other. The daemon refuses a save as `invalid` when a
/// resource it depends on (a profile, an MCP entry, an extension) changed while
/// it was validated, asking to retry: such a write is sent again `retries`
/// times, against the document read since. A conflict or any other refusal is
/// never sent again.
pub fn in_order(
    writes: Vec<Write>,
    retries: usize,
    documents: &Entity<AgentDocuments>,
    cx: &mut App,
) -> Task<()> {
    let documents = documents.clone();
    cx.spawn(async move |cx| {
        for write in writes {
            for _ in 0..=retries {
                let (changes, resets) = (write.changes.clone(), write.resets.clone());
                let save = documents.update(cx, |documents, cx| {
                    documents.save(write.layer, changes, resets, cx)
                });
                if save.await {
                    break;
                }
                let invalid = documents.read_with(cx, |documents, _| {
                    documents
                        .error(write.layer)
                        .is_some_and(|e| e.starts_with("Configuration invalid."))
                });
                if !invalid {
                    break;
                }
            }
        }
    })
}
