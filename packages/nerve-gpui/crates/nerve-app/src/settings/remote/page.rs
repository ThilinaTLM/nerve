//! Settings › Remote access: Tailscale, the same network, paired devices and
//! passkeys, and Recent activity (the web's `RemoteAccessSettingsPage`,
//! `DevicesSettingsPage` and `AccessActivityPage`).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Task, Window, div, prelude::FluentBuilder,
    rems,
};
use nerve_ui::components::{
    Badge, Callout, Confirm, ConfirmDialog, CopyButton, EmptyState, FieldRow, PageItem, PageList,
    RowText, Select, SettingsSection, Switch, TextInput, ToggleRow,
};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::api;
use super::dialogs::{PairDialog, RenameDialog, seconds_left, ticking};
use super::model::{self, TunnelView};
use super::qr::qr_code;
use crate::hub::HubEvent;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::app_config::{AppConfig, Field, Key, NotSaved};
use crate::settings::documents::AgentDocuments;
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};

const ALLOW_REMOTE: Key = ("network", "allowRemote");
const MOBILE_HTTPS: Key = ("network", "mobileHttps");
const HTTPS_PORT: Key = ("network", "httpsPort");
const TUNNEL_ENABLED: Key = ("network", "tunnelEnabled");
const TUNNEL_PORT: Key = ("network", "tunnelHttpsPort");

/// Long enough to find the phone and open the camera.
const PHONE_CODE_SECONDS: u32 = 300;

#[derive(Default)]
struct Devices {
    devices: Vec<Value>,
    passkeys: Vec<Value>,
    session: Value,
    legacy_bearer: bool,
}

/// The "Connect your phone" code, for one tunnel address.
struct PhoneCode {
    url: String,
    code: Option<Value>,
    error: Option<String>,
    _tick: Task<()>,
}

struct Activity {
    events: Vec<Value>,
    shown: usize,
    has_more: bool,
    loading: bool,
    busy: bool,
    error: Option<String>,
}

pub struct RemoteAccessPage {
    documents: Entity<AgentDocuments>,
    pub(super) config: Entity<AppConfig>,
    /// The daemon's `TunnelStatus`; null until read.
    tunnel: Value,
    /// Where this client reaches the daemon; only used for a pairing link
    /// when the daemon offers none of its own.
    origin: String,
    /// `None` until the first answer.
    devices: Option<Devices>,
    error: Option<String>,
    phone: Option<PhoneCode>,
    https_port: Field,
    activity: Option<Activity>,
    /// Bumped per read; late answers are dropped.
    generation: u64,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for RemoteAccessPage {}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_string()
}

