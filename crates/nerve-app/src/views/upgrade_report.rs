//! The report of a finished storage upgrade: its notice in the bell's list and
//! the dialog with what was set aside and adjusted (the web's
//! `UpgradeReportNotice.svelte` and `UpgradeReportDialog.svelte`).

use std::collections::HashSet;
use std::path::Path;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, FocusHandle, Focusable, SharedString, WeakEntity};
use gpui::{Window, div, rems};
use nerve_ui::components::CopyButton;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use crate::attention::Inbox;
use crate::attention::upgrade_report::{Group, groups, headline, in_home, losses};
use crate::hub::Hub;
use crate::views::notification_entry::{EntryAction, EntryTone, NotificationEntry};
use crate::views::notifications::Notifications;

pub fn notice(hub: &Hub, view: &WeakEntity<Notifications>, cx: &App) -> Option<AnyElement> {
    let inbox = hub.inbox.clone();
    let reports = inbox.read(cx).upgrade_reports();
    if reports.is_empty() {
        return None;
    }
    let headline = headline(reports);
    let tone = if headline.issues {
        EntryTone::Warning
    } else {
        EntryTone::Succeeded
    };
    let home = hub
        .connection
        .read(cx)
        .status()
        .map(|status| status.storage.home.clone());
    let (view, details) = (view.clone(), inbox.clone());
    Some(
        NotificationEntry::new("upgrade-report", tone, headline.title)
            .icon(Some(IconName::HardDrive))
            .context(headline.description)
            .action(EntryAction::new("Details", move |window, cx| {
                let _ = view.update(cx, |this, cx| this.set_open(false, cx));
                UpgradeReportDialog::open(details.clone(), home.clone(), window, cx);
            }))
            .on_dismiss(move |_, cx| inbox.update(cx, |inbox, cx| inbox.dismiss_upgrades(cx)))
            .into_any_element(),
    )
}

struct UpgradeReportDialog {
    focus: FocusHandle,
    inbox: Entity<Inbox>,
    /// The daemon's home, for shorter paths and the quarantine folder.
    home: Option<String>,
    groups: Vec<Group>,
    losses: Vec<(String, u64)>,
    /// The groups whose examples show.
    expanded: HashSet<usize>,
}

impl UpgradeReportDialog {
    fn open(inbox: Entity<Inbox>, home: Option<String>, window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| {
            let reports = inbox.read(cx).upgrade_reports();
            Self {
                focus: cx.focus_handle(),
                groups: groups(reports),
                losses: losses(reports),
                home,
                expanded: HashSet::new(),
                inbox,
            }
        });
        ModalLayer::open(view, ModalOptions::default(), window, cx);
    }

    fn group(&self, ix: usize, group: &Group, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.expanded.contains(&ix);
        let home = self.home.as_deref().unwrap_or_default();
        v_flex()
            .min_w_0()
            .child(Label::new(group.label()))
            .when(!group.reason.is_empty(), |el| {
                el.child(Label::new(group.reason.clone()).color(TextColor::Muted))
            })
            .child(
                // Its chevron starts where the text above does.
                h_flex().ml(rems(-0.4375)).child(
                    ButtonLike::new(("upgrade-examples", ix), "Show where they are kept")
                        .size(ControlSize::Small)
                        .muted()
                        .expanded(open)
                        .child(
                            h_flex()
                                .gap_1()
                                .child(Disclosure::new(open))
                                .child("Show where they are kept"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.expanded.remove(&ix) {
                                this.expanded.insert(ix);
                            }
                            cx.notify();
                        })),
                ),
            )
            .when(open, |el| {
                let shown = group.examples.len();
                el.child(
                    v_flex()
                        .mt_1()
                        .px_2()
                        .py_1p5()
                        .rounded(radius::MD)
                        .bg(cx.theme().colors.surface.field)
                        .children(group.examples.iter().map(|path| {
                            Label::new(in_home(path, home).to_string())
                                .mono()
                                .color(TextColor::Muted)
                        }))
                        .when(group.count > shown, |el| {
                            let more = format!("and {} more", group.count - shown);
                            el.child(Label::new(more).color(TextColor::Muted))
                        }),
                )
            })
    }

    fn quarantine(&self) -> Option<impl IntoElement + use<>> {
        let home = self.home.as_deref().filter(|_| !self.groups.is_empty())?;
        let separator = if home.contains('\\') { '\\' } else { '/' };
        let path = format!("{home}{separator}quarantine");
        Some(
            h_flex()
                .gap_1()
                .when(crate::files::local::daemon_is_local(), |el| {
                    let path = path.clone();
                    el.child(
                        Button::new("upgrade-quarantine", "Open quarantine folder")
                            .icon(IconName::Folder)
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Small)
                            .on_click(move |_, _, cx| {
                                crate::files::local::open_with_default_app(Path::new(&path), cx)
                            }),
                    )
                })
                .child(
                    CopyButton::new("upgrade-quarantine-path", path)
                        .label("Copy quarantine folder path"),
                ),
        )
    }
}

impl Focusable for UpgradeReportDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn section(label: &'static str) -> gpui::Div {
    v_flex()
        .gap_2()
        .child(Label::new(label).color(TextColor::Muted))
}

impl Render for UpgradeReportDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let set_aside: Vec<AnyElement> = self
            .groups
            .iter()
            .enumerate()
            .map(|(ix, group)| self.group(ix, group, cx).into_any_element())
            .collect();
        let inbox = self.inbox.clone();
        DialogShell::new("upgrade-report-dialog", &self.focus, "Upgrade report")
            .size(DialogSize::Small)
            .description(if set_aside.is_empty() {
                "Nerve upgraded your data."
            } else {
                "Nerve upgraded your data. Some items need your attention."
            })
            .when(!set_aside.is_empty(), |el| {
                el.child(section("Set aside").children(set_aside))
            })
            .when(!self.losses.is_empty(), |el| {
                el.child(
                    section("Adjusted during the upgrade").children(self.losses.iter().map(
                        |(reason, count)| {
                            div().child(SharedString::from(format!("{count} · {reason}")))
                        },
                    )),
                )
            })
            .children(self.quarantine())
            .footer(
                Button::new("upgrade-close", "Close")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("upgrade-dismiss", "Dismiss notice")
                    .style(ButtonStyle::Solid)
                    .on_click(move |_, window, cx| {
                        inbox.update(cx, |inbox, cx| inbox.dismiss_upgrades(cx));
                        ModalLayer::close(window, cx);
                    }),
            )
    }
}
