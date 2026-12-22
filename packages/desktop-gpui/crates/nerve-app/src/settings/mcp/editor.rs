//! An approved server's entry, edited on its page (the web's
//! `McpServerEditor`): Server and Environment or Headers. Changes save when
//! focus leaves the editor, on Enter, and when the page closes; saving records
//! the user's approval of what they wrote. A change made elsewhere replaces the
//! fields unless they hold unsaved edits.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
    rems,
};
use nerve_ui::components::{
    Callout, FieldRow, RowText, SegmentOption, SegmentedControl, SettingsSection,
};
use nerve_ui::prelude::*;

use super::fields::{FieldsEvent, ServerFields};
use super::form::{self, Submission, Transport};
use super::row::{Scope, ServerRow};
use super::state::{McpServers, SaveOutcome};

/// Called after a save with the name the server had and the entry as saved; a
/// rename moves its decisions and its page.
pub type SavedEntry = Rc<dyn Fn(&str, &ServerRow, &mut App)>;

pub struct ServerEditor {
    servers: Entity<McpServers>,
    scope: Scope,
    /// The entry as last read.
    row: ServerRow,
    fields: Entity<ServerFields>,
    /// What the file holds, as the fields would describe it.
    saved: Submission,
    /// The name the file has, or will have once the save in flight lands.
    name: String,
    saving: bool,
    name_locked: bool,
    /// Something else wants saving once the save in flight is answered.
    again: bool,
    /// The entry is being removed; nothing typed is saved any more.
    discarded: bool,
    error: Option<String>,
    file_problems: Option<Vec<String>>,
    on_saved: SavedEntry,
    focus: FocusHandle,
    stack_rows: bool,
    _subscriptions: Vec<Subscription>,
}

fn form_of(row: &ServerRow) -> form::FormValues {
    form::form_from_entry(&row.name, &row.entry, &row.secret_status())
}

impl ServerEditor {
    pub fn new(
        servers: Entity<McpServers>,
        row: ServerRow,
        on_saved: SavedEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fields = cx.new(|cx| ServerFields::new(window, cx));
        let values = form_of(&row);
        fields.update(cx, |fields, cx| fields.set(&values, window, cx));
        let focus = cx.focus_handle();
        let subscriptions = vec![
            cx.subscribe_in(
                &fields,
                window,
                |this, _, event: &FieldsEvent, window, cx| {
                    if matches!(event, FieldsEvent::Commit) {
                        this.commit(false, window, cx);
                    }
                },
            ),
            cx.observe(&fields, |_, _, cx| cx.notify()),
            // One focus scope: leaving it saves, moving inside does not.
            cx.on_focus_out(&focus, window, |this, _, window, cx| {
                this.commit(false, window, cx)
            }),
            // Leaving the page keeps what was typed.
            cx.on_release(|this, cx| this.commit_on_close(cx)),
        ];
        Self {
            servers,
            scope: row.scope,
            saved: form::entry_from_form(&values),
            name: row.name.clone(),
            row,
            fields,
            saving: false,
            name_locked: false,
            again: false,
            discarded: false,
            error: None,
            file_problems: None,
            on_saved,
            focus,
            stack_rows: false,
            _subscriptions: subscriptions,
        }
    }

    /// Forgets what was typed, for an entry being removed.
    pub fn discard(&mut self) {
        self.discarded = true;
    }

    pub fn set_stack_rows(&mut self, stack: bool, cx: &mut Context<Self>) {
        if self.stack_rows != stack {
            self.stack_rows = stack;
            cx.notify();
        }
    }

    fn current(&self, cx: &App) -> Submission {
        form::entry_from_form(&self.fields.read(cx).values(cx))
    }

    /// A rename moves the server's on/off choice in `agent.json`, which is not
    /// written while that file waits for a decision: the server would turn back
    /// on.
    pub fn lock_name(&mut self, locked: bool, cx: &mut Context<Self>) {
        if self.name_locked == locked {
            return;
        }
        self.name_locked = locked;
        let name = self.fields.read(cx).name.clone();
        name.update(cx, |name, cx| name.set_disabled(locked, cx));
        cx.notify();
    }

    /// The entry changed elsewhere (or a save came back): follow it unless the
    /// fields hold unsaved edits.
    pub fn sync(&mut self, row: &ServerRow, window: &mut Window, cx: &mut Context<Self>) {
        if (&row.name, &row.entry, &row.secrets)
            == (&self.row.name, &self.row.entry, &self.row.secrets)
        {
            return;
        }
        let next = form_of(row);
        if self.current(cx) == self.saved {
            self.fields
                .update(cx, |fields, cx| fields.set(&next, window, cx));
        }
        self.saved = form::entry_from_form(&next);
        self.name = row.name.clone();
        self.row = row.clone();
        cx.notify();
    }

    /// What a save would send, or why nothing is sent.
    fn pending(&self, replace_invalid: bool, cx: &App) -> Option<Result<Submission, String>> {
        if self.discarded {
            return None;
        }
        let values = self.fields.read(cx).values(cx);
        let submission = form::entry_from_form(&values);
        if submission == self.saved && !replace_invalid {
            return None;
        }
        Some(match form::validate(&values) {
            Some(problem) => Err(problem),
            None => Ok(submission),
        })
    }

