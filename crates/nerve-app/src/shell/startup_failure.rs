//! The recovery screen of a daemon that could not open its storage: what is
//! wrong, the items that failed, and the ways to go on.

use gpui::prelude::*;
use gpui::{App, Div, Entity, FontWeight, Role, ScrollHandle, SharedString, Window, div, rems};
use nerve_client::contracts::{ServerLifecycle, ServerLifecycleDiscardable};
use nerve_ui::components::{Confirm, ConfirmDialog, CopyButton};
use nerve_ui::prelude::*;
use nerve_ui::style::FONT_MONO;

use crate::capabilities::capabilities;
use crate::connection::{Recovery, RecoveryAction};
use crate::hub::Hub;
use crate::startup_failure::{
    DiscardPlan, FailureKind, can_roll_back, diagnostics, rollback_error,
};

/// The way out of a screen that nothing here can fix.
pub fn leave() -> impl IntoElement {
    #[cfg(target_family = "wasm")]
    return h_flex()
        .gap_2()
        .child(
            Button::new("startup-change-server", "Change server")
                .style(ButtonStyle::Outlined)
                .on_click(|_, _, cx| crate::web::change_server(cx)),
        )
        .child(
            Button::new("startup-reload", "Reload page")
                .style(ButtonStyle::Outlined)
                .on_click(|_, _, cx| crate::web::reload(cx)),
        );
    #[cfg(target_os = "android")]
    return Button::new("startup-change-server", "Change server")
        .style(ButtonStyle::Outlined)
        .on_click(|_, _, cx| crate::servers::add(cx));
    #[cfg(not(any(target_family = "wasm", target_os = "android")))]
    Button::new("startup-quit", "Quit Nerve")
        .style(ButtonStyle::Outlined)
        .on_click(|_, _, cx| cx.quit())
}

#[derive(IntoElement)]
pub struct StartupFailure {
    hub: Entity<Hub>,
    lifecycle: ServerLifecycle,
}

impl StartupFailure {
    pub fn new(hub: Entity<Hub>, lifecycle: ServerLifecycle) -> Self {
        Self { hub, lifecycle }
    }
}

/// A box that scrolls when its content is taller than `max` rem.
fn scroll_box(id: &'static str, max: f32, content: Div, window: &mut Window, cx: &mut App) -> Div {
    let c = cx.theme().colors.clone();
    let scroll = window
        .use_keyed_state(SharedString::from(format!("{id}-scroll")), cx, |_, _| {
            ScrollHandle::new()
        })
        .read(cx)
        .clone();
    div()
        .relative()
        .w_full()
        .rounded(nerve_ui::style::radius::MD)
        .border_1()
        .border_color(c.border.variant)
        .bg(c.surface.editor)
        .child(
            div()
                .id(id)
                .max_h(rems(max))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .child(content),
        )
        .child(Scrollbar::new(
            SharedString::from(format!("{id}-scrollbar")),
            scroll,
        ))
}

fn items(label: &'static str, items: &[&ServerLifecycleDiscardable]) -> Option<Div> {
    (!items.is_empty()).then(|| {
        v_flex()
            .px_3()
            .py_2()
            .gap_2()
            .child(
                Label::new(label)
                    .color(TextColor::Muted)
                    .weight(FontWeight::MEDIUM),
            )
            .children(items.iter().map(|item| {
                let name = item.title.clone().filter(|title| !title.is_empty());
                v_flex()
                    .min_w_0()
                    .child(Label::new(name.unwrap_or_else(|| item.id.clone())))
                    .child(Label::new(item.reason.clone()).color(TextColor::Muted))
            }))
    })
}

