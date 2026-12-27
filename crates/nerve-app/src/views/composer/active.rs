//! What the composer on screen would run, for views outside it.

use gpui::{App, Global, WeakEntity};
use nerve_client::contracts::ModelInfo;

use super::Composer;
use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::composer::state::Target;

/// Set by the composer when it is built.
pub(super) struct ActiveComposer(pub WeakEntity<Composer>);

impl Global for ActiveComposer {}

/// The models on offer for a conversation and what it uses now.
pub struct ModelChoices {
    pub conversation_id: String,
    pub models: Vec<ModelInfo>,
    pub model: Option<ModelRef>,
    pub reasoning: ThinkingLevel,
}

/// `None` when the composer is not on a loaded conversation.
pub fn model_choices(cx: &App) -> Option<ModelChoices> {
    let composer = cx.try_global::<ActiveComposer>()?.0.upgrade()?;
    let composer = composer.read(cx);
    let Target::Conversation(id) = composer.target.as_ref()? else {
        return None;
    };
    let project = composer
        .hub
        .read(cx)
        .selected_project(cx)
        .map(str::to_string);
    let state = composer.state.read(cx);
    let view = state.view(composer.target.as_ref()?)?;
    Some(ModelChoices {
        conversation_id: id.clone(),
        models: state
            .models(project.as_deref())
            .into_iter()
            .cloned()
            .collect(),
        model: view.resolution.model(),
        reasoning: view.resolution.reasoning(),
    })
}
