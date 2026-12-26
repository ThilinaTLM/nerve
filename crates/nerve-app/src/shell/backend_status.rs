//! The daemon's state in the window: a startup screen until the first
//! connection, then a card over the (stale) workspace while it is
//! unreachable, restarting or stopped, like the web's
//! `ServerReconnectOverlay`.

use std::path::Path;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
    div, relative, rems, svg,
};
use nerve_ui::components::CopyButton;
use nerve_ui::prelude::*;

use crate::backend::Health;
use crate::hub::Hub;
use crate::shell::startup_failure::{StartupFailure, leave};
use crate::startup_failure::FailureKind;

/// Where the card shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// The whole window body, before the first connection.
    Startup,
    /// Over the workspace, after it.
    Overlay,
}

/// The startup screen or the overlay for `health` (never [`Health::Ready`]).
pub fn backend_status(
    hub: &Entity<Hub>,
    health: &Health,
    placement: Placement,
    cx: &mut App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let card = card(hub, health, placement, cx);
    let width = match health {
        Health::StartupFailed(_) => rems(38.),
        _ => rems(22.),
    };
    match placement {
        Placement::Startup => div()
            .id("backend-startup")
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(c.surface.editor)
            .child(card)
            .into_any_element(),
        Placement::Overlay => div()
            .id("backend-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(c.scrim)
            .child(
                div()
                    .w(width)
                    .max_w_full()
                    .p_5()
                    .rounded(nerve_ui::style::radius::LG)
                    .elevation(Elevation::Modal, cx)
                    .child(card),
            )
            .into_any_element(),
    }
}

fn card(hub: &Entity<Hub>, health: &Health, placement: Placement, cx: &mut App) -> AnyElement {
    if let Health::StartupFailed(lifecycle) = health {
        return StartupFailure::new(hub.clone(), (**lifecycle).clone()).into_any_element();
    }
    let c = cx.theme().colors.clone();
    let failed = matches!(
        health,
        Health::Failed { .. } | Health::WrongVersion { .. } | Health::SignedOut { .. }
    );
    let mark = if placement == Placement::Startup {
        rems(3.)
    } else {
        rems(2.25)
    };
    let logo = div()
        .relative()
        .flex_none()
        .size(mark)
        .flex()
        .items_center()
        .justify_center()
        .rounded(rems(mark.0 * 0.25))
        .bg(c.text.default)
        .child(
            svg()
                .path(IconName::NerveMark.path())
                .size(rems(mark.0 * 0.6))
                .text_color(c.surface.chrome),
        );
    let progress = match health {
        Health::Upgrading {
            progress: Some(p), ..
        } => Some(*p),
        _ => None,
    };
    v_flex()
        .items_center()
        .gap_3()
        .max_w(rems(26.))
        .px_6()
        .text_center()
        .child(logo)
        .child(
            v_flex()
                .items_center()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .when(!failed, |el| {
                            el.child(Spinner::new().size(IconSize::Small).color(TextColor::Muted))
                        })
                        .child(
                            Label::new(health.title())
                                .role(TextRole::Heading)
                                .weight(FontWeight::MEDIUM),
                        ),
                )
                .child(Label::new(health.detail()).color(if failed {
                    TextColor::Default
                } else {
                    TextColor::Muted
                })),
        )
        .when_some(progress, |el, p| {
            el.child(
                div()
                    .w(rems(14.))
                    .h(rems(0.375))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(c.element.background)
                    .child(div().h_full().w(relative(p)).bg(c.text.accent)),
            )
        })
        .when(failed, |el| el.child(failure_actions(hub, health, cx)))
        .into_any_element()
}

fn failure_actions(hub: &Entity<Hub>, health: &Health, cx: &App) -> AnyElement {
    let Health::Failed { report, .. } = health else {
        return h_flex().gap_2().pt_1().child(leave()).into_any_element();
    };
    let Health::Failed { reason, .. } = health else {
        unreachable!("matched above");
    };
    let home = hub.read(cx).daemon.home().map(Path::to_path_buf);
    let logs = home.as_ref().map(|home| home.join("logs"));
    // A refused home stays refused: what helps is the folder, not a retry.
    let refused = FailureKind::of_refusal(reason).is_some();
    let diagnostics = failure_diagnostics(reason, report.as_deref(), logs.as_deref());
    h_flex()
        .flex_wrap()
        .justify_center()
        .gap_2()
        .pt_1()
        .when(!refused, |el| {
            el.child({
                let hub = hub.clone();
                Button::new("backend-retry", "Try again")
                    .icon(IconName::RotateCcw)
                    .style(ButtonStyle::Filled)
                    .on_click(move |_, _, cx| hub.read(cx).connection.read(cx).restart_daemon())
            })
        })
        .child(CopyButton::new("backend-copy", diagnostics).label("Copy diagnostics"))
        .when_some(home.filter(|_| refused), |el, home| {
            el.child(
                Button::new("backend-home", "Open folder")
                    .style(ButtonStyle::Outlined)
                    .on_click(move |_, _, cx| cx.open_with_system(&home)),
            )
        })
        .when_some(report.clone(), |el, report| {
            el.child(
                Button::new("backend-crash-report", "Open crash report")
                    .style(ButtonStyle::Outlined)
                    .on_click(move |_, _, cx| cx.open_with_system(&report)),
            )
        })
        .when_some(logs, |el, logs| {
            el.child(
                Button::new("backend-logs", "Open logs")
                    .style(ButtonStyle::Outlined)
                    .on_click(move |_, _, cx| cx.open_with_system(&logs)),
            )
        })
        .child(leave())
        .into_any_element()
}

/// What "Copy diagnostics" puts on the clipboard.
fn failure_diagnostics(reason: &str, report: Option<&Path>, logs: Option<&Path>) -> String {
    let mut text = reason.to_string();
    if let Some(report) = report {
        text.push_str(&format!("\nCrash report: {}", report.display()));
    }
    if let Some(logs) = logs {
        text.push_str(&format!("\nLogs: {}", logs.display()));
    }
    // The report holds the daemon's last output.
    if let Some(body) = report.and_then(|r| std::fs::read_to_string(r).ok()) {
        text.push_str("\n\n");
        text.push_str(&body);
    }
    text
}
