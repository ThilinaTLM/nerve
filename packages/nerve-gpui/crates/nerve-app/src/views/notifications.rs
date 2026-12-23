//! The title bar's activity slot: the attention island while something waits
//! or runs, else the bell with its notifications popover (the web app's
//! `WorkbenchTitlebarHost.svelte` and `ActivityPopover.svelte`).

use std::collections::HashSet;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, div, prelude::FluentBuilder, px, rems,
};
use nerve_client::contracts::ActivityUnreadableConversationsItem as Unreadable;
use nerve_ui::components::{Confirm, ConfirmDialog, SearchField};
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};

use crate::attention::entries::{AskAgent, Entry, Group, ask_agent_prompt};
use crate::attention::island::waiting_label;
use crate::hub::Hub;
use crate::launches::types::ConfigIssue;
use crate::notifications::{
    self, Action, Child, ChildStatus, Kind, NotificationItem, Source, notification_time,
};
use crate::project_index::ConversationsChanged;
use crate::settings_target::SettingsTarget;
use crate::views::attention::AttentionIsland;
use crate::views::composer::ComposerHost;
use crate::views::notification_entry::{EntryAction, EntryTone, NotificationEntry};
use crate::views::{system_notices, upgrade_report};

pub struct Notifications {
    hub: Entity<Hub>,
    island: Entity<AttentionIsland>,
    search: Entity<TextArea>,
    /// Entries whose disclosed body is open.
    expanded: HashSet<String>,
    was_open: bool,
    /// The attention the user has seen in the list; a new one pings the dot.
    seen_attention: (usize, bool),
    scroll: ScrollHandle,
    /// Why the last configuration reload or reset failed.
    project_error: Option<String>,
    /// The configuration issues as last drawn.
    issues: Vec<(String, String, String)>,
    /// Re-renders the times while the list is open.
    clock: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Notifications {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let delivery = hub.read(cx).delivery.clone();
        let profiles = hub.read(cx).profile_updates.clone();
        let (index, inbox, attention, island_model, launches) = {
            let hub = hub.read(cx);
            (
                hub.index.clone(),
                hub.inbox.clone(),
                hub.attention.clone(),
                hub.island.clone(),
                hub.launches.clone(),
            )
        };
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("Search notifications")
                .single_line(true)
        });
        let subscriptions = vec![
            cx.observe(&index, |_, _, cx| cx.notify()),
            cx.subscribe(&index, |_, _, _: &ConversationsChanged, cx| cx.notify()),
            cx.observe(&inbox, |_, _, cx| cx.notify()),
            cx.observe(&delivery, |_, _, cx| cx.notify()),
            cx.observe(&profiles, |_, _, cx| cx.notify()),
            cx.observe(&attention, |_, _, cx| cx.notify()),
            cx.observe(&island_model, |_, _, cx| cx.notify()),
            // The launches model also changes with every run; only its
            // configuration health shows here.
            cx.observe(&launches, |this, launches, cx| {
                let model = launches.read(cx);
                let issues: Vec<_> = model
                    .configuration_issues()
                    .into_iter()
                    .map(|i| {
                        let state = format!("{}{}", i.classification, model.resolving());
                        (i.project_id.clone(), i.kind.clone(), state)
                    })
                    .collect();
                if this.issues != issues {
                    this.issues = issues;
                    cx.notify();
                }
            }),
            cx.subscribe(&search, |_, _, event: &TextAreaEvent, cx| {
                if matches!(event, TextAreaEvent::Changed) {
                    cx.notify();
                }
            }),
        ];
        let island = cx.new(|cx| AttentionIsland::new(hub.clone(), cx));
        Self {
            hub,
            island,
            search,
            expanded: HashSet::new(),
            was_open: false,
            seen_attention: (0, false),
            scroll: ScrollHandle::new(),
            project_error: None,
            issues: Vec::new(),
            clock: None,
            _subscriptions: subscriptions,
        }
    }

    /// Reloads or resets a project configuration file.
    pub fn resolve_issue(&mut self, issue: &ConfigIssue, reset: bool, cx: &mut Context<Self>) {
        self.project_error = None;
        let launches = self.hub.read(cx).launches.clone();
        let task = launches.update(cx, |model, cx| model.resolve_issue(issue, reset, cx));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.project_error = result.err();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.clear(cx));
        let inbox = self.hub.read(cx).inbox.clone();
        inbox.update(cx, |inbox, cx| inbox.set_open(open, cx));
        if open {
            // Files change without an event; opening the list reads again.
            let attention = self.hub.read(cx).attention.clone();
            attention.update(cx, |attention, cx| attention.refresh(cx));
        }
        cx.notify();
    }

    /// Ticks while the list is open: each second while work runs.
    fn set_clock(&mut self, open: bool, running: bool, cx: &mut Context<Self>) {
        if !open {
            self.clock = None;
        } else if self.clock.is_none() {
            let every = Duration::from_secs(if running { 1 } else { 30 });
            self.clock = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(every).await;
                let _ = this.update(cx, |this, cx| {
                    this.clock = None;
                    cx.notify();
                });
            }));
        }
    }
}

