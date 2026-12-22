//! The layered Enabled switches, shared by the list and a server's page (the
//! web's `McpEnablementState`): what they show and what a change writes to the
//! user's and the project's agent settings.

use gpui::{App, Context, Entity, Task};
use serde_json::{Value, json};

use super::enablement::{self, EnabledLayers};
use super::row::{Scope, ServerRow};
use crate::settings::documents::AgentDocuments;
use crate::settings::layered::{Layer, apply_layer_change};
use crate::settings::ui::LayerSwitches;

fn overrides(documents: &AgentDocuments, layer: Layer) -> Value {
    documents.overrides(layer).cloned().unwrap_or(Value::Null)
}

/// A project is open and known, so there is a second column.
pub fn layered(documents: &Entity<AgentDocuments>, cx: &App) -> bool {
    documents.read(cx).project_name(cx).is_some()
}

/// Both documents were read (or could not be, which shows as their error).
pub fn ready(documents: &Entity<AgentDocuments>, cx: &App) -> bool {
    let layered = layered(documents, cx);
    let documents = documents.read(cx);
    documents.document(Layer::User).is_some()
        && (!layered || documents.document(Layer::Project).is_some())
}

pub fn layers(row: &ServerRow, documents: &Entity<AgentDocuments>, cx: &App) -> EnabledLayers {
    let layered = layered(documents, cx);
    let documents = documents.read(cx);
    let project = layered.then(|| overrides(documents, Layer::Project));
    enablement::layers(
        &row.entry,
        &row.name,
        &overrides(documents, Layer::User),
        project.as_ref(),
        row.scope == Scope::Project,
    )
}

/// The row's switches, showing what applies at each layer.
pub fn switches(
    id: &str,
    row: &ServerRow,
    documents: &Entity<AgentDocuments>,
    cx: &App,
) -> LayerSwitches {
    let state = layers(row, documents, cx);
    let documents = documents.read(cx);
    let mut switches = LayerSwitches::new(id.to_string(), row.name.clone(), state.user)
        .project_only(row.scope == Scope::Project)
        .pending(row.pending())
        .inapplicable(row.shadowed)
        .locked(documents.locked());
    if let Some(project) = documents.project_name(cx) {
        switches = switches.project(project, state.project, state.value.project.is_some());
    }
    switches
}

/// One save of one layer's agent settings.
struct Write {
    layer: Layer,
    changes: Value,
    resets: Vec<String>,
}

/// Saves one after the other, User first, as the web does. A write that is
/// refused is sent again `retries` times, against the document read since.
fn in_order(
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
            }
        }
    })
}

/// Writes a switch: only the layers whose choice changes.
pub fn change(
    row: &ServerRow,
    layer: Layer,
    next: bool,
    documents: &Entity<AgentDocuments>,
    cx: &mut App,
) -> Task<()> {
    let value = layers(row, documents, cx).value;
    let mut writes = Vec::new();
    apply_layer_change(&value, layer, Some(next), |layer, choice| {
        writes.push(match choice {
            Some(on) => Write {
                layer,
                changes: json!({ "mcpServers": { "servers": { row.name.clone(): on } } }),
                resets: Vec::new(),
            },
            None => Write {
                layer,
                changes: json!({}),
                resets: vec![enablement::enabled_pointer(&row.name)],
            },
        })
    });
    in_order(writes, 0, documents, cx)
}

/// A saved on/off decision for a name no listed server has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unused {
    pub layer: Layer,
    pub name: String,
    pub enabled: bool,
}

pub fn unused(rows: &[ServerRow], documents: &Entity<AgentDocuments>, cx: &App) -> Vec<Unused> {
    let layers: &[Layer] = if layered(documents, cx) {
        &[Layer::User, Layer::Project]
    } else {
        &[Layer::User]
    };
    let documents = documents.read(cx);
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    layers
        .iter()
        .flat_map(|&layer| {
            enablement::unused_decisions(&overrides(documents, layer), &names)
                .into_iter()
                .map(move |(name, enabled)| Unused {
                    layer,
                    name,
                    enabled,
                })
        })
        .collect()
}

/// Removes the entries, with one save per layer.
pub fn clear_unused(
    entries: &[Unused],
    documents: &Entity<AgentDocuments>,
    cx: &mut App,
) -> Task<()> {
    let writes = [Layer::User, Layer::Project]
        .into_iter()
        .filter_map(|layer| {
            let resets: Vec<String> = entries
                .iter()
                .filter(|e| e.layer == layer)
                .map(|e| enablement::enabled_pointer(&e.name))
                .collect();
            (!resets.is_empty()).then(|| Write {
                layer,
                changes: json!({}),
                resets,
            })
        })
        .collect();
    in_order(writes, 0, documents, cx)
}

/// Moves the decisions for a renamed server to its new name, so it keeps its
/// on/off state: the user's for a user server, and the project's unless that
/// file is locked.
pub fn rename(
    from: &str,
    server: &ServerRow,
    documents: &Entity<AgentDocuments>,
    cx: &mut App,
) -> Task<()> {
    let layered = layered(documents, cx);
    let locked = documents.read(cx).locked();
    let writes = [Layer::User, Layer::Project]
        .into_iter()
        .filter(|layer| match layer {
            Layer::User => server.scope == Scope::User,
            Layer::Project => layered && !locked,
        })
        .filter_map(|layer| {
            let own = overrides(documents.read(cx), layer);
            enablement::rename_change(&own, from, &server.name).map(|(changes, resets)| Write {
                layer,
                changes,
                resets,
            })
        })
        .collect();
    // Saving the renamed entry changes the daemon's resources, and it refuses a
    // save whose resources changed while it was validated, asking to retry
    // (`validateAgentResolution`). Losing the decision would turn the server
    // back on.
    in_order(writes, 1, documents, cx)
}

/// Runs `then` once the writes were answered.
pub fn after<T: 'static>(
    writes: Task<()>,
    cx: &mut Context<T>,
    then: impl FnOnce(&mut T, &mut Context<T>) + 'static,
) {
    cx.spawn(async move |this, cx| {
        writes.await;
        this.update(cx, then).ok();
    })
    .detach();
}

#[cfg(test)]
#[path = "tests/switches.rs"]
mod tests;
