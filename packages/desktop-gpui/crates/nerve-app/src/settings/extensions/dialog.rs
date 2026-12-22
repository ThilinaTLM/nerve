//! Add or edit one account (the web's `AccountDialog` and
//! `AccountSignInPanel`). Secrets are masked, go out encrypted and are dropped
//! with the dialog. Deleting is here too: the web keeps it on the Accounts
//! page, which has no native version.

use std::collections::BTreeMap;

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::components::{
    DialogShell, DialogSize, ModalLayer, ModalOptions, RadioGroup, RadioOption, Select, Switch,
    TextInput,
};
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};
use serde_json::{Value, json};

use super::account_form::{self, Input};
use super::model::{Account, AccountKind, Field, FieldType};
use super::signin::{SignIn, active};
use super::state::Extensions;

type Saved = Box<dyn Fn(&Account, &mut App)>;

enum FieldInput {
    Text(Entity<TextArea>),
    Choice(String),
    Switch(bool),
}

pub struct AccountDialog {
    state: Entity<Extensions>,
    kind: AccountKind,
    account: Option<Account>,
    /// The open project's name, offered as a level when adding.
    project: Option<SharedString>,
    project_only: bool,
    level: &'static str,
    name: Entity<TextArea>,
    fields: Vec<(String, Field, FieldInput)>,
    secrets: Vec<(String, super::model::SecretField, Entity<TextArea>)>,
    busy: bool,
    error: Option<String>,
    confirm_delete: bool,
    /// What the last connection test found: its line, and whether it needs
    /// attention.
    health: Option<(String, bool)>,
    /// After saving, the dialog shows the account's sign-in instead.
    signing_in: Option<(String, Entity<SignIn>, Subscription)>,
    answer: Entity<TextArea>,
    focus: FocusHandle,
    on_saved: Saved,
    _subscriptions: Vec<Subscription>,
}

fn input(
    name: &str,
    text: &str,
    placeholder: impl Into<SharedString>,
    cx: &mut App,
) -> Entity<TextArea> {
    let (name, placeholder, text) = (name.to_string(), placeholder.into(), text.to_string());
    cx.new(|cx| {
        let mut area = TextArea::new(cx)
            .single_line(true)
            .placeholder(placeholder)
            .accessible_name(name)
            .tab_stop();
        area.set_text(text, cx);
        area
    })
}

pub struct Request {
    pub state: Entity<Extensions>,
    pub kind: AccountKind,
    pub account: Option<Account>,
    pub project: Option<SharedString>,
    pub project_only: bool,
}

