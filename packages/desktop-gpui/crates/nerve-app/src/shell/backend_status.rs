//! The daemon's state in the window: a startup screen until the first
//! connection, then a card over the (stale) workspace while it is
//! unreachable, restarting or stopped, like the web's
//! `ServerReconnectOverlay`.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
    div, relative, rems, svg,
};
use nerve_ui::prelude::*;

use crate::backend::Health;
use crate::hub::Hub;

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
                    .w(rems(22.))
                    .p_5()
                    .rounded(nerve_ui::style::radius::LG)
                    .elevation(Elevation::Modal, cx)
                    .child(card),
            )
            .into_any_element(),
    }
}

fn card(hub: &Entity<Hub>, health: &Health, placement: Placement, cx: &mut App) -> AnyElement {
    let c = cx.theme().colors.clone();
    let failed = matches!(health, Health::Failed { .. });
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
    let Health::Failed { report, retry, .. } = health else {
        return div().into_any_element();
    };
    let logs = hub.read(cx).daemon.home().map(|home| home.join("logs"));
    h_flex()
        .gap_2()
        .pt_1()
        .when_some(*retry, |el, retry| {
            let hub = hub.clone();
            el.child(
                Button::new("backend-retry", "Retry")
                    .icon(IconName::RotateCcw)
                    .style(ButtonStyle::Filled)
                    .on_click(move |_, _, cx| hub.update(cx, |s, cx| s.retry(retry, cx))),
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
        .into_any_element()
}
