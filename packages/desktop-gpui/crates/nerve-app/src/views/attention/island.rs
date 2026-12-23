//! The title bar bell while something waits for the user or long-running work
//! runs (the web's `AttentionIsland.svelte`): one line for a new item, else
//! the count of the highest level waiting, and the lists below it. Work is
//! neutral and never covers what waits for the user.

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder, px, relative, rems,
};
use nerve_ui::motion::Presence;
use nerve_ui::prelude::*;

use crate::attention::island::{Arrival, Phase, work_compact_label, work_count};
use crate::attention::island_model::{
    ArrivalRow, ConversationRow, IslandModel, TrustRow, WorkRow, WorkStatus,
};
use crate::hub::Hub;

pub struct AttentionIsland {
    hub: Entity<Hub>,
    model: Entity<IslandModel>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl AttentionIsland {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let model = hub.read(cx).island.clone();
        let subscriptions = vec![cx.observe(&model, |_, _, cx| cx.notify())];
        Self {
            hub,
            model,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    fn update(&self, cx: &mut App, f: impl FnOnce(&mut IslandModel, &mut Context<IslandModel>)) {
        self.model.update(cx, f);
    }

    fn work_icon(row: &WorkRow, size: IconSize) -> AnyElement {
        let (icon, color): (IconName, TextColor) = match row.status {
            WorkStatus::Running => return Spinner::new().size(size).into_any_element(),
            WorkStatus::Failed => (IconName::CircleAlert, Tone::Destructive.into()),
            WorkStatus::Cancelled => (IconName::CircleSlash, TextColor::Muted),
            WorkStatus::Succeeded => (IconName::CircleCheck, Tone::Success.into()),
        };
        Icon::new(icon).size(size).color(color).into_any_element()
    }

    /// The titlebar button: icon and count of the highest level waiting, else
    /// the work's progress.
    fn compact(&self, cx: &mut Context<Self>) -> ButtonLike {
        let model = self.model.read(cx);
        let trust = model.trust_count(cx);
        let conversations = model.conversation_rows(cx).len();
        let work = model.running_work(cx);
        let waits = trust + conversations > 0;
        let mut label: Vec<String> = Vec::new();
        if trust > 0 {
            label.push(format!("{trust} to review"));
        }
        if conversations > 0 {
            let noun = if conversations == 1 {
                "conversation"
            } else {
                "conversations"
            };
            label.push(format!("{conversations} {noun} waiting"));
        }
        if !work.is_empty() {
            label.push(format!("{} running", work.len()));
        }
        let label = if label.is_empty() {
            "Activity".to_string()
        } else {
            label.join(", ")
        };
        let counted = |icon: IconName, tone: Tone, count: usize, cx: &App| {
            h_flex()
                .gap_1()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().status(tone).fg)
                .child(Icon::new(icon).size(IconSize::Medium).color(tone))
                .child(count.to_string())
                .into_any_element()
        };
        let content = if trust > 0 {
            counted(IconName::BellDot, Tone::Warning, trust, cx)
        } else if conversations > 0 {
            counted(
                IconName::MessageCircleQuestion,
                Tone::Info,
                conversations,
                cx,
            )
        } else if !work.is_empty() {
            let progress: Vec<_> = work.iter().map(|w| w.progress).collect();
            h_flex()
                .gap_1()
                .child(Spinner::new().size(IconSize::Medium))
                .child(work_compact_label(&progress))
                .into_any_element()
        } else {
            Icon::new(IconName::Bell)
                .size(IconSize::Medium)
                .color(TextColor::Muted)
                .into_any_element()
        };
        ButtonLike::new(
            "attention-island",
            SharedString::from(format!("{label}, show the list")),
        )
        .child(content)
        .when(waits && !work.is_empty(), |el| {
            el.child(Spinner::new().size(IconSize::XSmall))
        })
        .on_click(cx.listener(|this, _, _, cx| this.update(cx, |m, cx| m.expand(cx))))
    }

    /// The text of an arrival line, which opens the list.
    fn line(&self, name: String, cx: &mut Context<Self>) -> ButtonLike {
        ButtonLike::new("attention-arrival", SharedString::from(name))
            .size(ControlSize::Small)
            .on_click(cx.listener(|this, _, _, cx| this.update(cx, |m, cx| m.expand(cx))))
    }

    fn arrival(&self, row: ArrivalRow, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let warning = cx.theme().status(Tone::Warning).fg;
        let name_cell = |text: String| {
            div()
                .flex_none()
                .max_w(rems(12.))
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(text)
        };
        let muted =
            |text: String, c: gpui::Hsla| div().min_w_0().truncate().text_color(c).child(text);
        let mut bar = None;
        let (line, action): (ButtonLike, Option<AnyElement>) = match row {
            ArrivalRow::Trust(row) => {
                let line = self
                    .line(
                        format!(
                            "New: {}, {}. Show all waiting items",
                            row.name, row.kind_label
                        ),
                        cx,
                    )
                    .child(
                        Icon::new(row.icon)
                            .size(IconSize::Medium)
                            .color(Tone::Warning),
                    )
                    .child(name_cell(row.name.clone()))
                    .child(match row.risk.clone() {
                        Some(risk) => h_flex()
                            .min_w_0()
                            .gap_1()
                            .text_color(warning)
                            .child(
                                Icon::new(IconName::TriangleAlert)
                                    .size(IconSize::XSmall)
                                    .color(Tone::Warning),
                            )
                            .child(div().min_w_0().truncate().child(risk)),
                        None => h_flex()
                            .min_w_0()
                            .child(muted("needs your review".into(), c.text.muted)),
                    });
                let key = row.key.clone();
                let review = Button::new("attention-arrival-review", "Review")
                    .style(ButtonStyle::Solid)
                    .size(ControlSize::Small)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.update(cx, |m, cx| m.review(Some(&key), cx))
                    }));
                (line, Some(review.into_any_element()))
            }
            ArrivalRow::Conversation(row) => {
                let line = self
                    .line(
                        format!("{} {}. Show all waiting items", row.title, row.waits),
                        cx,
                    )
                    .child(Icon::new(row.icon).size(IconSize::Medium).color(Tone::Info))
                    .child(name_cell(row.title.clone()))
                    .child(muted(row.waits.into(), c.text.muted));
                let id = row.conversation_id.clone();
                let open = Button::new("attention-arrival-open", "Open")
                    .style(ButtonStyle::Solid)
                    .size(ControlSize::Small)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_conversation(id.clone(), cx)),
                    );
                (line, Some(open.into_any_element()))
            }
            ArrivalRow::Work(row) => {
                let counted = work_count(row.progress);
                let suffix = if counted.is_empty() {
                    String::new()
                } else {
                    format!(", {counted}")
                };
                let line = self
                    .line(format!("{}{suffix}. Show activity", row.title), cx)
                    .child(Self::work_icon(&row, IconSize::Medium))
                    .child(name_cell(row.title.clone()))
                    .when(
                        row.status == WorkStatus::Running && !counted.is_empty(),
                        |el| {
                            el.child(
                                div()
                                    .flex_none()
                                    .text_color(c.text.muted)
                                    .child(counted.clone()),
                            )
                        },
                    )
                    .when_some(row.detail.clone(), |el, detail| {
                        let color = if row.status == WorkStatus::Failed {
                            c.destructive.fg
                        } else {
                            c.text.muted
                        };
                        el.child(muted(detail, color))
                    });
                if row.status == WorkStatus::Running {
                    bar = row
                        .progress
                        .filter(|(_, total)| *total > 1.)
                        .map(|(done, total)| (done / total).clamp(0., 1.) as f32);
                }
                let action = if row.status == WorkStatus::Running && row.cancellable {
                    let key = row.key.clone();
                    Some(
                        Button::new("attention-arrival-cancel", "Cancel")
                            .size(ControlSize::Small)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.cancel(key.clone(), cx)),
                            ),
                    )
                } else if row.status == WorkStatus::Failed {
                    Some(
                        Button::new("attention-arrival-details", "Details")
                            .size(ControlSize::Small)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.update(cx, |m, cx| m.expand(cx))),
                            ),
                    )
                } else {
                    None
                };
                (line, action.map(IntoElement::into_any_element))
            }
        };
        h_flex()
            .id("attention-arrival-box")
            .role(Role::Region)
            .aria_label("Waiting for you")
            .relative()
            .overflow_hidden()
            .h(ControlSize::Large.height())
            .max_w(rems(26.))
            .min_w_0()
            .gap_1()
            .pr_0p5()
            .rounded(nerve_ui::style::radius::MD)
            .border_1()
            .border_color(c.border.default)
            .bg(c.surface.elevated)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                let hovered = *hovered;
                this.update(cx, |m, cx| m.hover(hovered, cx))
            }))
            // A block box, so a long line shrinks and truncates beside its
            // button.
            .child(div().min_w_0().overflow_hidden().child(line))
            .children(action)
            .when_some(bar, |el, share| {
                el.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .h(px(2.))
                        .w(relative(share))
                        .bg(c.solid.accent),
                )
            })
            .into_any_element()
    }

    fn open_conversation(&mut self, id: String, cx: &mut Context<Self>) {
        // The item stays until it is answered.
        self.update(cx, |m, cx| m.dismiss(cx));
        self.hub.update(cx, |hub, cx| hub.open_agent(id, cx));
    }

    fn cancel(&mut self, activity: String, cx: &mut Context<Self>) {
        let inbox = self.hub.read(cx).inbox.clone();
        inbox.update(cx, |inbox, cx| inbox.cancel(activity, cx));
    }

    /// One row of the lists: a bordered icon tile, the text and a chevron.
    fn row(
        &self,
        id: String,
        name: String,
        icon: IconName,
        icon_color: TextColor,
        lines: Vec<AnyElement>,
        cx: &App,
    ) -> ButtonLike {
        ButtonLike::new(SharedString::from(id), SharedString::from(name))
            .auto_height()
            .full_width()
            .child(
                h_flex()
                    .w_full()
                    .gap_2p5()
                    .items_start()
                    .child(tile(
                        Icon::new(icon).size(IconSize::Small).color(icon_color),
                        cx,
                    ))
                    .child(v_flex().flex_1().min_w_0().children(lines))
                    .child(
                        div().self_center().child(
                            Icon::new(IconName::ChevronRight)
                                .size(IconSize::Medium)
                                .color(TextColor::Muted),
                        ),
                    ),
            )
    }

    fn trust_row(&self, row: TrustRow, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let warning = cx.theme().status(Tone::Warning).fg;
        let meta = [
            Some(row.kind_label.as_str()),
            Some(row.scope_label),
            row.changed.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let mut lines = vec![div().truncate().child(row.name.clone()).into_any_element()];
        if let Some(risk) = row.risk.clone() {
            lines.push(
                h_flex()
                    .min_w_0()
                    .gap_1()
                    .text_role(TextRole::Caption)
                    .text_color(warning)
                    .child(
                        Icon::new(IconName::TriangleAlert)
                            .size(IconSize::XSmall)
                            .color(Tone::Warning),
                    )
                    .child(div().min_w_0().truncate().child(risk))
                    .into_any_element(),
            );
        }
        lines.push(caption(meta, c.text.muted));
        let key = row.key.clone();
        let item = self
            .row(
                format!("attention-trust-{}", row.key),
                format!("Review {}", row.name),
                row.icon,
                TextColor::Default,
                lines,
                cx,
            )
            .on_click(
                cx.listener(move |this, _, _, cx| {
                    this.update(cx, |m, cx| m.review(Some(&key), cx))
                }),
            );
        item.into_any_element()
    }

    fn conversation_row(&self, row: ConversationRow, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let meta = [row.project.as_deref(), Some(row.waits), Some(&row.time)]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let lines = vec![
            div().truncate().child(row.title.clone()).into_any_element(),
            caption(meta, c.text.muted),
        ];
        let id = row.conversation_id.clone();
        self.row(
            format!("attention-conversation-{}", row.conversation_id),
            format!("Open {}", row.title),
            row.icon,
            Tone::Info.into(),
            lines,
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.open_conversation(id.clone(), cx)))
        .into_any_element()
    }

    fn work_row(&self, row: WorkRow, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let running = row.status == WorkStatus::Running;
        let counted = work_count(row.progress);
        let glyph = if running {
            Icon::new(row.icon)
                .size(IconSize::Small)
                .color(TextColor::Muted)
                .into_any_element()
        } else {
            Self::work_icon(&row, IconSize::Small)
        };
        let color = if row.status == WorkStatus::Failed {
            c.destructive.fg
        } else {
            c.text.muted
        };
        let key = row.key.clone();
        let button = (!running || row.cancellable).then(|| {
            let verb = if running { "Cancel" } else { "Dismiss" };
            IconButton::new(
                SharedString::from(format!("attention-work-{}", row.key)),
                IconName::X,
                SharedString::from(format!("{verb} {}", row.title)),
            )
            .size(ControlSize::Small)
            .on_click(cx.listener(move |this, _, _, cx| {
                if running {
                    this.cancel(key.clone(), cx);
                } else {
                    let inbox = this.hub.read(cx).inbox.clone();
                    let key = key.clone();
                    inbox.update(cx, |inbox, cx| inbox.dismiss_activity(key, cx));
                }
            }))
        });
        h_flex()
            .w_full()
            .items_start()
            .gap_2p5()
            .px_2()
            .py_1p5()
            .child(tile(glyph, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(div().min_w_0().truncate().child(row.title.clone()))
                            .when(running && !counted.is_empty(), |el| {
                                el.child(caption(counted.clone(), c.text.muted))
                            }),
                    )
                    .when_some(row.detail.clone(), |el, detail| {
                        el.child(caption(detail, color))
                    })
                    .when_some(
                        row.progress.filter(|(_, total)| running && *total > 1.),
                        |el, (done, total)| {
                            el.child(
                                div()
                                    .h(px(3.))
                                    .w_full()
                                    .rounded_full()
                                    .bg(c.element.hover)
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative((done / total).clamp(0., 1.) as f32))
                                            .rounded_full()
                                            .bg(c.solid.accent),
                                    ),
                            )
                        },
                    ),
            )
            .children(button)
            .into_any_element()
    }

    fn expanded(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let model = self.model.read(cx);
        let trust = model.trust_rows(cx);
        let conversations = model.conversation_rows(cx);
        let work = model.running_work(cx);
        let finished = model.finished_work(cx);
        let count = trust.len();
        let waits = count + conversations.len() > 0;
        let region = if waits { "Waiting for you" } else { "Activity" };
        let nothing = !waits && work.is_empty() && finished.is_empty();

        let group = |id: &'static str,
                     label: &'static str,
                     icon: Option<IconName>,
                     rows: Vec<AnyElement>| {
            let count = rows.len();
            (count > 0).then(|| {
                v_flex()
                    .child(
                        div().px_2().pt_1p5().child(
                            GroupLabel::new(label)
                                .count(count)
                                .dense()
                                .when_some(icon, GroupLabel::icon)
                                .when(icon == Some(IconName::BellDot), |label| {
                                    label.tone(Tone::Warning)
                                }),
                        ),
                    )
                    .child(
                        v_flex()
                            .id(id)
                            .role(Role::List)
                            .aria_label(label)
                            .children(rows),
                    )
            })
        };
        let trust_rows = trust.into_iter().map(|r| self.trust_row(r, cx)).collect();
        let conversation_rows = conversations
            .into_iter()
            .map(|r| self.conversation_row(r, cx))
            .collect();
        let work_rows = work.into_iter().map(|r| self.work_row(r, cx)).collect();
        let finished_rows = finished.into_iter().map(|r| self.work_row(r, cx)).collect();
        let room = window.viewport_size().height - rems(9.).to_pixels(window.rem_size());

        v_flex()
            .id("attention-list")
            .role(Role::Dialog)
            .aria_label(region)
            .w(rems(24.))
            .child(
                h_flex()
                    .h(ControlSize::Large.height())
                    .mt_0p5()
                    .pl_3()
                    .pr_1()
                    .gap_2()
                    .border_b_1()
                    .border_color(c.border.variant)
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(region),
                    )
                    .child(
                        IconButton::new("attention-collapse", IconName::ChevronUp, "Collapse")
                            .size(ControlSize::Small)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.update(cx, |m, cx| m.collapse(cx))
                            })),
                    ),
            )
            .child(
                div()
                    .relative()
                    .child(
                        v_flex()
                            .id("attention-scroll")
                            .max_h(room.min(rems(28.).to_pixels(window.rem_size())))
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .p_0p5()
                            .pb_1p5()
                            .children(group(
                                "attention-trust",
                                "Needs your review",
                                Some(IconName::BellDot),
                                trust_rows,
                            ))
                            .children(group(
                                "attention-conversations",
                                "Conversations waiting",
                                Some(IconName::MessageCircleQuestion),
                                conversation_rows,
                            ))
                            .children(group("attention-running", "Running", None, work_rows))
                            .children(group(
                                "attention-finished",
                                "Just finished",
                                None,
                                finished_rows,
                            ))
                            .when(nothing, |el| {
                                el.child(
                                    div().py_6().flex().justify_center().child(
                                        Label::new("Nothing running").color(TextColor::Muted),
                                    ),
                                )
                            }),
                    )
                    .child(Scrollbar::new("attention-scrollbar", self.scroll.clone())),
            )
            .child(
                h_flex()
                    .gap_1()
                    .px_1p5()
                    .py_1p5()
                    .border_t_1()
                    .border_color(c.border.variant)
                    .child(
                        Button::new("attention-all", "All notifications")
                            .size(ControlSize::Small)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.update(cx, |m, cx| m.dismiss(cx));
                                let inbox = this.hub.read(cx).inbox.clone();
                                inbox.update(cx, |inbox, cx| inbox.set_open(true, cx));
                            })),
                    )
                    .child(div().flex_1())
                    .when(waits, |el| {
                        el.child(
                            Button::new("attention-later", "Later")
                                .size(ControlSize::Small)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.update(cx, |m, cx| m.later(cx))
                                })),
                        )
                    })
                    .when(count > 0, |el| {
                        el.child(
                            Button::new(
                                "attention-review-all",
                                SharedString::from(format!("Review all ({count})")),
                            )
                            .style(ButtonStyle::Solid)
                            .size(ControlSize::Small)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.update(cx, |m, cx| m.review(None, cx))
                            })),
                        )
                    }),
            )
            .into_any_element()
    }
}

