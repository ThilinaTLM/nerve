//! Settings › Remote access: one switch in the header, the method other devices
//! use with its status and settings, and connecting a device by QR code or by
//! copying the address and code. Paired devices and Recent activity are its
//! sub-pages.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable,
    InteractiveElement as _, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement as _, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::components::{
    Badge, Callout, Confirm, ConfirmDialog, CopyButton, EmptyState, FieldRow, FormField, PageItem,
    PageList, RadioGroup, RadioOption, RowText, SegmentOption, SegmentedControl, Select,
    SettingsSection, Switch, TextInput, Tooltip,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::api;
use super::dialogs::{RenameDialog, seconds_left, ticking};
use super::model;
use super::qr::{qr_code, qr_placeholder};
use crate::hub::HubEvent;
use crate::local_storage::LocalStorage;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::app_config::{AppConfig, Field, Key, NotSaved};
use crate::settings::documents::AgentDocuments;
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};

const ALLOW_REMOTE: Key = ("network", "allowRemote");
const MOBILE_HTTPS: Key = ("network", "mobileHttps");
const HTTPS_PORT: Key = ("network", "httpsPort");
const PUBLIC_URL: Key = ("network", "publicUrl");
const REMOTE_ENABLED: Key = ("network", "remoteEnabled");
const REMOTE_METHOD: Key = ("network", "remoteMethod");
const TAILSCALE_PORT: Key = ("network", "tailscalePort");

/// The network a pairing link was last made for.
const NETWORK_KEY: &str = "nerve:pairing-network:v1";

/// Long enough to find the phone and open the camera.
const CODE_SECONDS: u32 = 300;

/// The height of "Connect a device" with the most fields (same network), kept
/// by every method and state so that the page does not jump.
const CONNECT_HEIGHT: f32 = 18.;

/// What "Connect a device" says while it has no code to show.
struct NoCode {
    /// Below the empty QR code.
    caption: String,
    /// In place of the empty fields.
    instead: Option<AnyElement>,
}

/// The code that "Connect a device" shows.
struct Pairing {
    /// The address of the chosen method when it was made: its links name it.
    address: Option<String>,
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
    /// The daemon's `RemoteAccessStatus`; null until read.
    remote: Value,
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
    /// connected over the same network). Until chosen, so while no other device
    /// is paired.
    setup: Option<bool>,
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
                    "access.remote_changed" => {
                        this.remote = data["remoteAccess"].clone();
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
            remote: Value::Null,
            loaded: false,
            origin: String::new(),
            devices: None,
            error: None,
            pairing: None,
            network: LocalStorage::get(cx, NETWORK_KEY),
            setup: None,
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
                this.remote = status["remoteAccess"].clone();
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

    /// Remote access on or off. On again retries after a problem.
    pub(super) fn set_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.save(
            json!({ "remoteAccess": { "enabled": on } }),
            &[REMOTE_ENABLED],
            cx,
        );
    }

    pub(super) fn set_method(&mut self, method: &str, cx: &mut Context<Self>) {
        self.save(
            json!({ "remoteAccess": { "method": method } }),
            &[REMOTE_METHOD],
            cx,
        );
    }

    fn set_tailscale_port(&mut self, port: u64, cx: &mut Context<Self>) {
        self.save(
            json!({ "remoteAccess": { "tailscale": { "httpsPort": port } } }),
            &[TAILSCALE_PORT],
            cx,
        );
    }

