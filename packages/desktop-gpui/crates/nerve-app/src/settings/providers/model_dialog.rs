//! Add or edit one custom model as JSON (the web's `ModelDefinitionDialog`).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, StatefulInteractiveElement,
    Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::code_editor::{CodeEditor, CodeEditorEvent};
use nerve_ui::components::{
    DialogShell, DialogSize, ModalLayer, ModalOptions, Picker, PickerEvent, PickerItem, PickerMode,
    PickerSection, Popover, PopoverPlacement,
};
use nerve_ui::prelude::*;
use serde_json::Value;

use super::auth::search_keywords;
use super::model_json::{DEFAULT_MODEL_JSON, model_to_json, parse_model_json};
use crate::code_syntax;
use crate::settings::api::{Method, SettingsApi};

/// A provider a model can be added to.
#[derive(Clone, Debug, PartialEq)]
pub struct Eligible {
    pub id: String,
    pub label: String,
    /// `Custom provider`, `Subscription login` or `API key configured`.
    pub detail: &'static str,
}

type Changed = Rc<dyn Fn(&mut App)>;

pub struct ModelDialog {
    api: Rc<dyn SettingsApi>,
    stored: Option<Value>,
    eligible: Vec<Eligible>,
    provider: String,
    providers: Entity<Picker>,
    providers_open: bool,
    editor: Entity<CodeEditor>,
    busy: bool,
    error: Option<String>,
    changed: Changed,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl ModelDialog {
    pub fn open(
        api: Rc<dyn SettingsApi>,
        stored: Option<Value>,
        eligible: Vec<Eligible>,
        changed: impl Fn(&mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self::new(api, stored, eligible, Rc::new(changed), window, cx));
        ModalLayer::open(
            view,
            ModalOptions {
                keep_on_outside_click: true,
                on_close: None,
            },
            window,
            cx,
        );
    }

    fn new(
        api: Rc<dyn SettingsApi>,
        stored: Option<Value>,
        eligible: Vec<Eligible>,
        changed: Changed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = stored
            .as_ref()
            .map_or_else(|| DEFAULT_MODEL_JSON.to_string(), model_to_json);
        let editor = cx.new(|cx| CodeEditor::new(code_syntax::factory(), window, cx));
        editor.update(cx, |editor, cx| {
            editor.open(&text, Some("json"), window, cx);
            editor.set_soft_wrap(true, window, cx);
        });
        let providers = cx.new(|cx| {
            Picker::new("model-provider", PickerMode::Single, window, cx)
                .searchable("Search providers…", window, cx)
                .width(rems(24.))
                .max_list_height(rems(18.))
        });
        let subscriptions = vec![
            cx.subscribe(&editor, |this: &mut Self, _, event, cx| {
                if matches!(event, CodeEditorEvent::Changed) {
                    this.error = None;
                    cx.notify();
                }
            }),
            cx.subscribe(&providers, |this: &mut Self, _, event, cx| {
                if let PickerEvent::Confirm(id) = event {
                    this.provider = id.to_string();
                }
                if matches!(event, PickerEvent::Confirm(_) | PickerEvent::Dismiss) {
                    this.providers_open = false;
                    cx.notify();
                }
            }),
        ];
        let provider = stored
            .as_ref()
            .and_then(|m| m["provider"].as_str())
            .unwrap_or_default()
            .to_string();
        Self {
            api,
            stored,
            eligible,
            provider,
            providers,
            providers_open: false,
            editor,
            busy: false,
            error: None,
            changed,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    fn available(&self) -> bool {
        self.eligible.iter().any(|p| p.id == self.provider)
    }

    fn parsed(&self, cx: &App) -> Result<Value, String> {
        parse_model_json(
            &self.editor.read(cx).text(cx),
            &self.provider,
            self.stored.as_ref(),
        )
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(model) = self.parsed(cx) else {
            return;
        };
        if self.busy || !self.available() {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let reply = self.api.call(Method::ModelSave, model);
        cx.spawn_in(window, async move |this, cx| {
            let result = reply.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(_) => {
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

    fn open_providers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.providers_open = !self.providers_open;
        if self.providers_open {
            let section = |title: &str, custom: bool| {
                let items: Vec<PickerItem> = self
                    .eligible
                    .iter()
                    .filter(|p| (p.detail == "Custom provider") == custom)
                    .map(|p| {
                        let mut item = PickerItem::new(p.id.clone(), p.label.clone())
                            .icon(provider_icon(&p.id, ""))
                            .detail(p.detail)
                            .checked(p.id == self.provider);
                        for word in search_keywords(&p.id, &p.label) {
                            item = item.keyword(word);
                        }
                        item
                    })
                    .collect();
                (!items.is_empty()).then(|| PickerSection::new(Some(title.to_string()), items))
            };
            let sections: Vec<PickerSection> = [
                section("Custom providers", true),
                section("Connected providers", false),
            ]
            .into_iter()
            .flatten()
            .collect();
            self.providers.update(cx, |picker, cx| {
                picker.set_sections(sections, cx);
                picker.reset(cx);
                picker.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn provider_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = self
            .eligible
            .iter()
            .find(|p| p.id == self.provider)
            .map(|p| p.label.clone())
            .unwrap_or_else(|| match self.provider.is_empty() {
                true => "Select a provider".to_string(),
                false => self.provider.clone(),
            });
        let trigger = ButtonLike::new("model-provider-trigger", format!("Provider: {label}"))
            .style(ButtonStyle::Outlined)
            .full_width()
            .selected(self.providers_open)
            .disabled(self.busy || self.stored.is_some())
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.open_providers(window, cx)),
            )
            .when(!self.provider.is_empty(), |b| {
                b.child(Icon::new(provider_icon(&self.provider, "")))
            })
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(Icon::new(IconName::ChevronDown).size(IconSize::Small));
        let weak = cx.weak_entity();
        let popover = Popover::new("model-provider-popover", div().w_full().child(trigger))
            .placement(PopoverPlacement::BelowStart)
            .when(self.providers_open, |p| p.content(self.providers.clone()))
            .on_dismiss(move |_, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.providers_open = false;
                    cx.notify();
                });
            });
        v_flex()
            .w_full()
            .gap_1()
            .child("Provider")
            .child(popover)
            .into_any_element()
    }
}

impl Focusable for ModelDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ModelDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let colors = cx.theme().colors.clone();
        let danger = cx.theme().status(Tone::Destructive).fg;
        let editing = self.stored.is_some();
        let title = match &self.stored {
            Some(stored) => format!("Edit {}", stored["name"].as_str().unwrap_or_default()),
            None => "Add model".to_string(),
        };
        let unavailable = (!self.provider.is_empty() && !self.available()).then(|| {
            div()
                .text_color(danger)
                .child("This provider is not configured or authenticated.")
        });
        let parsed = self.parsed(cx);
        let note = match &parsed {
            Err(error) if !self.provider.is_empty() => {
                div().text_color(danger).child(error.clone())
            }
            _ => div().text_color(colors.text.muted).child(
                "Paste one object from a provider's models array. Provider URLs and API keys \
                 stay in provider settings.",
            ),
        };
        let link = div()
            .id("model-json-source")
            .role(Role::Link)
            .aria_label("pi.dev/models")
            .tab_index(0)
            .cursor_pointer()
            .underline()
            .text_color(cx.theme().status(Tone::Info).fg)
            .child("pi.dev/models")
            .on_click(|_, _, cx| cx.open_url("https://pi.dev/models"));
        // Smaller in a low window, so the buttons stay in view.
        let height = (window.viewport_size().height - rems(26.).to_pixels(window.rem_size()))
            .min(rems(24.).to_pixels(window.rem_size()))
            .max(rems(10.).to_pixels(window.rem_size()));
        let body = v_flex()
            .w_full()
            .gap_3()
            .child(self.provider_field(cx))
            .children(unavailable)
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .justify_between()
                            .gap_2()
                            .child("Model JSON")
                            .child(
                                h_flex()
                                    .gap_1()
                                    .text_color(colors.text.muted)
                                    .child("Find model JSON on")
                                    .child(link),
                            ),
                    )
                    .child(
                        div()
                            .id("model-json")
                            .role(Role::Group)
                            .aria_label("Model definition JSON")
                            .w_full()
                            .h(height)
                            .overflow_hidden()
                            .border_1()
                            .border_color(colors.border.default)
                            .rounded(nerve_ui::style::radius::MD)
                            .bg(colors.surface.editor)
                            .child(self.editor.clone()),
                    )
                    .child(note),
            )
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(danger).child(error)),
            );
        let weak = cx.weak_entity();
        let ready = !self.busy && parsed.is_ok() && self.available();
        DialogShell::new("model-definition", &self.focus, title)
            .description("Select a configured provider and define one pi-compatible model.")
            .size(DialogSize::Wide)
            .child(body)
            .footer(
                Button::new("model-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new(
                    "model-save",
                    if editing { "Save model" } else { "Add model" },
                )
                .style(ButtonStyle::Solid)
                .disabled(!ready)
                .on_click(move |_, window, cx| {
                    weak.update(cx, |this, cx| this.save(window, cx)).ok();
                }),
            )
    }
}
