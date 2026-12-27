//! The built-in extensions, in display order. Their code is `js/extensions`.

use super::definition::Extension;
use nerve_config::extensions::{Migration, Settings};
use serde_json::{Value, json};
use std::sync::Arc;

macro_rules! builtin {
    ($id:literal, [$($doc:literal),*]) => {
        Extension::from_data(
            include_str!(concat!("../../assets/extensions/", $id, "/definition.json")),
            "builtin",
            include_str!(concat!("../../assets/extensions/", $id, "/bundle.js")).into(),
            [$((
                concat!("docs/", $doc).to_owned(),
                include_str!(concat!("../../assets/extensions/", $id, "/docs/", $doc)).to_owned(),
            )),*]
            .into(),
        )
    };
}

/// The settings of image generation before the model was one value.
fn fold_image_model(mut settings: Settings) -> Result<Settings, String> {
    let backend = settings.shift_remove("backend");
    let model = settings.shift_remove("model");
    let backend = backend.as_ref().and_then(Value::as_str);
    let model = model.as_ref().and_then(Value::as_str);
    if backend.is_none() && model.is_none() {
        return Ok(settings);
    }
    settings.insert(
        "model".into(),
        json!({
            "provider": backend.unwrap_or("openai-codex"),
            "modelId": model.unwrap_or("gpt-image-2"),
        }),
    );
    Ok(settings)
}

/// The settings of image explanation before the level was part of the model.
fn fold_thinking_level(mut settings: Settings) -> Result<Settings, String> {
    let level = settings.shift_remove("thinkingLevel");
    if let Some(Value::String(level)) = level
        && let Some(Value::Object(model)) = settings.get_mut("model")
    {
        model.insert("reasoningLevel".into(), level.into());
    }
    Ok(settings)
}

pub fn builtins() -> Result<Vec<Arc<Extension>>, String> {
    let mut all = vec![
        builtin!("web-search", [])?,
        builtin!(
            "atlassian",
            [
                "confluence-raw.md",
                "confluence-writing.md",
                "jira-raw.md",
                "jira-workflows.md",
                "project-knowledge.md",
                "storage.md"
            ]
        )?,
        builtin!("diagram", ["diagrams.md"])?,
        builtin!("imagegen", ["imagegen.md"])?,
        builtin!("image-explanation", [])?,
    ];
    let icons = [
        (
            "web-search",
            include_str!("../../assets/extensions/web-search/icon.svg"),
        ),
        (
            "atlassian",
            include_str!("../../assets/extensions/atlassian/icon.svg"),
        ),
    ];
    for (id, svg) in icons {
        if let Some(extension) = all.iter_mut().find(|e| e.id == id) {
            extension.set_icon_file(svg);
        }
    }
    let folds: [(&str, Migration); 2] = [
        ("imagegen", Arc::new(fold_image_model)),
        ("image-explanation", Arc::new(fold_thinking_level)),
    ];
    for (id, fold) in folds {
        if let Some(extension) = all.iter_mut().find(|e| e.id == id) {
            extension.migrations.insert(2, fold);
        }
    }
    Ok(all.into_iter().map(Arc::new).collect())
}

#[cfg(test)]
#[path = "tests/builtins.rs"]
mod tests;
