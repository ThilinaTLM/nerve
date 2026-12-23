//! The floating marker at the top of a conversation while configuration waits
//! for the user's trust (the web's `ReviewMarker.svelte`): "N waiting for
//! your review" and Later. It opens the island's list.

use gpui::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, linear_color_stop,
    linear_gradient, rems,
};
use nerve_ui::motion::Presence;
use nerve_ui::prelude::*;

use crate::attention::island::waiting_label;
use crate::attention::island_model::IslandModel;
use crate::hub::Hub;

pub struct ReviewMarker {
    model: Entity<IslandModel>,
    _subscriptions: Vec<Subscription>,
}

impl ReviewMarker {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let model = hub.read(cx).island.clone();
        let subscriptions = vec![cx.observe(&model, |_, _, cx| cx.notify())];
        Self {
            model,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for ReviewMarker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let model = self.model.read(cx);
        let count = model.trust_count(cx);
        if !model.state().marker_shown(count) {
            return div().into_any_element();
        }
        // A new item plays the entrance again.
        let pulse = model.state().trust_arrivals;
        let c = cx.theme().colors.clone();
        let warning = cx.theme().status(Tone::Warning);
        let label = waiting_label(count);
        let base = c.surface.editor;
        // A fade band under the tab strip keeps it off the transcript's text.
        let band = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(rems(3.5))
            .bg(linear_gradient(
                180.,
                linear_color_stop(base, 0.5),
                linear_color_stop(base.opacity(0.), 1.),
            ));
        let pill =
            h_flex()
                .id("review-marker")
                .role(Role::Status)
                .aria_label(SharedString::from(label.clone()))
                .occlude()
                .h(ControlSize::Large.height())
                .min_w_0()
                .overflow_hidden()
                .rounded_full()
                .border_1()
                .border_color(warning.border)
                // Opaque base under the warning tint, so text never shows through.
                .bg(c.surface.elevated)
                .child(
                    h_flex()
                        .h_full()
                        .min_w_0()
                        .gap_0p5()
                        .pr_0p5()
                        .bg(warning.background)
                        .child(
                            ButtonLike::new(
                                "review-marker-open",
                                SharedString::from(format!("{label}, show the list")),
                            )
                            .child(
                                Icon::new(IconName::BellDot)
                                    .size(IconSize::Small)
                                    .color(Tone::Warning),
                            )
                            .child(div().font_weight(FontWeight::MEDIUM).child(label.clone()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.update(cx, |m, cx| m.expand(cx))
                            })),
                        )
                        .child(
                            IconButton::new("review-marker-later", IconName::X, "Later")
                                .size(ControlSize::Small)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.model.update(cx, |m, cx| m.later(cx))
                                })),
                        ),
                );
        div()
            .relative()
            .w_full()
            .h(rems(3.5))
            .child(band)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .px_3()
                    .pt_3()
                    .flex()
                    .justify_center()
                    .child(
                        Presence::new(SharedString::from(format!("review-marker-{pulse}")))
                            .child(pill),
                    ),
            )
            .into_any_element()
    }
}
