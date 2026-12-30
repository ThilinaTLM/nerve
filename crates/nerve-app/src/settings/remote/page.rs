//! Settings › Remote access: direct access for the apps, Tailscale, and connecting a device by QR code or
//! by copying the address and code. Paired devices, the same network and
//! Recent activity are its sub-pages.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Task, Window, div, prelude::FluentBuilder,
    rems,
};
use nerve_ui::components::{
    Badge, Callout, Confirm, ConfirmDialog, CopyButton, EmptyState, FieldRow, FormField, PageItem,
    PageList, RowText, SegmentOption, SegmentedControl, Select, SettingsSection, Switch, TextInput,
    ToggleRow,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::api;
use super::dialogs::{RenameDialog, seconds_left, ticking};
use super::model::{self, TunnelView};
use super::qr::qr_code;
use crate::hub::HubEvent;
use crate::local_storage::LocalStorage;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::app_config::{AppConfig, Field, Key, NotSaved};
use crate::settings::documents::AgentDocuments;
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};

const ALLOW_REMOTE: Key = ("network", "allowRemote");
const MOBILE_HTTPS: Key = ("network", "mobileHttps");
const HTTPS_PORT: Key = ("network", "httpsPort");
const TUNNEL_ENABLED: Key = ("network", "tunnelEnabled");
const TUNNEL_PORT: Key = ("network", "tunnelHttpsPort");
const IROH_ENABLED: Key = ("network", "irohEnabled");

/// The network a pairing link was last made for.
const NETWORK_KEY: &str = "nerve:pairing-network:v1";

/// Long enough to find the phone and open the camera.
const CODE_SECONDS: u32 = 300;

/// Where the server is reached from other networks: the tunnel and iroh.
type Addresses = [Option<String>; 2];