impl RenderOnce for StartupFailure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let lifecycle = &self.lifecycle;
        let kind = FailureKind::of(lifecycle);
        let failure = lifecycle.failure.as_ref();
        let hub = self.hub.read(cx);
        let connection = hub.connection.clone();
        let owned = connection.read(cx).owns_daemon();
        let recovery = connection.read(cx).recovery().clone();
        let busy = recovery == Recovery::Requested;
        let home = hub.daemon.home().map(std::path::Path::to_path_buf);
        let error = match &recovery {
            Recovery::Refused(error) => Some(error.clone()),
            _ if kind == FailureKind::Discardable => {
                failure.and_then(rollback_error).map(str::to_string)
            }
            _ => None,
        };
        let discardable = failure.map_or(&[][..], |f| f.discardable.as_deref().unwrap_or_default());
        let plan = DiscardPlan::new(discardable);

        let list = (kind == FailureKind::Discardable).then(|| {
            let content = div()
                .children(items("Conversations", &plan.conversations))
                .children(items("Settings files", &plan.files));
            scroll_box("startup-failed-items", 12., content, window, cx)
        });

        let expanded = window.use_keyed_state("startup-details-open", cx, |_, _| false);
        let open = *expanded.read(cx);
        let details = diagnostics(lifecycle);
        let logs = home.as_ref().map(|home| home.join("logs"));
        let technical = v_flex()
            .gap_2()
            .child(
                h_flex()
                    // The label lines up with the text above.
                    .ml_neg_2()
                    .child(
                        ButtonLike::new("startup-details", "Technical details")
                            .muted()
                            .expanded(open)
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(Disclosure::new(open))
                                    .child("Technical details"),
                            )
                            .on_click(move |_, _, cx| {
                                expanded.update(cx, |open, cx| {
                                    *open = !*open;
                                    cx.notify();
                                })
                            }),
                    )
                    .child(div().flex_1())
                    .when_some(logs.filter(|_| open), |el, logs| {
                        el.child(
                            Button::new("startup-logs", "Open logs")
                                .size(ControlSize::Small)
                                .on_click(move |_, _, cx| cx.open_with_system(&logs)),
                        )
                    })
                    .child(
                        CopyButton::new("startup-copy", details.clone()).label("Copy diagnostics"),
                    ),
            )
            .when(open, |el| {
                let content = div()
                    .p_2()
                    .font_family(FONT_MONO)
                    .text_role(TextRole::Caption)
                    .child(SharedString::from(details));
                el.child(scroll_box("startup-diagnostics", 12., content, window, cx))
            });

        let ask = |confirm: fn(&DiscardPlan) -> Confirm, action: RecoveryAction| {
            let connection = connection.clone();
            let confirm = confirm(&plan);
            let (title, description, label, destructive) = (
                confirm.title,
                confirm.description,
                confirm.confirm_label,
                confirm.destructive,
            );
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                let (connection, action) = (connection.clone(), action.clone());
                ConfirmDialog::open(
                    Confirm {
                        title: title.clone(),
                        description: description.clone(),
                        confirm_label: label.clone(),
                        destructive,
                    },
                    move |_, cx| connection.update(cx, |s, cx| s.recover(action.clone(), cx)),
                    window,
                    cx,
                );
            }
        };
        let rollback = failure.is_some_and(can_roll_back).then(|| {
            Button::new("startup-rollback", "Restore previous version")
                .style(ButtonStyle::Outlined)
                .disabled(busy)
                .on_click(ask(
                    |_| Confirm {
                        title: "Restore previous version?".into(),
                        description: Some(
                            "This undoes the upgrade and restores your data as it was before. \
                             Afterwards you need to quit Nerve and install the previous version."
                                .into(),
                        ),
                        confirm_label: "Restore previous version".into(),
                        destructive: false,
                    },
                    RecoveryAction::Rollback,
                ))
        });
        let forward = if kind == FailureKind::Discardable {
            let discard = discardable.iter().map(|item| item.id.clone()).collect();
            Some(
                Button::new("startup-discard", plan.action())
                    .style(ButtonStyle::Solid)
                    .disabled(busy)
                    .on_click(ask(
                        |plan| {
                            let (title, label) = plan.confirmation();
                            Confirm {
                                title: title.into(),
                                description: Some(
                                    "These items will be set aside in quarantine. Their original \
                                     data is kept until you delete it. Nerve then continues \
                                     starting, which can take a few minutes."
                                        .into(),
                                ),
                                confirm_label: label.into(),
                                destructive: true,
                            }
                        },
                        RecoveryAction::Retry { discard },
                    )),
            )
        } else {
            failure.is_some_and(|f| f.retryable).then(|| {
                let connection = connection.clone();
                Button::new("startup-retry", "Try again")
                    .style(ButtonStyle::Solid)
                    .disabled(busy)
                    .on_click(move |_, _, cx| {
                        let retry = RecoveryAction::Retry {
                            discard: Vec::new(),
                        };
                        connection.update(cx, |s, cx| s.recover(retry, cx))
                    })
            })
        };
        let folder = home
            .clone()
            .filter(|_| kind.is_home() && capabilities().local_files)
            .map(|home| {
                Button::new("startup-home", "Open folder")
                    .style(ButtonStyle::Outlined)
                    .on_click(move |_, _, cx| cx.open_with_system(&home))
            });

        v_flex()
            .id("startup-failure")
            .role(Role::Group)
            .aria_label(kind.title())
            .w_full()
            .max_w(rems(36.))
            .gap_3()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        Label::new(kind.title())
                            .role(TextRole::Heading)
                            .weight(FontWeight::MEDIUM),
                    )
                    .child(Label::new(kind.summary(lifecycle)).color(TextColor::Muted))
                    .children(
                        kind.next_step(owned)
                            .map(|step| Label::new(step).color(TextColor::Muted)),
                    ),
            )
            .when_some(home.filter(|_| kind.is_home()), |el, home| {
                el.child(Label::new(home.display().to_string()).mono())
            })
            .children(list)
            .child(technical)
            .children(
                error.map(|error| Label::new(error).color(TextColor::Status(Tone::Destructive))),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(leave())
                    .child(div().flex_1())
                    .children(folder)
                    .children(rollback)
                    .children(forward),
            )
    }
}
