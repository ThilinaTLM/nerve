//! What the status bar knows, for the phone layout, which has no bar: the
//! daemon and usage page, and the banner when something needs attention.

use chrono::{DateTime, Utc};
use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, div, rems};
use nerve_ui::prelude::*;

use super::usage::provider_label;
use super::{StatusBar, Usage, check, header, quota_list, usage};

/// The provider closest to its limit, when a quota is past the red line.
pub(super) fn usage_attention(usages: &[Usage]) -> Option<(&Usage, f64)> {
    usages
        .iter()
        .flat_map(|u| {
            u.quotas
                .iter()
                .filter_map(move |quota| quota.used_percent.map(|percent| (u, percent)))
        })
        .filter(|(_, percent)| *percent > 90.)
        .reduce(|worst, next| if next.1 > worst.1 { next } else { worst })
}

impl StatusBar {
    /// What the banner says, if anything needs attention.
    pub(in crate::shell) fn phone_banner(&self, cx: &App) -> Option<(Tone, String)> {
        let connection = self.hub.read(cx).connection.read(cx);
        if !connection.is_connected() && connection.ever_connected() {
            return Some(match connection.health().tone() {
                Tone::Destructive => (Tone::Destructive, "Disconnected from the daemon".into()),
                _ => (Tone::Warning, "Reconnecting to the daemon\u{2026}".into()),
            });
        }
        let (usage, percent) = usage_attention(&self.usage)?;
        let provider = provider_label(usage.provider);
        let percent = percent.round();
        Some((Tone::Warning, format!("{provider} usage at {percent}%")))
    }

    /// The daemon and each provider's usage.
    pub(in crate::shell) fn phone_status(&self, cx: &App) -> Vec<AnyElement> {
        let c = cx.theme().colors.clone();
        let connection = self.hub.read(cx).connection.read(cx);
        let health = connection.health();
        let connected = connection.is_connected();
        let status = connection.status();
        let uptime = status
            .filter(|_| connected)
            .and_then(|s| DateTime::parse_from_rfc3339(&s.started_at).ok())
            .and_then(|t| {
                let minutes = (Utc::now() - t.with_timezone(&Utc)).num_seconds() as f64 / 60.;
                usage::format_duration_minutes(minutes)
            });
        let index = match status {
            Some(s) if connected && s.storage.index_healthy => (Tone::Success, "Healthy"),
            Some(_) if connected => (Tone::Warning, "Rebuilding"),
            _ => (Tone::Neutral, "Unknown"),
        };
        let version = status.map(|s| format!("v{}", s.version));
        let daemon = v_flex()
            .px_3()
            .pb_2()
            .child(header("Nerve daemon", uptime.map(|t| format!("Up {t}"))))
            .child(check("Connection", health.tone(), health.summary()))
            .child(check("Search index", index.0, index.1))
            .children(version.map(|v| fact("Version", v)));
        let now = Utc::now();
        let mut blocks = vec![daemon.into_any_element()];
        blocks.extend(self.usage.iter().map(|u| {
            let title = format!("{} usage", provider_label(u.provider));
            v_flex()
                .px_3()
                .pb_2()
                .gap_2()
                .child(Label::new(title).weight(gpui::FontWeight::MEDIUM))
                .children(quota_list(Some(u), now, &c))
                .into_any_element()
        }));
        blocks
    }
}

/// Something to know that is neither good nor bad, in line with the text of
/// the [`check`]s.
fn fact(name: &'static str, value: String) -> impl IntoElement {
    h_flex()
        .h(rems(1.5))
        .gap_2()
        .child(div().flex_none().size(IconSize::Medium.rems()))
        .child(div().flex_1().child(name))
        .child(Label::new(value).color(TextColor::Muted))
}

#[cfg(test)]
#[path = "tests/phone.rs"]
mod tests;