/// The code that "Connect a device" shows.
struct Pairing {
    /// The remote addresses when it was made: its links name them.
    addresses: Addresses,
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
    /// The daemon's `IrohStatus`; null until read.
    iroh: Value,
    /// The daemon's status was read.
    loaded: bool,
    /// Where this client reaches the daemon; only used for a pairing link
    /// when the daemon offers none of its own.
    origin: String,
    /// `None` until the first answer.
    devices: Option<Vec<Value>>,
    error: Option<String>,
    /// Only while the page itself is open, not a sub-page.
    pairing: Option<Pairing>,
    /// The network chosen for the link, by label.
    network: Option<String>,
    /// The QR code installs the certificate first (a phone that has never
    /// connected over the same network).
    setup: bool,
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
                        cx.notify();
                    }
                    "access.iroh_changed" => {
                        this.iroh = data["status"].clone();
                        cx.notify();
                    }
                    "access.device_paired" => {
                        // The shown code may be the one just used.
                        this.pairing = None;
                        this.load_devices(cx);
                        cx.notify();
                    }
                    "access.device_revoked" => this.load_devices(cx),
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
            iroh: Value::Null,
            loaded: false,
            origin: String::new(),
            devices: None,
            error: None,
            pairing: None,
            network: LocalStorage::get(cx, NETWORK_KEY),
            setup: false,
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
                this.iroh = status["iroh"].clone();
                this.origin = text(&status, "origin");
                this.loaded = true;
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
        cx.spawn(async move |this, cx| {
            let devices = devices.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match devices {
                    Ok(mut reply) => {
                        let list = reply["devices"].as_array_mut().map(std::mem::take);
                        this.devices = Some(list.unwrap_or_default());
                        this.error = None;
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a change to devices, then reads them again.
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

    /// Direct access on or off. On again retries after a problem.
    pub(super) fn set_iroh(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.save(
            json!({ "iroh": { "enabled": enabled } }),
            &[IROH_ENABLED],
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

    fn addresses(&self) -> Addresses {
        [(&self.tunnel, "url"), (&self.iroh, "address")]
            .map(|(status, key)| (status["state"] == "ready").then(|| text(status, key)))
    }

    /// Makes a code when none is shown, or when its links are out of date.
    fn sync_pairing(&mut self, cx: &mut Context<Self>) {
        let addresses = self.addresses();
        let current = |p: &Pairing| p.addresses == addresses;
        if self.loaded && !self.pairing.as_ref().is_some_and(current) {
            self.new_code(cx);
        }
    }

    fn new_code(&mut self, cx: &mut Context<Self>) {
        let addresses = self.addresses();
        self.pairing = Some(Pairing {
            addresses: addresses.clone(),
            code: None,
            error: None,
            _tick: ticking(cx),
        });
        let reply = api::send(
            &*self.api(cx),
            "POST",
            "/pairing-codes",
            json!({ "purpose": "mobile", "ttlSeconds": CODE_SECONDS }),
        );
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| {
                let shown = this.pairing.as_mut();
                let Some(pairing) = shown.filter(|p| p.addresses == addresses) else {
                    return;
                };
                match reply {
                    Ok(code) => pairing.code = Some(code),
                    Err(error) => pairing.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // ---------- direct access ----------

    fn direct(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let enabled = self.config.read(cx).leaf(IROH_ENABLED)?;
        let on = enabled.on();
        let weak = cx.weak_entity();
        let mut section = SettingsSection::new("remote-direct", "Direct access")
            .description(
                "Reach Nerve from anywhere with the Nerve app for desktop or Android. Browsers can't use it.",
            )
            .divided()
            .row(ToggleRow::new(
                RowText::new("Allow Nerve apps").description(enabled.locked.unwrap_or_else(|| {
                    "Nothing else to install. Only paired apps can connect, and traffic is encrypted between them and this computer. Public iroh relays help them find each other: they see IP addresses, never the content.".into()
                })),
                Switch::new("remote-iroh", "Allow Nerve apps", on)
                    .disabled(!enabled.editable)
                    .on_toggle(move |next, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.set_iroh(next, cx));
                    }),
            ));
        if on {
            let ready = self.iroh["state"] == "ready";
            let view = model::describe_iroh(&self.iroh);
            section = section.row(self.state("iroh", ready, view, Self::set_iroh, cx));
        }
        Some(section.into_any_element())
    }

    // ---------- Tailscale ----------

    fn tailscale(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let config = self.config.read(cx);
        let enabled = config.leaf(TUNNEL_ENABLED)?;
        let port = config.leaf(TUNNEL_PORT)?;
        let (on, port_text) = (enabled.on(), port.text());
        let _ = window;
        let weak = cx.weak_entity();
        let mut section = SettingsSection::new("remote-tailscale", "Tailscale")
            .description(
                "Reach Nerve from anywhere. Only devices signed in to your Tailscale account can, and nothing is exposed to the internet.",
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
            let ready = self.tunnel["state"] == "ready";
            let view = model::describe_tunnel(&self.tunnel);
            let state = self.state("tunnel", ready, view, Self::set_tunnel, cx);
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

    /// How one way of access is going, and what to do about a problem. `set`
    /// turns it on again.
    fn state(
        &self,
        id: &'static str,
        ready: bool,
        view: TunnelView,
        set: fn(&mut Self, bool, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
                h_flex()
                    .gap_2()
                    .when(view.warning, |el| el.text_color(warning))
                    .children(ready.then(|| {
                        Icon::new(IconName::CircleCheck)
                            .size(IconSize::Small)
                            .color(Tone::Success)
                    }))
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
                            Button::new(format!("remote-{id}-link"), label)
                                .style(ButtonStyle::Outlined)
                                .size(ControlSize::Small)
                                .on_click(move |_, _, cx| {
                                    crate::markdown::links::open_web(&href, cx)
                                })
                        }))
                        .when(view.retry, |el| {
                            el.child(
                                Button::new(format!("remote-{id}-retry"), "Try again")
                                    .style(ButtonStyle::Outlined)
                                    .size(ControlSize::Small)
                                    .on_click(move |_, _, cx| {
                                        let _ = weak.update(cx, |this, cx| set(this, true, cx));
                                    }),
                            )
                        }),
                )
            })
            .into_any_element()
    }

    // ---------- connect a device ----------

    /// One code, to scan or to copy.
    fn connect(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.sync_pairing(cx);
        let section = SettingsSection::new("remote-connect", "Connect a device").description(
            "Scan the code with the Nerve app or the phone's camera, or enter the address and code yourself.",
        );
        let muted = cx.theme().colors.text.muted;
        let error = self.pairing.as_ref().and_then(|p| p.error.clone());
        if let Some(error) = error {
            let retry = self.new_code_button("Try again", cx);
            return section
                .bare()
                .row(Callout::new("remote-code-error", Tone::Destructive, error).action(retry))
                .into_any_element();
        }
        let Some(code) = self.pairing.as_ref().and_then(|p| p.code.clone()) else {
            return section
                .row(
                    div()
                        .px_3()
                        .py_2()
                        .text_color(muted)
                        .child("Creating a code…"),
                )
                .into_any_element();
        };
        let links = model::pairing_links(&code, &self.origin);
        if links.is_empty() {
            return section
                .bare()
                .row(
                    EmptyState::new(
                        "Other devices can't reach Nerve yet",
                        "Turn on direct access or Tailscale above, or allow devices under Same network.",
                    )
                    .card(),
                )
                .into_any_element();
        }
        let chosen = model::default_link(&links, self.network.as_deref(), &self.origin);
        let link = &links[chosen];
        let setup_url = link["setupUrl"].as_str();
        let installing = self.setup && setup_url.is_some();
        let scanned = setup_url
            .filter(|_| self.setup)
            .or(link["url"].as_str())
            .unwrap_or_default();
        let left = seconds_left(&code);
        let expired = left == 0;
        let qr = v_flex()
            .items_center()
            .gap_2()
            .child(div().when(expired, |el| el.opacity(0.2)).child(qr_code(
                scanned,
                if installing {
                    "QR code for installing the certificate and pairing"
                } else {
                    "QR code for pairing a device"
                },
            )))
            .child(
                div()
                    .text_role(TextRole::Caption)
                    .text_color(muted)
                    .child(if expired {
                        "This code has expired.".to_string()
                    } else {
                        format!("Works once · {}:{:02} left", left / 60, left % 60)
                    }),
            );
        let address = model::link_address(link).to_string();
        let digits = text(&code, "code");
        let details = v_flex()
            .flex_1()
            .min_w(rems(16.))
            .gap_4()
            .children(self.network_choice(&links, chosen, cx))
            .children((link["kind"] == "iroh").then(|| {
                div().text_color(muted).child(
                    "Scan it inside the Nerve app: the phone's camera and browsers can't open this address.",
                )
            }))
            .children(setup_url.map(|_| self.setup_choice(cx)))
            .child(copy_field(
                "Server address",
                "remote-address",
                address,
                false,
                cx,
            ))
            .child(copy_field(
                "Pairing code",
                "remote-code",
                digits,
                expired,
                cx,
            ))
            .child(h_flex().child(self.new_code_button("New code", cx)));
        section
            .row(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap_6()
                    .p_4()
                    .child(qr)
                    .child(details),
            )
            .into_any_element()
    }

    fn new_code_button(&self, label: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new("remote-new-code", label)
            .icon(IconName::RefreshCw)
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .on_click(cx.listener(|this, _, _, cx| this.new_code(cx)))
    }

    /// Which of several networks the device is on.
    fn network_choice(
        &self,
        links: &[Value],
        chosen: usize,
        cx: &mut Context<Self>,
    ) -> Option<FormField> {
        if links.len() < 2 {
            return None;
        }
        let label = |link: &Value| SharedString::from(text(link, "label"));
        let options = links.iter().map(|l| (label(l), label(l))).collect();
        let weak = cx.weak_entity();
        let select = Select::new(
            "remote-pair-network",
            "Network",
            options,
            label(&links[chosen]),
        )
        .full_width()
        .on_change(move |next, _, cx| {
            LocalStorage::set(cx, NETWORK_KEY, next);
            let next = next.to_string();
            let _ = weak.update(cx, |this, cx| {
                this.network = Some(next);
                cx.notify();
            });
        });
        Some(FormField::new("Network").control(select))
    }

    /// Same-network addresses use Nerve's own certificate, which a phone has
    /// to install once.
    fn setup_choice(&self, cx: &mut Context<Self>) -> FormField {
        let weak = cx.weak_entity();
        let choice = SegmentedControl::new("remote-pair-setup", "Certificate")
            .size(ControlSize::Medium)
            .option(SegmentOption::new("ready", "Installed"))
            .option(SegmentOption::new("setup", "First time"))
            .selected(Some(if self.setup { "setup" } else { "ready" }))
            .on_select(move |next, _, cx| {
                let setup = next.as_ref() == "setup";
                let _ = weak.update(cx, |this, cx| {
                    this.setup = setup;
                    cx.notify();
                });
            });
        FormField::new("Certificate")
            .control(h_flex().child(choice))
            .hint("The first time, scan with the phone's camera: the code installs Nerve's certificate, then pairs.")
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
        let Some(devices) = &self.devices else {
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
        let description =
            "Browsers and apps that can open this Nerve. Each has its own revocable credential.";
        let others = devices.iter().any(|d| d["current"] != true);
        let weak = cx.weak_entity();
        let section = SettingsSection::new("remote-devices", "Paired devices")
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
            );
        let section = section.bare();
        let section = if devices.is_empty() {
            section.row(
                EmptyState::new(
                    "No paired devices",
                    "Connect one from Remote access to open Nerve from it.",
                )
                .card(),
            )
        } else {
            let rows: Vec<PageItem> = devices.iter().map(|d| self.device(d, cx)).collect();
            section.row(PageList::new("remote-device-list", "Devices").rows(rows))
        };
        section.into_any_element()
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

    /// A phone manages the paired devices only: changing how it connects could
    /// cut it off.
    fn overview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = self.config.read(cx).notices(&["network"], cx);
        blocks.extend(self.direct(cx).map(|s| ("direct", s)));
        blocks.extend(self.tailscale(window, cx).map(|s| ("tailscale", s)));
        blocks.push(("connect", self.connect(cx)));
        blocks
    }

    fn devices_blocks(&self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let error = self.error.as_ref().map(|error| {
            let error = Callout::new("remote-error", Tone::Destructive, error.clone());
            ("", error.into_any_element())
        });
        error
            .into_iter()
            .chain([("devices", self.devices_section(cx))])
            .collect()
    }

    fn network_blocks(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = self.config.read(cx).notices(&["network"], cx);
        blocks.extend(self.local_network(window, cx).map(|s| ("local-network", s)));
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

/// A value to copy into another device.
fn copy_field(
    label: &'static str,
    id: &'static str,
    value: String,
    dimmed: bool,
    cx: &App,
) -> FormField {
    FormField::new(label).control(
        h_flex()
            .w_full()
            .min_h(ControlSize::Large.height())
            .gap_2()
            .pl_3()
            .pr_0p5()
            .rounded(radius::MD)
            .bg(cx.theme().colors.surface.field)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_mono()
                    .when(dimmed, |el| el.opacity(0.4))
                    .child(value.clone()),
            )
            .child(CopyButton::new(id, value).label(format!("Copy {}", label.to_lowercase()))),
    )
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
        if item != Some("activity") {
            self.activity = None;
        }
        if item.is_some() {
            self.pairing = None;
        }
        match item {
            Some("activity") => {
                self.open_activity(cx);
                self.activity_blocks(cx)
            }
            Some("devices") => self.devices_blocks(cx),
            _ if nerve_ui::phone::touch_sizes() => self.devices_blocks(cx),
            Some("network") => self.network_blocks(window, cx),
            _ => self.overview(window, cx),
        }
    }

    fn ready(&self, cx: &App) -> bool {
        self.config.read(cx).snapshot.is_some() && self.devices.is_some()
    }
}

#[cfg(test)]
#[path = "tests/page.rs"]
mod tests;
