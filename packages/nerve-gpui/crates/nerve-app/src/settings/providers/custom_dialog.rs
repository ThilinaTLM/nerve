//! Add or edit a custom provider (the web's `CustomProviderDialog`). A stored
//! key is never read back; an empty field keeps it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable,
    IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::components::{
    DialogShell, DialogSize, ModalLayer, ModalOptions, Picker, PickerEvent, PickerItem, PickerMode,
    PickerSection, Popover, PopoverPlacement, TextInput,
};
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};
use serde_json::{Map, Value, json};

use super::auth::search_keywords;
use super::store_key;
use crate::settings::api::{Method, SettingsApi};

/// The APIs a custom provider can speak: id, label, detail.
const APIS: [(&str, &str, Option<&str>); 9] = [
    (
        "openai-completions",
        "OpenAI Chat Completions",
        Some("OpenAI-compatible (Ollama, vLLM, Together, Groq…)"),
    ),
    (
        "openai-responses",
        "OpenAI Responses",
        Some("OpenAI Responses API"),
    ),
    ("azure-openai-responses", "Azure OpenAI Responses", None),
    ("anthropic-messages", "Anthropic Messages", None),
    ("google-generative-ai", "Google Generative AI", None),
    ("google-vertex", "Google Vertex AI", None),
    ("mistral-conversations", "Mistral Conversations", None),
    ("bedrock-converse-stream", "Amazon Bedrock Converse", None),
    ("openai-codex-responses", "OpenAI Codex Responses", None),
];

fn family(api: &str) -> &str {
    if api.starts_with("bedrock") {
        "amazon-bedrock"
    } else if api.starts_with("azure") {
        "openai"
    } else if api.starts_with("openai-codex") {
        "openai-codex"
    } else {
        api.split('-').next().unwrap_or(api)
    }
}

pub(super) fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').chars().take(64).collect()
}

pub(super) fn valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// One `Name: value` per line; lines without a colon or a name are dropped.
pub(super) fn parse_headers(text: &str) -> Map<String, Value> {
    text.lines()
        .filter_map(|line| {
            let (name, value) = line.trim().split_once(':')?;
            let name = name.trim();
            (!name.is_empty()).then(|| (name.to_string(), json!(value.trim())))
        })
        .collect()
}

fn headers_text(headers: &Value) -> String {
    headers
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, value)| format!("{name}: {}", value.as_str().unwrap_or_default()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Why a new provider cannot take `id`. Saving under a used id would replace
/// that provider's URL and send its stored key there.
pub(super) fn taken_id(id: &str, taken: &[(String, String)]) -> Option<String> {
    let (_, name) = taken.iter().find(|(used, _)| used == id)?;
    Some(format!(
        "“{id}” is already used by {name}. Choose another id."
    ))
}

/// The fields the form holds.
pub(super) struct Form<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub api: &'a str,
    pub base_url: &'a str,
    pub headers: &'a str,
    pub compat: &'a str,
}

/// The provider to store: what is stored, with the form's fields over it, so
/// a field the form does not know survives.
pub(super) fn provider_to_save(stored: Option<&Value>, form: &Form) -> Result<Value, String> {
    let compat = match form.compat.trim() {
        "" => None,
        text => Some(
            serde_json::from_str::<Value>(text)
                .map_err(|_| "Compatibility overrides must be valid JSON.".to_string())?,
        ),
    };
    let mut provider = stored
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    provider.insert("id".into(), json!(form.id));
    provider.insert("displayName".into(), json!(form.name.trim()));
    provider.insert("api".into(), json!(form.api));
    provider.insert("baseUrl".into(), json!(form.base_url.trim()));
    provider.insert("headers".into(), Value::Object(parse_headers(form.headers)));
    match compat {
        Some(compat) => provider.insert("compat".into(), compat),
        None => provider.remove("compat"),
    };
    Ok(Value::Object(provider))
}

type Changed = Rc<dyn Fn(&mut App)>;

pub struct CustomProviderDialog {
    api: Rc<dyn SettingsApi>,
    stored: Option<Value>,
    /// A key is stored for it.
    has_key: bool,
    /// The ids and names of the providers there were when the dialog opened,
    /// for a new one; empty when editing.
    taken: Vec<(String, String)>,
    name: Entity<TextArea>,
    id: Entity<TextArea>,
    kind: String,
    kinds: Entity<Picker>,
    kinds_open: bool,
    url: Entity<TextArea>,
    key: Entity<TextArea>,
    headers: Entity<TextArea>,
    compat: Entity<TextArea>,
    /// The id was typed, so it no longer follows the name.
    id_touched: bool,
    busy: bool,
    error: Option<String>,
    changed: Changed,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

fn area(
    name: &'static str,
    text: &str,
    placeholder: &'static str,
    single: bool,
    cx: &mut App,
) -> Entity<TextArea> {
    let text = text.to_string();
    cx.new(|cx| {
        let mut area = TextArea::new(cx)
            .single_line(single)
            .placeholder(placeholder)
            .accessible_name(name)
            .tab_stop();
        area.set_text(text, cx);
        area
    })
}

impl CustomProviderDialog {
    pub fn open(
        api: Rc<dyn SettingsApi>,
        stored: Option<Value>,
        has_key: bool,
        taken: Vec<(String, String)>,
        changed: impl Fn(&mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| {
            let mut dialog = Self::new(api, stored, has_key, Rc::new(changed), window, cx);
            if dialog.stored.is_none() {
                dialog.taken = taken;
            }
            dialog
        });
        ModalLayer::open(
            view.clone(),
            ModalOptions {
                keep_on_outside_click: true,
                on_close: None,
            },
            window,
            cx,
        );
        let name = view.read(cx).name.clone();
        window.focus(&name.focus_handle(cx), cx);
    }

