//! "Sign out": removes this browser's device from the daemon, so that a lost
//! or shared phone stops having access.

use gpui::{AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement, Window};
use nerve_client::access_request;
use nerve_ui::components::{Confirm, ConfirmDialog};
use nerve_ui::prelude::*;

use super::{PhoneSettings, nav_card, section};
use crate::hub::DaemonAccess;

#[derive(Default)]
pub(super) struct DeviceRow {
    started: bool,
    /// The paired device's name; `None` for a session without one.
    name: Option<String>,
    failed: bool,
}

impl PhoneSettings {
    pub(super) fn load_device(&mut self, cx: &mut Context<Self>) {
        if self.device.started {
            return;
        }
        self.device.started = true;
        let target = cx.global::<DaemonAccess>().target.clone();
        cx.spawn(async move |this, cx| {
            let body = serde_json::Value::Null;
            let session = access_request(&target, "GET", "/session", &body).await;
            let _ = this.update(cx, |this, cx| {
                match session {
                    Ok(session) => {
                        this.device.name = session["device"]["name"].as_str().map(str::to_string);
                    }
                    Err(e) => tracing::warn!("reading the session: {e:#}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn confirm_sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        ConfirmDialog::open(
            Confirm {
                title: "Sign out of Nerve?".into(),
                description: Some(
                    "This phone is removed from your devices. Pair it again to use Nerve here."
                        .into(),
                ),
                confirm_label: "Sign out".into(),
                destructive: true,
            },
            move |_, cx| {
                let _ = this.update(cx, |this, cx| this.sign_out(cx));
            },
            window,
            cx,
        );
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.device.failed = false;
        let target = cx.global::<DaemonAccess>().target.clone();
        cx.spawn(async move |this, cx| {
            let body = serde_json::json!({});
            let result = access_request(&target, "POST", "/logout", &body).await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(_) => crate::servers::forget_current(cx),
                Err(e) => {
                    tracing::warn!("signing out: {e:#}");
                    this.device.failed = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn device_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(name) = self.device.name.clone() else {
            return Vec::new();
        };
        let detail = match self.device.failed {
            true => "Could not sign out. Check the connection and try again.".to_string(),
            false => name,
        };
        vec![
            section("This device", None),
            nav_card(
                "phone-sign-out",
                Icon::new(IconName::LogOut)
                    .color(TextColor::Muted)
                    .into_any_element(),
                "Sign out".into(),
                Some(detail.into()),
                cx,
            )
            .on_click(cx.listener(|this, _, window, cx| this.confirm_sign_out(window, cx)))
            .into_any_element(),
        ]
    }
}
