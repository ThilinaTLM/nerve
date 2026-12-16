//! The window's root: sidebar, conversation header, transcript and composer.

use gpui::prelude::*;
use gpui::{
    Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
};
use nerve_client::contracts::ConversationSummaryStatus;
use nerve_ui::components::Badge;
use nerve_ui::style::FONT_SANS;
use nerve_ui::{ActiveTheme, Icon, IconName, StyledExt, TextRole, Tone};

use crate::store::{Connection, Store};
use crate::views::composer::Composer;
use crate::views::sidebar::Sidebar;
use crate::views::thread_view::ThreadView;
use crate::{FocusComposer, NewConversation};

pub struct Workspace {
    store: Entity<Store>,
    sidebar: Entity<Sidebar>,
    composer: Entity<Composer>,
    thread_view: Option<Entity<ThreadView>>,
    pub focus_handle: FocusHandle,
    _observe: Subscription,
}

impl Workspace {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let sidebar = cx.new(|cx| Sidebar::new(store.clone(), cx));
        let composer = cx.new(|cx| Composer::new(store.clone(), cx));
        let observe = cx.observe(&store, |this, store, cx| {
            // One ThreadView per open thread.
            let thread = store.read(cx).thread.clone();
            let current = this
                .thread_view
                .as_ref()
                .map(|v| v.read(cx).thread().clone());
            if thread != current {
                this.thread_view = thread.map(|t| cx.new(|cx| ThreadView::new(t, cx)));
            }
            cx.notify();
        });
        Self {
            store,
            sidebar,
            composer,
            thread_view: None,
            focus_handle: cx.focus_handle(),
            _observe: observe,
        }
    }

    fn header(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let store = self.store.read(cx);
        let conversation = store
            .selected_conversation(cx)
            .and_then(|id| store.summary(&id).cloned());
        let project = store
            .selected_project
            .as_deref()
            .and_then(|id| store.project(id))
            .cloned();
        let title = conversation
            .as_ref()
            .map(|c| c.title.clone())
            .unwrap_or_else(|| "New conversation".into());
        let status = conversation.as_ref().and_then(|c| match c.status {
            ConversationSummaryStatus::Running => Some(Badge::new("Running").tone(Tone::Brand)),
            ConversationSummaryStatus::Waiting => Some(Badge::new("Waiting").tone(Tone::Warning)),
            ConversationSummaryStatus::Failed => Some(Badge::new("Failed").tone(Tone::Destructive)),
            ConversationSummaryStatus::Interrupted => {
                Some(Badge::new("Interrupted").tone(Tone::Neutral))
            }
            ConversationSummaryStatus::Idle => None,
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(40.))
            .px_4()
            .border_b_1()
            .border_color(c.border_subtle)
            .child(Icon::new(IconName::MessageSquare).size(px(14.)))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(TextRole::Ui)
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .children(status)
            .child(div().flex_1())
            .when_some(project, |el, project| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_role(TextRole::Caption)
                        .text_color(c.muted_foreground)
                        .child(Icon::new(IconName::Folder).size(px(12.)))
                        .child(project.directory),
                )
            })
    }

    fn empty_state(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let store = self.store.read(cx);
        let (title, detail) = match &store.connection {
            Connection::Connecting => ("Connecting to Nerve", "Waiting for the daemon".to_string()),
            Connection::Disconnected(reason) => ("Nerve is offline", reason.clone()),
            Connection::Connected => match store
                .selected_project
                .as_deref()
                .and_then(|id| store.project(id))
            {
                Some(project) => (
                    "What should we work on?",
                    format!("A new conversation in {}", project.name),
                ),
                None => (
                    "No project selected",
                    "Pick a project in the sidebar".to_string(),
                ),
            },
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .px_6()
            .child(
                div()
                    .text_role(TextRole::Title)
                    .text_color(c.foreground)
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(560.))
                    .text_role(TextRole::Ui)
                    .text_color(c.muted_foreground)
                    .child(detail),
            )
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let banner = match &self.store.read(cx).connection {
            Connection::Disconnected(reason) if self.thread_view.is_some() => Some(reason.clone()),
            _ => None,
        };
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &NewConversation, window, cx| {
                let project = this.store.read(cx).selected_project.clone();
                if let Some(project) = project {
                    this.store.update(cx, |s, cx| s.select_project(project, cx));
                }
                window.focus(&this.composer.focus_handle(cx), cx);
            }))
            .on_action(cx.listener(|this, _: &FocusComposer, window, cx| {
                window.focus(&this.composer.focus_handle(cx), cx);
            }))
            .size_full()
            .flex()
            .font_family(FONT_SANS)
            .bg(c.background)
            .text_color(c.foreground)
            .text_role(TextRole::Ui)
            .child(
                div()
                    .w(px(280.))
                    .flex_none()
                    .h_full()
                    .child(self.sidebar.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.header(cx))
                    .when_some(banner, |el, reason| {
                        let tone = cx.theme().tone(Tone::Warning);
                        el.child(
                            div()
                                .px_4()
                                .py_1()
                                .bg(tone.subtle)
                                .text_role(TextRole::Caption)
                                .text_color(tone.base)
                                .child(format!("Reconnecting: {reason}")),
                        )
                    })
                    .child(match &self.thread_view {
                        Some(view) => div()
                            .flex_1()
                            .min_h_0()
                            .child(view.clone())
                            .into_any_element(),
                        None => self.empty_state(cx).into_any_element(),
                    })
                    .child(self.composer.clone()),
            )
    }
}
