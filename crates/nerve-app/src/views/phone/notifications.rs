//! The Android app's "Notifications" row.

use gpui::{AnyElement, Context, IntoElement, StatefulInteractiveElement};
use nerve_ui::prelude::*;

use super::{PhoneSettings, nav_card, section};
use crate::android;

impl PhoneSettings {
    pub(super) fn notification_rows(&self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let state = if android::notifications_allowed(cx) {
            "On"
        } else {
            "Off"
        };
        let icon = Icon::new(IconName::Bell).color(TextColor::Muted);
        let row = nav_card(
            "phone-notifications",
            icon.into_any_element(),
            "Notifications on this phone".into(),
            Some(state.into()),
            cx,
        )
        .on_click(|_, _, cx| android::manage_notifications(cx));
        [
            section("Notifications", None).into_any_element(),
            row.into_any_element(),
        ]
    }
}
