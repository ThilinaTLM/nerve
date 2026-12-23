//! Connecting one provider (the web's `AddProviderDialog` after the provider
//! is chosen): an API key, or its subscription sign-in. The key is masked,
//! goes out encrypted and is dropped with the dialog.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nerve_ui::components::{Callout, DialogShell, DialogSize, ModalLayer, ModalOptions, TextInput};
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};

use super::auth::{AuthRoute, DialogKind, Provider, route};
use super::store_key;
use crate::settings::api::SettingsApi;
use crate::settings::sign_in::{SignIn, SignInPanel};

type Changed = Rc<dyn Fn(&mut App)>;

pub struct AddProviderDialog {
    api: Rc<dyn SettingsApi>,
    provider: Provider,
    key: Entity<TextArea>,
    /// The subscription sign-in; `None` while the dialog asks for a key.
    panel: Option<Entity<SignInPanel>>,
    busy: bool,
    error: Option<String>,
    changed: Changed,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl AddProviderDialog {
    /// `changed` runs once a credential was stored.
    pub fn open(
        api: Rc<dyn SettingsApi>,
        provider: Provider,
        kind: DialogKind,
        changed: impl Fn(&mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self::new(api, provider, kind, Rc::new(changed), window, cx));
        ModalLayer::open(
            view.clone(),
            ModalOptions {
                keep_on_outside_click: true,
                on_close: None,
            },
            window,
            cx,
        );
        if view.read(cx).panel.is_none() {
            let key = view.read(cx).key.clone();
            window.focus(&key.focus_handle(cx), cx);
        }
    }

    fn new(
        api: Rc<dyn SettingsApi>,
        provider: Provider,
        kind: DialogKind,
        changed: Changed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let key = cx.new(|cx| {
            let mut area = TextArea::new(cx)
                .single_line(true)
                .placeholder("Paste your API key")
                .accessible_name("API key")
                .tab_stop();
            area.set_masked(true, cx);
            area
        });
        let mut subscriptions =
            vec![
                cx.subscribe_in(&key, window, |this: &mut Self, _, event, window, cx| {
                    if matches!(event, TextAreaEvent::Submit) {
                        this.save(window, cx);
                    }
                    cx.notify();
                }),
            ];
        let panel = (route(kind) == AuthRoute::OAuth).then(|| {
            let flow = cx.new(|cx| SignIn::provider(api.clone(), &provider.provider, cx));
            let done = changed.clone();
            let mut told = false;
            subscriptions.push(cx.observe(&flow, move |_, flow, cx| {
                if !told && flow.read(cx).succeeded() {
                    told = true;
                    done(cx);
                }
                cx.notify();
            }));
            let panel = cx.new(|cx| SignInPanel::new(flow, cx));
            subscriptions.push(cx.observe(&panel, |_, _, cx| cx.notify()));
            panel
        });
        Self {
            api,
            provider,
            key,
            panel,
            busy: false,
            error: None,
            changed,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.key.read(cx).text().trim().to_string();
        if self.busy || key.is_empty() {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let (api, provider) = (self.api.clone(), self.provider.provider.clone());
        let task = cx
            .foreground_executor()
            .spawn(store_key(api, provider, key));
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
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

    fn form(&self, cx: &App) -> AnyElement {
        let muted = cx.theme().colors.text.muted;
        let warning = cx.theme().status(Tone::Warning).fg;
        v_flex()
            .w_full()
            .gap_2()
            .when_some(
                (self.provider.credential_type.as_deref() == Some("oauth")).then_some(()),
                |el, ()| {
                    el.child(div().text_color(warning).child(
                        "Saving an API key will replace the connected subscription for this \
                         provider.",
                    ))
                },
            )
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child("API key")
                    .children(
                        self.provider
                            .env_var
                            .clone()
                            .map(|name| div().font_mono().text_color(muted).child(name)),
                    ),
            )
            .child(TextInput::new(&self.key))
            .into_any_element()
    }
}

impl Focusable for AddProviderDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AddProviderDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let title: SharedString = format!("Connect {}", self.provider.display_name).into();
        let description = if self.panel.is_some() {
            "Complete the subscription login. Secrets are exchanged directly between the \
             orchestrator and the provider."
        } else {
            "Your API key is encrypted before it is sent to the orchestrator."
        };
        let warning = self
            .panel
            .as_ref()
            .and(self.provider.warning.clone())
            .map(|text| {
                Callout::new("add-provider-warning", Tone::Warning, text)
                    .icon(IconName::TriangleAlert)
                    .into_any_element()
            });
        let replaces = (self.panel.is_some()
            && self.provider.credential_type.as_deref() == Some("api_key"))
        .then(|| {
            div()
                .text_color(cx.theme().status(Tone::Warning).fg)
                .child("Connecting the subscription will replace the API key for this provider.")
        });
        let body = match &self.panel {
            Some(panel) => panel.clone().into_any_element(),
            None => self.form(cx),
        };
        let error = self.error.clone().map(|error| {
            div()
                .text_color(cx.theme().status(Tone::Destructive).fg)
                .child(error)
        });
        let shell = DialogShell::new("add-provider", &self.focus, title)
            .description(description)
            .size(DialogSize::Small)
            .child(
                v_flex()
                    .w_full()
                    .gap_4()
                    .children(warning)
                    .children(replaces)
                    .child(body)
                    .children(error),
            );
        let succeeded = self
            .panel
            .as_ref()
            .is_some_and(|p| p.read(cx).flow().read(cx).succeeded());
        if succeeded {
            return shell.footer(
                Button::new("add-provider-done", "Done")
                    .style(ButtonStyle::Solid)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            );
        }
        let shell = shell.footer(
            Button::new("add-provider-cancel", "Cancel")
                .style(ButtonStyle::Outlined)
                .on_click(|_, window, cx| ModalLayer::close(window, cx)),
        );
        match &self.panel {
            None => {
                let weak = cx.weak_entity();
                let label = if self.busy {
                    "Saving…"
                } else {
                    "Save API key"
                };
                shell.footer(
                    Button::new("add-provider-save", label)
                        .style(ButtonStyle::Solid)
                        .disabled(self.busy || self.key.read(cx).text().trim().is_empty())
                        .on_click(move |_, window, cx| {
                            weak.update(cx, |this, cx| this.save(window, cx)).ok();
                        }),
                )
            }
            Some(panel) if panel.read(cx).asks_text(cx) => {
                let submit = panel.clone();
                shell.footer(
                    Button::new("add-provider-submit", "Submit")
                        .style(ButtonStyle::Solid)
                        .disabled(!panel.read(cx).can_submit(true, cx))
                        .on_click(move |_, _, cx| submit.update(cx, |p, cx| p.submit(cx))),
                )
            }
            Some(_) => shell,
        }
    }
}
