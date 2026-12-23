//! Layer semantics of the unified settings (the web's `state/layered.ts` and
//! `views/shared/layer-change.ts`): a value is chosen by the project, else by
//! the user, else it is the built-in default. An absent layer inherits.

/// The layer a switch, value or action applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    User,
    Project,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layered<T> {
    pub builtin_default: T,
    /// The user's own choice (every project); absent = the built-in default.
    pub user: Option<T>,
    /// This project's own choice; absent = the user's effective value.
    pub project: Option<T>,
}

/// The stored choices of both layers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerChoices<T> {
    pub user: Option<T>,
    pub project: Option<T>,
}

/// What applies for the user, ignoring any project.
pub fn user_effective<T>(value: &Layered<T>) -> &T {
    value.user.as_ref().unwrap_or(&value.builtin_default)
}

/// What applies in the project: project, else user, else built-in default.
#[cfg_attr(not(test), expect(dead_code, reason = "used by the on/off tables"))]
pub fn effective<T>(value: &Layered<T>) -> &T {
    value
        .project
        .as_ref()
        .unwrap_or_else(|| user_effective(value))
}

/// The choices after setting `layer` to `next`. A choice that equals what it
/// would inherit anyway is dropped, so a switch never needs a reset: putting
/// the project back to the user's value clears the project override, and a
/// user change that makes the user's value equal the project's clears the
/// project override.
pub fn set_layer<T: Clone + PartialEq>(
    value: &Layered<T>,
    layer: Layer,
    next: T,
) -> LayerChoices<T> {
    match layer {
        Layer::Project => LayerChoices {
            user: value.user.clone(),
            project: (next != *user_effective(value)).then_some(next),
        },
        Layer::User => {
            let user = (next != value.builtin_default).then_some(next);
            let inherited = user.as_ref().unwrap_or(&value.builtin_default);
            let project = value.project.clone().filter(|p| p != inherited);
            LayerChoices { user, project }
        }
    }
}

/// Removes a layer's choice (the ↺ of a value cell), then drops a project
/// choice the user layer now matches.
pub fn clear_layer<T: Clone + PartialEq>(value: &Layered<T>, layer: Layer) -> LayerChoices<T> {
    match layer {
        Layer::Project => LayerChoices {
            user: value.user.clone(),
            project: None,
        },
        Layer::User => LayerChoices {
            user: None,
            project: value
                .project
                .clone()
                .filter(|p| *p != value.builtin_default),
        },
    }
}

/// A switch or value changed at `layer`: works out the stored choices and
/// calls `write` (with `None` to remove) only for the layers that changed,
/// User first. `next` of `None` clears the layer's own choice.
pub fn apply_layer_change<T: Clone + PartialEq>(
    value: &Layered<T>,
    layer: Layer,
    next: Option<T>,
    mut write: impl FnMut(Layer, Option<T>),
) -> LayerChoices<T> {
    let choices = match next {
        None => clear_layer(value, layer),
        Some(next) => set_layer(value, layer, next),
    };
    if choices.user != value.user {
        write(Layer::User, choices.user.clone());
    }
    if choices.project != value.project {
        write(Layer::Project, choices.project.clone());
    }
    choices
}

#[cfg(test)]
#[path = "tests/layered.rs"]
mod tests;