    fn new(
        api: Rc<dyn SettingsApi>,
        stored: Option<Value>,
        has_key: bool,
        changed: Changed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = |key: &str| {
            stored
                .as_ref()
                .and_then(|p| p[key].as_str())
                .unwrap_or_default()
                .to_string()
        };
        let name = area(
            "Display name",
            &text("displayName"),
            "My local server",
            true,
            cx,
        );
        let id = area("Provider id", &text("id"), "ollama", true, cx);
        let url = area(
            "Base URL",
            &text("baseUrl"),
            "http://localhost:11434/v1",
            true,
            cx,
        );
        let key = area(
            "API key",
            "",
            if has_key {
                "Paste a replacement key"
            } else {
                "Paste an API key"
            },
            true,
            cx,
        );
        key.update(cx, |key, cx| key.set_masked(true, cx));
        let headers = stored
            .as_ref()
            .map(|p| headers_text(&p["headers"]))
            .unwrap_or_default();
        let headers = area(
            "Custom headers",
            &headers,
            "X-Header: value\nAnother-Header: value",
            false,
            cx,
        );
        let compat = stored
            .as_ref()
            .and_then(|p| p.get("compat"))
            .filter(|c| !c.is_null())
            .and_then(|c| serde_json::to_string_pretty(c).ok())
            .unwrap_or_default();
        let compat = area(
            "Compatibility overrides",
            &compat,
            "{ \"supportsDeveloperRole\": false }",
            false,
            cx,
        );
        let kind = match text("api") {
            api if api.is_empty() => APIS[0].0.to_string(),
            api => api,
        };
        let kinds = cx.new(|cx| {
            Picker::new("custom-provider-api", PickerMode::Single, window, cx)
                .searchable("Search provider APIs…", window, cx)
                .width(rems(24.))
                .max_list_height(rems(18.))
        });
        let mut subscriptions = vec![cx.subscribe(&kinds, |this: &mut Self, _, event, cx| {
            if let PickerEvent::Confirm(id) = event {
                this.kind = id.to_string();
            }
            if matches!(event, PickerEvent::Confirm(_) | PickerEvent::Dismiss) {
                this.kinds_open = false;
                cx.notify();
            }
        })];
        for input in [&name, &id, &url, &key] {
            let is_name = input == &name;
            let is_id = input == &id;
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                move |this: &mut Self, input, event, window, cx| {
                    match event {
                        TextAreaEvent::Changed => {
                            let typed = input.focus_handle(cx).is_focused(window);
                            if is_id && typed {
                                this.id_touched = true;
                            }
                            if is_name && this.stored.is_none() && !this.id_touched {
                                let slug = slugify(input.read(cx).text());
                                this.id.update(cx, |id, cx| id.set_text(slug, cx));
                            }
                        }
                        TextAreaEvent::Submit => this.save(window, cx),
                        _ => {}
                    }
                    cx.notify();
                },
            ));
        }
        if stored.is_some() {
            id.update(cx, |id, cx| id.set_disabled(true, cx));
        }
        Self {
            api,
            stored,
            has_key,
            taken: Vec::new(),
            name,
            id,
            kind,
            kinds,
            kinds_open: false,
            url,
            key,
            headers,
            compat,
            id_touched: false,
            busy: false,
            error: None,
            changed,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    fn can_submit(&self, cx: &App) -> bool {
        !self.busy
            && !self.name.read(cx).text().trim().is_empty()
            && valid_id(self.id.read(cx).text())
            && taken_id(self.id.read(cx).text(), &self.taken).is_none()
            && !self.url.read(cx).text().trim().is_empty()
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_submit(cx) {
            return;
        }
        let id = self.id.read(cx).text().to_string();
        let provider = provider_to_save(
            self.stored.as_ref(),
            &Form {
                id: &id,
                name: self.name.read(cx).text(),
                api: &self.kind,
                base_url: self.url.read(cx).text(),
                headers: self.headers.read(cx).text(),
                compat: self.compat.read(cx).text(),
            },
        );
        let provider = match provider {
            Ok(provider) => provider,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        let secret = self.key.read(cx).text().trim().to_string();
        let api = self.api.clone();
        let changed = self.changed.clone();
        self.busy = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let saved = api.call(Method::CustomProviderSave, provider).await;
            let result = match saved {
                Ok(_) => {
                    // The provider is stored even if its key then fails.
                    let _ = cx.update(|_, cx| changed(cx));
                    match secret.is_empty() {
                        true => Ok(()),
                        false => store_key(api, id, secret).await,
                    }
                }
                Err(error) => Err(error),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => {
                        this.key.update(cx, |key, cx| key.set_text("", cx));
                        (this.changed)(cx);
                        ModalLayer::close(window, cx);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_kinds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.kinds_open = !self.kinds_open;
        if self.kinds_open {
            let item = |(id, label, detail): &(&str, &str, Option<&str>)| {
                let mut item = PickerItem::new(id.to_string(), label.to_string())
                    .icon(provider_icon(family(id), ""))
                    .keyword(id.to_string())
                    .checked(*id == self.kind);
                for word in search_keywords(family(id), label) {
                    item = item.keyword(word);
                }
                match detail {
                    Some(detail) => item.detail(detail.to_string()).keyword(detail.to_string()),
                    None => item,
                }
            };
            let section = |title: &str, openai: bool| {
                let items = APIS
                    .iter()
                    .filter(|(id, ..)| id.contains("openai") == openai)
                    .map(item)
                    .collect();
                PickerSection::new(Some(title.to_string()), items)
            };
            let sections = vec![
                section("OpenAI-compatible", true),
                section("Other provider APIs", false),
            ];
            self.kinds.update(cx, |picker, cx| {
                picker.set_sections(sections, cx);
                picker.reset(cx);
                picker.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn labelled(label: impl Into<SharedString>, control: impl IntoElement) -> gpui::Div {
        v_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .child(label.into())
            .child(control)
    }

    fn api_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = APIS
            .iter()
            .find(|(id, ..)| *id == self.kind)
            .map_or(self.kind.as_str(), |(_, label, _)| label)
            .to_string();
        let trigger = ButtonLike::new("custom-provider-api-trigger", format!("API type: {label}"))
            .style(ButtonStyle::Outlined)
            .full_width()
            .selected(self.kinds_open)
            .disabled(self.busy)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_kinds(window, cx)))
            .child(Icon::new(provider_icon(family(&self.kind), "")))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(Icon::new(IconName::ChevronDown).size(IconSize::Small));
        let weak = cx.weak_entity();
        let popover = Popover::new("custom-provider-api-popover", div().w_full().child(trigger))
            .placement(PopoverPlacement::BelowStart)
            .when(self.kinds_open, |p| p.content(self.kinds.clone()))
            .on_dismiss(move |_, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.kinds_open = false;
                    cx.notify();
                });
            });
        Self::labelled("API type", popover).into_any_element()
    }
}

impl Focusable for CustomProviderDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for CustomProviderDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let muted = cx.theme().colors.text.muted;
        let danger = cx.theme().status(Tone::Destructive).fg;
        let editing = self.stored.is_some();
        let title = match &self.stored {
            Some(stored) => format!(
                "Edit {}",
                stored["displayName"].as_str().unwrap_or_default()
            ),
            None => "Add custom provider".to_string(),
        };
        let id = self.id.read(cx).text();
        let bad_id = (!id.is_empty() && !valid_id(id))
            .then(|| "Use lowercase letters, numbers, and dashes.".to_string())
            .or_else(|| taken_id(id, &self.taken))
            .map(|problem| div().text_color(danger).child(problem));
        let key_label = if self.has_key {
            "API key (stored — leave blank to keep)"
        } else {
            "API key (optional)"
        };
        let api_field = self.api_field(cx);
        let body = v_flex()
            .w_full()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .child(
                        Self::labelled("Display name", TextInput::new(&self.name))
                            .flex_1()
                            .min_w(rems(12.)),
                    )
                    .child(
                        Self::labelled("Provider id", TextInput::new(&self.id))
                            .flex_1()
                            .min_w(rems(12.))
                            .children(bad_id),
                    ),
            )
            .child(api_field)
            .child(Self::labelled("Base URL", TextInput::new(&self.url)))
            .child(Self::labelled(key_label, TextInput::new(&self.key)))
            .child(
                Self::labelled(
                    "Custom headers (optional)",
                    TextInput::new(&self.headers).min_lines(3.).max_lines(8.),
                )
                .child(div().text_color(muted).child("One Name: value per line.")),
            )
            .child(Self::labelled(
                "Compatibility overrides (optional JSON)",
                TextInput::new(&self.compat).min_lines(3.).max_lines(8.),
            ))
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(danger).child(error)),
            );
        let weak = cx.weak_entity();
        DialogShell::new("custom-provider", &self.focus, title)
            .description("Connect an OpenAI-compatible or other pi-ai supported endpoint.")
            .size(DialogSize::Small)
            .child(body)
            .footer(
                Button::new("custom-provider-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new(
                    "custom-provider-save",
                    if editing {
                        "Save provider"
                    } else {
                        "Add provider"
                    },
                )
                .style(ButtonStyle::Solid)
                .disabled(!self.can_submit(cx))
                .on_click(move |_, window, cx| {
                    weak.update(cx, |this, cx| this.save(window, cx)).ok();
                }),
            )
    }
}

#[cfg(test)]
#[path = "tests/custom_dialog.rs"]
mod tests;