impl RemoteAccessPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let config = AppConfig::new(&documents, cx);
        let hub = documents.read(cx).hub().clone();
        let https_port = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .accessible_name("HTTPS port")
                .tab_stop()
        });
        let focus = https_port.focus_handle(cx);
        let subscriptions = vec![
            cx.observe(&config, |_, _, cx| cx.notify()),
            // A port that was not written must not stay on screen.
            cx.subscribe(&config, |this: &mut Self, config, event: &NotSaved, cx| {
                if event.0.contains(&HTTPS_PORT) {
                    this.https_port.revert(&config, cx);
                }
            }),
            cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
                HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx),
                HubEvent::WorkbenchNotice { event_type, data } => match event_type.as_str() {
                    "access.tunnel_changed" => {
                        this.tunnel = data["status"].clone();
                        this.sync_phone(cx);
                        cx.notify();
                    }
                    "access.device_paired"
                    | "access.device_revoked"
                    | "access.passkeys_changed" => this.load_devices(cx),
                    _ => {}
                },
                _ => {}
            }),
            cx.subscribe(&https_port, |this, _, event, cx| {
                if matches!(event, TextAreaEvent::Submit) {
                    this.commit_port(cx);
                }
            }),
            cx.on_blur(&focus, window, |this, _, cx| this.commit_port(cx)),
        ];
        let mut this = Self {
            documents,
            config,
            tunnel: Value::Null,
            origin: String::new(),
            devices: None,
            error: None,
            phone: None,
            https_port: Field::new(HTTPS_PORT, https_port),
            activity: None,
            generation: 0,
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    fn api(&self, cx: &App) -> Rc<dyn SettingsApi> {
        self.documents.read(cx).api()
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let status = self.api(cx).call(Method::Status, json!({}));
        cx.spawn(async move |this, cx| {
            let Ok(status) = status.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.tunnel = status["tunnel"].clone();
                this.origin = text(&status, "origin");
                this.sync_phone(cx);
                cx.notify();
            });
        })
        .detach();
        self.load_devices(cx);
    }

    fn load_devices(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let api = self.api(cx);
        let devices = api::get(&*api, "/devices");
        let passkeys = api::get(&*api, "/passkeys");
        let session = api::get(&*api, "/session");
        cx.spawn(async move |this, cx| {
            let (devices, passkeys, session) = futures::join!(devices, passkeys, session);
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match (devices, passkeys, session) {
                    (Ok(mut devices), Ok(mut passkeys), Ok(session)) => {
                        let list = |value: &mut Value, key: &str| {
                            value[key]
                                .take()
                                .as_array_mut()
                                .map(std::mem::take)
                                .unwrap_or_default()
                        };
                        this.devices = Some(Devices {
                            legacy_bearer: devices["legacyBearerSeen"] == true,
                            devices: list(&mut devices, "devices"),
                            passkeys: list(&mut passkeys, "passkeys"),
                            session,
                        });
                        this.error = None;
                    }
                    (a, b, c) => this.error = a.and(b).and(c).err(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a change to devices or passkeys, then reads them again.
    fn mutate(&mut self, verb: &str, path: String, body: Value, cx: &mut Context<Self>) {
        let reply = api::send(&*self.api(cx), verb, &path, body);
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| match reply {
                Ok(_) => {
                    this.error = None;
                    this.load_devices(cx);
                }
                Err(error) => {
                    this.error = Some(error);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn save(&mut self, patch: Value, keys: &[Key], cx: &mut Context<Self>) {
        self.config.update(cx, |config, cx| {
            let seen = keys.iter().map(|key| config.seen(*key)).collect();
            config.save(json!({ "application": { "network": patch } }), seen, cx);
        });
    }

    /// Private access on or off, with the port it uses.
    pub(super) fn set_tunnel(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let port = self.config.read(cx).leaf(TUNNEL_PORT).map(|l| l.value);
        self.save(
            json!({ "tunnel": { "enabled": enabled, "httpsPort": port } }),
            &[TUNNEL_ENABLED, TUNNEL_PORT],
            cx,
        );
    }

    fn set_tunnel_port(&mut self, port: u64, cx: &mut Context<Self>) {
        self.save(
            json!({ "tunnel": { "httpsPort": port } }),
            &[TUNNEL_PORT],
            cx,
        );
    }

    pub(super) fn set_allow_remote(&mut self, on: bool, cx: &mut Context<Self>) {
        self.save(json!({ "allowRemote": on }), &[ALLOW_REMOTE], cx);
    }

    /// Saves a typed HTTPS port; anything else goes back to the saved one.
    pub(super) fn commit_port(&mut self, cx: &mut Context<Self>) {
        self.https_port.commit(
            &self.config,
            |typed| {
                typed
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port >= 1)
                    .map(Into::into)
            },
            |port| json!({ "application": { "network": { "httpsPort": port } } }),
            cx,
        );
        cx.notify();
    }

    /// A fresh phone code when the tunnel address appears or changes.
    fn sync_phone(&mut self, cx: &mut Context<Self>) {
        let url = (self.tunnel["state"] == "ready").then(|| text(&self.tunnel, "url"));
        match url {
            None => self.phone = None,
            Some(url) if self.phone.as_ref().is_none_or(|p| p.url != url) => {
                self.new_phone_code(url, cx)
            }
            Some(_) => {}
        }
    }

    fn new_phone_code(&mut self, url: String, cx: &mut Context<Self>) {
        self.phone = Some(PhoneCode {
            url: url.clone(),
            code: None,
            error: None,
            _tick: ticking(cx),
        });
        let reply = api::send(
            &*self.api(cx),
            "POST",
            "/pairing-codes",
            json!({ "purpose": "mobile", "ttlSeconds": PHONE_CODE_SECONDS }),
        );
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| {
                let Some(phone) = this.phone.as_mut().filter(|p| p.url == url) else {
                    return;
                };
                match reply {
                    Ok(code) => phone.code = Some(code),
                    Err(error) => phone.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // ---------- Tailscale ----------

    fn tailscale(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let config = self.config.read(cx);
        let enabled = config.leaf(TUNNEL_ENABLED)?;
        let port = config.leaf(TUNNEL_PORT)?;
        let (on, port_text) = (enabled.on(), port.text());
        let _ = window;
        let weak = cx.weak_entity();
        let mut section = SettingsSection::new("remote-tailscale", "Anywhere, with Tailscale")
            .description(
                "Recommended. Only devices signed in to your Tailscale account can reach Nerve, and nothing is exposed to the internet.",
            )
            .divided()
            .row(ToggleRow::new(
                RowText::new("Private access").description(
                    enabled.locked.unwrap_or_else(|| {
                        "Needs Tailscale on this computer and on your phone.".into()
                    }),
                ),
                Switch::new("remote-tunnel", "Private access", on)
                    .disabled(!enabled.editable)
                    .on_toggle(move |next, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.set_tunnel(next, cx));
                    }),
            ));
        if on {
            let state = if self.tunnel["state"] == "ready" {
                self.phone_card(cx)
            } else {
                self.tunnel_state(model::describe_tunnel(&self.tunnel), cx)
            };
            let weak = cx.weak_entity();
            let options = [
                ("443", "443 (no port in the address)"),
                ("8443", "8443"),
                ("10000", "10000"),
            ]
            .map(|(value, label)| (SharedString::from(value), SharedString::from(label)));
            let control = Select::new(
                "remote-tunnel-port",
                "Tailscale port",
                options.to_vec(),
                port_text,
            )
            .disabled(!port.editable)
            .on_change(move |next, _, cx| {
                if let Ok(port) = next.parse() {
                    let _ = weak.update(cx, |this, cx| this.set_tunnel_port(port, cx));
                }
            });
            section = section.row(state).row(
                FieldRow::new(
                    RowText::new("Port").description(port.locked.unwrap_or_else(|| {
                        "Change it only if another service already uses this port on Tailscale."
                            .into()
                    })),
                )
                .control(control),
            );
        }
        Some(section.into_any_element())
    }

    /// Anything but ready: what is wrong and the one thing to do about it.
    fn tunnel_state(&self, view: TunnelView, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let warning = cx.theme().status(Tone::Warning).fg;
        let weak = cx.weak_entity();
        v_flex()
            .w_full()
            .items_start()
            .gap_2()
            .px_3()
            .py_2()
            .child(
                div()
                    .when(view.warning, |el| el.text_color(warning))
                    .child(view.summary),
            )
            .children(
                view.detail
                    .map(|detail| div().text_color(c.text.muted).child(detail)),
            )
            .children(view.command.map(|command| {
                h_flex()
                    .max_w_full()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .font_mono()
                            .text_role(TextRole::Caption)
                            .child(command.clone()),
                    )
                    .child(CopyButton::new("remote-command", command).label("Copy command"))
            }))
            .when(view.link.is_some() || view.retry, |el| {
                el.child(
                    h_flex()
                        .gap_2()
                        .children(view.link.map(|(label, href)| {
                            Button::new("remote-tunnel-link", label)
                                .style(ButtonStyle::Outlined)
                                .size(ControlSize::Small)
                                .on_click(move |_, _, cx| cx.open_url(&href))
                        }))
                        .when(view.retry, |el| {
                            el.child(
                                Button::new("remote-tunnel-retry", "Try again")
                                    .style(ButtonStyle::Outlined)
                                    .size(ControlSize::Small)
                                    .on_click(move |_, _, cx| {
                                        let _ =
                                            weak.update(cx, |this, cx| this.set_tunnel(true, cx));
                                    }),
                            )
                        }),
                )
            })
            .into_any_element()
    }

    /// A QR code that opens Nerve's tailnet address and pairs the phone.
    fn phone_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let url = text(&self.tunnel, "url");
        let address = url.trim_end_matches('/').to_string();
        let code = self.phone.as_ref().and_then(|p| p.code.as_ref());
        let error = self.phone.as_ref().and_then(|p| p.error.clone());
        let left = code.map(seconds_left);
        let expired = left == Some(0);
        let remaining = |seconds: i64| {
            if seconds >= 60 {
                format!("{}:{:02}", seconds / 60, seconds % 60)
            } else {
                format!("{seconds}s")
            }
        };
        let weak = cx.weak_entity();
        let again = url.clone();
        let pair = code.map(|code| {
            format!(
                "{address}/#pair={}",
                code["code"].as_str().unwrap_or_default()
            )
        });
        let qr = v_flex()
            .items_center()
            .gap_2()
            .child(match pair {
                Some(pair) => div()
                    .when(expired, |el| el.opacity(0.4))
                    .child(qr_code(&pair, "QR code that connects your phone"))
                    .into_any_element(),
                None => div().size(rems(12.)).into_any_element(),
            })
            .when(expired || error.is_some(), |el| {
                el.child(
                    Button::new("remote-phone-code", "New code")
                        .icon(IconName::RefreshCw)
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            let url = again.clone();
                            let _ = weak.update(cx, |this, cx| this.new_phone_code(url, cx));
                        }),
                )
            })
            .children(left.filter(|_| !expired).map(|left| {
                div()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(format!("Works once · {} left", remaining(left)))
            }));
        let steps = [
            "Install Tailscale on your phone and sign in with the same account.",
            "Scan this code with the phone's camera.",
            "Add Nerve to the home screen to get notifications.",
        ];
        let guide = v_flex()
            .flex_1()
            .min_w(rems(16.))
            .gap_2()
            .child("Connect your phone")
            .children(steps.into_iter().enumerate().map(|(ix, step)| {
                h_flex()
                    .items_start()
                    .gap_2()
                    .text_color(c.text.muted)
                    .child(format!("{}.", ix + 1))
                    .child(div().flex_1().min_w_0().child(step))
            }))
            .children(
                error.map(|error| Callout::new("remote-phone-error", Tone::Destructive, error)),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_mono()
                            .text_role(TextRole::Caption)
                            .child(address.clone()),
                    )
                    .child(CopyButton::new("remote-address", address).label("Copy address")),
            );
        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_6()
            .px_3()
            .py_3()
            .child(qr)
            .child(guide)
            .into_any_element()
    }

    // ---------- same network ----------

    fn local_network(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let config = self.config.read(cx);
        let allow = config.leaf(ALLOW_REMOTE)?;
        let https = config.leaf(MOBILE_HTTPS)?;
        let port = config.leaf(HTTPS_PORT)?;
        self.https_port.sync(&self.config, window, cx);
        let weak = cx.weak_entity();
        let mut section = SettingsSection::new("remote-network", "On the same network")
            .description("For phones and computers on your Wi-Fi or home network.")
            .divided()
            .row(ToggleRow::new(
                RowText::new("Allow devices on this network").description(
                    allow.locked.clone().unwrap_or_else(|| {
                        "Each device pairs once with a code from this computer.".into()
                    }),
                ),
                Switch::new("remote-allow", "Allow devices on this network", allow.on())
                    .disabled(!allow.editable)
                    .on_toggle(move |next, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.set_allow_remote(next, cx));
                    }),
            ));
        if allow.on() {
            let weak = cx.weak_entity();
            section = section.row(ToggleRow::new(
                RowText::new("HTTPS for phones").description(https.locked.clone().unwrap_or_else(
                    || {
                        "Lets a phone install Nerve as an app. The phone trusts Nerve's certificate once while pairing.".into()
                    },
                )),
                Switch::new("remote-https", "HTTPS for phones", https.on())
                    .disabled(!https.editable)
                    .on_toggle(move |next, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.save(json!({ "mobileHttps": next }), &[MOBILE_HTTPS], cx)
                        });
                    }),
            ));
            if https.on() {
                self.https_port
                    .input
                    .update(cx, |input, cx| input.set_disabled(!port.editable, cx));
                let mut label = RowText::new("HTTPS port");
                if let Some(locked) = port.locked {
                    label = label.description(locked);
                }
                section = section.row(
                    FieldRow::new(label).control(
                        div()
                            .w(rems(7.))
                            .child(TextInput::new(&self.https_port.input)),
                    ),
                );
            }
        }
        Some(section.into_any_element())
    }

    // ---------- devices ----------

    fn devices_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(data) = &self.devices else {
            return SettingsSection::new("remote-devices", "Devices")
                .bare()
                .row(
                    EmptyState::new(
                        if self.error.is_some() {
                            "Could not load devices."
                        } else {
                            "Loading…"
                        },
                        "",
                    )
                    .card(),
                )
                .into_any_element();
        };
        let mut description =
            "Browsers and apps that can open this Nerve. Each has its own revocable credential."
                .to_string();
        if self.tunnel["state"] == "ready" {
            description += &format!(
                " Phones on your tailnet can pair at {}.",
                text(&self.tunnel, "url")
            );
        }
        let others = data.devices.iter().any(|d| d["current"] != true);
        let (weak, pair_weak) = (cx.weak_entity(), cx.weak_entity());
        let section = SettingsSection::new("remote-devices", "Devices")
            .description(description)
            .action(
                Button::new("remote-revoke-all", "Revoke all others")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .disabled(!others)
                    .on_click(move |_, window, cx| {
                        let weak = weak.clone();
                        ConfirmDialog::open(
                            Confirm {
                                title: "Revoke all other devices?".into(),
                                description: Some(
                                    "Every device except this one is signed out immediately."
                                        .into(),
                                ),
                                confirm_label: "Revoke all others".into(),
                                destructive: true,
                            },
                            move |_, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.mutate(
                                        "POST",
                                        "/devices/revoke-all".into(),
                                        json!({ "keepCurrent": true }),
                                        cx,
                                    )
                                });
                            },
                            window,
                            cx,
                        );
                    }),
            )
            .action(
                Button::new("remote-pair", "Pair a device")
                    .style(ButtonStyle::Solid)
                    .size(ControlSize::Small)
                    .on_click(move |_, window, cx| {
                        let _ = pair_weak.update(cx, |this, cx| this.pair(window, cx));
                    }),
            );
        let section = section.bare();
        let section = if data.devices.is_empty() {
            section.row(
                EmptyState::new(
                    "No paired devices",
                    "Pair a phone or another browser to open Nerve from it.",
                )
                .card(),
            )
        } else {
            let rows: Vec<PageItem> = data.devices.iter().map(|d| self.device(d, cx)).collect();
            section.row(PageList::new("remote-device-list", "Devices").rows(rows))
        };
        section.into_any_element()
    }

    fn pair(&self, window: &mut Window, cx: &mut Context<Self>) {
        let secure = self
            .devices
            .as_ref()
            .is_some_and(|d| d.session["secureTransport"] == true);
        PairDialog::open(self.api(cx), self.origin.clone(), secure, window, cx);
    }

    fn device(&self, device: &Value, cx: &mut Context<Self>) -> PageItem {
        let id = text(device, "id");
        let name = text(device, "name");
        let current = device["current"] == true;
        let expired = device["status"] == "expired";
        let seen = if current {
            "active now".to_string()
        } else {
            let at = device["lastSeenAt"].as_i64().unwrap_or(0);
            format!(
                "seen {}",
                model::last_seen(at, chrono::Utc::now().timestamp_millis())
            )
        };
        let summary = format!(
            "{} · {} · {seen}",
            model::kind_label(&text(device, "kind")),
            model::method_label(&text(device, "method")),
        );
        let api = self.api(cx);
        let weak = cx.weak_entity();
        let (rename_id, rename_name) = (id.clone(), name.clone());
        let mut item = PageItem::new(SharedString::from(format!("device-{id}")), name.clone())
            .summary(summary)
            .no_chevron()
            .action(
                IconButton::new(
                    SharedString::from(format!("device-{id}-rename")),
                    IconName::NotebookPen,
                    format!("Rename {name}"),
                )
                .on_click(move |_, window, cx| {
                    let weak = weak.clone();
                    RenameDialog::open(
                        api.clone(),
                        &rename_id,
                        &rename_name,
                        Rc::new(move |cx| {
                            let _ = weak.update(cx, |this, cx| this.load_devices(cx));
                        }),
                        window,
                        cx,
                    );
                }),
            );
        if current {
            item = item.badge(Badge::new("This device").tone(Tone::Brand));
        }
        if expired {
            item = item.badge(Badge::new("Expired").tone(Tone::Warning));
        }
        if !current {
            let weak = cx.weak_entity();
            let label = if expired { "Dismiss" } else { "Revoke" };
            item = item.action(
                IconButton::new(
                    SharedString::from(format!("device-{id}-revoke")),
                    IconName::Trash2,
                    format!("{label} {name}"),
                )
                .style(ButtonStyle::GhostDestructive)
                .on_click(move |_, window, cx| {
                    let (weak, path) = (weak.clone(), format!("/devices/{}", api::segment(&id)));
                    let revoke = move |cx: &mut App| {
                        let _ = weak.update(cx, |this, cx| {
                            this.mutate("DELETE", path.clone(), json!({}), cx)
                        });
                    };
                    // An expired device can't sign in: dismissing it asks nothing.
                    if expired {
                        revoke(cx);
                        return;
                    }
                    ConfirmDialog::open(
                        Confirm {
                            title: format!("Revoke {name}?").into(),
                            description: Some(
                                "It is signed out immediately and has to be paired again.".into(),
                            ),
                            confirm_label: "Revoke".into(),
                            destructive: true,
                        },
                        move |_, cx| revoke(cx),
                        window,
                        cx,
                    );
                }),
            );
        }
        item
    }

    fn passkeys_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let data = self.devices.as_ref()?;
        let enabled = data.session["passkey"]["required"] == true || !data.passkeys.is_empty();
        let description = if enabled {
            "Passkeys sign devices in when Nerve is reachable at its public URL."
        } else {
            "Passkeys are used when Nerve has a public URL. You can enroll them ahead of time."
        };
        let section = SettingsSection::new("remote-passkeys", "Passkeys").description(format!(
            "{description} Add one from Nerve in a web browser; this app can't create passkeys."
        ));
        let section = section.bare();
        let section = if data.passkeys.is_empty() {
            section.row(
                EmptyState::new("No passkeys", "A passkey signs in without a pairing code.").card(),
            )
        } else {
            let rows: Vec<PageItem> = data.passkeys.iter().map(|p| self.passkey(p, cx)).collect();
            section.row(PageList::new("remote-passkey-list", "Passkeys").rows(rows))
        };
        Some(section.into_any_element())
    }

    fn passkey(&self, passkey: &Value, cx: &mut Context<Self>) -> PageItem {
        let id = text(passkey, "id");
        let name = text(passkey, "name");
        let summary = match passkey["lastUsedAt"].as_i64() {
            Some(at) => format!(
                "Last used {}",
                model::last_seen(at, chrono::Utc::now().timestamp_millis())
            ),
            None => format!(
                "Added {}",
                model::date(passkey["createdAt"].as_i64().unwrap_or(0))
            ),
        };
        let weak = cx.weak_entity();
        PageItem::new(SharedString::from(format!("passkey-{id}")), name.clone())
            .summary(summary)
            .no_chevron()
            .action(
                IconButton::new(
                    SharedString::from(format!("passkey-{id}-remove")),
                    IconName::Trash2,
                    format!("Remove {name}"),
                )
                .style(ButtonStyle::GhostDestructive)
                .on_click(move |_, window, cx| {
                    let (weak, path) = (weak.clone(), format!("/passkeys/{}", api::segment(&id)));
                    ConfirmDialog::open(
                        Confirm {
                            title: format!("Remove {name}?").into(),
                            description: Some(
                                "You can no longer sign in with it. The last passkey can't be removed while a public URL is set.".into(),
                            ),
                            confirm_label: "Remove".into(),
                            destructive: true,
                        },
                        move |_, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.mutate("DELETE", path.clone(), json!({}), cx)
                            });
                        },
                        window,
                        cx,
                    );
                }),
            )
    }

    fn overview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = self.config.read(cx).notices(&["network"], cx);
        blocks.extend(self.tailscale(window, cx).map(|s| ("tailscale", s)));
        blocks.extend(self.local_network(window, cx).map(|s| ("local-network", s)));
        if let Some(error) = &self.error {
            blocks.push((
                "",
                Callout::new("remote-error", Tone::Destructive, error.clone()).into_any_element(),
            ));
        }
        if self.devices.as_ref().is_some_and(|d| d.legacy_bearer) {
            blocks.push((
                "",
                Callout::new(
                    "remote-legacy",
                    Tone::Warning,
                    "A remote client used the daemon token",
                )
                .icon(IconName::ShieldAlert)
                .text("Using the daemon token from another machine is deprecated and will stop working. Pair that client as a device instead, then rotate the local token.")
                .into_any_element(),
            ));
        }
        blocks.push(("devices", self.devices_section(cx)));
        blocks.extend(self.passkeys_section(cx).map(|s| ("passkeys", s)));
        blocks
    }

    // ---------- recent activity ----------

    fn open_activity(&mut self, cx: &mut Context<Self>) {
        if self.activity.is_none() {
            self.activity = Some(Activity {
                events: Vec::new(),
                shown: model::FIRST_PAGE,
                has_more: false,
                loading: true,
                busy: false,
                error: None,
            });
            self.load_activity(cx);
        }
    }

    fn load_activity(&mut self, cx: &mut Context<Self>) {
        let Some(activity) = self.activity.as_mut() else {
            return;
        };
        activity.busy = true;
        let shown = activity.shown;
        let path = format!("/audit?limit={}", model::activity_limit(shown));
        let reply = api::get(&*self.api(cx), &path);
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| {
                let Some(activity) = this.activity.as_mut() else {
                    return;
                };
                activity.busy = false;
                activity.loading = false;
                match reply {
                    Ok(mut reply) => {
                        let mut events = reply["events"]
                            .take()
                            .as_array_mut()
                            .map(std::mem::take)
                            .unwrap_or_default();
                        activity.has_more = model::has_more(events.len(), shown);
                        events.truncate(shown);
                        activity.events = events;
                        activity.error = None;
                    }
                    Err(error) => activity.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn show_more(&mut self, cx: &mut Context<Self>) {
        if let Some(activity) = self.activity.as_mut() {
            activity.shown += model::MORE_PAGE;
            self.load_activity(cx);
        }
    }

    fn clear_activity(&mut self, cx: &mut Context<Self>) {
        let reply = api::send(&*self.api(cx), "DELETE", "/audit", json!({}));
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| match reply {
                Ok(_) => this.load_activity(cx),
                Err(error) => {
                    if let Some(activity) = this.activity.as_mut() {
                        activity.error = Some(error);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn activity_blocks(&self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let Some(activity) = &self.activity else {
            return Vec::new();
        };
        let mut blocks = Vec::new();
        if let Some(error) = &activity.error {
            blocks.push((
                "",
                Callout::new("activity-error", Tone::Destructive, error.clone()).into_any_element(),
            ));
        }
        let muted = cx.theme().colors.text.muted;
        if activity.loading || activity.events.is_empty() {
            let text = if activity.loading {
                "Loading…"
            } else {
                "Nothing recorded yet."
            };
            blocks.push(("", div().text_color(muted).child(text).into_any_element()));
            return blocks;
        }
        let rows = activity.events.iter().enumerate().map(|(ix, event)| {
            let summary: Vec<String> = [
                Some(model::date_time(event["at"].as_i64().unwrap_or(0))),
                event["ip"].as_str().map(Into::into),
                event["detail"].as_str().map(Into::into),
            ]
            .into_iter()
            .flatten()
            .collect();
            let mut item = PageItem::new(
                SharedString::from(format!("activity-{ix}")),
                model::audit_label(event),
            )
            .summary(summary.join(" · "))
            .no_chevron();
            if model::audit_warns(event) {
                item = item.badge(Badge::new("Attention").tone(Tone::Warning));
            }
            item
        });
        blocks.push((
            "",
            PageList::new("activity-list", "Recent access activity")
                .rows(rows)
                .into_any_element(),
        ));
        if activity.has_more {
            let weak = cx.weak_entity();
            blocks.push((
                "",
                h_flex()
                    .w_full()
                    .justify_center()
                    .child(
                        Button::new("activity-more", "Show more")
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Small)
                            .disabled(activity.busy)
                            .on_click(move |_, _, cx| {
                                let _ = weak.update(cx, |this, cx| this.show_more(cx));
                            }),
                    )
                    .into_any_element(),
            ));
        }
        blocks
    }
}

impl SettingsPage for RemoteAccessPage {
    fn header(
        &mut self,
        item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        if item != Some("activity") {
            return PageHeader::default();
        }
        let empty = self
            .activity
            .as_ref()
            .is_none_or(|a| a.busy || a.events.is_empty());
        let weak = cx.weak_entity();
        PageHeader {
            actions: vec![
                Button::new("activity-clear", "Clear")
                    .icon(IconName::Trash2)
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .disabled(empty)
                    .on_click(move |_, window, cx| {
                        let weak = weak.clone();
                        ConfirmDialog::open(
                            Confirm {
                                title: "Clear recent activity?".into(),
                                description: Some(
                                    "Every recorded event is deleted. One entry stays, saying who cleared the activity.".into(),
                                ),
                                confirm_label: "Clear".into(),
                                destructive: true,
                            },
                            move |_, cx| {
                                let _ = weak.update(cx, |this, cx| this.clear_activity(cx));
                            },
                            window,
                            cx,
                        );
                    })
                    .into_any_element(),
            ],
            ..PageHeader::default()
        }
    }

    fn blocks(
        &mut self,
        item: Option<&str>,
        _layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        if item == Some("activity") {
            self.open_activity(cx);
            return self.activity_blocks(cx);
        }
        self.activity = None;
        self.overview(window, cx)
    }

    fn ready(&self, cx: &App) -> bool {
        self.config.read(cx).snapshot.is_some() && self.devices.is_some()
    }
}

#[cfg(test)]
#[path = "tests/page.rs"]
mod tests;
