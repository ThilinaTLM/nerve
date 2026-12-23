//! Add or edit one account (the web's `AccountDialog`). Secrets are masked,
//! go out encrypted and are dropped with the dialog.

use std::collections::BTreeMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::components::{
    DialogShell, DialogSize, ModalLayer, ModalOptions, RadioGroup, RadioOption, Select, Switch,
    TextInput,
};
use nerve_ui::prelude::*;
use nerve_ui::text_area::TextArea;
use serde_json::json;

use super::account_form::{self, Input};
use super::model::{Account, AccountKind, Field, FieldType};
use super::state::Extensions;
use crate::settings::sign_in::{ACCOUNT_DESCRIPTION, SignIn, SignInPanel};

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
    /// After saving, the dialog shows the account's sign-in instead.
    signing_in: Option<(String, Entity<SignInPanel>, [Subscription; 2])>,
    focus: FocusHandle,
    on_saved: Saved,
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
        let level = if project_only && project.is_some() {
            "project"
        } else {
            "user"
        };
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
            signing_in: None,
            focus: cx.focus_handle(),
            on_saved,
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
        let flow = cx.new(|cx| SignIn::account(api, &kind, &id, cx));
        // A finished sign-in closes the dialog, as the web does.
        let observe = cx.observe_in(&flow, window, |this: &mut Self, flow, window, cx| {
            if flow.read(cx).succeeded() {
                this.state.update(cx, |state, cx| state.load(cx));
                ModalLayer::close(window, cx);
            }
            cx.notify();
        });
        let panel = cx.new(|cx| SignInPanel::new(flow, cx));
        let typed = cx.observe(&panel, |_, _, cx| cx.notify());
        self.signing_in = Some((name, panel, [observe, typed]));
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
        let body;
        let mut footer: Vec<AnyElement> = Vec::new();
        if let Some((name, panel, _)) = &self.signing_in {
            title = format!("Sign in to {name}").into();
            description = Some(ACCOUNT_DESCRIPTION);
            footer.push(cancel.into_any_element());
            if panel.read(cx).asks_text(cx) {
                let submit = panel.clone();
                footer.push(
                    Button::new("account-answer", "Submit")
                        .style(ButtonStyle::Solid)
                        .disabled(!panel.read(cx).can_submit(false, cx))
                        .on_click(move |_, _, cx| submit.update(cx, |p, cx| p.submit(cx)))
                        .into_any_element(),
                );
            }
            body = vec![panel.clone().into_any_element()];
        } else {
            let editing = self.account.is_some();
            title = format!(
                "{} {}",
                if editing { "Edit" } else { "Add" },
                self.kind.label
            )
            .into();
            body = self.form(cx);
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
