//! Projects and their conversations.

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use nerve_client::contracts::{ConversationSummary, ConversationSummaryStatus};
use nerve_ui::components::{GroupLabel, IconAction, ListRow, StatusDot};
use nerve_ui::style::radius;
use nerve_ui::{ActiveTheme, Icon, IconName, Spinner, StyledExt, TextRole, Tone};

use crate::store::{Connection, Store};

/// Conversations shown per project before "Show more".
const PAGE: usize = 30;

pub struct Sidebar {
    store: Entity<Store>,
    collapsed: HashSet<String>,
    shown: HashMap<String, usize>,
}

impl Sidebar {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            collapsed: HashSet::new(),
            shown: HashMap::new(),
        }
    }
}

impl Render for Sidebar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let store = self.store.read(cx);
        let selected_conversation = store.selected_conversation(cx);
        let selected_project = store.selected_project.clone();
        let connection = store.connection.clone();

        let mut rows: Vec<AnyElement> = Vec::new();
        for project in &store.projects {
            let project_id = project.id.clone();
            let collapsed = self.collapsed.contains(&project.id);
            let is_selected = selected_project.as_deref() == Some(project.id.as_str())
                && selected_conversation.is_none();
            let conversations = store
                .conversations
                .get(&project.id)
                .map(Vec::as_slice)
                .unwrap_or_default();

            let toggle_id = project_id.clone();
            let new_id = project_id.clone();
            rows.push(
                div()
                    .id(gpui::ElementId::Name(
                        format!("project-{}", project.id).into(),
                    ))
                    .role(Role::Button)
                    .aria_label(project.name.clone())
                    .aria_expanded(!collapsed)
                    .group("project")
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(28.))
                    .pl(px(6.))
                    .pr(px(4.))
                    .mt(px(6.))
                    .rounded(radius::MD)
                    .cursor_pointer()
                    .text_role(TextRole::Ui)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.foreground)
                    .when(is_selected, |el| el.bg(c.selected))
                    .hover(|s| s.bg(c.hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.collapsed.remove(&toggle_id) {
                            this.collapsed.insert(toggle_id.clone());
                        }
                        cx.notify();
                    }))
                    .child(
                        Icon::new(if collapsed {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        })
                        .size(px(14.))
                        .color(c.muted_foreground),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(project.name.clone()),
                    )
                    .child(
                        IconAction::new(
                            gpui::ElementId::Name(format!("new-{}", project.id).into()),
                            IconName::Plus,
                            format!("New conversation in {}", project.name),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.store
                                    .update(cx, |s, cx| s.select_project(new_id.clone(), cx));
                                window.dispatch_action(Box::new(crate::FocusComposer), cx);
                                cx.stop_propagation();
                            },
                        )),
                    )
                    .into_any_element(),
            );
            if collapsed {
                continue;
            }
            let limit = *self.shown.get(&project.id).unwrap_or(&PAGE);
            for conversation in conversations.iter().take(limit) {
                rows.push(conversation_row(
                    conversation,
                    selected_conversation.as_deref(),
                    &self.store,
                    cx,
                ));
            }
            if conversations.len() > limit {
                let more_id = project_id.clone();
                rows.push(
                    div()
                        .id(gpui::ElementId::Name(format!("more-{}", project.id).into()))
                        .role(Role::Button)
                        .aria_label(format!("Show more conversations in {}", project.name))
                        .h(px(24.))
                        .pl(px(30.))
                        .flex()
                        .items_center()
                        .text_role(TextRole::Caption)
                        .text_color(c.muted_foreground)
                        .cursor_pointer()
                        .hover(|s| s.text_color(c.foreground))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            *this.shown.entry(more_id.clone()).or_insert(PAGE) += PAGE;
                            cx.notify();
                        }))
                        .child(format!("Show more ({})", conversations.len() - limit))
                        .into_any_element(),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(c.panel)
            .border_r_1()
            .border_color(c.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(40.))
                    .px_3()
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .child(
                        div()
                            .text_role(TextRole::Title)
                            .font_weight(FontWeight::MEDIUM)
                            .child("Nerve"),
                    )
                    .child(connection_indicator(&connection, cx)),
            )
            .child(
                div()
                    .pl_1()
                    .child(GroupLabel::new("Projects").count(store.projects.len())),
            )
            .child(
                div()
                    .id("sidebar-scroll")
                    .role(Role::List)
                    .aria_label("Projects")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_2()
                    .pb_3()
                    .children(rows),
            )
    }
}

fn conversation_row(
    conversation: &ConversationSummary,
    selected: Option<&str>,
    store: &Entity<Store>,
    cx: &App,
) -> AnyElement {
    let c = &cx.theme().colors;
    let id = conversation.id.clone();
    let store = store.clone();
    let leading: AnyElement = match conversation.status {
        ConversationSummaryStatus::Running => Spinner::new()
            .size(px(12.))
            .color(c.primary)
            .into_any_element(),
        ConversationSummaryStatus::Waiting => StatusDot::new(Tone::Warning).into_any_element(),
        ConversationSummaryStatus::Failed => StatusDot::new(Tone::Destructive).into_any_element(),
        _ if conversation.pinned_at.is_some() => StatusDot::new(Tone::Brand).into_any_element(),
        _ => StatusDot::new(Tone::Neutral).into_any_element(),
    };
    ListRow::new(
        gpui::ElementId::Name(format!("conv-{}", conversation.id).into()),
        conversation.title.clone(),
    )
    .indent(1)
    .leading(leading)
    .selected(selected == Some(conversation.id.as_str()))
    .trailing(
        div()
            .flex_none()
            .text_role(TextRole::Caption)
            .text_color(c.muted_foreground)
            .child(relative_time(&conversation.updated_at)),
    )
    .on_click(move |_, _, cx| store.update(cx, |s, cx| s.open_conversation(id.clone(), cx)))
    .into_any_element()
}

fn connection_indicator(connection: &Connection, cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    let (tone, label) = match connection {
        Connection::Connected => (Tone::Success, "Connected"),
        Connection::Connecting => (Tone::Warning, "Connecting"),
        Connection::Disconnected(_) => (Tone::Destructive, "Offline"),
    };
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .text_role(TextRole::Caption)
        .text_color(c.muted_foreground)
        .child(StatusDot::new(tone))
        .child(label)
        .into_any_element()
}

/// "now", "5m", "3h", "2d", or a short date.
pub fn relative_time(timestamp: &str) -> String {
    let Ok(time) = chrono::DateTime::parse_from_rfc3339(timestamp) else {
        return String::new();
    };
    let elapsed = chrono::Utc::now().signed_duration_since(time);
    match elapsed.num_seconds() {
        s if s < 60 => "now".into(),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86_400 => format!("{}h", s / 3600),
        s if s < 7 * 86_400 => format!("{}d", s / 86_400),
        _ => time.format("%b %-d").to_string(),
    }
}