impl AccountDialog {
    pub fn open(
        request: Request,
        on_saved: impl Fn(&Account, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self::new(request, Box::new(on_saved), cx));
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

    fn new(request: Request, on_saved: Saved, cx: &mut Context<Self>) -> Self {
        let Request {
            state,
            kind,
            account,
            project,
            project_only,
        } = request;
        let name = input(
            "Account name",
            account.as_ref().map_or("", |a| &a.name),
            "Work",
            cx,
        );
        let fields = account_form::initial_fields(&kind, account.as_ref())
            .into_iter()
            .map(|(key, field, value)| {
                let value = match value {
                    Input::Switch(on) => FieldInput::Switch(on),
                    Input::Text(text) if field.kind == FieldType::Enum => FieldInput::Choice(text),
                    Input::Text(text) => FieldInput::Text(input(
                        &field.label,
                        &text,
                        field.placeholder.clone().unwrap_or_default(),
                        cx,
                    )),
                };
                (key, field, value)
            })
            .collect();
        let stored = account.as_ref().is_some_and(|a| a.state != "needs_sign_in");
        let secrets = kind
            .secret_fields()
            .into_iter()
            .map(|(name, secret)| {
                let placeholder = if stored {
                    "Leave blank to keep the current one".to_string()
                } else {
                    format!("Paste the {}", secret.label)
                };
                let area = input(&secret.label, "", placeholder, cx);
                area.update(cx, |area, cx| area.set_masked(true, cx));
                (name, secret, area)
            })
            .collect();
        let answer = input("Response", "", "Enter a response", cx);
        let level = if project_only && project.is_some() {
            "project"
        } else {
            "user"
        };
        let subscriptions = vec![cx.subscribe(&answer, |this: &mut Self, _, event, cx| {
            if matches!(event, TextAreaEvent::Submit) {
                this.answer_text(cx);
            }
            cx.notify();
        })];
        Self {
            state,
            kind,
            account,
            project,
            project_only,
            level,
            name,
            fields,
            secrets,
            busy: false,
            error: None,
            confirm_delete: false,
            health: None,
            signing_in: None,
            answer,
            focus: cx.focus_handle(),
            on_saved,
            _subscriptions: subscriptions,
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let inputs: Vec<(String, Field, Input)> = self
            .fields
            .iter()
            .map(|(key, field, value)| {
                let value = match value {
                    FieldInput::Text(area) => Input::Text(area.read(cx).text().to_string()),
                    FieldInput::Choice(value) => Input::Text(value.clone()),
                    FieldInput::Switch(on) => Input::Switch(*on),
                };
                (key.clone(), field.clone(), value)
            })
            .collect();
        let secrets: Vec<(String, String)> = self
            .secrets
            .iter()
            .map(|(name, _, area)| (name.clone(), area.read(cx).text().to_string()))
            .collect();
        let stored = self
            .account
            .as_ref()
            .is_some_and(|a| a.state != "needs_sign_in");
        let name = self.name.read(cx).text().to_string();
        let submission = match account_form::submit(&self.kind, &name, &inputs, &secrets, stored) {
            Ok(submission) => submission,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        let mut params = json!({
            "kind": self.kind.kind,
            "name": submission.name,
            "fields": submission.fields,
        });
        match &self.account {
            Some(account) => params["id"] = json!(account.id),
            None => {
                if self.level == "project"
                    && let Some(project) = self.state.read(cx).project_id()
                {
                    params["projectId"] = json!(project);
                }
            }
        }
        let adding = self.account.is_none();
        let secrets: BTreeMap<String, String> = submission.secrets;
        let task = self
            .state
            .update(cx, |state, cx| state.save_account(params, secrets, cx));
        self.busy = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(account) => {
                        if adding {
                            (this.on_saved)(&account, cx);
                        }
                        if adding && this.kind.signs_in() && account.state == "needs_sign_in" {
                            this.sign_in(account.id.clone(), account.name.clone(), window, cx);
                        } else {
                            ModalLayer::close(window, cx);
                        }
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sign_in(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let api = self.state.read(cx).api();
        let kind = self.kind.kind.clone();
        let flow = cx.new(|cx| SignIn::new(api, &kind, &id, cx));
        // A finished sign-in closes the dialog, as the web does.
        let observe = cx.observe_in(&flow, window, |this: &mut Self, flow, window, cx| {
            if flow.read(cx).succeeded() {
                this.state.update(cx, |state, cx| state.load(cx));
                ModalLayer::close(window, cx);
            }
            cx.notify();
        });
        self.signing_in = Some((name, flow, observe));
        cx.notify();
    }

    /// Signs in an account the list already has.
    pub fn open_sign_in(request: Request, window: &mut Window, cx: &mut App) {
        let Some(account) = request.account.clone() else {
            return;
        };
        let view = cx.new(|cx| {
            let mut this = Self::new(request, Box::new(|_, _| {}), cx);
            this.sign_in(account.id.clone(), account.name.clone(), window, cx);
            this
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
        window.focus(&view.read(cx).focus.clone(), cx);
    }

    fn answer_text(&mut self, cx: &mut Context<Self>) {
        let Some((_, flow, _)) = &self.signing_in else {
            return;
        };
        let Some((kind, id)) = flow.read(cx).asks_text() else {
            return;
        };
        let value = self.answer.read(cx).text().to_string();
        let allow_empty = flow
            .read(cx)
            .flow()
            .is_some_and(|f| f["interaction"]["allowEmpty"] == true);
        if value.trim().is_empty() && !allow_empty {
            return;
        }
        let value = if kind == "manual_redirect" {
            value.trim().to_string()
        } else {
            value
        };
        // The answer is not kept: a new field replaces the typed one.
        let answer = input("Response", "", "Enter a response", cx);
        self._subscriptions
            .push(cx.subscribe(&answer, |this, _, event, cx| {
                if matches!(event, TextAreaEvent::Submit) {
                    this.answer_text(cx);
                }
                cx.notify();
            }));
        self.answer = answer;
        flow.update(cx, |flow, cx| {
            flow.respond(
                json!({ "type": kind, "interactionId": id, "value": value }),
                cx,
            )
        });
    }

    /// Tests the account as it is saved.
    fn test(&mut self, cx: &mut Context<Self>) {
        let Some(account) = &self.account else {
            return;
        };
        let (kind, id) = (account.kind.clone(), account.id.clone());
        let task = self
            .state
            .update(cx, |state, cx| state.test_account(&kind, &id, cx));
        self.busy = true;
        self.error = None;
        self.health = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(health) => {
                        let status = health["status"].as_str().unwrap_or_default();
                        let (label, attention) = account_form::health_label(status);
                        let line = match health["message"].as_str() {
                            Some(message) => format!("{label}: {message}"),
                            None => label.to_string(),
                        };
                        this.health = Some((line, attention));
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = &self.account else {
            return;
        };
        let (kind, id) = (account.kind.clone(), account.id.clone());
        let task = self
            .state
            .update(cx, |state, cx| state.delete_account(&kind, &id, cx));
        self.busy = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => ModalLayer::close(window, cx),
                    Err(error) => {
                        this.error = Some(error);
                        this.confirm_delete = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn labelled(
        label: &str,
        control: impl IntoElement,
        help: Option<AnyElement>,
        cx: &App,
    ) -> AnyElement {
        v_flex()
            .w_full()
            .gap_1()
            .child(
                div()
                    .text_role(TextRole::Caption)
                    .text_color(cx.theme().colors.text.muted)
                    .child(label.to_string()),
            )
            .child(control)
            .children(help)
            .into_any_element()
    }

    /// Help text with its `http(s)` URLs as links.
    fn help(text: &str, id: &str, cx: &App) -> AnyElement {
        let colors = &cx.theme().colors;
        let link = cx.theme().status(Tone::Info).fg;
        let mut parts = Vec::new();
        for (index, (part, is_link)) in account_form::help_parts(text).into_iter().enumerate() {
            if !is_link {
                parts.push(div().child(part).into_any_element());
                continue;
            }
            let url = part.clone();
            parts.push(
                div()
                    .id(SharedString::from(format!("help-{id}-{index}")))
                    .role(Role::Link)
                    .aria_label(SharedString::from(part.clone()))
                    .tab_index(0)
                    .cursor_pointer()
                    .text_color(link)
                    .underline()
                    .child(part)
                    .on_click(move |_, _, cx| cx.open_url(&url))
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_wrap()
            .whitespace_normal()
            .text_role(TextRole::Caption)
            .text_color(colors.text.muted)
            .children(parts)
            .into_any_element()
    }

    fn form(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let page = cx.weak_entity();
        let mut body = vec![Self::labelled(
            "Account name",
            TextInput::new(&self.name),
            None,
            cx,
        )];
        for (key, field, value) in &self.fields {
            let help = field
                .description
                .as_ref()
                .map(|text| Self::help(text, key, cx));
            let control: AnyElement = match value {
                FieldInput::Text(area) => TextInput::new(area).into_any_element(),
                FieldInput::Choice(selected) => {
                    let (weak, key) = (page.clone(), key.clone());
                    Select::new(
                        format!("account-{key}"),
                        field.label.clone(),
                        field
                            .options
                            .iter()
                            .map(|o| (o.value.clone().into(), o.label.clone().into()))
                            .collect(),
                        selected.clone(),
                    )
                    .full_width()
                    .on_change(move |next, _, cx| {
                        weak.update(cx, |this, cx| {
                            this.set(&key, FieldInput::Choice(next.to_string()), cx)
                        })
                        .ok();
                    })
                    .into_any_element()
                }
                FieldInput::Switch(on) => {
                    let (weak, key) = (page.clone(), key.clone());
                    h_flex()
                        .child(
                            Switch::new(
                                SharedString::from(format!("account-{key}")),
                                field.label.clone(),
                                *on,
                            )
                            .hide_label()
                            .on_toggle(move |next, _, cx| {
                                weak.update(cx, |this, cx| {
                                    this.set(&key, FieldInput::Switch(next), cx)
                                })
                                .ok();
                            }),
                        )
                        .into_any_element()
                }
            };
            body.push(Self::labelled(&field.label, control, help, cx));
        }
        if let (None, Some(project)) = (&self.account, &self.project) {
            let weak = page.clone();
            let mut options = Vec::new();
            // A project's own extension keeps its accounts in the project.
            if !self.project_only {
                options.push(RadioOption::new("user", "User").detail("Available in every project"));
            }
            options.push(
                RadioOption::new("project", "Project only")
                    .detail(format!("Stored with {project}’s settings on this machine")),
            );
            let group = RadioGroup::new("account-level", "Level", options, self.level).on_change(
                move |next, _, cx| {
                    let level = if next.as_ref() == "project" {
                        "project"
                    } else {
                        "user"
                    };
                    weak.update(cx, |this, cx| {
                        this.level = level;
                        cx.notify();
                    })
                    .ok();
                },
            );
            // The rows' padding is taken back, so the marks start under the labels.
            let group = div().mx(rems(-0.5)).child(group);
            body.push(Self::labelled("Available to", group, None, cx));
        }
        for (name, secret, area) in &self.secrets {
            let help = secret.help.as_ref().map(|text| Self::help(text, name, cx));
            body.push(Self::labelled(
                &secret.label,
                TextInput::new(area),
                help,
                cx,
            ));
        }
        body
    }

    fn set(&mut self, key: &str, value: FieldInput, cx: &mut Context<Self>) {
        if let Some(field) = self.fields.iter_mut().find(|(k, ..)| k == key) {
            field.2 = value;
        }
        cx.notify();
    }

    /// What the sign-in asks for.
    fn panel(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some((_, flow, _)) = &self.signing_in else {
            return Vec::new();
        };
        let flow_entity = flow.clone();
        let flow = flow.read(cx);
        let muted = cx.theme().colors.text.muted;
        let danger = cx.theme().status(Tone::Destructive).fg;
        let line = |text: &str| {
            div()
                .text_color(muted)
                .child(text.to_string())
                .into_any_element()
        };
        let open = |id: String, label: String, url: String| {
            Button::new(SharedString::from(id), label)
                .style(ButtonStyle::Outlined)
                .icon(IconName::ExternalLink)
                .on_click(move |_, _, cx| cx.open_url(&url))
                .into_any_element()
        };
        let copy = |id: &str, label: &str, text: String| {
            Button::new(SharedString::from(id.to_string()), label.to_string())
                .style(ButtonStyle::Outlined)
                .icon(IconName::Copy)
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                })
                .into_any_element()
        };
        let again = {
            let flow = flow_entity.clone();
            Button::new("sign-in-again", "Try again")
                .style(ButtonStyle::Outlined)
                .disabled(flow_entity.read(cx).busy())
                .on_click(move |_, _, cx| flow.update(cx, |flow, cx| flow.start(cx)))
                .into_any_element()
        };
        let mut body = Vec::new();
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        match flow.flow() {
            Some(info) if active(info) => {
                let interaction = &info["interaction"];
                match interaction["type"].as_str().unwrap_or_default() {
                    "choice" => {
                        body.push(line(&text(&interaction["message"])));
                        for option in interaction["options"].as_array().into_iter().flatten() {
                            let id = text(&option["id"]);
                            let response = json!({
                                "type": "select",
                                "interactionId": interaction["interactionId"],
                                "selectedId": id,
                            });
                            let flow = flow_entity.clone();
                            let description = option["description"].as_str();
                            body.push(
                                Button::new(
                                    SharedString::from(format!("sign-in-option-{id}")),
                                    text(&option["label"]),
                                )
                                .style(ButtonStyle::Outlined)
                                .disabled(flow_entity.read(cx).busy())
                                .on_click(move |_, _, cx| {
                                    flow.update(cx, |flow, cx| flow.respond(response.clone(), cx))
                                })
                                .into_any_element(),
                            );
                            body.extend(description.map(|d| {
                                div()
                                    .mt(rems(-0.5))
                                    .text_role(TextRole::Caption)
                                    .text_color(muted)
                                    .child(d.to_string())
                                    .into_any_element()
                            }));
                        }
                    }
                    "browser" => {
                        let url = text(&interaction["authorizationUrl"]);
                        body.push(open(
                            "sign-in-open".into(),
                            "Open login page".into(),
                            url.clone(),
                        ));
                        body.push(copy("sign-in-copy-url", "Copy login URL", url));
                        body.push(line(&text(&interaction["instructions"])));
                        if !interaction["manualEntry"].is_null() {
                            body.push(Self::labelled(
                                &text(&interaction["manualEntry"]["label"]),
                                TextInput::new(&self.answer),
                                None,
                                cx,
                            ));
                        }
                    }
                    "device_code" => {
                        let url = text(&interaction["verificationUrl"]);
                        body.push(open(
                            "sign-in-verify".into(),
                            "Open verification page".into(),
                            url,
                        ));
                        let code = text(&interaction["userCode"]);
                        body.push(line("Enter this code:"));
                        body.push(
                            div()
                                .font_mono()
                                .text_role(TextRole::Heading)
                                .child(code.clone())
                                .into_any_element(),
                        );
                        body.push(copy("sign-in-copy-code", "Copy device code", code));
                    }
                    "text_input" => {
                        body.push(line(&text(&interaction["message"])));
                        let secret = interaction["inputKind"] == "secret";
                        self.answer
                            .update(cx, |area, cx| area.set_masked(secret, cx));
                        body.push(TextInput::new(&self.answer).into_any_element());
                    }
                    "progress" => {
                        body.push(line(&text(&interaction["message"])));
                        for (index, link) in interaction["links"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .enumerate()
                        {
                            let label = link["label"].as_str().unwrap_or("Open link");
                            body.push(open(
                                format!("sign-in-link-{index}"),
                                label.to_string(),
                                text(&link["url"]),
                            ));
                        }
                    }
                    _ => body.push(line("Starting login…")),
                }
            }
            Some(info) if info["state"] == "succeeded" => {
                body.push(line(&text(&info["successMessage"])));
            }
            Some(info) if info["state"] == "failed" => {
                body.push(
                    div()
                        .text_color(danger)
                        .child(text(&info["failure"]["message"]))
                        .into_any_element(),
                );
                if let Some(detail) = info["failure"]["detail"].as_str() {
                    body.push(line(detail));
                }
                body.push(again);
            }
            Some(_) => {
                body.push(line("Login was cancelled."));
                body.push(again);
            }
            None if flow_entity.read(cx).busy() => body.push(line("Starting login…")),
            None => body.push(again),
        }
        if let Some(error) = flow_entity.read(cx).error() {
            body.push(
                div()
                    .text_color(danger)
                    .child(error.to_string())
                    .into_any_element(),
            );
        }
        body
    }
}

impl Focusable for AccountDialog {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AccountDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.weak_entity();
        let cancel = Button::new("account-cancel", "Cancel")
            .style(ButtonStyle::Outlined)
            .on_click(|_, window, cx| ModalLayer::close(window, cx));
        let error = self.error.clone().map(|error| {
            div()
                .text_color(cx.theme().status(Tone::Destructive).fg)
                .child(error)
        });
        let title: SharedString;
        let mut description = None;
        let mut body;
        let mut footer: Vec<AnyElement> = Vec::new();
        if let Some((name, flow, _)) = &self.signing_in {
            title = format!("Sign in to {name}").into();
            description = Some(
                "Complete the sign-in in your browser. Your credentials stay on this computer.",
            );
            let flow = flow.read(cx);
            let asks = flow.asks_text().is_some();
            let weak = weak.clone();
            footer.push(
                Button::new("account-close", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx))
                    .into_any_element(),
            );
            if asks {
                footer.push(
                    Button::new("account-answer", "Submit")
                        .style(ButtonStyle::Solid)
                        .on_click(move |_, _, cx| {
                            weak.update(cx, |this, cx| this.answer_text(cx)).ok();
                        })
                        .into_any_element(),
                );
            }
            body = self.panel(cx);
        } else if let Some(account) = self.account.clone().filter(|_| self.confirm_delete) {
            title = "Delete account?".into();
            body = vec![
                div()
                    .child(format!(
                        "Delete “{}” and its stored credentials? Extensions that use it need \
                         another account.",
                        account.name
                    ))
                    .into_any_element(),
            ];
            footer.push(cancel.into_any_element());
            footer.push(
                Button::new("account-delete-confirm", "Delete")
                    .style(ButtonStyle::Destructive)
                    .disabled(self.busy)
                    .on_click(move |_, window, cx| {
                        weak.update(cx, |this, cx| this.delete(window, cx)).ok();
                    })
                    .into_any_element(),
            );
        } else {
            let editing = self.account.is_some();
            title = format!(
                "{} {}",
                if editing { "Edit" } else { "Add" },
                self.kind.label
            )
            .into();
            body = self.form(cx);
            if let Some((line, attention)) = &self.health {
                let colors = &cx.theme().colors;
                let color = if *attention {
                    cx.theme().status(Tone::Warning).fg
                } else {
                    colors.text.muted
                };
                body.push(
                    div()
                        .text_color(color)
                        .child(line.clone())
                        .into_any_element(),
                );
            }
            let testable = self
                .account
                .as_ref()
                .is_some_and(|a| account_form::can_test(&self.kind, a));
            if testable {
                let weak = weak.clone();
                footer.push(
                    Button::new("account-test", "Test connection")
                        .style(ButtonStyle::Outlined)
                        .disabled(self.busy)
                        .on_click(move |_, _, cx| {
                            weak.update(cx, |this, cx| this.test(cx)).ok();
                        })
                        .into_any_element(),
                );
            }
            if editing {
                let weak = weak.clone();
                footer.push(
                    Button::new("account-delete", "Delete account")
                        .style(ButtonStyle::Destructive)
                        .on_click(move |_, _, cx| {
                            weak.update(cx, |this, cx| {
                                this.confirm_delete = true;
                                cx.notify();
                            })
                            .ok();
                        })
                        .into_any_element(),
                );
            }
            let label = if editing {
                "Save account"
            } else if self.kind.signs_in() {
                "Add and sign in"
            } else {
                "Add"
            };
            footer.push(cancel.into_any_element());
            footer.push(
                Button::new("account-save", label)
                    .style(ButtonStyle::Solid)
                    .disabled(self.busy)
                    .on_click(move |_, window, cx| {
                        weak.update(cx, |this, cx| this.save(window, cx)).ok();
                    })
                    .into_any_element(),
            );
        }
        let mut dialog = DialogShell::new("account-dialog", &self.focus, title)
            .size(DialogSize::Medium)
            .when_some(description, |el, text| el.description(text))
            .child(v_flex().w_full().gap_3().children(body).children(error));
        for button in footer {
            dialog = dialog.footer(button);
        }
        dialog
    }
}
