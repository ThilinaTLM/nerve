//! The bell's System notices about files that do not work: one entry per
//! invalid settings file and per project configuration issue (the web's
//! `SettingsHealthItem.svelte` and `ProjectConfigurationHealthItem.svelte`).

use std::rc::Rc;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window,
};
use nerve_ui::components::{Confirm, ConfirmDialog};
use nerve_ui::prelude::*;

use crate::attention::health::{
    IssueAction, issue_actions, issue_reset_copy, settings_context, settings_reset_copy,
};
use crate::hub::Hub;
use crate::launches::types::ConfigIssue;
use crate::views::notification_entry::{EntryAction, EntryTone, NotificationEntry};
use crate::views::notifications::Notifications;

/// Closes the bell's list, then asks to confirm.
fn ask(
    view: &WeakEntity<Notifications>,
    copy: (String, String, &'static str),
    destructive: bool,
    on_confirm: impl Fn(&mut Window, &mut App) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = view.clone();
    let on_confirm = Rc::new(on_confirm);
    move |window, cx| {
        let _ = view.update(cx, |this, cx| this.set_open(false, cx));
        let (title, description, label) = copy.clone();
        let on_confirm = on_confirm.clone();
        ConfirmDialog::open(
            Confirm {
                title: title.into(),
                description: Some(description.into()),
                confirm_label: label.into(),
                destructive,
            },
            move |window, cx| on_confirm(window, cx),
            window,
            cx,
        );
    }
}

pub fn settings(hub: &Hub, view: &WeakEntity<Notifications>, cx: &App) -> Option<AnyElement> {
    let inbox = hub.inbox.clone();
    let notice = inbox.read(cx).settings();
    if !notice.shown() {
        return None;
    }
    let pending = notice.pending;
    let invalid = notice.health.iter().flat_map(|h| h.invalid.iter());
    let rows = invalid.map(|item| {
        let id = item.id.to_string();
        let reload = {
            let (inbox, id) = (inbox.clone(), id.clone());
            EntryAction::new("Reload", move |_, cx| {
                inbox.update(cx, |inbox, cx| inbox.repair_settings(id.clone(), false, cx))
            })
        };
        let reset = {
            let (inbox, id) = (inbox.clone(), id.clone());
            let (title, description) = settings_reset_copy(&id);
            EntryAction::new(
                "Reset to defaults",
                ask(
                    view,
                    (title, description, "Reset to defaults"),
                    false,
                    move |_, cx| {
                        inbox.update(cx, |inbox, cx| inbox.repair_settings(id.clone(), true, cx))
                    },
                ),
            )
        };
        NotificationEntry::new(
            SharedString::from(format!("settings-health-{id}")),
            EntryTone::Failed,
            format!("{id}.json needs attention"),
        )
        .icon(Some(IconName::Settings2))
        .title_hint(item.path.clone())
        .context(settings_context(&id))
        .detail(Some(item.reason.clone()))
        .action(reload.disabled(pending))
        .action(reset.disabled(pending))
        .into_any_element()
    });
    let rows: Vec<_> = rows.collect();
    let error = notice.error.clone().map(|error| {
        let inbox = inbox.clone();
        NotificationEntry::new(
            "settings-health-error",
            EntryTone::Warning,
            "Couldn't check settings",
        )
        .icon(Some(IconName::Settings2))
        .detail(Some(error))
        .action(
            EntryAction::new("Retry", move |_, cx| {
                inbox.update(cx, |inbox, cx| inbox.check_settings(cx))
            })
            .disabled(pending),
        )
    });
    Some(
        v_flex()
            .id("settings-health")
            .role(Role::Group)
            .aria_label("Settings need attention")
            .gap_1()
            .children(rows)
            .children(error)
            .into_any_element(),
    )
}

/// Opens the file, or the folder that holds the old files.
fn open(hub: &mut Hub, issue: &ConfigIssue, folder: bool, cx: &mut gpui::Context<Hub>) {
    if folder && crate::files::local::daemon_is_local() {
        crate::files::local::open_with_default_app(std::path::Path::new(&issue.path), cx);
        return;
    }
    if hub.selected_project(cx) != Some(issue.project_id.as_str()) {
        hub.select_project(issue.project_id.clone(), cx);
    }
    if !folder {
        crate::files::open::open_path(&issue.path, None, cx);
    }
}

pub fn project(
    hub: &gpui::Entity<Hub>,
    view: &WeakEntity<Notifications>,
    error: Option<&str>,
    cx: &App,
) -> Option<AnyElement> {
    let launches = hub.read(cx).launches.clone();
    let model = launches.read(cx);
    let pending = model.resolving();
    let issues: Vec<ConfigIssue> = model.configuration_issues().into_iter().cloned().collect();
    if issues.is_empty() && error.is_none() {
        return None;
    }
    let index = hub.read(cx).index.read(cx);
    let rows: Vec<AnyElement> = issues
        .into_iter()
        .map(|issue| {
            let migrated = issue.classification == "migrated";
            let tone = match issue.classification.as_str() {
                "migrated" => EntryTone::Info,
                "corrupted" => EntryTone::Failed,
                _ => EntryTone::Warning,
            };
            let context = [
                index.project(&issue.project_id).map(|p| p.name.as_str()),
                migrated.then_some("Upgraded to the current format"),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            let hint = if issue.classification == "legacy" {
                issue.files.join("\n")
            } else {
                issue.path.clone()
            };
            let resolve = |reset: bool| {
                let (view, issue) = (view.clone(), issue.clone());
                move |_: &mut Window, cx: &mut App| {
                    let _ = view.update(cx, |this, cx| this.resolve_issue(&issue, reset, cx));
                }
            };
            let mut entry = NotificationEntry::new(
                SharedString::from(format!(
                    "project-config-{}-{}",
                    issue.project_id, issue.kind
                )),
                tone,
                issue.label.clone(),
            )
            .icon(Some(IconName::FolderCog))
            .title_hint(hint)
            .context(context)
            .detail((!migrated).then(|| issue.display_message().to_string()));
            // A migrated file only waits to be acknowledged, on the corner.
            if migrated {
                if !pending {
                    entry = entry.on_dismiss(resolve(false));
                }
                return entry.into_any_element();
            }
            for action in issue_actions(&issue) {
                let label = action.label();
                entry = entry.action(match action {
                    IssueAction::OpenFile | IssueAction::OpenFolder => {
                        let (view, hub, issue) = (view.clone(), hub.clone(), issue.clone());
                        EntryAction::new(label, move |_, cx| {
                            let _ = view.update(cx, |this, cx| this.set_open(false, cx));
                            let folder = action == IssueAction::OpenFolder;
                            hub.update(cx, |hub, cx| open(hub, &issue, folder, cx));
                        })
                    }
                    IssueAction::Reload | IssueAction::Dismiss => {
                        EntryAction::new(label, resolve(false)).disabled(pending)
                    }
                    IssueAction::Reset | IssueAction::RemoveOld => EntryAction::new(
                        label,
                        ask(view, issue_reset_copy(&issue), true, resolve(true)),
                    )
                    .disabled(pending),
                });
            }
            entry.into_any_element()
        })
        .collect();
    Some(
        v_flex()
            .id("project-configuration-health")
            .role(Role::Group)
            .aria_label("Project configuration")
            .gap_1()
            .children(rows)
            .children(error.map(|error| {
                NotificationEntry::new(
                    "project-config-error",
                    EntryTone::Failed,
                    "Couldn't update project configuration",
                )
                .icon(Some(IconName::FolderCog))
                .detail(Some(error.to_string()))
            }))
            .into_any_element(),
    )
}