/// A bordered icon tile.
fn tile(glyph: impl IntoElement, cx: &App) -> gpui::Div {
    let c = &cx.theme().colors;
    div()
        .flex_none()
        .size(rems(1.75))
        .flex()
        .items_center()
        .justify_center()
        .rounded(nerve_ui::style::radius::MD)
        .border_1()
        .border_color(c.border.default)
        .bg(c.surface.card)
        .child(glyph)
}

fn caption(text: String, color: gpui::Hsla) -> AnyElement {
    div()
        .truncate()
        .text_role(TextRole::Caption)
        .text_color(color)
        .child(text)
        .into_any_element()
}

impl Render for AttentionIsland {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let model = self.model.read(cx);
        let state = model.state();
        let phase = state.phase;
        let arrival_key = match &state.arrival {
            Some(Arrival::Trust(key)) => format!("trust-{key}"),
            Some(Arrival::Conversation(key)) => format!("conversation-{key}"),
            Some(Arrival::Work { key, finished }) => format!("work-{key}-{finished}"),
            None => String::new(),
        };
        let arrival = (phase == Phase::Arrival)
            .then(|| model.arrival(cx))
            .flatten();
        let slot = h_flex().flex_none().justify_end();
        if let Some(row) = arrival {
            return slot.child(
                Presence::new(SharedString::from(format!("island-{arrival_key}")))
                    .child(self.arrival(row, cx)),
            );
        }
        let content = (phase == Phase::Expanded).then(|| self.expanded(window, cx));
        let trigger = self.compact(cx).selected(content.is_some());
        let this = cx.weak_entity();
        slot.child(
            Presence::new("island-compact").child(
                Popover::new("attention-island-anchor", trigger)
                    .placement(PopoverPlacement::BelowEnd)
                    .when_some(content, |p, content| p.content(content))
                    .on_dismiss(move |_, cx| {
                        let _ = this.update(cx, |this, cx| this.update(cx, |m, cx| m.collapse(cx)));
                    }),
            ),
        )
    }
}