/// Closes the list, then does `run` with the hub.
fn leave(
    view: &gpui::WeakEntity<Notifications>,
    run: impl Fn(&mut Hub, &mut Window, &mut Context<Hub>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = view.clone();
    move |window, cx| {
        let Some(view) = view.upgrade() else {
            return;
        };
        let hub = view.read(cx).hub.clone();
        view.update(cx, |this, cx| this.set_open(false, cx));
        hub.update(cx, |hub, cx| run(hub, window, cx));
    }
}

fn source_icon(source: Source) -> Option<IconName> {
    Some(match source {
        Source::Approval => IconName::ShieldQuestionMark,
        Source::Question => IconName::MessageCircleQuestion,
        Source::Plan => IconName::ListChecks,
        Source::Configuration => IconName::FileCog,
        Source::Conversation => IconName::MessageSquare,
        Source::Conversations => IconName::MessagesSquare,
        Source::Git => IconName::GitBranch,
        Source::Download => IconName::Download,
        Source::Maintenance => IconName::HardDrive,
        Source::Files => IconName::Folder,
        Source::Background => IconName::Timer,
        Source::Other => return None,
    })
}

fn tone(kind: Kind) -> EntryTone {
    match kind {
        Kind::Attention => EntryTone::Attention,
        Kind::Running => EntryTone::Running,
        Kind::Failed => EntryTone::Failed,
        Kind::Cancelled => EntryTone::Cancelled,
        Kind::Succeeded => EntryTone::Succeeded,
    }
}

fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// The steps of a grouped activity.
fn steps(children: &[Child], cx: &App) -> AnyElement {
    let c = cx.theme().colors.clone();
    v_flex()
        .mt_1()
        .gap_0p5()
        .pl_2()
        .border_l_1()
        .border_color(c.border.default)
        .children(children.iter().map(|child| {
            let (icon, tone, label): (_, TextColor, _) = match child.status {
                ChildStatus::Done => (Some(IconName::CircleCheck), Tone::Success.into(), "Done"),
                ChildStatus::Running => (None, TextColor::Muted, "Running"),
                ChildStatus::Failed => (
                    Some(IconName::CircleAlert),
                    Tone::Destructive.into(),
                    "Failed",
                ),
                ChildStatus::Queued => (Some(IconName::CircleDashed), TextColor::Muted, "Queued"),
            };
            h_flex()
                .gap_1p5()
                .child(match icon {
                    Some(icon) => Icon::new(icon)
                        .size(IconSize::XSmall)
                        .color(tone)
                        .into_any_element(),
                    None => Spinner::new().size(IconSize::XSmall).into_any_element(),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(child.title.clone()),
                )
                .child(
                    div()
                        .text_role(TextRole::Caption)
                        .text_color(c.text.muted)
                        .child(label),
                )
        }))
        .into_any_element()
}

/// Asks before deleting unreadable conversations (the web's confirmation).
fn delete_unreadable(
    view: &gpui::WeakEntity<Notifications>,
    entries: Vec<Unreadable>,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = view.clone();
    move |window, cx| {
        let Some(view) = view.upgrade() else {
            return;
        };
        let inbox = view.read(cx).hub.read(cx).inbox.clone();
        view.update(cx, |this, cx| this.set_open(false, cx));
        let ids: Vec<String> = entries.iter().map(|e| e.id.clone()).collect();
        let (title, description, label) = notifications::delete_copy(&entries);
        ConfirmDialog::open(
            Confirm {
                title: title.into(),
                description: Some(description.into()),
                confirm_label: label.into(),
                destructive: true,
            },
            move |_, cx| {
                let ids = ids.clone();
                inbox.update(cx, |inbox, cx| inbox.delete_conversations(ids, cx))
            },
            window,
            cx,
        );
    }
}

/// Unreadable conversations grouped by project. When all failed the same way
/// the entry shows that error once.
fn unreadable(
    item: &NotificationItem,
    view: &gpui::WeakEntity<Notifications>,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let shared = notifications::shared_error(&item.unreadable).is_some();
    v_flex()
        .mt_1()
        .gap_2()
        .pl_2()
        .border_l_1()
        .border_color(c.border.default)
        .children(
            notifications::unreadable_groups(&item.unreadable)
                .into_iter()
                .map(|(project, entries)| {
                    v_flex()
                        .child(
                            div()
                                .text_color(c.text.muted)
                                .truncate()
                                .child(format!("{project} · {}", entries.len())),
                        )
                        .children(entries.into_iter().map(|entry| {
                            let title = if entry.title.is_empty() {
                                entry.id.clone()
                            } else {
                                entry.title.clone()
                            };
                            let delete = delete_unreadable(view, vec![entry.clone()]);
                            h_flex()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(div().truncate().child(title.clone()))
                                        .when(!shared, |el| {
                                            el.child(
                                                div()
                                                    .truncate()
                                                    .text_color(c.destructive.fg)
                                                    .child(entry.error.clone()),
                                            )
                                        }),
                                )
                                .child(
                                    IconButton::new(
                                        SharedString::from(format!(
                                            "delete-unreadable-{}",
                                            entry.id
                                        )),
                                        IconName::Trash2,
                                        SharedString::from(format!("Delete {title}")),
                                    )
                                    .size(ControlSize::Small)
                                    .on_click(
                                        move |_, window, cx| {
                                            cx.stop_propagation();
                                            delete(window, cx)
                                        },
                                    ),
                                )
                        }))
                }),
        )
        .into_any_element()
}

impl Notifications {
    fn entry(&self, item: &NotificationItem, now_ms: i64, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let inbox = self.hub.read(cx).inbox.clone();
        let id = SharedString::from(format!("notification-{}", item.id));
        let mut entry = NotificationEntry::new(id, tone(item.kind), item.title.clone())
            .icon(source_icon(item.source))
            .context(item.context.clone())
            .detail(item.detail.clone())
            .time(notification_time(item, now_ms))
            .unread(item.unread)
            .highlighted(item.kind == Kind::Attention)
            .compact(item.is_compact())
            .progress(item.progress.map(|(done, total)| {
                if total > 0. {
                    (done / total) as f32
                } else {
                    0.
                }
            }));
        let conversation = item.conversation_id.clone();
        let settings = item.settings_page.clone();
        if let Some(conversation) = conversation {
            entry = entry.on_open(leave(&view, move |hub, _, cx| {
                hub.open_agent(conversation.clone(), cx)
            }));
        } else if let Some(page) = settings.clone() {
            entry = entry.on_open(leave(&view, move |hub, _, cx| {
                hub.open_settings(SettingsTarget::page(page.clone()), cx)
            }));
        }
        if !item.unreadable.is_empty() {
            let label = if item.unreadable.len() == 1 {
                "Delete"
            } else {
                "Delete all"
            };
            let delete = delete_unreadable(&view, item.unreadable.clone());
            entry = entry.action(EntryAction::new(label, delete).destructive());
        }
        // "Open" is the card itself; only actions that change work get buttons.
        match item.action {
            Some(Action::Stop) => {
                let (inbox, id) = (inbox.clone(), item.id.clone());
                entry = entry.action(EntryAction::new("Stop", move |_, cx| {
                    inbox.update(cx, |inbox, cx| inbox.cancel(id.clone(), cx))
                }));
            }
            Some(Action::Retry) => {
                let (inbox, id) = (inbox.clone(), item.id.clone());
                entry = entry.action(EntryAction::new("Retry", move |_, cx| {
                    inbox.update(cx, |inbox, cx| inbox.retry(id.clone(), cx))
                }));
            }
            Some(Action::Settings) => {
                if let Some(page) = settings {
                    let open = leave(&view, move |hub, _, cx| {
                        hub.open_settings(SettingsTarget::page(page.clone()), cx)
                    });
                    entry = entry.action(EntryAction::new("Open settings", open));
                }
            }
            Some(Action::Open) | None => {}
        }
        if item.is_dismissible() {
            let item = item.clone();
            entry = entry
                .on_dismiss(move |_, cx| inbox.update(cx, |inbox, cx| inbox.dismiss(&item, cx)));
        }
        let body = if !item.unreadable.is_empty() {
            Some((
                plural(item.unreadable.len(), "conversation"),
                unreadable(item, &view, cx),
            ))
        } else if !item.children.is_empty() {
            Some((
                plural(item.children.len(), "step"),
                steps(&item.children, cx),
            ))
        } else {
            None
        };
        if let Some((label, body)) = body {
            let key = item.id.clone();
            let expanded = self.expanded.contains(&key);
            entry = entry.disclosure(
                label,
                expanded,
                move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        if !this.expanded.remove(&key) {
                            this.expanded.insert(key.clone());
                        }
                        cx.notify();
                    });
                },
                body,
            );
        }
        entry.into_any_element()
    }

    /// Configuration that waits (one summary entry, which opens the island's
    /// list) or does not work (one entry each).
    fn configuration(&self, entries: &[Entry], cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = cx.weak_entity();
        let waiting = entries.iter().filter(|e| e.group == Group::Review).count();
        let broken: Vec<&Entry> = entries
            .iter()
            .filter(|e| e.group == Group::Broken)
            .collect();
        if waiting == 0 && broken.is_empty() {
            return None;
        }
        let project_id = self
            .hub
            .read(cx)
            .attention
            .read(cx)
            .project_id()
            .map(str::to_string);
        let summary = (waiting > 0).then(|| {
            let island = self.hub.read(cx).island.clone();
            let view = view.clone();
            NotificationEntry::new(
                "notification-review",
                EntryTone::Attention,
                waiting_label(waiting),
            )
            .icon(Some(IconName::FileCog))
            .context("Not used until you trust them")
            .action(EntryAction::new("Show", move |_, cx| {
                let _ = view.update(cx, |this, cx| this.set_open(false, cx));
                island.update(cx, |island, cx| island.expand(cx));
            }))
        });
        let count = broken.len();
        let rows = broken.into_iter().map(|entry| {
            let mut row = NotificationEntry::new(
                SharedString::from(format!("attention-{}", entry.key)),
                EntryTone::Failed,
                entry.title.clone(),
            )
            .icon(Some(IconName::FileCog))
            .context(entry.origin)
            .detail(Some(entry.detail.clone()));
            if let Some(ask) = entry.ask_agent
                && project_id.is_some()
            {
                let prompt = ask_agent_prompt(entry);
                let label = if ask == AskAgent::Upgrade {
                    "Ask the agent to upgrade"
                } else {
                    "Ask the agent to fix"
                };
                // The agent works from the diagnostics; this grants nothing.
                let open = leave(&view, move |hub, window, cx| {
                    hub.new_draft(Some("forge".into()), cx);
                    let prompt = prompt.clone();
                    window.defer(cx, move |window, cx| {
                        ComposerHost::append_once(&prompt, window, cx)
                    });
                });
                row = row.action(EntryAction::new(label, open));
            }
            if let Some(target) = &entry.target {
                let target = SettingsTarget {
                    project_id: (target.scope == crate::attention::entries::Scope::Project)
                        .then(|| project_id.clone())
                        .flatten(),
                    item: target.item.clone(),
                    ..SettingsTarget::page(target.page)
                };
                let open = leave(&view, move |hub, _, cx| {
                    hub.open_settings(target.clone(), cx)
                });
                row = row.action(EntryAction::new("Details", open));
            } else if let Some(path) = entry.path.clone()
                && entry.scope == crate::attention::entries::Scope::Project
            {
                let open = leave(&view, move |hub, _, cx| hub.open_file(&path, None, cx));
                row = row.action(EntryAction::new("Open file", open));
            }
            row.into_any_element()
        });
        Some(
            v_flex()
                .id("configuration-attention")
                .role(Role::Group)
                .aria_label("Configuration needs attention")
                .gap_1()
                .children(summary)
                .when(count > 0, |el| {
                    el.child(
                        div()
                            .px_1()
                            .pt_1()
                            .child(GroupLabel::new("Not working").count(count).dense()),
                    )
                    .children(rows)
                })
                .into_any_element(),
        )
    }

    /// (conversation, title, project and conversation, detail) of each
    /// changed profile that matches `query`.
    fn profile_entries(&self, query: &str, cx: &App) -> Vec<(String, String, String, String)> {
        let hub = self.hub.read(cx);
        hub.profile_updates
            .read(cx)
            .list()
            .map(|(id, update)| {
                let conversation = hub.summary(id, cx).map(|s| {
                    let project = hub.project(&s.project_id, cx).map(|p| p.name.clone());
                    let title = crate::conversation_list::plain_title(&s.title);
                    match project {
                        Some(project) => format!("{project} · {title}"),
                        None => title,
                    }
                });
                (
                    id.to_string(),
                    "Updated profile available".to_string(),
                    conversation.unwrap_or_default(),
                    format!(
                        "{} has changed. The conversation keeps its copy until you apply.",
                        update.label()
                    ),
                )
            })
            .filter(|(_, title, context, detail)| {
                query.is_empty()
                    || [title, context, detail]
                        .iter()
                        .any(|s| s.to_lowercase().contains(query))
            })
            .collect()
    }

    fn profile_entry(
        &self,
        id: &str,
        title: &str,
        context: &str,
        detail: &str,
        cx: &mut Context<Self>,
    ) -> NotificationEntry {
        let view = cx.weak_entity();
        let conversation = id.to_string();
        NotificationEntry::new(
            SharedString::from(format!("profile-update-{id}")),
            EntryTone::Info,
            title.to_string(),
        )
        .context(context.to_string())
        .detail(Some(detail.to_string()))
        .action(EntryAction::new("Review", move |window, cx| {
            let _ = view.update(cx, |this, cx| {
                this.set_open(false, cx);
                crate::views::profile_review::open(&this.hub, &conversation, window, cx);
            });
        }))
    }

    fn list(
        &mut self,
        items: &[NotificationItem],
        entries: &[Entry],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now_ms = crate::relative_time::now_ms();
        let query = self.search.read(cx).text().trim().to_lowercase();
        let matches = |item: &&NotificationItem| {
            query.is_empty()
                || [
                    item.title.as_str(),
                    item.context.as_str(),
                    item.detail.as_deref().unwrap_or(""),
                ]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
        };
        let mut body = v_flex().w_full().p_1p5().gap_1();
        let mut empty = true;
        let heading =
            |label: &'static str| div().px_1().pt_1().child(GroupLabel::new(label).dense());
        if query.is_empty() {
            let error = self.hub.read(cx).inbox.read(cx).error().map(str::to_string);
            let view = cx.weak_entity();
            let settings = system_notices::settings(self.hub.read(cx), &view, cx);
            let upgrade = upgrade_report::notice(self.hub.read(cx), &view, cx);
            let configuration = self.configuration(entries, cx);
            let project =
                system_notices::project(&self.hub, &view, self.project_error.as_deref(), cx);
            if error.is_some()
                || upgrade.is_some()
                || settings.is_some()
                || configuration.is_some()
                || project.is_some()
            {
                empty = false;
                body = body
                    .child(heading("System"))
                    .children(error.map(|error| {
                        NotificationEntry::new(
                            "notification-error",
                            EntryTone::Failed,
                            "Notifications couldn't update",
                        )
                        .detail(Some(error))
                    }))
                    .children(upgrade)
                    .children(settings)
                    .children(configuration)
                    .children(project);
            }
        }
        let profiles = self.profile_entries(&query, cx);
        for (label, rank) in [("Needs attention", 0u8), ("Running", 1), ("Finished", 2)] {
            // Nothing waits for these: below what needs the user.
            if rank == 1 && !profiles.is_empty() {
                empty = false;
                body = body.child(heading("Profile updates"));
                body = body.children(profiles.iter().map(|(id, title, context, detail)| {
                    self.profile_entry(id, title, context, detail, cx)
                }));
            }
            let section: Vec<&NotificationItem> = items
                .iter()
                .filter(|i| i.rank() == rank)
                .filter(matches)
                .collect();
            if section.is_empty() {
                continue;
            }
            empty = false;
            body = body.child(heading(label));
            for item in section {
                body = body.child(self.entry(item, now_ms, cx));
            }
        }
        if empty {
            let text = if items.is_empty() {
                "You're all caught up"
            } else {
                "No notifications match your search."
            };
            body = body.child(
                div()
                    .py_6()
                    .flex()
                    .justify_center()
                    .child(Label::new(text).color(TextColor::Muted)),
            );
        }
        body.into_any_element()
    }
}

