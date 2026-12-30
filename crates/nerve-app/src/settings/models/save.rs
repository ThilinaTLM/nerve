//! Saving choices: each profile in its own file, the default in `agent.json`
//! and the list in the conversation defaults. One place that cannot be saved
//! does not stop the others.

use std::rc::Rc;

use gpui::{Context, Task};
use serde_json::{Value, json};

use super::page::{ModelsPage, models_of};
use super::setup::{Choice, DEFAULT, ListChange, change_list, change_profile};
use crate::settings::api::{Method, SettingsApi};
use crate::settings::layered::Layer;
use crate::settings::profiles::pointer;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Batch {
    /// By the key of the use.
    pub choices: Vec<(String, Choice)>,
    pub list: Option<ListChange>,
}

fn saved(reply: Result<Value, String>) -> Result<(), String> {
    match reply?["status"].as_str().unwrap_or("refused") {
        "saved" => Ok(()),
        "conflict" => Err("it was changed elsewhere, try again".into()),
        status => Err(format!("could not be saved ({status})")),
    }
}

/// Changes the user's file of a profile; a built-in one gets the user's copy.
/// The choice is one setting, so it applies to whatever the file holds now.
async fn save_profile(api: &dyn SettingsApi, name: &str, choice: &Choice) -> Result<(), String> {
    let scope = json!({ "scope": "user" });
    let read = api
        .call(
            Method::ProfilesRead,
            json!({ "scope": scope, "name": name }),
        )
        .await?;
    let definition = &read["profile"]["definition"];
    if read["status"] != "available" || definition.is_null() {
        return Err("the file can't be read".into());
    }
    let params = json!({
        "scope": scope,
        "name": name,
        "expectedDigest": read["localDigest"].as_str().unwrap_or("missing"),
        "definition": change_profile(definition, choice)?,
    });
    saved(api.call(Method::ProfilesSave, params).await)
}

async fn save_list(api: &dyn SettingsApi, change: &ListChange) -> Result<(), String> {
    let scope = json!({ "scope": "user" });
    let read = api
        .call(Method::DefaultsGet, json!({ "scope": scope }))
        .await?;
    if read["status"] != "available" {
        return Err("the file can't be read".into());
    }
    let listed = models_of(&read["effective"]["scopedModels"]);
    let Some(next) = change_list(&listed, change) else {
        return Ok(());
    };
    let next: Vec<Value> = next.iter().map(|m| m.to_json()).collect();
    let params = json!({
        "scope": scope,
        "expectedRevision": read["source"]["revision"],
        "expectedDigest": read["source"]["digest"],
        "changes": { "scopedModels": next },
        "resets": [],
    });
    saved(api.call(Method::DefaultsSave, params).await)
}

impl ModelsPage {
    /// Saves the batch and resolves to the places that failed, each with why.
    pub(super) fn write(&mut self, batch: Batch, cx: &mut Context<Self>) -> Task<Vec<String>> {
        let documents = self.documents.clone();
        let api: Rc<dyn SettingsApi> = documents.read(cx).api();
        let labels = self.setup.clone();
        cx.spawn(async move |_, cx| {
            let mut failed = Vec::new();
            let mut changes = json!({});
            let mut resets = Vec::new();
            for (key, choice) in &batch.choices {
                if key == DEFAULT {
                    if let Choice::Model { model, .. } = choice {
                        changes["model"] = model.to_json();
                    }
                    if let Choice::Model {
                        level: Some(level), ..
                    }
                    | Choice::Level(level) = choice
                    {
                        changes["reasoningLevel"] = level.key().into();
                    }
                    continue;
                }
                match save_profile(&*api, key, choice).await {
                    // An older launch setting would still outrank the profile.
                    Ok(()) => resets.extend(launch_resets(&documents, key, cx)),
                    Err(error) => {
                        let label = labels.find(key).map_or(key.as_str(), |u| &u.label);
                        failed.push(format!("{label}: {error}"));
                    }
                }
            }
            if changes != json!({}) || !resets.is_empty() {
                let save = documents.update(cx, |documents, cx| {
                    documents.save(Layer::User, changes, resets, cx)
                });
                if !save.await {
                    let error = documents.read_with(cx, |documents, _| {
                        documents.error(Layer::User).map(str::to_string)
                    });
                    let error = error.unwrap_or_else(|| "try again".into());
                    failed.push(format!("Default model: {error}"));
                }
            }
            if let Some(change) = &batch.list
                && let Err(error) = save_list(&*api, change).await
            {
                failed.push(format!("Model list: {error}"));
            }
            failed
        })
    }
}

/// The launch settings of `agent.json` that a profile has.
fn launch_resets(
    documents: &gpui::Entity<crate::settings::documents::AgentDocuments>,
    name: &str,
    cx: &gpui::AsyncApp,
) -> Vec<String> {
    documents.read_with(cx, |documents, _| {
        let own = documents
            .overrides(Layer::User)
            .map(|o| o["subagents"][name].clone())
            .unwrap_or_default();
        ["model", "reasoningLevel"]
            .into_iter()
            .filter(|field| !own[field].is_null())
            .map(|field| pointer(name, field))
            .collect()
    })
}
