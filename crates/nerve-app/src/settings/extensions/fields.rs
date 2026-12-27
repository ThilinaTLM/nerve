//! The control of one extension setting, generated from its schema field (the
//! web's `ExtensionFieldControl`). Fixed values show their value and a lock.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement, SharedString, Styled, div,
};
use nerve_client::contracts::ModelInfo;
use nerve_ui::components::{Select, Switch, TextInput};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::model::{Extension, FieldType};
use super::page::ExtensionsPage;
use super::state::Change;
use super::view::{self, AccountChoices, FieldItem, Level};

/// The lists the select controls offer.
#[derive(Default)]
pub struct Catalogs {
    pub models: Vec<ModelInfo>,
    /// Lead profiles as `(name, label)`.
    pub profiles: Vec<(String, String)>,
    /// Selectable rule sets as `(id, name)`.
    pub rule_sets: Vec<(String, String)>,
}

fn model_key(value: &Value) -> Option<String> {
    Some(format!(
        "{}/{}",
        value["provider"].as_str()?,
        value["modelId"].as_str()?
    ))
}

fn model_value(key: &str) -> Option<Value> {
    let (provider, model) = key.split_once('/')?;
    Some(json!({ "provider": provider, "modelId": model }))
}

pub struct Control<'a> {
    pub extension: &'a Extension,
    pub level: Level,
    pub item: &'a FieldItem,
    pub accounts: &'a AccountChoices,
    pub disabled: bool,
}

type Options = Vec<(SharedString, SharedString)>;

