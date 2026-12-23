//! The scoped models by provider (the web's `scoped-models` over its model
//! catalog).

use nerve_client::contracts::ModelInfo;

use crate::composer::settings::{ModelRef, provider_display_name};
use crate::views::model_picker::model_name;

pub struct ScopedRow<'a> {
    pub selection: ModelRef,
    /// Absent when the model is no longer available; pickers ignore it.
    pub model: Option<&'a ModelInfo>,
}

pub struct ScopedGroup<'a> {
    /// The provider id, or `unavailable` for models that are gone.
    pub id: String,
    pub label: String,
    pub rows: Vec<ScopedRow<'a>>,
}

fn matches(selection: &ModelRef, model: &ModelInfo) -> bool {
    selection.provider == model.provider && selection.model_id == model.model_id
}

/// Groups in the catalog's order (provider, then name); models that are no
/// longer available come last in their own group.
pub fn scoped_groups<'a>(scoped: &[ModelRef], available: &[&'a ModelInfo]) -> Vec<ScopedGroup<'a>> {
    let mut catalog = available.to_vec();
    catalog.sort_by_cached_key(|m| {
        (
            provider_display_name(&m.provider).to_lowercase(),
            model_name(m).to_lowercase(),
            m.model_id.clone(),
        )
    });
    let mut groups: Vec<ScopedGroup> = Vec::new();
    for model in &catalog {
        let Some(selection) = scoped.iter().find(|s| matches(s, model)) else {
            continue;
        };
        let row = ScopedRow {
            selection: selection.clone(),
            model: Some(model),
        };
        match groups.iter_mut().find(|g| g.id == model.provider) {
            Some(group) => group.rows.push(row),
            None => groups.push(ScopedGroup {
                id: model.provider.clone(),
                label: provider_display_name(&model.provider),
                rows: vec![row],
            }),
        }
    }
    let gone: Vec<ScopedRow> = scoped
        .iter()
        .filter(|s| !catalog.iter().any(|m| matches(s, m)))
        .map(|selection| ScopedRow {
            selection: selection.clone(),
            model: None,
        })
        .collect();
    if !gone.is_empty() {
        groups.push(ScopedGroup {
            id: "unavailable".into(),
            label: "No longer available".into(),
            rows: gone,
        });
    }
    groups
}

#[cfg(test)]
#[path = "tests/scoped.rs"]
mod tests;
