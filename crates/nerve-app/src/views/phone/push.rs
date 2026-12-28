//! The phone's "Notifications" section: Web Push, for when no screen is in
//! use.

use gpui::{AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement};
use nerve_ui::prelude::*;

use super::{PhoneSettings, nav_card, section};
use crate::browser::push;
use crate::hub::DaemonAccess;
use crate::push_status::{PushStatus, derive};

#[derive(Default)]
pub(super) struct PushRow {
    started: bool,
    loading: bool,
    busy: bool,
    error: Option<&'static str>,
    public_key: Option<String>,
    subscribed: bool,
}

impl PhoneSettings {
    /// Reads the daemon's state for this device, once the row is shown.
    pub(super) fn load_push(&mut self, cx: &mut Context<Self>) {
        if self.push.started {
            return;
        }
        self.push.started = true;
        self.push.loading = true;
        let target = cx.global::<DaemonAccess>().target.clone();
        cx.spawn(async move |this, cx| {
            let state = push::server_state(&target).await;
            let _ = this.update(cx, |this, cx| {
                this.push.loading = false;
                match state {
                    Ok(state) => {
                        this.push.public_key = Some(state.public_key);
                        this.push.subscribed = state.subscribed;
                        this.push.error = None;
                    }
                    Err(e) => {
                        tracing::warn!("push state: {e:#}");
                        this.push.error = Some("Could not reach Nerve.");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_push(&mut self, cx: &mut Context<Self>) {
        if self.push.busy {
            return;
        }
        let status = derive(push::environment(self.push.subscribed));
        let target = cx.global::<DaemonAccess>().target.clone();
        let on = status == PushStatus::On;
        // Started here, in the tap: the permission prompt needs it.
        let enable = (!on).then(|| {
            push::enable(
                target.clone(),
                self.push.public_key.as_deref().unwrap_or_default(),
            )
        });
        self.push.busy = true;
        self.push.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = match enable {
                Some(enable) => enable.await,
                None => push::disable(target).await.map(|()| false),
            };
            let _ = this.update(cx, |this, cx| {
                this.push.busy = false;
                match result {
                    // A refusal of the permission leaves it off.
                    Ok(subscribed) => this.push.subscribed = subscribed,
                    Err(e) => {
                        tracing::warn!("push subscription: {e:#}");
                        this.push.error = Some(if on {
                            "Could not turn off notifications. Try again."
                        } else {
                            "Could not turn on notifications. Try again."
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn test_push(&mut self, cx: &mut Context<Self>) {
        self.push.error = None;
        let target = cx.global::<DaemonAccess>().target.clone();
        cx.spawn(async move |this, cx| {
            if let Err(e) = push::send_test(target).await {
                tracing::warn!("test push: {e:#}");
                let _ = this.update(cx, |this, cx| {
                    this.push.error = Some("Could not send the test notification.");
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn push_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let status = derive(push::environment(self.push.subscribed));
        let detail = match (self.push.error, self.push.loading) {
            (Some(error), _) => error,
            (None, true) => "Checking",
            (None, false) => status.label(),
        };
        let toggleable = !self.push.loading && matches!(status, PushStatus::Off | PushStatus::On);
        let icon = |name| Icon::new(name).color(TextColor::Muted).into_any_element();
        let mut rows = vec![
            section("Notifications", None).into_any_element(),
            nav_card(
                "phone-push",
                icon(IconName::Bell),
                "Notifications on this phone".into(),
                Some(detail.into()),
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if toggleable {
                    this.toggle_push(cx);
                }
            }))
            .into_any_element(),
        ];
        if status == PushStatus::On {
            rows.push(
                nav_card(
                    "phone-push-test",
                    icon(IconName::BellRing),
                    "Send test notification".into(),
                    None,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.test_push(cx)))
                .into_any_element(),
            );
        }
        rows
    }
}