impl Control<'_> {
    fn id(&self, part: &str) -> SharedString {
        format!(
            "extension-{}-{}-{}{part}",
            self.extension.metadata.id,
            self.item.key,
            self.level.key()
        )
        .into()
    }

    /// The value as the read-only text shows it.
    fn shown(&self, page: &ExtensionsPage, cx: &App) -> String {
        let label = |value: &Value| {
            let key = model_key(value)?;
            let state = page.state.read(cx);
            let images = state
                .view_at(self.level)
                .into_iter()
                .flat_map(|view| &view.image_models)
                .find(|m| format!("{}/{}", m.provider, m.model_id) == key)
                .map(|m| m.label.clone());
            images.or_else(|| {
                page.catalogs
                    .models
                    .iter()
                    .find(|m| format!("{}/{}", m.provider, m.model_id) == key)
                    .map(|m| m.name.clone())
            })
        };
        view::display_value(
            &self.item.field,
            self.item.value.as_ref(),
            self.accounts,
            &label,
        )
        .unwrap_or_else(|| "Not set".to_string())
    }

    fn select(
        &self,
        part: &str,
        options: Options,
        selected: String,
        details: Vec<(SharedString, SharedString)>,
        to_value: impl Fn(&str) -> Option<Value> + 'static,
        cx: &mut Context<ExtensionsPage>,
    ) -> Select {
        let page = cx.weak_entity();
        let (id, key, level) = (
            self.extension.metadata.id.clone(),
            self.item.key.clone(),
            self.level,
        );
        let mut select = Select::new(
            self.id(part),
            self.item.field.label.clone(),
            options,
            selected,
        )
        .full_width()
        .disabled(self.disabled)
        .on_change(move |value, _, cx| {
            let change = Change::Setting(key.clone(), to_value(value));
            page.update(cx, |page, cx| page.change(&id, level, change, cx))
                .ok();
        });
        for (value, detail) in details {
            select = select.detail(value, detail);
        }
        select
    }

    pub fn render(
        &self,
        page: &ExtensionsPage,
        inputs: Option<&Entity<nerve_ui::text_area::TextArea>>,
        cx: &mut Context<ExtensionsPage>,
    ) -> AnyElement {
        let field = &self.item.field;
        let value = self.item.value.as_ref();
        let muted = cx.theme().colors.text.muted;
        if !self.item.editable() {
            return h_flex()
                .justify_end()
                .gap_1p5()
                .text_color(muted)
                .child(self.shown(page, cx))
                .child(Icon::new(IconName::Lock).size(IconSize::XSmall))
                .into_any_element();
        }
        let text = |value: Option<&Value>| value.and_then(Value::as_str).unwrap_or("").to_string();
        let pair = |a: &str, b: &str| {
            (
                SharedString::from(a.to_string()),
                SharedString::from(b.to_string()),
            )
        };
        let with_unset = |unset: &str, rest: Options| {
            let mut options = vec![pair("", unset)];
            options.extend(rest);
            options
        };
        let string_value = |v: &str| (!v.is_empty()).then(|| Value::String(v.to_string()));
        match field.kind {
            FieldType::Boolean => {
                let weak = cx.weak_entity();
                let (id, key, level) = (
                    self.extension.metadata.id.clone(),
                    self.item.key.clone(),
                    self.level,
                );
                h_flex()
                    .justify_end()
                    .child(
                        Switch::new(
                            self.id(""),
                            field.label.clone(),
                            value == Some(&Value::Bool(true)),
                        )
                        .hide_label()
                        .disabled(self.disabled)
                        .on_toggle(move |on, _, cx| {
                            let change = Change::Setting(key.clone(), Some(on.into()));
                            weak.update(cx, |page, cx| page.change(&id, level, change, cx))
                                .ok();
                        }),
                    )
                    .into_any_element()
            }
            FieldType::Enum => {
                let options = field
                    .options
                    .iter()
                    .map(|o| pair(&o.value, &o.label))
                    .collect();
                let details = field
                    .options
                    .iter()
                    .filter_map(|o| Some(pair(&o.value, o.description.as_deref()?)))
                    .collect();
                self.select("", options, text(value), details, string_value, cx)
                    .into_any_element()
            }
            FieldType::Account => {
                let choices = view::account_choices_for(field, self.accounts, None);
                let options = choices.iter().map(|a| pair(&a.id, &a.name)).collect();
                let details = choices
                    .iter()
                    .filter_map(|a| Some(pair(&a.id, a.detail.as_deref()?)))
                    .collect();
                self.select(
                    "",
                    with_unset("None", options),
                    text(value),
                    details,
                    string_value,
                    cx,
                )
                .into_any_element()
            }
            FieldType::AgentProfile | FieldType::PermissionRuleSet => {
                let list = if field.kind == FieldType::AgentProfile {
                    &page.catalogs.profiles
                } else {
                    &page.catalogs.rule_sets
                };
                let options = list.iter().map(|(id, name)| pair(id, name)).collect();
                self.select(
                    "",
                    with_unset("Default", options),
                    text(value),
                    Vec::new(),
                    string_value,
                    cx,
                )
                .into_any_element()
            }
            FieldType::ImageModel => {
                let models = page
                    .state
                    .read(cx)
                    .view_at(self.level)
                    .map(|view| view.image_models.clone())
                    .unwrap_or_default();
                let options = models
                    .iter()
                    .map(|m| pair(&format!("{}/{}", m.provider, m.model_id), &m.label))
                    .collect();
                let details = models
                    .iter()
                    .map(|m| {
                        let detail = if m.ready {
                            m.provider.clone()
                        } else {
                            format!("{} · not signed in", m.provider)
                        };
                        pair(&format!("{}/{}", m.provider, m.model_id), &detail)
                    })
                    .collect();
                let selected = value.and_then(model_key).unwrap_or_default();
                self.select(
                    "",
                    with_unset("None", options),
                    selected,
                    details,
                    model_value,
                    cx,
                )
                .into_any_element()
            }
            FieldType::Model => {
                let vision = field.capability.as_deref() == Some("vision");
                let options = page
                    .catalogs
                    .models
                    .iter()
                    .filter(|m| !vision || m.input.iter().any(|i| i.to_string() == "image"))
                    .map(|m| {
                        pair(
                            &format!("{}/{}", m.provider, m.model_id),
                            &format!("{} · {}", m.name, m.provider),
                        )
                    })
                    .collect();
                let selected = value.and_then(model_key).unwrap_or_default();
                // The chosen level is kept only once the user chose one.
                let level = value.and_then(|v| v["reasoningLevel"].as_str().map(str::to_string));
                let kept = level.clone();
                let model = self
                    .select(
                        "",
                        options,
                        selected.clone(),
                        Vec::new(),
                        move |key| {
                            let mut next = model_value(key)?;
                            if let Some(level) = &kept {
                                next["reasoningLevel"] = level.clone().into();
                            }
                            Some(next)
                        },
                        cx,
                    )
                    .placeholder("Choose model");
                let levels: Vec<String> = page
                    .catalogs
                    .models
                    .iter()
                    .find(|m| format!("{}/{}", m.provider, m.model_id) == selected)
                    .filter(|_| field.reasoning)
                    .map(|m| {
                        m.supported_thinking_levels
                            .iter()
                            .map(|l| l.to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                let reasoning = (levels.len() > 1).then(|| {
                    let chosen = value.cloned().unwrap_or_default();
                    let options = levels.iter().map(|l| pair(l, &view::sentence(l))).collect();
                    self.select(
                        "-reasoning",
                        with_unset("Default reasoning", options),
                        level.unwrap_or_default(),
                        Vec::new(),
                        move |level| {
                            let mut next = chosen.clone();
                            let object = next.as_object_mut()?;
                            if level.is_empty() {
                                object.shift_remove("reasoningLevel");
                            } else {
                                object.insert("reasoningLevel".into(), level.into());
                            }
                            Some(next)
                        },
                        cx,
                    )
                });
                v_flex()
                    .gap_1()
                    .child(model)
                    .children(reasoning)
                    .into_any_element()
            }
            FieldType::String | FieldType::Number => h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .children(inputs.map(|input| div().flex_1().min_w_0().child(TextInput::new(input))))
                .children(
                    field
                        .unit
                        .clone()
                        .map(|unit| div().flex_none().text_color(muted).child(unit)),
                )
                .into_any_element(),
        }
    }
}
