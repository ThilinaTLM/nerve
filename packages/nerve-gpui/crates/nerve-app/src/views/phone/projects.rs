//! The phone's list of projects, with a search that also finds
//! conversations.

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div, px,
};
use nerve_ui::components::SearchField;
use nerve_ui::prelude::*;

use super::{nav_row, row, section, waits};
use crate::conversation_item::ConversationItem;
use crate::conversation_list::{last_prompt_at, plain_title};
use crate::hub::Hub;
use crate::project_index::ConversationsChanged;
use crate::shell::workspace::Workspace;
use crate::shell::workspace::phone::Page;

/// How many conversations a search lists.
const MATCHES: usize = 30;

pub struct Projects {
    hub: Entity<Hub>,
    workspace: WeakEntity<Workspace>,
    search: Entity<TextArea>,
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
                row(format!("found-{id}"), plain_title(&conv.title).into(), cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.hub
                            .update(cx, |hub, cx| hub.open_conversation(id.clone(), cx))
                    }))
                    .child(
                        ConversationItem::new(Rc::new(conv), indicator)
                            .tags([div().child(project).into_any_element()]),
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
                    let place = crate::projects::short_label(&item.project.directory, index.home());
                    (item, waiting, place)
                })
                .collect()
        };
        let tile = cx.theme().colors.element.background;
        let mut rows = vec![
            div()
                .px_4()
                .pt_3()
                .child(SearchField::new(&self.search))
                .into_any_element(),
            section("Projects", None),
        ];
        for (item, waiting, place) in items {
            let id = item.project.id.clone();
            let initial: String = item
                .label
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().collect())
                .unwrap_or_else(|| "?".into());
            let detail = match waiting {
                0 => place,
                1 => "1 needs you".into(),
                n => format!("{n} need you"),
            };
            rows.push(
                nav_row(
                    format!("project-{id}"),
                    div()
                        .flex_none()
                        .size(px(36.))
                        .rounded(px(9.))
                        .bg(tile)
                        .h_flex()
                        .justify_center()
                        .child(initial)
                        .into_any_element(),
                    item.label.into(),
                    Some(detail.into()),
                    cx,
                )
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
            rows.push(section("Add", None));
            rows.push(
                nav_row(
                    "phone-open-folder",
                    Icon::new(IconName::FolderOpen)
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
        div()
            .id("phone-project-list")
            .size_full()
            .overflow_y_scroll()
            .pb(px(84.))
            .children(rows)
    }
}
