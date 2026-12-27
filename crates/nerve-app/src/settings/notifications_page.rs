//! Settings › Notifications (the web's `NotificationsSettingsPage`).
//! [`Delivery`] acts on the settings, and plays the previews and the test.

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, IntoElement, ParentElement, SharedString,
    Styled, Subscription, Window, div, rems,
};
use nerve_ui::components::{
    Button, ButtonStyle, Callout, EmptyState, FieldRow, RowText, Select, SettingsSection, Switch,
    ToggleRow,
};
use nerve_ui::prelude::*;
use nerve_ui::style::ControlSize;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::page::{PageContext, PageEvent, PageLayout, SettingsPage};
use super::store::{SettingsStore, settings_store};
use crate::attention::Delivery;

/// (value, label, what it sounds like)
const TONES: [(&str, &str, &str); 13] = [
    ("none", "None", "Do not play a sound"),
    ("bell", "Bell", "Soft two-note bell"),
    ("chime", "Chime", "Gentle three-note chime"),
    ("click", "Click", "Short and understated"),
    ("pop", "Pop", "Soft rounded pop"),
    ("success", "Success", "Warm ascending notes"),
    ("alert", "Alert", "Restrained descending notes"),
    ("ping", "Ping", "Clear crystalline cue"),
    ("pulse", "Pulse", "Rounded two-part pulse"),
    ("ripple", "Ripple", "Soft cascading notes"),
    ("sparkle", "Sparkle", "Bright ascending shimmer"),
    ("knock", "Knock", "Short woody tap"),
    ("signal", "Signal", "Clean neutral double cue"),
];

/// (settings key, label, when it plays)
const EVENTS: [(&str, &str, &str); 5] = [
    (
        "question",
        "Question for you",
        "When an agent asks you a question and waits for your answer.",
    ),
    (
        "planReview",
        "Plan ready for review",
        "When an agent presents a plan for your approval.",
    ),
    (
        "approval",
        "Approval needed",
        "When a tool call needs your approval.",
    ),
    (
        "completed",
        "Agent finished",
        "When an agent finishes, including its sub-agents and background commands.",
    ),
    (
        "failed",
        "Agent failed or interrupted",
        "When an agent fails or stops unexpectedly.",
    ),
];

pub struct NotificationsPage {
    store: Entity<SettingsStore>,
    delivery: Entity<Delivery>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<PageEvent> for NotificationsPage {}

impl NotificationsPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hub = ctx.documents.read(cx).hub().clone();
        let store = settings_store(&hub, cx);
        let delivery = hub.read(cx).delivery.clone();
        let subscriptions = [
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&delivery, |_, _, cx| cx.notify()),
        ];
        Self {
            store,
            delivery,
            _subscriptions: subscriptions,
        }
    }

    /// Changes one notification setting at once.
    fn save(&self, patch: Value, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            store.update(json!({ "notifications": patch }), true, cx)
        });
    }

    fn switch(
        &self,
        key: &'static str,
        title: &'static str,
        description: &'static str,
        on: bool,
        cx: &mut Context<Self>,
    ) -> ToggleRow {
        let page = cx.weak_entity();
        ToggleRow::new(
            RowText::new(title).description(description),
            Switch::new(key, title, on).on_toggle(move |next, _, cx| {
                // A browser only asks from a tap.
                #[cfg(target_family = "wasm")]
                if key == "systemEnabled" && next {
                    let asked = crate::browser::notifications::request_permission();
                    cx.spawn(async move |_| asked.await).detach();
                }
                let _ = page.update(cx, |this, cx| this.save(json!({ key: next }), cx));
            }),
        )
    }
}

/// Why this build shows no system notification, if it cannot: macOS takes
/// them from an app bundle only.
fn cannot_notify() -> Option<&'static str> {
    let bare = cfg!(target_os = "macos")
        && std::env::current_exe()
            .is_ok_and(|exe| !exe.to_string_lossy().contains(".app/Contents/MacOS/"));
    bare.then_some("macOS shows notifications only when Nerve runs from its app bundle.")
}

#[cfg(not(target_family = "wasm"))]
fn send_test(delivery: &Entity<Delivery>, cx: &mut App) {
    delivery.update(cx, |delivery, cx| delivery.send_test(cx));
}

