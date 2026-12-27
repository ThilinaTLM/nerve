//! "Rename device", and the countdown of pairing codes.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, Task, Window,
};
use nerve_ui::components::{Callout, DialogShell, DialogSize, ModalLayer, ModalOptions, TextInput};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::api;
use crate::settings::api::SettingsApi;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Seconds a pairing code still works.
pub fn seconds_left(code: &Value) -> i64 {
    let expires = code["expiresAt"].as_i64().unwrap_or(0);
    ((expires - now_ms()).max(0) + 999) / 1000
}

/// Redraws the view once a second while it lives, for countdowns.
pub fn ticking<V: 'static>(cx: &mut Context<V>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
}

pub struct RenameDialog {
    focus: FocusHandle,
    api: Rc<dyn SettingsApi>,
    path: String,
    name: Entity<TextArea>,
    error: Option<String>,
    busy: bool,
    on_saved: Rc<dyn Fn(&mut App)>,
    _subscription: gpui::Subscription,
}

impl RenameDialog {
    pub fn open(
        api: Rc<dyn SettingsApi>,
        device_id: &str,
        current: &str,
        on_saved: Rc<dyn Fn(&mut App)>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let path = format!("/devices/{}", api::segment(device_id));
        let current = current.to_string();
        let view = cx.new(|cx| {
            let name = cx.new(|cx| {
                let mut input = TextArea::new(cx)
                    .single_line(true)
                    .accessible_name("Device name")
                    .tab_stop();
                input.set_text(&current, cx);
                input
            });
            let subscription = cx.subscribe_in(
                &name,
                window,
                |this: &mut Self, _, event, window, cx| match event {
                    TextAreaEvent::Submit => this.save(window, cx),
                    _ => cx.notify(),
                },
            );
            Self {
                focus: cx.focus_handle(),
                api,
                path,
                name,
                error: None,
                busy: false,
                on_saved,
                _subscription: subscription,
            }
        });
        let name = view.read(cx).name.clone();
        ModalLayer::open(view, ModalOptions::default(), window, cx);
        window.focus(&name.focus_handle(cx), cx);
    }

    /// The name to save: 1 to 80 characters.
    fn typed(&self, cx: &App) -> Option<String> {
        let name = self.name.read(cx).text().trim().to_string();
        (1..=80).contains(&name.chars().count()).then_some(name)
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.typed(cx).filter(|_| !self.busy) else {
            return;
        };
        self.busy = true;
        self.error = None;
        let reply = api::send(&*self.api, "PATCH", &self.path, json!({ "name": name }));
        cx.spawn_in(window, async move |this, cx| {
            let reply = reply.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match reply {
                    Ok(_) => {
                        (this.on_saved)(cx);
                        ModalLayer::close(window, cx);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Focusable for RenameDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for RenameDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let usable = self.typed(cx).is_some() && !self.busy;
        DialogShell::new("rename-device", &self.focus, "Rename device")
            .size(DialogSize::Small)
            .child(TextInput::new(&self.name).label("Device name"))
            .children(
                self.error
                    .clone()
                    .map(|error| Callout::new("rename-error", Tone::Destructive, error)),
            )
            .footer(
                Button::new("rename-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("rename-save", "Save")
                    .style(ButtonStyle::Solid)
                    .disabled(!usable)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
    }
}
