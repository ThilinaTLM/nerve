//! The phone settings' own facts and its ways into the settings pages.

use gpui::{AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement};
use nerve_ui::prelude::*;

use super::{PhoneSettings, chevron, nav_card, section};
use crate::hub::DaemonAccess;
use crate::settings::pages::{PHONE_PAGES, get};

impl PhoneSettings {
    /// Reads how this daemon is reached, once the screen is shown.
    pub(super) fn load_access(&mut self, cx: &mut Context<Self>) {
        if self.access.is_some() {
            return;
        }
        self.access = Some(None);
        let target = cx.global::<DaemonAccess>().target.clone();
        cx.spawn(async move |this, cx| {
            let status = nerve_client::get_status(&target).await;
            let _ = this.update(cx, |this, cx| {
                match status {
                    Ok(status) => {
                        let json = |tunnel, iroh| serde_json::json!([tunnel, iroh]);
                        this.access = Some(Some(json(status.tunnel, status.iroh)));
                    }
                    Err(e) => tracing::warn!("reading the daemon status: {e:#}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn access_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let summary = match &self.access {
            Some(Some(access)) => crate::settings::phone_access_summary(&access[0], &access[1]),
            _ => "Checking".into(),
        };
        let icon = |name| Icon::new(name).color(TextColor::Muted).into_any_element();
        let mut rows = vec![
            section("Remote access", None),
            nav_card(
                "phone-private-access",
                icon(IconName::Globe),
                "Private access".into(),
                Some(summary.into()),
                cx,
            )
            .into_any_element(),
            section("Settings", None),
        ];
        rows.extend(PHONE_PAGES.map(|id| {
            let page = get(id);
            let workspace = self.workspace.clone();
            nav_card(
                format!("phone-page-{id}"),
                icon(page.icon),
                page.label.into(),
                Some(page.description.into()),
                cx,
            )
            .child(chevron())
            .on_click(move |_, _, cx| {
                let _ = workspace.update(cx, |w, cx| w.phone_open_settings(id, cx));
            })
            .into_any_element()
        }));
        rows
    }
}
