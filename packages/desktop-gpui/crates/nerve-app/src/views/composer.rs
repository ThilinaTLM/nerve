//! The prompt composer: a growing text area with send and stop.

use gpui::prelude::*;
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, prelude::FluentBuilder, px,
};
use nerve_ui::components::{Button, ButtonSize, ButtonVariant};
use nerve_ui::style::radius;
use nerve_ui::text_area::{TextArea, TextAreaEvent};
use nerve_ui::{ActiveTheme, IconName, StyledExt, TextRole};

use crate::store::{Connection, Store};
use crate::views::thread_view::COLUMN_WIDTH;

pub struct Composer {
    store: Entity<Store>,
    input: Entity<TextArea>,
    _subscriptions: Vec<Subscription>,
}

impl Composer {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("Ask anything, or describe a task")
                .submit_on_enter(true)
        });
        let subscriptions = vec![
            cx.subscribe(&input, |this, _, event, cx| match event {
                TextAreaEvent::Submit => this.send(cx),
                TextAreaEvent::Changed => cx.notify(),
            }),
            cx.observe(&store, |_, _, cx| cx.notify()),
        ];
        Self {
            store,
            input,
            _subscriptions: subscriptions,
        }
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text().to_string();
        let sent = self.store.update(cx, |store, cx| store.submit(text, cx));
        if sent {
            self.input.update(cx, |input, cx| input.clear(cx));
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| store.stop(cx));
    }
}

impl Focusable for Composer {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let store = self.store.read(cx);
        let busy = store.is_busy(cx);
        let connected = store.connection == Connection::Connected;
        let has_thread = store.thread.is_some();
        let target = match (
            &store.thread,
            store
                .selected_project
                .as_deref()
                .and_then(|id| store.project(id)),
        ) {
            (Some(_), _) => None,
            (None, Some(project)) => Some(format!("New conversation in {}", project.name)),
            (None, None) => Some("Select a project to start".to_string()),
        };
        let can_send = connected
            && !store.sending
            && !self.input.read(cx).is_empty()
            && store.selected_project.is_some();
        let error = store.error.clone();
        let focused = self.input.focus_handle(cx).is_focused(window);

        div()
            .w_full()
            .flex()
            .justify_center()
            .px_6()
            .pb_4()
            .pt_2()
            .child(
                div()
                    .w_full()
                    .max_w(px(COLUMN_WIDTH))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .when_some(error, |el, error| {
                        el.child(
                            div()
                                .px_1()
                                .text_role(TextRole::Caption)
                                .text_color(c.destructive.base)
                                .child(error),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded(radius::XL)
                            .border_1()
                            .border_color(if focused { c.focus } else { c.border })
                            .bg(c.card)
                            .shadow_sm()
                            .child(
                                div()
                                    .id("composer-scroll")
                                    .px_3()
                                    .pt_3()
                                    .pb_1()
                                    .max_h(px(260.))
                                    .overflow_y_scroll()
                                    .text_role(TextRole::Body)
                                    .text_color(c.foreground)
                                    .child(self.input.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_2()
                                    .pb_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .px_1()
                                            .text_role(TextRole::Caption)
                                            .text_color(c.muted_foreground)
                                            .children(target),
                                    )
                                    .when(busy && has_thread, |el| {
                                        el.child(
                                            Button::icon("composer-stop", IconName::Square, "Stop")
                                                .size(ButtonSize::IconSm)
                                                .variant(ButtonVariant::Outline)
                                                .on_click(
                                                    cx.listener(|this, _, _, cx| this.stop(cx)),
                                                ),
                                        )
                                    })
                                    .child(
                                        Button::icon("composer-send", IconName::ArrowUp, "Send")
                                            .size(ButtonSize::IconSm)
                                            .variant(ButtonVariant::Primary)
                                            .disabled(!can_send)
                                            .on_click(cx.listener(|this, _, _, cx| this.send(cx))),
                                    ),
                            ),
                    ),
            )
    }
}
