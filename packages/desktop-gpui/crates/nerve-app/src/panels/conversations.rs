//! The selected project's conversations, grouped by what needs attention and
//! then by recency.

use std::rc::Rc;

use chrono::{DateTime, Local, NaiveDate};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    uniform_list,
};
use nerve_client::contracts::{ConversationSummary, ConversationSummaryStatus};
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};

use crate::actions::NewConversation;
use crate::shell::dock::DockSide;
use crate::shell::panel::{Panel, panel_header};
use crate::store::Store;

pub struct ConversationsPanel {
    store: Entity<Store>,
    filter: Entity<TextArea>,
    _subscriptions: Vec<Subscription>,
}

impl ConversationsPanel {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("Filter")
                .submit_on_enter(true)
        });
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.subscribe(&filter, |_, _, _: &TextAreaEvent, cx| cx.notify()),
        ];
        Self {
            store,
            filter,
            _subscriptions: subscriptions,
        }
    }

    fn conversations<'a>(&self, cx: &'a App) -> &'a [ConversationSummary] {
        let store = self.store.read(cx);
        store
            .selected_project
            .as_deref()
            .and_then(|id| store.conversations.get(id))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    NeedsYou,
    Pinned,
    Running,
    Today,
    Yesterday,
    Week,
    Older,
}

impl Group {
    fn label(self) -> &'static str {
        match self {
            Group::NeedsYou => "Needs you",
            Group::Pinned => "Pinned",
            Group::Running => "Running",
            Group::Today => "Today",
            Group::Yesterday => "Yesterday",
            Group::Week => "Previous 7 days",
            Group::Older => "Older",
        }
    }

    fn of(c: &ConversationSummary, today: NaiveDate) -> Group {
        if c.pending_input.is_some() || c.status == ConversationSummaryStatus::Failed {
            return Group::NeedsYou;
        }
        if c.pinned_at.is_some() {
            return Group::Pinned;
        }
        if matches!(
            c.status,
            ConversationSummaryStatus::Running | ConversationSummaryStatus::Waiting
        ) {
            return Group::Running;
        }
        let Some(date) = local_date(&c.updated_at) else {
            return Group::Older;
        };
        match (today - date).num_days() {
            d if d <= 0 => Group::Today,
            1 => Group::Yesterday,
            d if d < 7 => Group::Week,
            _ => Group::Older,
        }
    }
}

/// One line of the virtualised list: a group header or a conversation.
#[derive(Clone)]
enum Row {
    Header(Group, usize),
    Conversation(Rc<ConversationSummary>, bool),
}

impl Panel for ConversationsPanel {
    const ID: &'static str = "conversations";
    const ICON: IconName = IconName::MessagesSquare;
    const DEFAULT_SIDE: DockSide = DockSide::Left;

    fn title(&self, _cx: &App) -> SharedString {
        "Conversations".into()
    }

    fn count(&self, cx: &App) -> Option<SharedString> {
        Some(self.conversations(cx).len().to_string().into())
    }

    fn badge(&self, cx: &App) -> bool {
        self.conversations(cx)
            .iter()
            .any(|c| c.pending_input.is_some())
    }
}