    /// Runs `change`, after a warning when this client itself may be connected
    /// through remote access.
    pub(super) fn change_access(
        &mut self,
        title: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let on = self
            .config
            .read(cx)
            .leaf(REMOTE_ENABLED)
            .is_some_and(|l| l.on());
        if !on || self.origin.is_empty() || model::is_this_computer(&self.origin) {
            return change(self, cx);
        }
        let weak = cx.weak_entity();
        ConfirmDialog::open(
            Confirm {
                title: title.into(),
                description: Some(
                    "You are connected from another device. It may lose its connection, and you can then only undo this on the computer running Nerve.".into(),
                ),
                confirm_label: "Continue".into(),
                destructive: true,
            },
            move |_, cx| {
                let _ = weak.update(cx, |this, cx| change(this, cx));
            },
            window,
            cx,
        );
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

    /// The address of the chosen method, once it works. Just after a change the
    /// daemon still reports the method before it.
    fn address(&self, cx: &App) -> Option<String> {
        let status = &self.remote["status"];
        let current = self.enabled(cx)
            && self
                .chosen(cx)
                .is_some_and(|m| self.remote["method"] == m.id);
        (current && status["state"] == "ready").then(|| text(status, "address"))
    }

    /// Makes a code when none is shown, or when its links are out of date.
    fn sync_pairing(&mut self, cx: &mut Context<Self>) {
        let address = self.address(cx);
        let current = |p: &Pairing| p.address == address;
        if self.loaded && !self.pairing.as_ref().is_some_and(current) {
            self.new_code(cx);
        }
    }

    fn new_code(&mut self, cx: &mut Context<Self>) {
        let address = self.address(cx);
        self.pairing = Some(Pairing {
            address: address.clone(),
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
                let Some(pairing) = shown.filter(|p| p.address == address) else {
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

    // ---------- the switch and the methods ----------

    /// The switch in the page's header.
    fn switch(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let enabled = self.config.read(cx).leaf(REMOTE_ENABLED)?;
        let weak = cx.weak_entity();
        let tip = enabled.locked.unwrap_or_else(|| {
            "Only devices you paired with a code from this computer can connect.".into()
        });
        let switch = Switch::new(
            "remote-enabled",
            "Allow remote access",
            enabled.value == true,
        )
        .disabled(!enabled.editable)
        .on_toggle(move |next, window, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.change_access("Turn off remote access?", window, cx, move |this, cx| {
                    this.set_enabled(next, cx)
                })
            });
        });
        Some(
            div()
                .id("remote-enabled-tip")
                .child(switch)
                .tooltip(Tooltip::text(tip))
                .into_any_element(),
        )
    }

    fn enabled(&self, cx: &App) -> bool {
        let enabled = self.config.read(cx).leaf(REMOTE_ENABLED);
        enabled.is_some_and(|l| l.on())
    }

    /// The method that is chosen, also while remote access is off.
    fn chosen(&self, cx: &App) -> Option<&'static model::Method> {
        let method = self.config.read(cx).leaf(REMOTE_METHOD)?.text();
        model::METHODS.iter().find(|m| m.id == method)
    }

    /// The choice, and below it the status and settings of the chosen method.
    fn method(
        &mut self,
        chosen: &'static model::Method,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.https_port.sync(&self.config, window, cx);
        let weak = cx.weak_entity();
        let options = model::METHODS
            .iter()
            .map(|method| RadioOption::new(method.id, method.label).tooltip(method.tooltip()))
            .collect();
        let choice = RadioGroup::new("remote-method", "Connection method", options, chosen.id)
            .horizontal()
            .on_change(move |next, window, cx| {
                if next.as_ref() == chosen.id {
                    return;
                }
                let next = next.clone();
                let _ = weak.update(cx, |this, cx| {
                    this.change_access(
                        "Change how devices connect?",
                        window,
                        cx,
                        move |this, cx| this.set_method(&next, cx),
                    )
                });
            });
        // The description follows the choice; the tooltips tell of the others.
        let view = self.view(chosen, cx);
        // Without a code to show, "Connect a device" tells of the problem.
        let problem = view.warning && self.reachable(cx);
        let text = RowText::new("Method")
            .mark(Self::status_mark(&view))
            .description(chosen.description);
        SettingsSection::new("remote-methods", "Connection")
            .divided()
            .row(
                FieldRow::new(text)
                    .stacked(true)
                    // The circles line up with the text above.
                    .control(div().mx(rems(-0.5625)).child(choice)),
            )
            .rows(problem.then(|| {
                div()
                    .px_3()
                    .py_2()
                    .child(self.problem(view, cx))
                    .into_any_element()
            }))
            .rows(self.method_settings(chosen.id, cx))
            .into_any_element()
    }

    /// The settings only one method has.
    fn method_settings(&self, method: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        match method {
            "lan" => {
                let port = self.config.read(cx).leaf(HTTPS_PORT)?;
                self.https_port
                    .input
                    .update(cx, |input, cx| input.set_disabled(!port.editable, cx));
                let label = RowText::new("Port").description(
                    port.locked
                        .unwrap_or_else(|| "Devices connect to this computer on it.".into()),
                );
                let input = TextInput::new(&self.https_port.input);
                let row = FieldRow::new(label).control(div().w(rems(7.)).child(input));
                Some(row.into_any_element())
            }
            "tailscale" => {
                let port = self.config.read(cx).leaf(TAILSCALE_PORT)?;
                let weak = cx.weak_entity();
                let options = [
                    ("443", "443 (no port in the address)"),
                    ("8443", "8443"),
                    ("10000", "10000"),
                ]
                .map(|(value, label)| (SharedString::from(value), SharedString::from(label)));
                let control = Select::new(
                    "remote-tailscale-port",
                    "Tailscale port",
                    options.to_vec(),
                    port.text(),
                )
                .disabled(!port.editable)
                .on_change(move |next, _, cx| {
                    if let Ok(port) = next.parse() {
                        let _ = weak.update(cx, |this, cx| this.set_tailscale_port(port, cx));
                    }
                });
                let label = RowText::new("Port").description(
                    port.locked
                        .unwrap_or_else(|| "Change it if another service uses it.".into()),
                );
                Some(FieldRow::new(label).control(control).into_any_element())
            }
            // Says so in a row, which keeps the sections below in their place.
            _ => {
                let label = RowText::new("Port").description("Direct connections don't need one.");
                let none = h_flex()
                    .min_h(ControlSize::Medium.height())
                    .text_color(cx.theme().colors.text.muted)
                    .child("Automatic");
                Some(FieldRow::new(label).control(none).into_any_element())
            }
        }
    }

    /// A server started to listen on the network does so whatever is chosen above.
    fn always_listening(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let config = self.config.read(cx);
        let allow = config.leaf(ALLOW_REMOTE)?;
        let https = config.leaf(MOBILE_HTTPS)?;
        if !allow.on() {
            return None;
        }
        let locked = allow.locked.or(https.locked);
        let text = RowText::new("Listens on the network at every start").description(
            locked.clone().unwrap_or_else(|| {
                "Set for a server that others reach by its address or through a proxy. Turning remote access off or changing the method doesn't affect it.".into()
            }),
        );
        let mut row = FieldRow::new(text);
        if locked.is_none() {
            row = row.control(
                Button::new("remote-always-off", "Turn off")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.change_access(
                            "Stop listening on the network?",
                            window,
                            cx,
                            |this, cx| {
                                this.save(
                                    json!({ "allowRemote": false, "mobileHttps": false }),
                                    &[ALLOW_REMOTE, MOBILE_HTTPS],
                                    cx,
                                )
                            },
                        )
                    })),
            );
        }
        Some(row.into_any_element())
    }

    /// Whether another device could connect now, so that a pairing code is of use.
    fn reachable(&self, cx: &App) -> bool {
        let config = self.config.read(cx);
        let set = |key| {
            config
                .leaf(key)
                .is_some_and(|l| l.on() || !l.text().is_empty() && l.text() != "false")
        };
        self.address(cx).is_some() || set(ALLOW_REMOTE) || set(PUBLIC_URL)
    }

    /// How the chosen method is doing.
    fn view(&self, method: &model::Method, cx: &App) -> model::StatusView {
        if !self.enabled(cx) {
            return model::describe(&Value::Null);
        }
        // Just after a change the daemon still reports the method before it.
        if self.remote["method"] == method.id {
            model::describe(&self.remote)
        } else {
            model::describe(&json!({ "status": { "state": "starting" } }))
        }
    }

    /// The status as an icon next to the label, with the words in its tooltip.
    fn status_mark(view: &model::StatusView) -> AnyElement {
        let still = |icon, color: TextColor| {
            Icon::new(icon)
                .size(IconSize::Small)
                .color(color)
                .into_any_element()
        };
        let icon = if view.warning {
            still(IconName::TriangleAlert, Tone::Warning.into())
        } else if view.ready {
            still(IconName::CircleCheck, Tone::Success.into())
        } else if view.off {
            still(IconName::CircleOff, TextColor::Muted)
        } else {
            Spinner::new().into_any_element()
        };
        let words: Vec<&str> = [Some(view.summary.as_str()), view.detail.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        div()
            .id("remote-status")
            .role(Role::Image)
            .aria_label(SharedString::from(format!("Status: {}", view.summary)))
            .tab_index(0)
            .child(icon)
            .tooltip(Tooltip::text(words.join("\n")))
            .into_any_element()
    }

    /// What is wrong with the chosen method and what to do about it.
    fn problem(&self, view: model::StatusView, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let warning = cx.theme().status(Tone::Warning).fg;
        let weak = cx.weak_entity();
        v_flex()
            .w_full()
            .items_start()
            .gap_2()
            .child(div().text_color(warning).child(view.summary))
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
                            Button::new("remote-state-link", label)
                                .style(ButtonStyle::Outlined)
                                .size(ControlSize::Small)
                                .on_click(move |_, _, cx| {
                                    crate::markdown::links::open_web(&href, cx)
                                })
                        }))
                        .when(view.retry, |el| {
                            el.child(
                                Button::new("remote-state-retry", "Try again")
                                    .style(ButtonStyle::Outlined)
                                    .size(ControlSize::Small)
                                    .on_click(move |_, _, cx| {
                                        let _ =
                                            weak.update(cx, |this, cx| this.set_enabled(true, cx));
                                    }),
                            )
                        }),
                )
            })
            .into_any_element()
    }

    // ---------- connect a device ----------

    /// One code, to scan or to copy, or its empty layout while there is none.
    fn connect(&mut self, method: &model::Method, cx: &mut Context<Self>) -> AnyElement {
        let reachable = self.reachable(cx);
        if reachable {
            self.sync_pairing(cx);
        } else {
            self.pairing = None;
        }
        // A server that always listens offers its other addresses meanwhile.
        let apps_only = method.id == "iroh" && (self.address(cx).is_some() || !reachable);
        let section = SettingsSection::new("remote-connect", "Connect a device").description(
            if apps_only {
                "Scan the code inside the Nerve app, not with the phone's camera, or enter the address and code there."
            } else {
                "Scan the code with the Nerve app or the phone's camera, or enter the address and code yourself."
            },
        );
        let body = match self.code(method, reachable, cx) {
            Ok((code, links)) => self.code_body(&code, &links, cx),
            Err(none) => self.no_code_body(method, none, cx),
        };
        let body = body
            .w_full()
            .min_h(rems(CONNECT_HEIGHT))
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap_6()
            .p_4();
        section.row(body).into_any_element()
    }

    /// The code to show with its links, or why there is none.
    fn code(
        &self,
        method: &model::Method,
        reachable: bool,
        cx: &mut Context<Self>,
    ) -> Result<(Value, Vec<Value>), NoCode> {
        let waiting = |caption: &str| NoCode {
            caption: caption.into(),
            instead: None,
        };
        if !reachable {
            let view = self.view(method, cx);
            if view.off {
                return Err(waiting("Remote access is off"));
            }
            if view.warning {
                return Err(NoCode {
                    caption: "No code yet".into(),
                    instead: Some(self.problem(view, cx)),
                });
            }
            return Err(waiting(&view.summary));
        }
        let pairing = self.pairing.as_ref();
        if let Some(error) = pairing.and_then(|p| p.error.clone()) {
            let retry = self.new_code_button("Try again", cx);
            let error = Callout::new("remote-code-error", Tone::Destructive, error).action(retry);
            return Err(NoCode {
                caption: "No code yet".into(),
                instead: Some(error.into_any_element()),
            });
        }
        let Some(code) = pairing.and_then(|p| p.code.clone()) else {
            return Err(waiting("Creating a code…"));
        };
        let links = model::pairing_links(&code, &self.origin);
        if links.is_empty() {
            let text = EmptyState::new(
                "Other devices can't reach Nerve yet",
                "Open Nerve through an address that starts with https, or turn on remote access above.",
            );
            return Err(NoCode {
                caption: "No code yet".into(),
                instead: Some(text.into_any_element()),
            });
        }
        Ok((code, links))
    }

    /// The layout of [`Self::code_body`] with nothing in it.
    fn no_code_body(
        &self,
        method: &model::Method,
        none: NoCode,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let qr = v_flex()
            .items_center()
            .gap_2()
            .child(qr_placeholder(cx))
            .child(
                div()
                    .text_role(TextRole::Caption)
                    .text_color(cx.theme().colors.text.muted)
                    .child(none.caption),
            );
        let details = v_flex().flex_1().min_w(rems(16.)).gap_4();
        let details = match none.instead {
            Some(instead) => details.child(instead),
            None => details
                .when(method.id == "lan", |el| {
                    el.child(empty_field("Network", cx))
                        .child(self.setup_choice(true, cx))
                })
                .child(empty_field("Server address", cx))
                .child(empty_field("Pairing code", cx))
                .child(h_flex().child(self.new_code_button("New code", cx).disabled(true))),
        };
        h_flex().child(qr).child(details)
    }

    fn code_body(&self, code: &Value, links: &[Value], cx: &mut Context<Self>) -> gpui::Div {
        let muted = cx.theme().colors.text.muted;
        let chosen = model::default_link(links, self.network.as_deref(), &self.origin);
        let link = &links[chosen];
        let setup_url = link["setupUrl"].as_str();
        let first_time = self.first_time();
        let installing = first_time && setup_url.is_some();
        let scanned = setup_url
            .filter(|_| first_time)
            .or(link["url"].as_str())
            .unwrap_or_default();
        let left = seconds_left(code);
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
        let digits = text(code, "code");
        let details = v_flex()
            .flex_1()
            .min_w(rems(16.))
            .gap_4()
            .children(self.network_choice(links, chosen, cx))
            .children(setup_url.map(|_| self.setup_choice(false, cx)))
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
        h_flex().child(qr).child(details)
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
        // Same network always names it, as its empty layout does.
        if links.len() < 2 && links[chosen]["setupUrl"].is_null() {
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

    fn first_time(&self) -> bool {
        let devices = self.devices.iter().flatten();
        self.setup
            .unwrap_or_else(|| !devices.into_iter().any(|d| d["current"] != true))
    }

    /// Same-network addresses use Nerve's own certificate, which a phone has
    /// to install once.
    fn setup_choice(&self, disabled: bool, cx: &mut Context<Self>) -> FormField {
        let weak = cx.weak_entity();
        let choice = SegmentedControl::new("remote-pair-setup", "Certificate")
            .size(ControlSize::Medium)
            .option(SegmentOption::new("ready", "Installed").disabled(disabled))
            .option(SegmentOption::new("setup", "First time").disabled(disabled))
            .selected(Some(if self.first_time() { "setup" } else { "ready" }))
            .on_select(move |next, _, cx| {
                let setup = next.as_ref() == "setup";
                let _ = weak.update(cx, |this, cx| {
                    this.setup = Some(setup);
                    cx.notify();
                });
            });
        FormField::new("Certificate")
            .control(h_flex().child(choice))
            .hint("The first time, scan with the phone's camera: the code installs Nerve's certificate, then pairs.")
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
        if let Some(method) = self.chosen(cx) {
            blocks.push(("method", self.method(method, window, cx)));
        }
        if let Some(row) = self.always_listening(cx) {
            let section = SettingsSection::new("remote-always", "This server").row(row);
            blocks.push(("always", section.into_any_element()));
        }
        if let Some(method) = self.chosen(cx) {
            blocks.push(("connect", self.connect(method, cx)));
        }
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

/// The place of a [`copy_field`] that has no value yet.
fn empty_field(label: &'static str, cx: &App) -> FormField {
    FormField::new(label).control(
        div()
            .w_full()
            .h(ControlSize::Large.height())
            .rounded(radius::MD)
            .bg(cx.theme().colors.surface.field)
            .opacity(0.5),
    )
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
            // A phone only manages the paired devices.
            let shown = item.is_none() && !nerve_ui::phone::touch_sizes();
            let switch = shown.then(|| self.switch(cx)).flatten();
            return PageHeader {
                actions: switch.into_iter().collect(),
                ..PageHeader::default()
            };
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
