//! The phone's first page: what waits for the user, what runs, and recent
//! conversations, of every project.

use std::rc::Rc;

use chrono::Local;
use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement, Pixels, Point, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window,
};
use nerve_client::contracts::ConversationSummary;
use nerve_ui::prelude::*;

use super::{CardKind, LOGO, NEW_BUTTON, card, chevron, list, nav_card, section, waits};
use crate::activity::Indicator;
use crate::conversation_item::ConversationItem;
use crate::conversation_list::{SectionKey, date_section, last_prompt_at, plain_title};
use crate::hub::Hub;
use crate::project_index::ConversationsChanged;
use crate::shell::workspace::Workspace;
use crate::shell::workspace::phone::PhoneMenu;
use crate::views::launchpad::ProjectAvatar;

/// How many recent conversations are listed; the rest is in Projects.
const RECENT: usize = 30;

pub struct Inbox {
    hub: Entity<Hub>,
    workspace: WeakEntity<Workspace>,
    waiting: Vec<Entry>,
    running: Vec<Entry>,
    /// By day.
    recent: Vec<(SectionKey, Vec<Entry>)>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

struct Entry {
    conversation: Rc<ConversationSummary>,
    indicator: Indicator,
    project: SharedString,
}

impl Inbox {
    pub fn new(hub: Entity<Hub>, workspace: WeakEntity<Workspace>, cx: &mut Context<Self>) -> Self {
        let index = hub.read(cx).index.clone();
        let launches = hub.read(cx).launches.clone();
        let subscriptions = vec![
            cx.observe(&index, |this, _, cx| this.rebuild(cx)),
            cx.subscribe(&index, |this, _, _: &ConversationsChanged, cx| {
                this.rebuild(cx)
            }),
            cx.observe(&launches, |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            hub,
            workspace,
            waiting: Vec::new(),
            running: Vec::new(),
            scroll: ScrollHandle::new(),
            recent: Vec::new(),
            _subscriptions: subscriptions,
        };
        this.rebuild(cx);
        this
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.read(cx);
        let mut all: Vec<&ConversationSummary> = hub
            .index
            .read(cx)
            .all_conversations(cx)
            .filter(|c| c.parent_conversation_id.is_none())
            .collect();
        all.sort_by(|a, b| last_prompt_at(b).cmp(last_prompt_at(a)));
        let entry = |c: &ConversationSummary| Entry {
            conversation: Rc::new(c.clone()),
            indicator: hub.indicator(c, cx),
            project: hub
                .project(&c.project_id, cx)
                .map(|p| p.name.clone())
                .unwrap_or_default()
                .into(),
        };
        let (waiting, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|c| waits(c));
        let (running, others): (Vec<_>, Vec<_>) = others.into_iter().partition(|c| {
            matches!(
                Indicator::of(c),
                Indicator::Running | Indicator::AwaitingAsync
            )
        });
        let waiting = waiting.into_iter().map(entry).collect();
        let running = running.into_iter().map(entry).collect();
        let recent = others
            .into_iter()
            .filter(|c| c.completed_at.is_none())
            .take(RECENT);
        let today = Local::now().date_naive();
        let mut days: Vec<(SectionKey, Vec<Entry>)> = Vec::new();
        for conversation in recent {
            let day = date_section(conversation, today);
            match days.last_mut() {
                Some((last, entries)) if *last == day => entries.push(entry(conversation)),
                _ => days.push((day, vec![entry(conversation)])),
            }
        }
        self.waiting = waiting;
        self.running = running;
        self.recent = days;
        cx.notify();
    }

    fn conversation(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let conv = &entry.conversation;
        let (open, menu) = (conv.id.clone(), conv.id.clone());
        card(
            format!("inbox-{}", conv.id),
            plain_title(&conv.title).into(),
            CardKind::waiting(waits(conv)),
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.hub
                .update(cx, |hub, cx| hub.open_conversation(open.clone(), cx))
        }))
        .on_menu_gesture(cx.listener(move |this, at: &Point<Pixels>, window, cx| {
            let menu = PhoneMenu::Conversation(menu.clone());
            let _ = this
                .workspace
                .update(cx, |w, cx| w.phone_menu(menu, *at, window, cx));
        }))
        .child(
            ConversationItem::new(conv.clone(), entry.indicator)
                .avatar(ProjectAvatar::new(
                    conv.project_id.clone(),
                    entry.project.to_string(),
                    LOGO,
                ))
                .tags([Label::new(entry.project.clone())
                    .role(TextRole::Caption)
                    .color(TextColor::Muted)
                    .truncate()
                    .into_any_element()]),
        )
        .into_any_element()
    }
}

impl Render for Inbox {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let launches: Vec<_> = {
            let hub = self.hub.read(cx);
            hub.launches
                .read(cx)
                .launches()
                .iter()
                .filter(|l| l.status.is_active())
                .map(|l| {
                    let project = l.project_id.as_deref().and_then(|id| hub.project(id, cx));
                    let title = l
                        .display_name
                        .clone()
                        .or(l.name.clone())
                        .unwrap_or_else(|| l.command.clone());
                    let detail = match project {
                        Some(p) => format!("{} \u{b7} {}", p.name, l.status.label()),
                        None => l.status.label().to_string(),
                    };
                    (l.id.clone(), l.project_id.clone(), title, detail)
                })
                .collect()
        };
        let mut rows = Vec::new();
        if self.waiting.is_empty() {
            rows.push(
                h_flex()
                    .pt_4()
                    .gap_2()
                    .child(
                        Icon::new(IconName::CircleCheck)
                            .size(IconSize::Small)
                            .color(TextColor::Status(Tone::Success)),
                    )
                    .child(
                        Label::new("Nothing needs you")
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    )
                    .into_any_element(),
            );
        } else {
            rows.push(section("Needs you", Some(self.waiting.len())));
            rows.extend(self.waiting.iter().map(|e| self.conversation(e, cx)));
        }
        let running = self.running.len() + launches.len();
        if running > 0 {
            rows.push(section("Running", Some(running)));
            rows.extend(self.running.iter().map(|e| self.conversation(e, cx)));
            rows.extend(launches.into_iter().map(|(id, project, title, detail)| {
                nav_card(
                    format!("inbox-launch-{id}"),
                    Icon::new(IconName::Terminal)
                        .size(IconSize::Small)
                        .color(TextColor::Status(Tone::Success))
                        .into_any_element(),
                    title.into(),
                    Some(detail.into()),
                    cx,
                )
                .child(chevron())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hub.update(cx, |hub, cx| {
                        if let Some(project) = &project {
                            hub.select_project(project.clone(), cx);
                        }
                        hub.open_launch_output(&id, cx);
                    })
                }))
                .into_any_element()
            }));
        }
        for (day, entries) in &self.recent {
            rows.push(section(day.label(), None));
            rows.extend(entries.iter().map(|e| self.conversation(e, cx)));
        }
        list("phone-inbox-list", &self.scroll, rows, NEW_BUTTON)
    }
}