    pub fn commit(&mut self, replace_invalid: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending(replace_invalid, cx) else {
            return;
        };
        if self.saving {
            self.again = true;
            return;
        }
        let submission = match pending {
            Ok(submission) => submission,
            Err(problem) => {
                self.error = Some(problem);
                cx.notify();
                return;
            }
        };
        let submitted = submission.clone();
        let previous = std::mem::replace(&mut self.name, submission.name.clone());
        self.saving = true;
        self.error = None;
        self.file_problems = None;
        cx.notify();
        let (scope, from) = (self.scope, previous.clone());
        let task = self.servers.update(cx, |servers, cx| {
            servers.save(scope, submission, Some(from), replace_invalid, cx)
        });
        let on_saved = self.on_saved.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            // The decisions follow a rename even if the page closed meanwhile.
            if let Ok(SaveOutcome::Saved { server }) = &result {
                cx.update(|_, cx| on_saved(&previous, server, cx)).ok();
            }
            this.update_in(cx, |this, window, cx| {
                this.saving = false;
                let mut saved = false;
                match result {
                    Ok(SaveOutcome::Saved { server }) => {
                        let next = form_of(&server);
                        // Typed secret values are stored now; the fields show
                        // them as kept.
                        if this.current(cx) == submitted {
                            this.fields
                                .update(cx, |fields, cx| fields.set(&next, window, cx));
                        }
                        this.saved = form::entry_from_form(&next);
                        this.name = server.name.clone();
                        this.row = *server;
                        saved = true;
                    }
                    Ok(SaveOutcome::Invalid { problems }) => {
                        this.name = previous;
                        this.error = Some(problems.join(" "));
                    }
                    Ok(SaveOutcome::FileInvalid { problems }) => {
                        this.name = previous;
                        this.file_problems = Some(problems);
                    }
                    Err(error) => {
                        this.name = previous;
                        this.error = Some(error);
                    }
                }
                if std::mem::take(&mut this.again) && saved {
                    this.commit(false, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn commit_on_close(&mut self, cx: &mut App) {
        let Some(Ok(submission)) = self.pending(false, cx) else {
            return;
        };
        let (scope, previous) = (self.scope, self.name.clone());
        let from = previous.clone();
        let task = self.servers.update(cx, |servers, cx| {
            servers.save(scope, submission, Some(from), false, cx)
        });
        let on_saved = self.on_saved.clone();
        cx.spawn(async move |cx| {
            if let Ok(SaveOutcome::Saved { server }) = task.await {
                cx.update(|cx| on_saved(&previous, &server, cx));
            }
        })
        .detach();
    }
}

impl Render for ServerEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let fields = self.fields.read(cx);
        let http = fields.transport == Transport::Http;
        let stack = self.stack_rows;
        let row = |title: &'static str, description: &'static str, control: gpui::AnyElement| {
            let text = RowText::new(title);
            let text = if description.is_empty() {
                text
            } else {
                text.description(description)
            };
            FieldRow::new(text).control(control).stacked(stack)
        };
        let wide = |title: &'static str, description: &'static str, input: TextInput| {
            let text = RowText::new(title);
            let text = if description.is_empty() {
                text
            } else {
                text.description(description)
            };
            FieldRow::new(text)
                .control(div().w_full().child(input))
                .stacked(true)
        };
        let entity = self.fields.clone();
        let transport = SegmentedControl::new("mcp-type", "Type")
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
        let full = |input: &Entity<TextArea>| div().w_full().child(TextInput::new(input));
        let mut server = SettingsSection::new("server", "Server")
            .description("Changes save when you leave a field.")
            .divided()
            .row(row(
                "Name",
                if self.name_locked {
                    "Read-only while your agent settings file is not trusted: a rename could not keep its on/off choice."
                } else {
                    "How the agent refers to it."
                },
                full(&fields.name).into_any_element(),
            ))
            .row(row("Type", "", transport.into_any_element()));
        if self.saving {
            server = server.action(
                h_flex()
                    .gap_1p5()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(Spinner::new().size(IconSize::XSmall))
                    .child("Saving"),
            );
        }
        server = if http {
            server.row(wide("URL", "", TextInput::new(&fields.url)))
        } else {
            server
                .row(row("Command", "", full(&fields.command).into_any_element()))
                .row(wide(
                    "Arguments",
                    "One per line.",
                    TextInput::new(&fields.args).min_lines(2.).max_lines(8.),
                ))
                .row(wide(
                    "Working directory",
                    "Optional.",
                    TextInput::new(&fields.cwd),
                ))
        };
        server = server
            .row(wide(
                "Description",
                "Optional. Shown in the list and to the agent.",
                TextInput::new(&fields.description),
            ))
            .row(row(
                "Request timeout",
                "Seconds. Optional.",
                div()
                    .w(rems(6.))
                    .child(TextInput::new(&fields.timeout))
                    .into_any_element(),
            ));
        let (title, pairs) = if http {
            ("Headers", fields.headers.clone())
        } else {
            ("Environment", fields.env.clone())
        };
        let environment = SettingsSection::new("environment", title)
            .description(
                "A secret value is stored on this computer; the file holds only a reference.",
            )
            .row(div().w_full().p_3().child(pairs));
        v_flex()
            .id("mcp-editor")
            .track_focus(&self.focus)
            .w_full()
            .gap_5()
            .children(
                self.error
                    .clone()
                    .map(|text| Callout::new("mcp-editor-error", Tone::Destructive, text)),
            )
            .when_some(self.file_problems.as_ref(), |el, problems| {
                el.child(
                    Callout::new(
                        "mcp-editor-file",
                        Tone::Warning,
                        "The file on disk is not valid",
                    )
                    .text(format!("{} Nothing was written.", problems.join(" ")))
                    .action(
                        Button::new("mcp-editor-replace", "Replace with a valid file")
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Compact)
                            .disabled(self.saving)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.commit(true, window, cx)),
                            ),
                    ),
                )
            })
            .child(server)
            .child(environment)
    }
}

#[cfg(test)]
#[path = "tests/editor.rs"]
mod tests;
