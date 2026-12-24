//! The files a projection needs, loaded before it.

use super::projection::{ProjectionOptions, select_context_events};
use crate::engine::Engine;
use crate::error::Result;
use crate::event::Event;
use crate::store;
use nerve_contracts::{ConversationEventType, LlmRepresentation};
use std::collections::HashMap;

fn responses(path: &[Event]) -> Result<Vec<&Event>> {
    let (_, events) = select_context_events(path)?;
    Ok(events
        .into_iter()
        .filter(|event| {
            event.kind == ConversationEventType::ToolCallResponse
                && event.llm_representation != LlmRepresentation::None
        })
        .collect())
}

impl Engine {
    /// The images named by agent projections and the output files of cleared results.
    pub(crate) async fn load_projection(
        &self,
        path: &[Event],
        options: &mut ProjectionOptions,
    ) -> Result<()> {
        let mut images = HashMap::new();
        for event in responses(path)? {
            let blocks = event.payload["agentProjection"].as_array();
            for block in blocks.into_iter().flatten() {
                if block["type"] == "image"
                    && let Some(id) = block["assetId"].as_str()
                    && !images.contains_key(id)
                {
                    let data = nerve_compat::base64::encode(&self.read_asset(id).await?);
                    images.insert(id.to_owned(), data);
                }
            }
        }
        options.images = Some(images);
        self.load_output_paths(path, options).await
    }

    /// By response: the readable file that holds the call's full output.
    pub(crate) async fn load_output_paths(
        &self,
        path: &[Event],
        options: &mut ProjectionOptions,
    ) -> Result<()> {
        let wanted: Vec<(String, Vec<String>)> = responses(path)?
            .into_iter()
            .map(|event| {
                let ids = event.payload["assetIds"].as_array();
                let ids = ids
                    .into_iter()
                    .flatten()
                    .filter_map(|id| id.as_str().map(str::to_owned))
                    .collect();
                (event.id.clone(), ids)
            })
            .collect();
        let found = self
            .read_db(move |db| {
                let mut found = Vec::new();
                for (event, ids) in wanted {
                    let mut paths = Vec::new();
                    for id in ids {
                        if let Some(asset) = store::assets::get(db, &id)? {
                            paths.push(asset.logical_path);
                        }
                    }
                    let output = paths
                        .iter()
                        .find(|path| path.ends_with("/files/output.txt"))
                        .or_else(|| paths.iter().find(|path| path.ends_with("/result.json")));
                    if let Some(output) = output {
                        found.push((event, output.clone()));
                    }
                }
                Ok(found)
            })
            .await?;
        for (event, logical_path) in found {
            let path = self.asset_path(&logical_path)?;
            options
                .output_paths
                .insert(event, path.to_string_lossy().into_owned());
        }
        Ok(())
    }
}
