//! "Pair a device" and "Rename device".

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, FontWeight,
    IntoElement, ParentElement, Render, SharedString, Styled, Task, Window, div,
    prelude::FluentBuilder,
};
use nerve_ui::components::{
    Callout, CopyButton, DialogShell, DialogSize, FormField, ModalLayer, ModalOptions,
    SegmentOption, SegmentedControl, Select, TextInput,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::api;
use super::model;
use super::qr::qr_code;
use crate::local_storage::LocalStorage;
use crate::settings::api::SettingsApi;

const NETWORK_KEY: &str = "nerve:pairing-network:v1";

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Seconds a pairing code still works.
pub fn seconds_left(code: &Value) -> i64 {
    let expires = code["expiresAt"].as_i64().unwrap_or(0);
    ((expires - now_ms()).max(0) + 999) / 1000
}

/// Redraws the view once a second while it lives, for countdowns.
pub fn ticking<V: 'static>(cx: &mut Context<V>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
}

pub struct PairDialog {
    focus: FocusHandle,
    api: Rc<dyn SettingsApi>,
    /// The address this client talks to the daemon at.
    origin: String,
    secure_transport: bool,
    code: Option<Value>,
    error: Option<String>,
    loading: bool,
    network: Option<String>,
    /// Install the certificate first (a phone that has never connected).
    setup: bool,
    _tick: Task<()>,
}

impl PairDialog {
    pub fn open(
        api: Rc<dyn SettingsApi>,
        origin: String,
        secure_transport: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| {
            let mut this = Self {
                focus: cx.focus_handle(),
                api,
                origin,
                secure_transport,
                code: None,
                error: None,
                loading: false,
                network: LocalStorage::get(cx, NETWORK_KEY),
                setup: false,
                _tick: ticking(cx),
            };
            this.generate(cx);
            this
        });
        let focus = view.read(cx).focus.clone();
        ModalLayer::open(view, ModalOptions::default(), window, cx);
        window.focus(&focus, cx);
    }

    fn generate(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        let reply = api::send(
            &*self.api,
            "POST",
            "/pairing-codes",
            json!({ "purpose": "mobile" }),
        );
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match reply {
                    Ok(code) => this.code = Some(code),
                    Err(error) => {
                        this.code = None;
                        this.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn body(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = cx.theme().colors.clone();
        if let Some(error) = &self.error {
            let error = Callout::new("pair-error", Tone::Destructive, error.clone());
            return vec![error.into_any_element()];
        }
        let Some(code) = &self.code else {
            let loading = div().text_color(c.text.muted).child("Creating a code…");
            return vec![loading.into_any_element()];
        };
        let links = model::pairing_links(code, &self.origin);
        let chosen = model::default_link(&links, self.network.as_deref(), &self.origin);
        let link = &links[chosen];
        let label = link["label"].as_str().unwrap_or_default().to_string();
        let setup_url = link["setupUrl"].as_str();
        let url = setup_url
            .filter(|_| self.setup)
            .or(link["url"].as_str())
            .unwrap_or_default()
            .to_string();
        let left = seconds_left(code);
        let installing = self.setup && setup_url.is_some();
        let weak = cx.weak_entity();
        let no_links = code["links"].as_array().is_none_or(Vec::is_empty);
        let mut body = Vec::new();
        if links.len() > 1 {
            let weak = weak.clone();
            let options = links
                .iter()
                .map(|l| {
                    let label = SharedString::from(l["label"].as_str().unwrap_or("").to_string());
                    (label.clone(), label)
                })
                .collect();
            let select = Select::new("pair-network", "Network", options, label)
                .full_width()
                .on_change(move |next, _, cx| {
                    LocalStorage::set(cx, NETWORK_KEY, next);
                    let next = next.to_string();
                    let _ = weak.update(cx, |this, cx| {
                        this.network = Some(next);
                        cx.notify();
                    });
                });
            body.push(FormField::new("Network").control(select).into_any_element());
        }
        if setup_url.is_some() {
            let setup = SegmentedControl::new("pair-setup", "Device setup")
                .size(ControlSize::Medium)
                .option(SegmentOption::new("ready", "Ready"))
                .option(SegmentOption::new("setup", "First time on this device"))
                .selected(Some(if self.setup { "setup" } else { "ready" }))
                .on_select(move |next, _, cx| {
                    let setup = next.as_ref() == "setup";
                    let _ = weak.update(cx, |this, cx| {
                        this.setup = setup;
                        cx.notify();
                    });
                });
            body.push(
                FormField::new("Device setup")
                    .control(h_flex().child(setup))
                    .into_any_element(),
            );
        }
        let qr = qr_code(
            &url,
            if installing {
                "QR code for installing the certificate and pairing"
            } else {
                "QR code for pairing a device"
            },
        );
        let expiry = if left == 0 {
            "Code expired.".to_string()
        } else {
            format!("Expires in {left}s")
        };
        body.extend([
            FormField::new("QR code")
                .control(h_flex().when(left == 0, |el| el.opacity(0.4)).child(qr))
                .when(installing, |field| {
                    field.hint(
                        "Installs Nerve's local certificate so the phone trusts this address, then pairs. Only needed once per device.",
                    )
                })
                .into_any_element(),
            FormField::new("Code")
                .control(
                    div()
                        .font_mono()
                        .text_role(TextRole::Heading)
                        .font_weight(FontWeight::MEDIUM)
                        .child(code["code"].as_str().unwrap_or_default().to_string()),
                )
                .hint(expiry)
                .into_any_element(),
            FormField::new("Address")
                .control(
                    h_flex()
                        .w_full()
                        .min_h(ControlSize::Large.height())
                        .gap_2()
                        .pl_2()
                        .pr_0p5()
                        .rounded(radius::MD)
                        .bg(c.surface.field)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_mono()
                                .child(url.clone()),
                        )
                        .child(CopyButton::new("pair-copy", url).label("Copy pairing link")),
                )
                .into_any_element(),
        ]);
        if no_links {
            let warning = if self.secure_transport {
                Callout::new(
                    "pair-local",
                    Tone::Warning,
                    "This address only works on this computer. Turn on private access or same-network access to pair another device.",
                )
            } else {
                Callout::new(
                    "pair-plain",
                    Tone::Warning,
                    "This address isn't HTTPS, so other devices can't pair through it. Open Nerve through its HTTPS address, or set a public URL.",
                )
            };
            body.push(warning.into_any_element());
        }
        body
    }
}

impl Focusable for PairDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PairDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let body = self.body(cx);
        DialogShell::new("pair-dialog", &self.focus, "Pair a device")
            .size(DialogSize::Small)
            .description(
                "Scan the QR code with the device's camera, or open the address and enter the code. It works once.",
            )
            .children(body)
            .footer(
                Button::new("pair-close", "Close")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("pair-new", "New code")
                    .icon(IconName::RefreshCw)
                    .style(ButtonStyle::Outlined)
                    .disabled(self.loading)
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.generate(cx)
                    })),
            )
    }
}