impl Render for Notifications {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let hub = self.hub.read(cx);
        let inbox = hub.inbox.read(cx);
        let open = inbox.is_open();
        let shown = hub.island.read(cx).shown(cx);
        let became_open = open && !self.was_open;
        self.was_open = open;
        if shown {
            self.set_clock(false, false, cx);
            return self.island.clone().into_any_element();
        }
        let items = inbox.items(cx);
        // Files the health notices show are left to them.
        let launches = hub.launches.read(cx);
        let issues = launches.configuration_issues();
        let settings = inbox.settings();
        let project = hub.attention.read(cx).project_id();
        let shown_paths: Vec<String> = settings
            .health
            .iter()
            .flat_map(|h| h.invalid.iter().map(|i| i.path.clone()))
            .chain(
                issues
                    .iter()
                    .filter(|i| {
                        Some(i.project_id.as_str()) == project && i.classification != "migrated"
                    })
                    .flat_map(|i| std::iter::once(i.path.clone()).chain(i.files.iter().cloned())),
            )
            .collect();
        let health = settings.shown() || !issues.is_empty();
        let entries = hub.attention.read(cx).entries_excluding(&shown_paths);
        let muted = hub.delivery.read(cx).muted();
        let needs = items.iter().filter(|i| i.kind == Kind::Attention).count();
        let running = items.iter().filter(|i| i.is_running()).count();
        let failure = items.iter().any(|i| i.unread && i.kind == Kind::Failed);
        let finished = items.iter().any(|i| i.rank() == 2);
        let upgraded = !inbox.upgrade_reports().is_empty();
        let unreadable = items.iter().any(|i| !i.unreadable.is_empty());
        let system = health || !entries.is_empty();
        self.set_clock(open, running > 0, cx);

