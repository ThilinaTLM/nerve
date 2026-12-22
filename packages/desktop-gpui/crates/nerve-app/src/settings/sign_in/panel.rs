//! What one sign-in flow shows (the web's `OAuthInteractionPanel`): a login
//! page, a device code with its countdown, a choice, a typed answer, progress
//! and how it ended. The answer field is masked for secrets and replaced once
//! sent.

use std::time::Duration;

use chrono::{DateTime, Utc};
use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Task, Window, div, prelude::FluentBuilder,
};
use nerve_ui::components::TextInput;
use nerve_ui::motion::Spinner;
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};
use serde_json::{Value, json};

use super::flow::{SignIn, active};

/// Whole seconds until a device code expires, never below zero; `None` when
/// it has no readable expiry.
pub(super) fn seconds_remaining(expires_at: Option<&str>, now: DateTime<Utc>) -> Option<i64> {
    let expiry = DateTime::parse_from_rfc3339(expires_at?).ok()?;
    let millis = (expiry.with_timezone(&Utc) - now).num_milliseconds();
    Some((millis.max(0) + 999) / 1000)
}

#[derive(Clone, PartialEq)]
enum Copied {
    LoginUrl(String),
    Code(String),
}

pub struct SignInPanel {
    flow: Entity<SignIn>,
    answer: Entity<TextArea>,
    copied: Option<Copied>,
    /// Redraws the countdown.
    ticker: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

fn answer_input(cx: &mut Context<SignInPanel>) -> (Entity<TextArea>, Subscription) {
    let answer = cx.new(|cx| {
        TextArea::new(cx)
            .single_line(true)
            .placeholder("Enter a response")
            .accessible_name("Response")
            .tab_stop()
    });
    let subscription = cx.subscribe(&answer, |this: &mut SignInPanel, _, event, cx| {
        if matches!(event, TextAreaEvent::Submit) {
            this.submit(cx);
        }
        cx.notify();
    });
    (answer, subscription)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

impl SignInPanel {
    pub fn new(flow: Entity<SignIn>, cx: &mut Context<Self>) -> Self {
        let (answer, typed) = answer_input(cx);
        let observe = cx.observe(&flow, |_, _, cx| cx.notify());
        Self {
            flow,
            answer,
            copied: None,
            ticker: None,
            _subscriptions: [observe, typed],
        }
    }

    pub fn flow(&self) -> &Entity<SignIn> {
        &self.flow
    }

    /// The flow asks for something sent with Submit.
    pub fn asks_text(&self, cx: &App) -> bool {
        self.flow.read(cx).asks_text().is_some()
    }

    fn allows_empty(&self, cx: &App) -> bool {
        self.flow
            .read(cx)
            .flow()
            .is_some_and(|f| f["interaction"]["allowEmpty"] == true)
    }

    /// Submit would send something. `honor_empty` accepts an empty answer
    /// where the flow allows one (the provider dialog's button).
    pub fn can_submit(&self, honor_empty: bool, cx: &App) -> bool {
        !self.flow.read(cx).busy()
            && (honor_empty && self.allows_empty(cx)
                || !self.answer.read(cx).text().trim().is_empty())
    }

    pub fn submit(&mut self, cx: &mut Context<Self>) {
        let Some((kind, id)) = self.flow.read(cx).asks_text() else {
            return;
        };
        let value = self.answer.read(cx).text().to_string();
        if self.flow.read(cx).busy() || value.trim().is_empty() && !self.allows_empty(cx) {
            return;
        }
        let value = if kind == "manual_redirect" {
            value.trim().to_string()
        } else {
            value
        };
        // The answer is not kept: a new field replaces the typed one.
        let (answer, typed) = answer_input(cx);
        self.answer = answer;
        self._subscriptions[1] = typed;
        self.flow.update(cx, |flow, cx| {
            flow.respond(
                json!({ "type": kind, "interactionId": id, "value": value }),
                cx,
            )
        });
        cx.notify();
    }

    fn copy(&mut self, what: Copied, cx: &mut Context<Self>) {
        let (Copied::LoginUrl(value) | Copied::Code(value)) = &what;
        cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
        self.copied = Some(what);
        cx.notify();
    }

    fn open_button(id: impl Into<SharedString>, label: String, url: String) -> AnyElement {
        Button::new(id.into(), label)
            .style(ButtonStyle::Outlined)
            .icon(IconName::ExternalLink)
            .on_click(move |_, _, cx| cx.open_url(&url))
            .into_any_element()
    }

    fn follow_countdown(&mut self, counting: bool, cx: &mut Context<Self>) {
        if !counting {
            self.ticker = None;
        } else if self.ticker.is_none() {
            self.ticker = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }));
        }
    }

    fn body(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted = cx.theme().colors.text.muted;
        let danger = cx.theme().status(Tone::Destructive).fg;
        let success = cx.theme().status(Tone::Success).fg;
        let line = |text: &str| {
            div()
                .text_color(muted)
                .child(text.to_string())
                .into_any_element()
        };
        let waiting = |text: &str| {
            h_flex()
                .gap_2()
                .text_color(muted)
                .child(Spinner::new())
                .child(text.to_string())
                .into_any_element()
        };
        let weak = cx.weak_entity();
        let (info, busy, error) = {
            let flow = self.flow.read(cx);
            (
                flow.flow().cloned(),
                flow.busy(),
                flow.error().map(str::to_string),
            )
        };
        let flow = self.flow.clone();
        let again = Button::new("sign-in-again", "Try again")
            .style(ButtonStyle::Outlined)
            .disabled(busy)
            .on_click(move |_, _, cx| flow.update(cx, |flow, cx| flow.start(cx)))
            .into_any_element();
        let mut body = Vec::new();
        let mut counting = false;
        match &info {
            Some(info) if active(info) => {
                let interaction = &info["interaction"];
                match interaction["type"].as_str().unwrap_or_default() {
                    "choice" => {
                        body.push(
                            div()
                                .child(text(&interaction["message"]))
                                .into_any_element(),
                        );
                        for option in interaction["options"].as_array().into_iter().flatten() {
                            let id = text(&option["id"]);
                            let response = json!({
                                "type": "select",
                                "interactionId": interaction["interactionId"],
                                "selectedId": id,
                            });
                            let flow = self.flow.clone();
                            let button = Button::new(
                                SharedString::from(format!("sign-in-option-{id}")),
                                text(&option["label"]),
                            )
                            .style(ButtonStyle::Outlined)
                            .full_width()
                            .disabled(busy)
                            .on_click(move |_, _, cx| {
                                flow.update(cx, |flow, cx| flow.respond(response.clone(), cx))
                            });
                            body.push(
                                v_flex()
                                    .gap_1()
                                    .child(button)
                                    .children(option["description"].as_str().map(|d| {
                                        div()
                                            .text_role(TextRole::Caption)
                                            .text_color(muted)
                                            .child(d.to_string())
                                    }))
                                    .into_any_element(),
                            );
                        }
                    }
                    "browser" => {
                        let url = text(&interaction["authorizationUrl"]);
                        let copied = self.copied == Some(Copied::LoginUrl(url.clone()));
                        let weak = weak.clone();
                        let value = url.clone();
                        let copy = Button::new(
                            "sign-in-copy-url",
                            if copied {
                                "Copied login URL"
                            } else {
                                "Copy login URL"
                            },
                        )
                        .style(ButtonStyle::Outlined)
                        .icon(if copied {
                            IconName::Check
                        } else {
                            IconName::Copy
                        })
                        .on_click(move |_, _, cx| {
                            let value = Copied::LoginUrl(value.clone());
                            weak.update(cx, |this, cx| this.copy(value, cx)).ok();
                        });
                        body.push(
                            h_flex()
                                .gap_2()
                                .flex_wrap()
                                .child(Self::open_button(
                                    "sign-in-open",
                                    "Open login page".into(),
                                    url,
                                ))
                                .child(copy)
                                .into_any_element(),
                        );
                        body.push(line(&text(&interaction["instructions"])));
                        let manual = &interaction["manualEntry"];
                        if !manual.is_null() {
                            let placeholder = text(&manual["placeholder"]);
                            self.answer.update(cx, |area, cx| {
                                area.set_placeholder(placeholder, cx);
                                area.set_masked(false, cx)
                            });
                            body.push(
                                v_flex()
                                    .gap_1()
                                    .child(text(&manual["label"]))
                                    .child(TextInput::new(&self.answer))
                                    .into_any_element(),
                            );
                        }
                    }
                    "device_code" => {
                        let url = text(&interaction["verificationUrl"]);
                        body.push(
                            h_flex()
                                .child(Self::open_button(
                                    "sign-in-verify",
                                    "Open verification page".into(),
                                    url,
                                ))
                                .into_any_element(),
                        );
                        let code = text(&interaction["userCode"]);
                        let copied = self.copied == Some(Copied::Code(code.clone()));
                        let weak = weak.clone();
                        let value = code.clone();
                        body.push(line("Enter this code:"));
                        body.push(
                            h_flex()
                                .gap_2()
                                .child(div().font_mono().text_role(TextRole::Heading).child(code))
                                .child(
                                    IconButton::new(
                                        "sign-in-copy-code",
                                        if copied {
                                            IconName::Check
                                        } else {
                                            IconName::Copy
                                        },
                                        "Copy device code",
                                    )
                                    .on_click(
                                        move |_, _, cx| {
                                            let value = Copied::Code(value.clone());
                                            weak.update(cx, |this, cx| this.copy(value, cx)).ok();
                                        },
                                    ),
                                )
                                .into_any_element(),
                        );
                        let left = seconds_remaining(interaction["expiresAt"].as_str(), Utc::now());
                        counting = left.is_some_and(|left| left > 0);
                        body.extend(left.map(|left| match left {
                            0 => line("Code expired. Waiting for the provider…"),
                            left => line(&format!("Expires in {left}s")),
                        }));
                    }
                    "text_input" => {
                        body.push(
                            div()
                                .child(text(&interaction["message"]))
                                .into_any_element(),
                        );
                        let secret = interaction["inputKind"] == "secret";
                        let placeholder = interaction["placeholder"]
                            .as_str()
                            .unwrap_or("Enter a response")
                            .to_string();
                        self.answer.update(cx, |area, cx| {
                            area.set_placeholder(placeholder, cx);
                            area.set_masked(secret, cx)
                        });
                        body.push(TextInput::new(&self.answer).into_any_element());
                    }
                    "progress" => {
                        body.push(waiting(&text(&interaction["message"])));
                        for (index, link) in interaction["links"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .enumerate()
                        {
                            let label = link["label"].as_str().unwrap_or("Open link");
                            body.push(
                                h_flex()
                                    .child(Self::open_button(
                                        format!("sign-in-link-{index}"),
                                        label.to_string(),
                                        text(&link["url"]),
                                    ))
                                    .into_any_element(),
                            );
                        }
                    }
                    _ => body.push(waiting("Starting login…")),
                }
            }
            Some(info) if info["state"] == "succeeded" => body.push(
                div()
                    .text_color(success)
                    .child(text(&info["successMessage"]))
                    .into_any_element(),
            ),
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
                body.push(h_flex().child(again).into_any_element());
            }
            Some(_) => {
                body.push(line("Login was cancelled."));
                body.push(h_flex().child(again).into_any_element());
            }
            None if busy => body.push(waiting("Starting login…")),
            None => body.push(h_flex().child(again).into_any_element()),
        }
        self.follow_countdown(counting, cx);
        body.extend(error.map(|error| div().text_color(danger).child(error).into_any_element()));
        body
    }
}

impl Render for SignInPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        v_flex()
            .w_full()
            .gap_3()
            .children(self.body(cx))
            .when(false, |el| el)
    }
}

#[cfg(test)]
#[path = "tests/panel.rs"]
mod tests;
