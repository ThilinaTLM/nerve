//! Details of the active conversation, and its tool calls ("Activity").

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, uniform_list,
};
use nerve_client::contracts::{ConversationSummary, ConversationSummaryStatus};
use nerve_ui::prelude::*;

use crate::panels::conversations::relative_time;
use crate::shell::dock::DockSide;
use crate::shell::panel::{Panel, panel_header};
use crate::store::Store;
use crate::transcript::{Item, ToolStatus};

pub struct DetailsPanel {
    store: Entity<Store>,
}

impl DetailsPanel {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        Self { store }
    }

    fn summary(&self, cx: &App) -> Option<ConversationSummary> {
        let store = self.store.read(cx);
        store
            .active
            .as_deref()
            .and_then(|id| store.summary(id))
            .cloned()
    }
}

impl Panel for DetailsPanel {
    const ID: &'static str = "details";
    const ICON: IconName = IconName::FileText;
    const DEFAULT_SIDE: DockSide = DockSide::Right;

    fn title(&self, _cx: &App) -> SharedString {
        "Details".into()
    }
}

impl Render for DetailsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.summary(cx) {
            None => empty("Open a conversation to see its details").into_any_element(),
            Some(c) => {
                let store = self.store.read(cx);
                let project = store.project(&c.project_id);
                let (status, tone) = status_label(&c);
                let mut rows: Vec<(&str, AnyElement)> = vec![
                    ("Status", Badge::new(status).tone(tone).into_any_element()),
                    ("Title", value(c.title.clone())),
                ];
                if let Some(model) = &c.model {
                    rows.push((
                        "Model",
                        value(format!("{} · {}", model.model_id, model.provider)),
                    ));
                }
                if let Some(profile) = &c.agent_profile {
                    rows.push(("Agent", value(profile.clone())));
                }
                if let Some(project) = project {
                    rows.push(("Project", value(project.name.clone())));
                    rows.push(("Directory", mono(project.directory.clone())));
                }
                if c.child_count > 0 {
                    rows.push(("Sub-agents", value(c.child_count.to_string())));
                }
                rows.push(("Created", value(relative_time(&c.created_at))));
                rows.push(("Updated", value(relative_time(&c.updated_at))));
                rows.push(("Id", mono(c.id.clone())));
                v_flex()
                    .px_3()
                    .py_1()
                    .gap_1p5()
                    .children(rows.into_iter().map(|(k, v)| {
                        h_flex()
                            .items_start()
                            .gap_2()
                            .child(
                                div()
                                    .w(gpui::rems(5.5))
                                    .flex_none()
                                    .child(Label::new(k).color(TextColor::Muted)),
                            )
                            .child(v_flex().flex_1().min_w_0().items_start().child(v))
                    }))
                    .into_any_element()
            }
        };
        v_flex()
            .size_full()
            .child(panel_header("Details", None, []))
            .child(body)
    }
}

fn value(text: impl Into<SharedString>) -> AnyElement {
    Label::new(text).into_any_element()
}

fn mono(text: impl Into<SharedString>) -> AnyElement {
    Label::new(text)
        .role(TextRole::Code)
        .color(TextColor::Muted)
        .into_any_element()
}

fn empty(text: &'static str) -> impl IntoElement {
    div().p_3().child(Label::new(text).color(TextColor::Muted))
}

fn status_label(c: &ConversationSummary) -> (&'static str, Tone) {
    if c.pending_input.is_some() {
        return ("Needs you", Tone::Warning);
    }
    match c.status {
        ConversationSummaryStatus::Running => ("Running", Tone::Info),
        ConversationSummaryStatus::Waiting => ("Waiting", Tone::Info),
        ConversationSummaryStatus::Failed => ("Failed", Tone::Destructive),
        ConversationSummaryStatus::Interrupted => ("Interrupted", Tone::Neutral),
        ConversationSummaryStatus::Idle if c.completed_at.is_some() => ("Done", Tone::Success),
        ConversationSummaryStatus::Idle => ("Idle", Tone::Neutral),
    }
}

/// The active conversation's tool calls, newest last.
pub struct ActivityPanel {
    store: Entity<Store>,
    _observe: Option<gpui::Subscription>,
    observed: Option<String>,
}

impl ActivityPanel {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |this, _, cx| this.follow_active(cx))
            .detach();
        let mut panel = Self {
            store,
            _observe: None,
            observed: None,
        };
        panel.follow_active(cx);
        panel
    }

    /// Re-renders when the active thread changes, not only the store.
    fn follow_active(&mut self, cx: &mut Context<Self>) {
        let store = self.store.read(cx);
        let active = store.active.clone();
        if active != self.observed {
            self.observed = active;
            self._observe = store
                .active_thread(cx)
                .map(|thread| cx.observe(&thread, |_, _, cx| cx.notify()));
        }
        cx.notify();
    }

    fn tools(&self, cx: &App) -> Vec<(String, String, ToolStatus)> {
        let Some(thread) = self.store.read(cx).active_thread(cx) else {
            return Vec::new();
        };
        thread
            .read(cx)
            .transcript
            .items()
            .into_iter()
            .filter_map(|item| match item {
                Item::Tool {
                    name,
                    summary,
                    status,
                } => Some((name, summary, status)),
                _ => None,
            })
            .collect()
    }
}

impl Panel for ActivityPanel {
    const ID: &'static str = "activity";
    const ICON: IconName = IconName::ListChecks;
    const DEFAULT_SIDE: DockSide = DockSide::Right;

    fn title(&self, _cx: &App) -> SharedString {
        "Activity".into()
    }

    fn badge(&self, cx: &App) -> bool {
        self.tools(cx)
            .iter()
            .any(|(_, _, s)| matches!(s, ToolStatus::AwaitingApproval | ToolStatus::AwaitingInput))
    }
}

impl Render for ActivityPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tools = Rc::new(self.tools(cx));
        let count = (!tools.is_empty()).then(|| SharedString::from(tools.len().to_string()));
        v_flex()
            .size_full()
            .child(panel_header("Activity", count, []))
            .child(if tools.is_empty() {
                empty("No tool calls yet").into_any_element()
            } else {
                uniform_list("activity-rows", tools.len(), move |range, _, _| {
                    range
                        .map(|ix| {
                            let (name, summary, status) = &tools[ix];
                            ListItem::new(
                                SharedString::from(format!("tool-{ix}")),
                                format!("{name}  {summary}"),
                            )
                            .start(tool_glyph(*status))
                            .into_any_element()
                        })
                        .collect::<Vec<_>>()
                })
                .id("activity-list")
                .role(Role::List)
                .aria_label("Tool calls")
                .flex_1()
                .px_1()
                .into_any_element()
            })
    }
}

pub fn tool_glyph(status: ToolStatus) -> AnyElement {
    let icon = |name, color: TextColor| {
        Icon::new(name)
            .size(IconSize::Small)
            .color(color)
            .into_any_element()
    };
    match status {
        ToolStatus::Drafting | ToolStatus::Pending | ToolStatus::Running => {
            Spinner::new().color(Tone::Info).into_any_element()
        }
        ToolStatus::AwaitingApproval => icon(IconName::Shield, Tone::Warning.into()),
        ToolStatus::AwaitingInput => icon(IconName::Bell, Tone::Warning.into()),
        ToolStatus::Completed => icon(IconName::Check, Tone::Success.into()),
        ToolStatus::Failed => icon(IconName::X, Tone::Destructive.into()),
        ToolStatus::Denied | ToolStatus::Cancelled => icon(IconName::X, TextColor::Muted),
    }
}