        let attention = (needs, system || unreadable || upgraded);
        if open {
            self.seen_attention = attention;
        }
        let ping = attention != (0, false) && attention != self.seen_attention;
        if became_open {
            let search = self.search.read(cx).focus_handle_ref().clone();
            window.defer(cx, move |window, cx| window.focus(&search, cx));
        }

        let mut name = String::from("Notifications");
        if needs > 0 {
            name.push_str(&format!(", {needs} need you"));
        } else if running > 0 {
            name.push_str(", running");
        }
        if failure {
            name.push_str(", unseen failure");
        }
        if system {
            name.push_str(", settings need attention");
        } else if unreadable {
            name.push_str(", conversations need attention");
        } else if upgraded {
            name.push_str(", upgrade finished");
        }

        let glyph = if needs == 0 && running > 0 {
            Spinner::new().size(IconSize::Medium).into_any_element()
        } else {
            Icon::new(IconName::Bell)
                .size(IconSize::Medium)
                .color(TextColor::Muted)
                .into_any_element()
        };
        let toggle = cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
            let open = this.hub.read(cx).inbox.read(cx).is_open();
            this.set_open(!open, cx)
        });
        let trigger = div()
            .relative()
            .child(
                ButtonLike::new("notifications-bell", SharedString::from(name))
                    .square()
                    .selected(open)
                    .child(glyph)
                    .on_click(toggle),
            )
            .when(needs > 0, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(rems(-0.25))
                        .right(rems(-0.25))
                        .min_w(rems(1.))
                        .px_1()
                        .flex()
                        .justify_center()
                        .rounded_full()
                        .bg(c.warning.fg)
                        .text_color(c.surface.chrome)
                        .text_role(TextRole::Caption)
                        .line_height(rems(1.))
                        .child(needs.to_string()),
                )
            })
            .when(attention.1 && needs == 0, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(0.))
                        .right(px(0.))
                        .child(StatusDot::new(Tone::Warning).pulse(ping)),
                )
            })
            .when(failure, |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom(rems(0.25))
                        .right(rems(0.25))
                        .size(rems(0.375))
                        .rounded_full()
                        .bg(c.destructive.fg),
                )
            });

        let content = open.then(|| {
            let body = self.list(&items, &entries, cx);
            // Leaves the window's edges free at the smallest heights.
            let room = window.viewport_size().height - rems(10.).to_pixels(window.rem_size());
            v_flex()
                .id("notifications-popover")
                .role(Role::Dialog)
                .aria_label("Notifications")
                .w(rems(25.))
                .child(
                    h_flex()
                        .h(ControlSize::Large.height())
                        .mt_0p5()
                        .pl_3()
                        .pr_1()
                        .gap_2()
                        .child(Label::new("Notifications").weight(gpui::FontWeight::MEDIUM))
                        .child(div().flex_1().when(needs > 0, |el| {
                            el.child(
                                Label::new(format!("{needs} need you"))
                                    .role(TextRole::Caption)
                                    .color(TextColor::Muted),
                            )
                        }))
                        .child(
                            IconButton::new(
                                "notifications-mute",
                                if muted {
                                    IconName::BellOff
                                } else {
                                    IconName::Bell
                                },
                                if muted {
                                    "Unmute notifications"
                                } else {
                                    "Mute notifications for one hour"
                                },
                            )
                            .size(ControlSize::Small)
                            .selected(muted)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let delivery = this.hub.read(cx).delivery.clone();
                                delivery.update(cx, |d, cx| d.set_muted(!d.muted(), cx));
                            })),
                        )
                        .child(
                            Button::new("notifications-clear", "Clear finished")
                                .style(ButtonStyle::Ghost)
                                .size(ControlSize::Small)
                                .disabled(!finished)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let inbox = this.hub.read(cx).inbox.clone();
                                    inbox.update(cx, |inbox, cx| inbox.clear(cx));
                                })),
                        ),
                )
                .child(
                    div()
                        .px_1p5()
                        .pb_1p5()
                        .border_b_1()
                        .border_color(c.border.variant)
                        .child(SearchField::new(&self.search)),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            div()
                                .id("notifications-list")
                                .role(Role::List)
                                .aria_label("Notification list")
                                .max_h(room.min(rems(30.).to_pixels(window.rem_size())))
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                .child(body),
                        )
                        .child(Scrollbar::new(
                            "notifications-scrollbar",
                            self.scroll.clone(),
                        )),
                )
        });

        let this = cx.weak_entity();
        Popover::new("notifications-popover-anchor", trigger)
            .placement(PopoverPlacement::BelowEnd)
            .when_some(content, |p, content| p.content(content))
            .on_dismiss(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.set_open(false, cx));
            })
            .into_any_element()
    }
}