/// A browser asks for the permission first, from this tap.
#[cfg(target_family = "wasm")]
fn send_test(delivery: &Entity<Delivery>, cx: &mut App) {
    let asked = crate::browser::notifications::request_permission();
    let delivery = delivery.clone();
    cx.spawn(async move |cx| {
        asked.await;
        delivery.update(cx, |delivery, cx| delivery.send_test(cx));
    })
    .detach();
}

impl SettingsPage for NotificationsPage {
    fn blocks(
        &mut self,
        _item: Option<&str>,
        _layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let Some(settings) = self
            .store
            .read(cx)
            .draft()
            .map(|d| d["notifications"].clone())
        else {
            return vec![("", EmptyState::new("Loading…", "").into_any_element())];
        };
        let sounds = settings["soundsEnabled"] == true;
        let muted_until = self.delivery.read(cx).muted_until();
        let delivery = self.delivery.clone();
        let test = FieldRow::new(
            RowText::new("Test")
                .description("Plays your sound and shows a notification as if you were away."),
        )
        .control(
            Button::new("notification-test", "Send test notification")
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Medium)
                .disabled(muted_until.is_some())
                .on_click(move |_, _, cx| send_test(&delivery, cx)),
        );
        let general = SettingsSection::new("notifications-general", "General").divided();
        let general = match cannot_notify() {
            Some(why) => general.row(Callout::new(
                "notifications-unavailable",
                Tone::Warning,
                why,
            )),
            None => general,
        };
        let general = general
            .row(self.switch(
                "systemEnabled",
                "System notifications",
                "Show a system notification when you're away from Nerve. While you're using Nerve, what needs you appears on the island and in the bell.",
                settings["systemEnabled"] == true,
                cx,
            ))
            .row(self.switch(
                "soundsEnabled",
                "Notification sounds",
                "Play a sound for the events below, unless you're already looking at that conversation.",
                sounds,
                cx,
            ));
        let general = match muted_until {
            Some(until) => {
                let delivery = self.delivery.clone();
                general.row(
                    Callout::new(
                        "notifications-muted",
                        Tone::Info,
                        format!("Notifications are muted in this app until {until}."),
                    )
                    .action(
                        Button::new("notifications-unmute", "Unmute")
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Small)
                            .on_click(move |_, _, cx| {
                                delivery.update(cx, |d, cx| d.set_muted(false, cx))
                            }),
                    ),
                )
            }
            None => general,
        }
        .row(test);
        let rows = EVENTS.map(|(key, label, description)| {
            let page = cx.weak_entity();
            let delivery = self.delivery.clone();
            let mut select = Select::new(
                format!("notification-{key}"),
                format!("{label} sound"),
                TONES
                    .map(|(value, label, _)| (SharedString::from(value), SharedString::from(label)))
                    .to_vec(),
                settings["events"][key]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            )
            .full_width()
            .disabled(!sounds)
            .option_action(IconName::Play, "Preview", "none", move |tone, _, cx| {
                delivery.update(cx, |d, _| d.preview(tone))
            })
            .on_change(move |next, _, cx| {
                let next = next.to_string();
                let _ = page.update(cx, |this, cx| {
                    this.save(json!({ "events": { key: next } }), cx)
                });
            });
            for (value, _, detail) in TONES {
                select = select.detail(value, detail);
            }
            FieldRow::new(RowText::new(label).description(description))
                .control(div().w(rems(12.)).child(select))
                .into_any_element()
        });
        let mut section = SettingsSection::new("notifications-sounds", "Sounds").divided();
        if !sounds {
            section = section.description(
                "Notification sounds are turned off. Enable them in the General section to use these sounds.",
            );
        }
        let muted = cx.theme().colors.text.muted;
        vec![
            ("general", general.into_any_element()),
            ("sounds", section.rows(rows).into_any_element()),
            (
                "",
                div()
                    .text_color(muted)
                    .child(
                        "Sub-agents only notify you when they need your input. Their results and errors go to the lead agent.",
                    )
                    .into_any_element(),
            ),
        ]
    }

    fn ready(&self, cx: &gpui::App) -> bool {
        self.store.read(cx).draft().is_some()
    }
}