pub struct RenameDialog {
    focus: FocusHandle,
    api: Rc<dyn SettingsApi>,
    path: String,
    name: Entity<TextArea>,
    error: Option<String>,
    busy: bool,
    on_saved: Rc<dyn Fn(&mut App)>,
    _subscription: gpui::Subscription,
}

impl RenameDialog {
    pub fn open(
        api: Rc<dyn SettingsApi>,
        device_id: &str,
        current: &str,
        on_saved: Rc<dyn Fn(&mut App)>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let path = format!("/devices/{}", api::segment(device_id));
        let current = current.to_string();
        let view = cx.new(|cx| {
            let name = cx.new(|cx| {
                let mut input = TextArea::new(cx)
                    .single_line(true)
                    .accessible_name("Device name")
                    .tab_stop();
                input.set_text(&current, cx);
                input
            });
            let subscription = cx.subscribe_in(
                &name,
                window,
                |this: &mut Self, _, event, window, cx| match event {
                    TextAreaEvent::Submit => this.save(window, cx),
                    _ => cx.notify(),
                },
            );
            Self {
                focus: cx.focus_handle(),
                api,
                path,
                name,
                error: None,
                busy: false,
                on_saved,
                _subscription: subscription,
            }
        });
        let name = view.read(cx).name.clone();
        ModalLayer::open(view, ModalOptions::default(), window, cx);
        window.focus(&name.focus_handle(cx), cx);
    }

    /// The name to save: 1 to 80 characters.
    fn typed(&self, cx: &App) -> Option<String> {
        let name = self.name.read(cx).text().trim().to_string();
        (1..=80).contains(&name.chars().count()).then_some(name)
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.typed(cx).filter(|_| !self.busy) else {
            return;
        };
        self.busy = true;
        self.error = None;
        let reply = api::send(&*self.api, "PATCH", &self.path, json!({ "name": name }));
        cx.spawn_in(window, async move |this, cx| {
            let reply = reply.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match reply {
                    Ok(_) => {
                        (this.on_saved)(cx);
                        ModalLayer::close(window, cx);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Focusable for RenameDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for RenameDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let usable = self.typed(cx).is_some() && !self.busy;
        DialogShell::new("rename-device", &self.focus, "Rename device")
            .size(DialogSize::Small)
            .child(TextInput::new(&self.name).label("Device name"))
            .children(
                self.error
                    .clone()
                    .map(|error| Callout::new("rename-error", Tone::Destructive, error)),
            )
            .footer(
                Button::new("rename-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("rename-save", "Save")
                    .style(ButtonStyle::Solid)
                    .disabled(!usable)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
    }
}
