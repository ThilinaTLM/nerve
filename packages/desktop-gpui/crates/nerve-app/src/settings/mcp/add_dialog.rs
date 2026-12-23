//! Add one server (the web's `McpServerDialog` and `McpServerForm`). The form
//! and the pasted JSON are two views of the same entry. Saving goes through the
//! daemon, which validates, stores secrets and records the approval; a file
//! that is invalid on disk is replaced only when the user chooses to.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, FontWeight, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
    rems,
};
use nerve_ui::components::{
    Callout, DialogShell, DialogSize, ModalLayer, ModalOptions, RadioGroup, RadioOption,
    SegmentOption, SegmentedControl,
};
use nerve_ui::prelude::*;
use serde_json::{Map, Value};

use super::fields::{FieldsEvent, ServerFields};
use super::form::{self, Transport};
use super::paste;
use super::row::Scope;
use super::state::{McpServers, SaveOutcome};

/// Called with the new server's level and name.
pub type Saved = Rc<dyn Fn(Scope, &str, &mut Window, &mut App)>;

const DESCRIPTION: &str = "Secret values are stored on this computer, never in the file.";
const JSON_PLACEHOLDER: &str = "{ \"mcpServers\": { \"github\": { \"command\": \"npx\", \"args\": [\"-y\", \"@modelcontextprotocol/server-github\"] } } }";

pub struct AddServerDialog {
    focus: FocusHandle,
    servers: Entity<McpServers>,
    /// A project is open, so the server can be added to it.
    project: bool,
    fields: Entity<ServerFields>,
    json_mode: bool,
    json: Entity<TextArea>,
    level: Scope,
    busy: bool,
    error: Option<String>,
    notice: Option<String>,
    file_problems: Option<Vec<String>>,
    /// Secret values typed in the form, kept while the JSON view is shown.
    typed_secrets: Map<String, Value>,
    on_saved: Saved,
    _subscriptions: Vec<Subscription>,
}

