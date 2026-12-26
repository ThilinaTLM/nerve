//! Environment variables or headers of an entry (the web's
//! `McpKeyValueEditor`). A value marked secret is masked; a stored secret is
//! never shown and a blank field keeps it.

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, Focusable as _, IntoElement, ParentElement,
    Render, Role, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::components::{ButtonLike, Checkbox};
use nerve_ui::prelude::*;

use super::form::KeyValue;

pub enum KeyValueEvent {
    /// Typing.
    Edited,
    /// A row was removed or switched to or from secret, or Enter was pressed:
    /// what is there should be saved.
    Commit,
}

struct Row {
    id: u64,
    key: Entity<TextArea>,
    value: Entity<TextArea>,
    secret: bool,
    secret_name: Option<String>,
    stored: bool,
    _subscriptions: [Subscription; 2],
}

pub struct KeyValueEditor {
    /// "variable" or "header".
    noun: &'static str,
    key_placeholder: &'static str,
    rows: Vec<Row>,
    next_id: u64,
}

impl EventEmitter<KeyValueEvent> for KeyValueEditor {}

fn value_placeholder(secret: bool, stored: bool) -> &'static str {
    match (secret, stored) {
        (true, true) => "Stored; leave blank to keep",
        (true, false) => "Not set",
        (false, _) => "Value",
    }
}

impl KeyValueEditor {
    pub fn new(noun: &'static str, key_placeholder: &'static str) -> Self {
        Self {
            noun,
            key_placeholder,
            rows: Vec::new(),
            next_id: 0,
        }
    }

    fn input(
        placeholder: &str,
        text: &str,
        masked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<TextArea>, Subscription) {
        let input = cx.new(|cx| {
            let mut area = TextArea::new(cx)
                .single_line(true)
                .placeholder(placeholder.to_string())
                .tab_stop();
            area.set_masked(masked, cx);
            area.load_document(text.to_string(), cx);
            area
        });
        let subscription =
            cx.subscribe_in(
                &input,
                window,
                |_, _, event: &TextAreaEvent, _, cx| match event {
                    TextAreaEvent::Changed => cx.emit(KeyValueEvent::Edited),
                    TextAreaEvent::Submit => cx.emit(KeyValueEvent::Commit),
                    _ => {}
                },
            );
        (input, subscription)
    }

    fn row(&mut self, values: &KeyValue, window: &mut Window, cx: &mut Context<Self>) -> Row {
        let (key, a) = Self::input(self.key_placeholder, &values.key, false, window, cx);
        let (value, b) = Self::input(
            value_placeholder(values.secret, values.stored),
            &values.value,
            values.secret,
            window,
            cx,
        );
        self.next_id += 1;
        Row {
            id: self.next_id,
            key,
            value,
            secret: values.secret,
            secret_name: values.secret_name.clone(),
            stored: values.stored,
            _subscriptions: [a, b],
        }
    }

    /// Shows `values`, keeping the inputs that are there (and their focus).
    /// A text that changes loses its history, so undo cannot bring back a
    /// stored secret's typed value.
    pub fn set(&mut self, values: &[KeyValue], window: &mut Window, cx: &mut Context<Self>) {
        self.rows.truncate(values.len());
        for (row, values) in self.rows.iter_mut().zip(values) {
            row.secret = values.secret;
            row.secret_name = values.secret_name.clone();
            row.stored = values.stored;
            for (input, text) in [(&row.key, &values.key), (&row.value, &values.value)] {
                if input.read(cx).text() != text {
                    input.update(cx, |input, cx| input.load_document(text.clone(), cx));
                }
            }
            row.value.update(cx, |input, cx| {
                input.set_masked(values.secret, cx);
                input.set_placeholder(value_placeholder(values.secret, values.stored), cx);
            });
        }
        for values in &values[self.rows.len()..] {
            let row = self.row(values, window, cx);
            self.rows.push(row);
        }
        self.relabel(cx);
        cx.notify();
    }

    /// Names each input by its row's position.
    fn relabel(&mut self, cx: &mut Context<Self>) {
        for (ix, row) in self.rows.iter().enumerate() {
            let number = ix + 1;
            for (input, part) in [(&row.key, "Name"), (&row.value, "Value")] {
                let name = format!("{part} of {} {number}", self.noun);
                input.update(cx, |input, cx| input.set_accessible_name(name, cx));
            }
        }
    }

    pub fn values(&self, cx: &gpui::App) -> Vec<KeyValue> {
        self.rows
            .iter()
            .map(|row| KeyValue {
                key: row.key.read(cx).text().to_string(),
                value: row.value.read(cx).text().to_string(),
                secret: row.secret,
                secret_name: row.secret_name.clone(),
                stored: row.stored,
            })
            .collect()
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.row(&KeyValue::default(), window, cx);
        window.focus(&row.key.focus_handle(cx), cx);
        self.rows.push(row);
        self.relabel(cx);
        cx.notify();
    }

    fn remove(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        // Focus must stay in the editor, so removing does not read as leaving.
        self.rows.retain(|row| row.id != id);
        self.relabel(cx);
        if let Some(row) = self.rows.last() {
            window.focus(&row.key.focus_handle(cx), cx);
        }
        cx.emit(KeyValueEvent::Commit);
        cx.notify();
    }

    fn toggle_secret(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter_mut().find(|row| row.id == id) else {
            return;
        };
        row.secret = !row.secret;
        if !row.secret {
            row.stored = false;
        }
        let (secret, stored) = (row.secret, row.stored);
        row.value.update(cx, |input, cx| {
            input.set_masked(secret, cx);
            input.set_placeholder(value_placeholder(secret, stored), cx);
        });
        cx.emit(KeyValueEvent::Commit);
        cx.notify();
    }
}

impl Render for KeyValueEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let noun = self.noun;
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(ix, row)| {
                let (id, secret) = (row.id, row.secret);
                let number = ix + 1;
                // Narrow, the checkbox and Remove go below the two fields.
                h_flex()
                    .flex_wrap()
                    .gap_x_2()
                    .gap_y_1()
                    .w_full()
                    .child(
                        div()
                            .flex_none()
                            .w(rems(9.))
                            .child(TextInput::new(&row.key)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(rems(9.))
                            .child(TextInput::new(&row.value)),
                    )
                    .child(
                        ButtonLike::new(
                            SharedString::from(format!("mcp-{noun}-secret-{id}")),
                            format!("Secret value of {noun} {number}"),
                        )
                        .role(Role::CheckBox)
                        .toggled(secret)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_secret(id, cx)))
                        .child(
                            h_flex()
                                .gap_1p5()
                                .child(Checkbox::new(secret))
                                .child("Secret"),
                        ),
                    )
                    .child(
                        IconButton::new(
                            SharedString::from(format!("mcp-{noun}-remove-{id}")),
                            IconName::X,
                            format!("Remove {noun}"),
                        )
                        .tooltip(None)
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.remove(id, window, cx)),
                        ),
                    )
            })
            .collect();
        v_flex()
            .gap_2()
            .w_full()
            .when(!rows.is_empty(), |el| el.children(rows))
            .child(
                // The button's padding is taken back.
                h_flex().ml(rems(-0.375)).child(
                    Button::new(
                        SharedString::from(format!("mcp-{noun}-add")),
                        format!("Add {noun}"),
                    )
                    .icon(IconName::Plus)
                    .size(ControlSize::Compact)
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                ),
            )
    }
}
