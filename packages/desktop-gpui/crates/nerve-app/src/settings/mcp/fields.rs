//! The inputs of one entry, shared by the Add server dialog and the server's
//! page: the text fields, the transport and the two key/value editors.

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Subscription, Window};
use nerve_ui::prelude::*;

use super::form::{FormValues, Transport};
use super::key_value::{KeyValueEditor, KeyValueEvent};

pub enum FieldsEvent {
    Edited,
    /// Enter, a removed row or a switched secret.
    Commit,
}

pub struct ServerFields {
    pub name: Entity<TextArea>,
    pub transport: Transport,
    pub command: Entity<TextArea>,
    pub args: Entity<TextArea>,
    pub cwd: Entity<TextArea>,
    pub url: Entity<TextArea>,
    pub description: Entity<TextArea>,
    pub timeout: Entity<TextArea>,
    pub env: Entity<KeyValueEditor>,
    pub headers: Entity<KeyValueEditor>,
    enabled: Option<bool>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FieldsEvent> for ServerFields {}

pub const ARGS_PLACEHOLDER: &str = "-y\n@modelcontextprotocol/server-github";

impl ServerFields {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::new();
        let mut input =
            |name: &str, placeholder: &str, single_line: bool, cx: &mut Context<Self>| {
                let input = cx.new(|cx| {
                    TextArea::new(cx)
                        .single_line(single_line)
                        .placeholder(placeholder.to_string())
                        .accessible_name(name.to_string())
                        .tab_stop()
                });
                subscriptions.push(cx.subscribe_in(
                    &input,
                    window,
                    |_, _, event: &TextAreaEvent, _, cx| match event {
                        TextAreaEvent::Changed => {
                            cx.emit(FieldsEvent::Edited);
                            cx.notify();
                        }
                        TextAreaEvent::Submit => cx.emit(FieldsEvent::Commit),
                        _ => {}
                    },
                ));
                input
            };
        let name = input("Name", "github", true, cx);
        let command = input("Command", "npx", true, cx);
        let args = input("Arguments", ARGS_PLACEHOLDER, false, cx);
        let cwd = input("Working directory", "", true, cx);
        let url = input("URL", "https://example.com/mcp", true, cx);
        let description = input("Description", "", true, cx);
        let timeout = input("Request timeout", "", true, cx);
        let env = cx.new(|_| KeyValueEditor::new("variable", "GITHUB_TOKEN"));
        let headers = cx.new(|_| KeyValueEditor::new("header", "Authorization"));
        for editor in [&env, &headers] {
            subscriptions.push(cx.subscribe(editor, |_, _, event: &KeyValueEvent, cx| {
                cx.emit(match event {
                    KeyValueEvent::Edited => FieldsEvent::Edited,
                    KeyValueEvent::Commit => FieldsEvent::Commit,
                });
                cx.notify();
            }));
        }
        Self {
            name,
            transport: Transport::default(),
            command,
            args,
            cwd,
            url,
            description,
            timeout,
            env,
            headers,
            enabled: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn values(&self, cx: &App) -> FormValues {
        let text = |input: &Entity<TextArea>| input.read(cx).text().to_string();
        FormValues {
            name: text(&self.name),
            transport: self.transport,
            command: text(&self.command),
            args: text(&self.args),
            cwd: text(&self.cwd),
            env: self.env.read(cx).values(cx),
            url: text(&self.url),
            headers: self.headers.read(cx).values(cx),
            timeout: text(&self.timeout),
            description: text(&self.description),
            enabled: self.enabled,
        }
    }

    /// Fills the fields; the history is dropped, so undo cannot bring a
    /// stored secret's typed value back.
    pub fn set(&mut self, values: &FormValues, window: &mut Window, cx: &mut Context<Self>) {
        for (input, text) in [
            (&self.name, &values.name),
            (&self.command, &values.command),
            (&self.args, &values.args),
            (&self.cwd, &values.cwd),
            (&self.url, &values.url),
            (&self.description, &values.description),
            (&self.timeout, &values.timeout),
        ] {
            if input.read(cx).text() != text {
                input.update(cx, |input, cx| input.load_document(text.clone(), cx));
            }
        }
        self.transport = values.transport;
        self.env
            .update(cx, |editor, cx| editor.set(&values.env, window, cx));
        self.headers
            .update(cx, |editor, cx| editor.set(&values.headers, window, cx));
        self.enabled = values.enabled;
        cx.notify();
    }

    pub fn set_transport(&mut self, transport: Transport, cx: &mut Context<Self>) {
        if self.transport != transport {
            self.transport = transport;
            cx.emit(FieldsEvent::Edited);
            cx.notify();
        }
    }
}