impl AddServerDialog {
    pub fn open(servers: Entity<McpServers>, on_saved: Saved, window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| Self::new(servers, on_saved, window, cx));
        ModalLayer::open(
            view.clone(),
            ModalOptions {
                keep_on_outside_click: true,
                on_close: None,
            },
            window,
            cx,
        );
        let name = view.read(cx).fields.read(cx).name.clone();
        window.focus(&name.focus_handle(cx), cx);
    }

    pub(super) fn new(
        servers: Entity<McpServers>,
        on_saved: Saved,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let project = servers.read(cx).project_id().is_some();
        let fields = cx.new(|cx| ServerFields::new(window, cx));
        let json = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder(JSON_PLACEHOLDER)
                .accessible_name("Server JSON")
                .tab_stop()
        });
        let subscriptions = vec![
            cx.subscribe_in(
                &fields,
                window,
                |this, _, event: &FieldsEvent, window, cx| {
                    // Enter submits the form; a removed row is not a submit.
                    if matches!(event, FieldsEvent::Commit) && this.enter_submits(window, cx) {
                        this.save(false, window, cx);
                    }
                },
            ),
            cx.observe(&fields, |_, _, cx| cx.notify()),
        ];
        Self {
            focus: cx.focus_handle(),
            servers,
            project,
            fields,
            json_mode: false,
            json,
            level: Scope::User,
            busy: false,
            error: None,
            notice: None,
            file_problems: None,
            typed_secrets: Map::new(),
            on_saved,
            _subscriptions: subscriptions,
        }
    }

    fn enter_submits(&self, window: &Window, cx: &App) -> bool {
        let fields = self.fields.read(cx);
        [
            &fields.name,
            &fields.command,
            &fields.cwd,
            &fields.url,
            &fields.description,
            &fields.timeout,
        ]
        .iter()
        .any(|input| input.focus_handle(cx).is_focused(window))
    }

    fn show_json(&mut self, cx: &mut Context<Self>) {
        let values = self.fields.read(cx).values(cx);
        let submission = form::entry_from_form(&values);
        let content = !values.command.trim().is_empty() || !values.url.trim().is_empty();
        let text = if content {
            form::entry_json(&submission.entry)
        } else {
            String::new()
        };
        self.typed_secrets = submission.secrets;
        self.json
            .update(cx, |json, cx| json.load_document(text, cx));
        self.notice = None;
        self.json_mode = true;
        cx.notify();
    }

    /// Reads the JSON into the form; false (with the error set) when it cannot
    /// be read.
    fn apply_json(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let pasted = match paste::parse(self.json.read(cx).text()) {
            Ok(pasted) => pasted,
            Err(message) => {
                self.error = Some(message.to_string());
                cx.notify();
                return false;
            }
        };
        let count = pasted.servers.len();
        let Some(first) = pasted.servers.into_iter().next() else {
            return false;
        };
        let name = first
            .name
            .unwrap_or_else(|| self.fields.read(cx).name.read(cx).text().to_string());
        let values = form::with_secret_values(
            form::form_from_entry(&name, &first.entry, &[]),
            &self.typed_secrets,
        );
        self.fields
            .update(cx, |fields, cx| fields.set(&values, window, cx));
        let mut notes = Vec::new();
        if count > 1 {
            notes.push(format!(
                "Found {count} servers; filled in {name}. Add the others one by one."
            ));
        }
        if !pasted.ignored.is_empty() {
            notes.push(format!("Not used by Nerve: {}.", pasted.ignored.join(", ")));
        }
        self.notice = (!notes.is_empty()).then(|| notes.join(" "));
        self.error = None;
        cx.notify();
        true
    }

    fn show_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.apply_json(window, cx) {
            self.json_mode = false;
        }
    }

    pub(super) fn save(
        &mut self,
        replace_invalid: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || (self.json_mode && !self.apply_json(window, cx)) {
            return;
        }
        let values = self.fields.read(cx).values(cx);
        if let Some(problem) = form::validate(&values) {
            self.error = Some(problem);
            cx.notify();
            return;
        }
        let submission = form::entry_from_form(&values);
        let name = submission.name.clone();
        let scope = if self.project {
            self.level
        } else {
            Scope::User
        };
        self.busy = true;
        self.error = None;
        cx.notify();
        let task = self.servers.update(cx, |servers, cx| {
            servers.save(scope, submission, None, replace_invalid, cx)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(SaveOutcome::Saved { .. }) => {
                        ModalLayer::close(window, cx);
                        (this.on_saved.clone())(scope, &name, window, cx);
                    }
                    Ok(SaveOutcome::Invalid { problems }) => {
                        this.file_problems = None;
                        this.error = Some(problems.join(" "));
                    }
                    Ok(SaveOutcome::FileInvalid { problems }) => {
                        this.file_problems = Some(problems);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn form(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let fields = self.fields.read(cx);
        let http = fields.transport == Transport::Http;
        let entity = self.fields.clone();
        let transport = SegmentedControl::new("mcp-add-transport", "Transport")
            .options([
                SegmentOption::new("stdio", "Local command"),
                SegmentOption::new("http", "HTTP URL"),
            ])
            .selected(Some(if http { "http" } else { "stdio" }))
            .on_select(move |value: &SharedString, _, cx| {
                let transport = if value.as_ref() == "http" {
                    Transport::Http
                } else {
                    Transport::Stdio
                };
                entity.update(cx, |fields, cx| fields.set_transport(transport, cx));
            });
        let labelled = |label: &'static str, content: gpui::AnyElement| {
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_role(TextRole::Ui)
                        .font_weight(FontWeight::MEDIUM)
                        .child(label),
                )
                .child(content)
        };
        v_flex()
            .gap_3()
            .child(h_flex().child(transport))
            .map(|el| {
                if http {
                    el.child(TextInput::new(&fields.url).label("URL"))
                        .child(labelled(
                            "Headers",
                            fields.headers.clone().into_any_element(),
                        ))
                } else {
                    el.child(TextInput::new(&fields.command).label("Command"))
                        .child(
                            TextInput::new(&fields.args)
                                .label("Arguments, one per line")
                                .min_lines(2.)
                                .max_lines(6.),
                        )
                        .child(TextInput::new(&fields.cwd).label("Working directory (optional)"))
                        .child(labelled(
                            "Environment variables",
                            fields.env.clone().into_any_element(),
                        ))
                }
            })
            .child(TextInput::new(&fields.description).label("Description (optional)"))
            .child(div().w(rems(16.)).child(
                TextInput::new(&fields.timeout).label("Request timeout in seconds (optional)"),
            ))
            .into_any_element()
    }
}

impl Focusable for AddServerDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AddServerDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let this = cx.weak_entity();
        let level = self.project.then(|| {
            let this = this.clone();
            RadioGroup::new(
                "mcp-add-level",
                "Available to",
                vec![
                    RadioOption::new("user", "User").detail("Available in every project"),
                    RadioOption::new("project", "This project")
                        .detail("Stored in the project and shared through the repository"),
                ],
                self.level.key(),
            )
            .on_change(move |value: &SharedString, _, cx| {
                let level = if value.as_ref() == "project" {
                    Scope::Project
                } else {
                    Scope::User
                };
                this.update(cx, |this, cx| {
                    this.level = level;
                    cx.notify();
                })
                .ok();
            })
        });
        let mode = {
            let this = this.clone();
            SegmentedControl::new("mcp-add-mode", "Editing mode")
                .options([
                    SegmentOption::new("form", "Form"),
                    SegmentOption::new("json", "Paste JSON"),
                ])
                .selected(Some(if self.json_mode { "json" } else { "form" }))
                .on_select(move |value: &SharedString, window, cx| {
                    let json = value.as_ref() == "json";
                    this.update(cx, |this, cx| {
                        if json && !this.json_mode {
                            this.show_json(cx);
                        } else if !json && this.json_mode {
                            this.show_form(window, cx);
                        }
                    })
                    .ok();
                })
        };
        let body = if self.json_mode {
            TextInput::new(&self.json)
                .min_lines(10.)
                .max_lines(16.)
                .into_any_element()
        } else {
            self.form(cx)
        };
        let name = self.fields.read(cx).name.clone();
        DialogShell::new("mcp-add-dialog", &self.focus, "Add MCP server")
            .size(DialogSize::Medium)
            .description(DESCRIPTION)
            .child(
                v_flex()
                    .gap_3()
                    .children(level)
                    .child(TextInput::new(&name).label("Name"))
                    .child(h_flex().child(mode))
                    .children(
                        self.notice
                            .clone()
                            .map(|text| Callout::new("mcp-add-notice", Tone::Info, text)),
                    )
                    .child(body)
                    .children(self.file_problems.as_ref().map(|problems| {
                        Callout::new(
                            "mcp-add-file",
                            Tone::Warning,
                            "The file on disk is not valid",
                        )
                        .text(format!("{} Nothing was written.", problems.join(" ")))
                        .action(
                            Button::new("mcp-add-replace", "Replace with a valid file")
                                .style(ButtonStyle::Outlined)
                                .size(ControlSize::Compact)
                                .disabled(self.busy)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.save(true, window, cx)),
                                ),
                        )
                    }))
                    .children(
                        self.error
                            .clone()
                            .map(|text| Callout::new("mcp-add-error", Tone::Destructive, text)),
                    ),
            )
            .footer(
                Button::new("mcp-add-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("mcp-add-save", "Save")
                    .style(ButtonStyle::Solid)
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.save(false, window, cx))),
            )
    }
}

#[cfg(test)]
#[path = "tests/add_dialog.rs"]
mod tests;