impl Render for ConversationsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let today = Local::now().date_naive();
        let needle = self.filter.read(cx).text().trim().to_lowercase();
        let active = self.store.read(cx).active.clone();

        let mut grouped: Vec<(Group, &ConversationSummary)> = self
            .conversations(cx)
            .iter()
            .filter(|c| needle.is_empty() || c.title.to_lowercase().contains(&needle))
            .map(|c| (Group::of(c, today), c))
            .collect();
        grouped.sort_by_key(|(g, _)| *g);
        let mut rows = Vec::with_capacity(grouped.len() + 7);
        for (ix, (group, conv)) in grouped.iter().enumerate() {
            if ix == 0 || grouped[ix - 1].0 != *group {
                let n = grouped.iter().filter(|(g, _)| g == group).count();
                rows.push(Row::Header(*group, n));
            }
            let selected = active.as_deref() == Some(conv.id.as_str());
            rows.push(Row::Conversation(Rc::new((*conv).clone()), selected));
        }
        let rows = Rc::new(rows);
        let count = self.count(cx);
        let store = self.store.clone();
        let empty = rows.is_empty();

        v_flex()
            .size_full()
            .child(panel_header(
                "Conversations",
                count,
                [
                    IconButton::new("new-conversation", IconName::Plus, "New conversation")
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(NewConversation), cx)
                        })
                        .into_any_element(),
                ],
            ))
            .child(
                div()
                    .mx_2()
                    .mt_1()
                    .mb_1()
                    .px_2()
                    .py_0p5()
                    .rounded(nerve_ui::style::radius::MD)
                    .border_1()
                    .border_color(c.border.variant)
                    .bg(c.surface.well_chrome)
                    .text_role(TextRole::Ui)
                    .text_color(c.text.default)
                    .child(self.filter.clone()),
            )
            .child(if empty {
                div()
                    .p_4()
                    .child(
                        Label::new(if needle.is_empty() {
                            "No conversations yet"
                        } else {
                            "No matches"
                        })
                        .color(TextColor::Muted),
                    )
                    .into_any_element()
            } else {
                uniform_list(
                    "conversation-rows",
                    rows.len(),
                    move |range, _window, _cx| {
                        range
                            .map(|ix| render_row(&rows[ix], &store))
                            .collect::<Vec<AnyElement>>()
                    },
                )
                .id("conversation-list")
                .role(Role::List)
                .aria_label("Conversations")
                .flex_1()
                .px_1()
                .pb_2()
                .into_any_element()
            })
    }
}

fn render_row(row: &Row, store: &Entity<Store>) -> AnyElement {
    match row {
        Row::Header(group, n) => div()
            .h(nerve_ui::style::ROW_HEIGHT)
            .flex()
            .items_end()
            .child(GroupLabel::new(group.label()).count(*n))
            .into_any_element(),
        Row::Conversation(conv, selected) => {
            let id = conv.id.clone();
            let store = store.clone();
            let (glyph, meta) = glyph_and_meta(conv);
            ListItem::new(
                SharedString::from(format!("conv-{}", conv.id)),
                conv.title.clone(),
            )
            .selected(*selected)
            .start(glyph)
            .end(meta)
            .on_click(move |_, _, cx| {
                store.update(cx, |s, cx| s.open_conversation(id.clone(), cx));
            })
            .into_any_element()
        }
    }
}

/// The activity glyph and the trailing meta (time, or what is needed).
fn glyph_and_meta(conv: &ConversationSummary) -> (AnyElement, AnyElement) {
    let time = || {
        Label::new(relative_time(&conv.updated_at))
            .role(TextRole::Caption)
            .color(TextColor::Muted)
            .into_any_element()
    };
    if let Some(pending) = &conv.pending_input {
        let what = format!("{:?}", pending.kind);
        return (
            Icon::new(IconName::Bell)
                .size(IconSize::XSmall)
                .color(Tone::Warning)
                .into_any_element(),
            Label::new(what)
                .role(TextRole::Caption)
                .color(Tone::Warning)
                .into_any_element(),
        );
    }
    let glyph = match conv.status {
        ConversationSummaryStatus::Running | ConversationSummaryStatus::Waiting => Spinner::new()
            .size(IconSize::XSmall)
            .color(Tone::Info)
            .into_any_element(),
        ConversationSummaryStatus::Failed => Icon::new(IconName::TriangleAlert)
            .size(IconSize::XSmall)
            .color(Tone::Destructive)
            .into_any_element(),
        ConversationSummaryStatus::Interrupted => Icon::new(IconName::CircleDot)
            .size(IconSize::XSmall)
            .color(TextColor::Muted)
            .into_any_element(),
        ConversationSummaryStatus::Idle => StatusDot::new(if conv.completed_at.is_some() {
            Tone::Success
        } else {
            Tone::Neutral
        })
        .into_any_element(),
    };
    (glyph, time())
}

fn local_date(timestamp: &str) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(timestamp)
        .ok()
        .map(|t| t.with_timezone(&Local).date_naive())
}

/// "now", "5m", "3h", "2d", then "Nov 20".
pub fn relative_time(timestamp: &str) -> String {
    let Ok(time) = DateTime::parse_from_rfc3339(timestamp) else {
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
