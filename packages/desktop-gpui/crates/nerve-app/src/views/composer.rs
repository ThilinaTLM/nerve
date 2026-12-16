//! The prompt composer: a growing text area with send and stop.

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::prelude::*;
use nerve_ui::style::TRANSCRIPT_MAX_WIDTH;
use nerve_ui::text_area::{TextArea, TextAreaEvent};

use crate::store::{Connection, Store};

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
        let has_thread = store.active.is_some();
        let target = match (
            &store.active,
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

        v_flex()
            .id("composer")
            .w_full()
            .flex_none()
            .items_center()
            .px_6()
            .pt_2()
            .pb_2()
            .border_t_1()
            .border_color(if focused {
                c.border.focused
            } else {
                c.border.default
            })
            .bg(c.surface.editor)
            .child(
                v_flex()
                    .w_full()
                    .max_w(TRANSCRIPT_MAX_WIDTH)
                    .gap_1()
                    .when_some(error, |el, error| {
                        el.child(
                            Label::new(error)
                                .role(TextRole::Caption)
                                .color(Tone::Destructive),
                        )
                    })
                    .child(
                        div()
                            .id("composer-scroll")
                            .min_h(rems(2.75))
                            .max_h(rems(16.))
                            .cursor_text()
                            .on_click(cx.listener(|this, _, window, cx| {
                                window.focus(&this.input.focus_handle(cx), cx)
                            }))
                            .overflow_y_scroll()
                            .text_role(TextRole::Body)
                            .text_color(c.text.default)
                            .child(self.input.clone()),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .child(div().flex_1().min_w_0().children(target.map(|t| {
                                Label::new(t)
                                    .role(TextRole::Caption)
                                    .color(TextColor::Muted)
                                    .truncate()
                            })))
                            .when(busy && has_thread, |el| {
                                el.child(
                                    IconButton::new("composer-stop", IconName::Square, "Stop")
                                        .style(ButtonStyle::SolidDestructive)
                                        .on_click(cx.listener(|this, _, _, cx| this.stop(cx))),
                                )
                            })
                            .child(
                                IconButton::new("composer-send", IconName::ArrowUp, "Send")
                                    .style(ButtonStyle::Solid)
                                    .disabled(!can_send)
                                    .on_click(cx.listener(|this, _, _, cx| this.send(cx))),
                            ),
                    ),
            )
    }
}
