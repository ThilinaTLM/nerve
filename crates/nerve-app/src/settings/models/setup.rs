//! Which models the user has and what uses each: the default model and the
//! agent profiles, over the user's `agent.json`, profile files and model list.

use serde_json::{Value, json};

use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::settings::profiles::{Draft, Mode, Origin, Row, apply, changes};

/// The key of the default model's use; profiles have their name, which cannot
/// hold a colon.
pub const DEFAULT: &str = ":default";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseKind {
    Default,
    Lead,
    Subagent,
}

/// The default model or an agent profile. Model and reasoning level are
/// settings of their own; `None` follows the default.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub key: String,
    pub label: String,
    pub kind: UseKind,
    pub model: Option<ModelRef>,
    pub level: Option<ThinkingLevel>,
}

/// A new choice for one use.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// `level: None` keeps the level's setting as it is.
    Model {
        model: ModelRef,
        level: Option<ThinkingLevel>,
    },
    Level(ThinkingLevel),
    /// Back to the default's model and level.
    Follow,
}

/// A change of the user's model list, applied to what is stored by then.
#[derive(Clone, Debug, PartialEq)]
pub enum ListChange {
    Add(Vec<ModelRef>),
    Remove(ModelRef),
    Replace(ModelRef, ModelRef),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setup {
    /// The default comes first.
    pub uses: Vec<Use>,
    /// Empty when the composer offers every model.
    pub listed: Vec<ModelRef>,
}

fn level_of(value: &Value) -> Option<ThinkingLevel> {
    ThinkingLevel::from_key(value.as_str()?)
}

impl Setup {
    /// `settings` are the user's choices in `agent.json`, `profiles` the rows
    /// of the user listing.
    pub fn new(settings: &Value, profiles: &[Row], listed: Vec<ModelRef>) -> Self {
        let default = Use {
            key: DEFAULT.into(),
            label: "Default model".into(),
            kind: UseKind::Default,
            model: ModelRef::from_json(&settings["model"]),
            level: level_of(&settings["reasoningLevel"]),
        };
        let mut uses: Vec<Use> = profiles
            .iter()
            .filter(|row| row.origin != Origin::Project && !row.untrusted())
            .filter_map(|row| {
                let definition = row.definition()?;
                // An older launch setting outranks what a profile recommends.
                let launch = &settings["subagents"][row.entry.name.as_str()];
                let own = |key: &str| {
                    [
                        &definition["requirements"],
                        launch,
                        &definition["recommendations"],
                    ]
                    .into_iter()
                    .map(|part| part[key].clone())
                    .find(|value| !value.is_null())
                    .unwrap_or_default()
                };
                Some(Use {
                    key: row.entry.name.clone(),
                    label: row.label().to_string(),
                    kind: if definition["usableBy"] == "subagent" {
                        UseKind::Subagent
                    } else {
                        UseKind::Lead
                    },
                    model: ModelRef::from_json(&own("model")),
                    level: level_of(&own("reasoningLevel")),
                })
            })
            .collect();
        uses.sort_by_cached_key(|u| (u.kind == UseKind::Subagent, u.label.to_lowercase()));
        uses.insert(0, default);
        Self { uses, listed }
    }

    pub fn find(&self, key: &str) -> Option<&Use> {
        self.uses.iter().find(|u| u.key == key)
    }

    /// The model a use runs: its own or the default.
    pub fn model(&self, used: &Use) -> Option<ModelRef> {
        used.model
            .clone()
            .or_else(|| self.uses.first()?.model.clone())
    }

    /// The level a use asks for, before it is fitted to the model.
    pub fn level(&self, used: &Use) -> ThinkingLevel {
        used.level
            .or_else(|| self.uses.first()?.level)
            .unwrap_or(ThinkingLevel::Off)
    }

    /// The uses that chose `model` themselves.
    pub fn users(&self, model: &ModelRef) -> Vec<&Use> {
        self.uses
            .iter()
            .filter(|u| u.model.as_ref() == Some(model))
            .collect()
    }

    /// The profiles that run the default model.
    pub fn followers(&self) -> Vec<&Use> {
        self.uses
            .iter()
            .filter(|u| u.kind != UseKind::Default && u.model.is_none())
            .collect()
    }

    /// Every model in use, once.
    pub fn used(&self) -> Vec<ModelRef> {
        let mut used = Vec::new();
        for model in self.uses.iter().filter_map(|u| u.model.as_ref()) {
            if !used.contains(model) {
                used.push(model.clone());
            }
        }
        used
    }

    /// The models in use that a list of the user's own leaves out, of those
    /// that can be listed.
    pub fn unlisted(&self, listable: impl Fn(&ModelRef) -> bool) -> Vec<ModelRef> {
        if self.listed.is_empty() {
            return Vec::new();
        }
        let mut used = self.used();
        used.retain(|m| !self.listed.contains(m) && listable(m));
        used
    }

    /// The page's rows: the list and the models in use that cannot be in it.
    /// Without a list, the models in use. Unavailable models come first, then
    /// the default, other used models and the rest.
    pub fn rows(
        &self,
        available: impl Fn(&ModelRef) -> bool,
        hidden: &[ModelRef],
    ) -> Vec<ModelRef> {
        let mut rows = self.listed.clone();
        for model in self.used() {
            if !rows.contains(&model) && !hidden.contains(&model) {
                rows.push(model);
            }
        }
        rows.sort_by_key(|model| {
            let users = self.users(model);
            (
                available(model) || users.is_empty(),
                !users.iter().any(|u| u.kind == UseKind::Default),
                users.is_empty(),
            )
        });
        rows
    }
}

/// The list with `change`; `None` when it already is that way.
pub fn change_list(listed: &[ModelRef], change: &ListChange) -> Option<Vec<ModelRef>> {
    let mut next = listed.to_vec();
    match change {
        ListChange::Add(models) => {
            for model in models {
                if !next.contains(model) {
                    next.push(model.clone());
                }
            }
        }
        ListChange::Remove(model) => next.retain(|m| m != model),
        ListChange::Replace(from, to) => {
            let known = next.contains(to);
            next.retain(|m| !known || m != from);
            for model in &mut next {
                if model == from {
                    *model = to.clone();
                }
            }
        }
    }
    (next != listed).then_some(next)
}

/// A profile's definition with the choice. Each setting stays recommended or
/// required, whichever it was.
pub fn change_profile(definition: &Value, choice: &Choice) -> Result<Value, String> {
    let mut value = changes(definition)
        .into_iter()
        .find(|c| c.key == "model")
        .map_or_else(
            || {
                json!({
                    "model": null, "thinking": null,
                    "modelMode": "settings", "thinkingMode": "settings",
                })
            },
            |c| c.value,
        );
    let mut set = |key: &str, mode: &str, to: Value| {
        if value[mode] == "settings" {
            value[mode] = "recommend".into();
        }
        value[key] = to;
    };
    match choice {
        Choice::Model { model, level } => {
            set("model", "modelMode", model.to_json());
            if let Some(level) = level {
                set("thinking", "thinkingMode", level.key().into());
            }
        }
        Choice::Level(level) => set("thinking", "thinkingMode", level.key().into()),
        Choice::Follow => {
            value["modelMode"] = "settings".into();
            value["thinkingMode"] = "settings".into();
        }
    }
    let draft = Draft {
        key: "model".into(),
        mode: Mode::Recommend,
        value,
    };
    apply(definition, &draft)
}

#[cfg(test)]
#[path = "tests/setup.rs"]
mod tests;
