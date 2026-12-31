//! The phone's list of projects, with a search that also finds
//! conversations.

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement, Render, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div,
};
use nerve_ui::components::{Badge, SearchField};
use nerve_ui::prelude::*;

use super::{
    CardKind, LOGO, NEW_BUTTON, card, chevron, list, nav_card, nav_card_of, section, waits,
};
use crate::activity::Indicator;
use crate::conversation_item::ConversationItem;
use crate::conversation_list::{last_prompt_at, plain_title, relative_time};
use crate::hub::Hub;
use crate::project_index::ConversationsChanged;
use crate::projects::place_label;
use crate::shell::workspace::Workspace;
use crate::shell::workspace::phone::Page;
use crate::views::launchpad::ProjectAvatar;

/// How many conversations a search lists.
const MATCHES: usize = 30;

pub struct Projects {
    hub: Entity<Hub>,
    workspace: WeakEntity<Workspace>,
    search: Entity<TextArea>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl Projects {
    pub fn new(hub: Entity<Hub>, workspace: WeakEntity<Workspace>, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("Search projects and conversations")
                .single_line(true)
        });
        let index = hub.read(cx).index.clone();
        let subscriptions = vec![
            cx.observe(&index, |_, _, cx| cx.notify()),
            cx.subscribe(&index, |_, _, _: &ConversationsChanged, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event: &TextAreaEvent, cx| {
                if matches!(event, TextAreaEvent::Changed) {
                    cx.notify();
                }
            }),
        ];
        Self {
            hub,
            workspace,
            search,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    fn conversations(&self, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let hub = self.hub.read(cx);
        let mut found: Vec<_> = hub
            .index
            .read(cx)
            .all_conversations(cx)
            .filter(|c| {
                c.parent_conversation_id.is_none()
                    && plain_title(&c.title).to_lowercase().contains(query)
            })
            .cloned()
            .collect();
        found.sort_by(|a, b| last_prompt_at(b).cmp(last_prompt_at(a)));
        found.truncate(MATCHES);
        let found: Vec<_> = found
            .into_iter()
            .map(|c| {
                let project = hub.project(&c.project_id, cx).map(|p| p.name.clone());
                (hub.indicator(&c, cx), project.unwrap_or_default(), c)
            })
            .collect();
        found
            .into_iter()
            .map(|(indicator, project, conv)| {
                let id = conv.id.clone();
                let logo = ProjectAvatar::new(conv.project_id.clone(), project.clone(), LOGO);
                card(
                    format!("found-{id}"),
                    plain_title(&conv.title).into(),
                    CardKind::Plain,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hub
                        .update(cx, |hub, cx| hub.open_conversation(id.clone(), cx))
                }))
                .child(
                    ConversationItem::new(Rc::new(conv), indicator)
                        .avatar(logo)
                        .tags([Label::new(project)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted)
                            .truncate()
                            .into_any_element()]),
                )
                .into_any_element()
            })
            .collect()
    }
}

impl Render for Projects {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let query = self.search.read(cx).text().trim().to_lowercase();
        let items: Vec<_> = {
            let index = self.hub.read(cx).index.read(cx);
            index
                .items(cx)
                .into_iter()
                .filter(|item| {
                    query.is_empty()
                        || item.label.to_lowercase().contains(&query)
                        || item.key.to_lowercase().contains(&query)
                })
                .map(|item| {
                    let conversations = index.conversations(&item.project.id, cx);
                    let waiting = conversations.iter().filter(|c| waits(c)).count();
                    let running = conversations
                        .iter()
                        .filter(|c| Indicator::of(c) == Indicator::Running)
                        .count();
                    let last = conversations.iter().map(last_prompt_at).max();
                    let last = last.map(relative_time).unwrap_or_default();
                    let place = place_label(&item.project.directory, index.home());
                    (item, waiting, running, last, place)
                })
                .collect()
        };
        let mut rows = vec![
            div()
                .pt_3()
                .child(SearchField::new(&self.search))
                .into_any_element(),
        ];
        if !items.is_empty() {
            rows.push(section("Projects", None));
        }
        for (item, waiting, running, last, place) in items {
            let id = item.project.id.clone();
            let card = nav_card_of(
                CardKind::waiting(waiting > 0),
                format!("project-{id}"),
                ProjectAvatar::new(id.clone(), item.label.clone(), LOGO).into_any_element(),
                item.label.into(),
                Some(place.into()),
                cx,
            );
            let state = match (waiting, running) {
                (0, 0) => Label::new(last)
                    .role(TextRole::Caption)
                    .color(TextColor::Muted)
                    .into_any_element(),
                (0, running) => Badge::new(format!("{running} working"))
                    .tone(Tone::Info)
                    .into_any_element(),
                (waiting, _) => Badge::new(waiting.to_string())
                    .icon(IconName::Bell)
                    .tone(Tone::Warning)
                    .into_any_element(),
            };
            rows.push(
                card.child(div().flex_none().child(state))
                    .child(chevron())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let page = Page::Project(id.clone());
                        let _ = this
                            .workspace
                            .update(cx, |w, cx| w.phone_open(page, window, cx));
                    }))
                    .into_any_element(),
            );
        }
        if query.is_empty() {
            rows.push(
                nav_card(
                    "phone-open-folder",
                    Icon::new(IconName::Plus)
                        .color(TextColor::Muted)
                        .into_any_element(),
                    "Open folder".into(),
                    None,
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    let _ = this
                        .workspace
                        .update(cx, |w, cx| w.prompt_open_folder(window, cx));
                }))
                .into_any_element(),
            );
        } else {
            let found = self.conversations(&query, cx);
            if !found.is_empty() {
                rows.push(section("Conversations", None));
                rows.extend(found);
            }
        }
        list("phone-project-list", &self.scroll, rows, NEW_BUTTON)
    }
}
