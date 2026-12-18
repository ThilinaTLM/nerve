//! Gallery of the `nerve_ui::motion` primitives (`NERVE_GPUI_MOTION_DEMO=1`),
//! run without a daemon. Each section is one primitive, so a recording of the
//! window (gpui-qa) can be cropped to it:
//!
//! - **Rows in a `list`**: `AnimatedSize` expanding and collapsing variable
//!   rows; the owner remeasures the row when it settles. "Check heights"
//!   compares the list's scroll range before and after a full remeasure.
//! - **Containment**: how many times per second a cached parent view renders
//!   while a spinner, the legacy `with_animation` spinner or the shimmer runs
//!   inside it.
//! - **Presence**: enter, exit with collapse, `MotionBudget` bursts, and a
//!   `Crossfade` skin swap.
//! - **Streaming**: `RevealPacer`, `ChunkFade` and `Caret`.
//! - **Shimmer**: the per-character sweep beside the pulsing-opacity
//!   fallback.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::Result;
use gpui::prelude::*;
use gpui::{
    Animation, AnimationExt, AnyElement, App, AppContext, Bounds, Context, Entity, FollowMode,
    InteractiveElement, IntoElement, ListAlignment, ListState, ParentElement, Render, SharedString,
    Styled, StyledText, TitlebarOptions, Transformation, WeakEntity, Window, WindowBounds,
    WindowOptions, div, list, percentage, px, rems, size, svg,
};
use gpui_platform::application;
use nerve_ui::motion::{
    AnimatedSize, Caret, ChunkFade, Crossfade, MotionBudget, MotionProfile, Presence, PresenceList,
    RevealPacer, SPINNER_PERIOD, Shimmer, reveal_prefix,
};
use nerve_ui::prelude::*;
use nerve_ui::style::{CONTENT_INSET, radius};
use nerve_ui::{Assets, Theme, ThemeId};

use super::frame_stats::StatsRoot;

const ROWS: usize = 36;
/// A little longer than the standard spring response.
const BULK_SETTLE: Duration = Duration::from_millis(450);
const STREAM_BURST_EVERY: Duration = Duration::from_millis(250);
const STREAM_LENGTH: usize = 1400;
const CORPUS: &str = "The transcript streams in bursts, so the reveal pacer smooths them into an even per-frame \
    reveal: never faster than the target lag allows, never slower than forty-five characters a second. \
    Café, naïve, résumé — multi-byte characters must never be split. ";

pub fn run(theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            log::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme));
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(window_size.0), px(window_size.1)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // gpui-qa finds the window by this title.
                titlebar: Some(TitlebarOptions {
                    title: Some("Nerve".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            // `NERVE_GPUI_FRAME_STATS=1` logs draw times and draws/s.
            |_, cx| {
                let demo = cx.new(MotionDemo::new);
                cx.new(|cx| StatsRoot::new(demo, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

struct RowData {
    lines: usize,
    expanded: bool,
    /// Changed while off-screen: snap instead of playing when scrolled to.
    snap: bool,
}

struct Chip {
    label: SharedString,
    profile: MotionProfile,
    delay: Duration,
}

impl Chip {
    fn new(id: u32, profile: MotionProfile, delay: Duration) -> Self {
        Self {
            label: format!("Tool call {id}").into(),
            profile,
            delay,
        }
    }

    fn duplicate(&self) -> Self {
        Self {
            label: self.label.clone(),
            profile: self.profile,
            delay: self.delay,
        }
    }
}

struct MotionDemo {
    started: Instant,
    renders: Rc<Cell<u64>>,
    rows: Vec<RowData>,
    list_state: ListState,
    range_check: SharedString,
    probes: Vec<(&'static str, Entity<Probe>)>,
    rates: Vec<u64>,
    stream: Entity<StreamDemo>,
    chips: PresenceList<u32, Chip>,
    next_chip: u32,
    budget: MotionBudget,
    delivered: bool,
}

impl MotionDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let rows = (0..ROWS)
            .map(|ix| RowData {
                lines: 1 + (ix * 7 + 3) % 9,
                expanded: false,
                snap: false,
            })
            .collect();
        let list_state = ListState::new(ROWS, ListAlignment::Top, px(400.)).measure_all();
        list_state.set_follow_mode(FollowMode::Normal);
        let probes = [
            ("Static icon", ProbeKind::Idle),
            ("with_animation spinner", ProbeKind::Legacy),
            ("Spinner", ProbeKind::Spinner),
            ("Shimmer", ProbeKind::Shimmer),
        ]
        .map(|(name, kind)| (name, cx.new(|_| Probe::new(kind))));
        let probes = probes.to_vec();
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let mut last = Vec::new();
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let updated = this.update(cx, |this, cx| {
                    let mut now: Vec<u64> = this
                        .probes
                        .iter()
                        .map(|(_, probe)| probe.read(cx).renders.get())
                        .collect();
                    now.push(this.renders.get());
                    last.resize(now.len(), 0);
                    this.rates = now
                        .iter()
                        .zip(&last)
                        .map(|(now, last)| now - last)
                        .collect();
                    last = now;
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut chips = PresenceList::new();
        chips.set(
            (0..3)
                .map(|id| (id, Chip::new(id, MotionProfile::Standard, Duration::ZERO)))
                .collect(),
        );
        Self {
            started: Instant::now(),
            renders: Rc::new(Cell::new(0)),
            rows,
            list_state,
            range_check: SharedString::default(),
            probes,
            rates: Vec::new(),
            stream: cx.new(StreamDemo::new),
            chips,
            next_chip: 3,
            budget: MotionBudget::new(),
            delivered: false,
        }
    }

    fn live_chips(&self) -> Vec<(u32, Chip)> {
        self.chips
            .iter()
            .filter(|(_, _, present)| *present)
            .map(|(id, chip, _)| (*id, chip.duplicate()))
            .collect()
    }

    fn add_chips(&mut self, count: usize, cx: &mut Context<Self>) {
        let allocation = self.budget.allocate_batch(self.started.elapsed(), count);
        let mut live = self.live_chips();
        for index in 0..count {
            let id = self.next_chip;
            self.next_chip += 1;
            live.push((
                id,
                Chip::new(id, allocation.profile, allocation.delays[index]),
            ));
        }
        self.chips.set(live);
        cx.notify();
    }

    fn remove_chips(&mut self, count: usize, cx: &mut Context<Self>) {
        let mut live = self.live_chips();
        live.truncate(live.len().saturating_sub(count));
        self.chips.set(live);
        cx.notify();
    }

    fn set_all(&mut self, expanded: bool, window: &Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size().height;
        for (ix, row) in self.rows.iter_mut().enumerate() {
            let visible = self
                .list_state
                .bounds_for_item(ix)
                .is_some_and(|b| b.bottom() > px(0.) && b.top() < viewport);
            row.snap = row.expanded != expanded && !visible;
            row.expanded = expanded;
        }
        self.list_state.remeasure_items(0..ROWS);
        // Rows pushed out of the list's overdraw mid-motion stop being
        // rendered, so they cannot report settling. After the longest spring
        // the owner remeasures them all, at rest (`STALE_AFTER` snaps them).
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            cx.background_executor().timer(BULK_SETTLE).await;
            this.update(cx, |this, cx| {
                this.list_state.remeasure_items(0..ROWS);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Compares the list's cached row heights with a full remeasure, which
    /// renders every row at rest (the oracle). Rows on screen must agree
    /// exactly. Rows that left the screen mid-motion keep a stale cached
    /// height until they come within the list's overdraw, where the list
    /// measures them again; the check reports them separately.
    fn check_heights(&mut self, window: &Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size().height;
        let heights = move |list: &ListState| -> Vec<Option<(f32, bool)>> {
            (0..ROWS)
                .map(|ix| {
                    list.bounds_for_item(ix).map(|b| {
                        let on_screen = b.bottom() > px(0.) && b.top() < viewport;
                        (f32::from(b.size.height), on_screen)
                    })
                })
                .collect()
        };
        let before = heights(&self.list_state);
        let range_before = f32::from(self.list_state.max_offset_for_scrollbar().y);
        self.list_state.remeasure_items(0..ROWS);
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            this.update(cx, |this, cx| {
                let after = heights(&this.list_state);
                let range_after = f32::from(this.list_state.max_offset_for_scrollbar().y);
                let (mut on_screen, mut stale_on_screen, mut stale_off) = (0, 0, 0);
                for (before, after) in before.iter().zip(&after) {
                    let (Some((b, visible)), Some((a, _))) = (before, after) else {
                        continue;
                    };
                    on_screen += usize::from(*visible);
                    if (a - b).abs() > 0.5 {
                        if *visible {
                            stale_on_screen += 1;
                        } else {
                            stale_off += 1;
                        }
                    }
                }
                this.range_check = format!(
                    "on-screen rows stale: {stale_on_screen}/{on_screen}; off-screen stale: {stale_off}; \
                     scroll range {range_before:.0} -> {range_after:.0} px"
                )
                .into();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.rows[ix];
        let state = self.list_state.clone();
        let this_settled = cx.entity();
        let this = cx.entity();
        let body = (0..row.lines)
            .map(|line| {
                format!(
                    "Line {} of row {ix}: variable content that wraps when the pane is narrow.",
                    line + 1
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        v_flex()
            .id(("row", ix))
            .border_b_1()
            .border_color(cx.theme().colors.border.variant)
            .child(
                ButtonLike::new(("row-toggle", ix), format!("Toggle row {ix}"))
                    .full_width()
                    .on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| {
                            let row = &mut this.rows[ix];
                            row.expanded = !row.expanded;
                            cx.notify();
                        })
                    })
                    .child(
                        h_flex()
                            .gap_2()
                            .child(Icon::new(if row.expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            }))
                            .child(Label::new(format!("Row {ix}")))
                            .child(
                                Label::new(format!("{} lines", row.lines)).color(TextColor::Muted),
                            ),
                    ),
            )
            .child(
                AnimatedSize::new(("row-size", ix))
                    .collapsed(!row.expanded)
                    .animate(!row.snap)
                    .on_settled(move |_, cx| {
                        state.remeasure_items(ix..ix + 1);
                        this_settled.update(cx, |this, _| this.rows[ix].snap = false);
                    })
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .child(Label::new(body).color(TextColor::Muted)),
                    ),
            )
            .into_any_element()
    }
}

impl Render for MotionDemo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let colors = cx.theme().colors.clone();
        let reduce = cx.reduce_motion();
        let this = cx.entity();
        let toggle = |id: &'static str,
                      label: &'static str,
                      f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            Button::new(id, label)
                .on_click(move |_, window, cx| this.update(cx, |this, cx| f(this, window, cx)))
        };
        let rates = |ix: usize| self.rates.get(ix).copied().unwrap_or(0);

        let containment = v_flex()
            .gap_1()
            .children(self.probes.iter().enumerate().map(|(ix, (name, probe))| {
                let style = div().w(rems(5.)).h(rems(1.25)).style().clone();
                h_flex()
                    .gap_2()
                    .child(probe.clone().cached(style))
                    .child(Label::new(*name).w_40_compat())
                    .child(
                        Label::new(format!("parent renders/s: {}", rates(ix)))
                            .color(TextColor::Muted),
                    )
            }));

        let chips = v_flex()
            .gap_1()
            .h(rems(8.))
            .overflow_hidden()
            .children(self.chips.iter().map(|(id, chip, present)| {
                let this = this.clone();
                let key = *id;
                Presence::new(("chip", key))
                    .present(present)
                    .collapse(true)
                    .profile(chip.profile)
                    .delay(chip.delay)
                    .on_exited(move |_, cx| {
                        this.update(cx, |this, _| this.chips.finish(&key));
                    })
                    .child(
                        h_flex()
                            .gap_2()
                            .px_2()
                            .h(rems(1.5))
                            .rounded(radius::MD)
                            .bg(colors.element.background)
                            .child(Icon::new(IconName::Check))
                            .child(Label::new(chip.label.clone()))
                            .child(
                                Label::new(format!("{:?}", chip.profile)).color(TextColor::Muted),
                            ),
                    )
            }));

        let delivered = self.delivered;
        let skin = Crossfade::new("skin", delivered, move |delivered, _, cx| {
            let colors = &cx.theme().colors;
            let (label, fill) = if *delivered {
                ("Delivered: a longer skin", colors.element.selected)
            } else {
                ("Queued", colors.element.background)
            };
            div()
                .px_3()
                .py_2()
                .rounded(radius::MD)
                .bg(fill)
                .child(Label::new(label))
                .into_any_element()
        });

        let pulse = div()
            .child(Label::new("Thinking…").color(TextColor::Muted))
            .with_animation(
                "pulse",
                Animation::new(Duration::from_millis(1300))
                    .repeat()
                    .with_easing(|t| {
                        let wave = (t * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                        0.45 + 0.55 * wave
                    }),
                |el, opacity| el.opacity(opacity),
            );

        v_flex()
            .size_full()
            .bg(colors.surface.editor)
            .text_color(colors.text.default)
            .child(
                h_flex()
                    .gap_2()
                    .px(CONTENT_INSET)
                    .h(rems(2.5))
                    .border_b_1()
                    .border_color(colors.border.default)
                    .child(Label::new("Motion gallery").role(TextRole::Heading))
                    .child(
                        Button::new(
                            "reduce-motion",
                            if reduce {
                                "Reduce motion: on"
                            } else {
                                "Reduce motion: off"
                            },
                        )
                        .selected(reduce)
                        .on_click(move |_, _, cx| cx.set_reduce_motion(!cx.reduce_motion())),
                    )
                    .child(
                        Label::new(format!("gallery renders: {}", self.renders.get()))
                            .color(TextColor::Muted),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(
                        v_flex()
                            .id("rows-section")
                            .w(rems(26.))
                            .h_full()
                            .flex_none()
                            .border_r_1()
                            .border_color(colors.border.default)
                            .child(
                                h_flex()
                                    .gap_1()
                                    .p_2()
                                    .child(toggle("expand-all", "Expand all", |t, w, cx| {
                                        t.set_all(true, w, cx)
                                    }))
                                    .child(toggle("collapse-all", "Collapse all", |t, w, cx| {
                                        t.set_all(false, w, cx)
                                    }))
                                    .child(toggle("check-heights", "Check heights", |t, w, cx| {
                                        t.check_heights(w, cx)
                                    })),
                            )
                            .child(div().px_2().pb_2().child(
                                Label::new(self.range_check.clone()).color(TextColor::Muted),
                            ))
                            .child(
                                list(
                                    self.list_state.clone(),
                                    cx.processor(|this, ix, _, cx| this.row(ix, cx)),
                                )
                                .flex_1()
                                .min_h_0(),
                            ),
                    )
                    .child(
                        v_flex()
                            .id("sections")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .gap_3()
                            .p_3()
                            .child(section(
                                "Containment: a cached parent view, one animating child",
                                containment,
                            ))
                            .child(section(
                                "Presence, collapse and MotionBudget bursts",
                                v_flex()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .child(toggle("add-chip", "Add", |t, _, cx| {
                                                t.add_chips(1, cx)
                                            }))
                                            .child(toggle("remove-chip", "Remove", |t, _, cx| {
                                                t.remove_chips(1, cx)
                                            }))
                                            .child(toggle("burst-chips", "Burst 12", |t, _, cx| {
                                                t.add_chips(12, cx)
                                            }))
                                            .child(toggle(
                                                "clear-chips",
                                                "Remove 12",
                                                |t, _, cx| t.remove_chips(12, cx),
                                            )),
                                    )
                                    .child(chips),
                            ))
                            .child(section(
                                "Crossfade (180 ms)",
                                v_flex()
                                    .gap_2()
                                    .items_start()
                                    .child(toggle("swap-skin", "Swap", |t, _, cx| {
                                        t.delivered = !t.delivered;
                                        cx.notify();
                                    }))
                                    .child(skin),
                            ))
                            .child(section(
                                "Streaming reveal, chunk fade and caret",
                                self.stream.clone(),
                            ))
                            .child(section(
                                "Shimmer: per-character sweep (top), rejected pulsing-opacity fallback (bottom)",
                                v_flex()
                                    .gap_1()
                                    .child(
                                        Shimmer::new("shimmer-demo", "Thinking about the answer…")
                                            .role(TextRole::Body),
                                    )
                                    .child(pulse),
                            ))
                            .child(section(
                                "Spinner and caret",
                                h_flex()
                                    .gap_3()
                                    .child(Spinner::new().size(IconSize::Large))
                                    .child(Spinner::new().color(Tone::Info))
                                    .child(Caret::new()),
                            )),
                    ),
            )
    }
}

/// Section frame: a title over the content.
fn section(title: &'static str, content: impl IntoElement) -> impl IntoElement {
    v_flex()
        .gap_1p5()
        .child(
            Label::new(title)
                .role(TextRole::Caption)
                .color(TextColor::Muted),
        )
        .child(content)
}

trait LabelWidth {
    fn w_40_compat(self) -> gpui::Div;
}

impl LabelWidth for Label {
    fn w_40_compat(self) -> gpui::Div {
        div().w(rems(12.)).child(self)
    }
}

#[derive(Clone, Copy)]
enum ProbeKind {
    Idle,
    Legacy,
    Spinner,
    Shimmer,
}

/// A view that counts its renders, shown cached: it re-renders only when it
/// or something inside it is notified.
struct Probe {
    kind: ProbeKind,
    renders: Rc<Cell<u64>>,
}

impl Probe {
    fn new(kind: ProbeKind) -> Self {
        Self {
            kind,
            renders: Rc::new(Cell::new(0)),
        }
    }
}

impl Render for Probe {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        match self.kind {
            ProbeKind::Idle => Icon::new(IconName::LoaderCircle).into_any_element(),
            ProbeKind::Legacy => svg()
                .path(IconName::LoaderCircle.path())
                .size(rems(0.8125))
                .text_color(cx.theme().colors.text.muted)
                .with_animation(
                    "legacy-spinner",
                    Animation::new(SPINNER_PERIOD).repeat(),
                    |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
                )
                .into_any_element(),
            ProbeKind::Spinner => Spinner::new().into_any_element(),
            ProbeKind::Shimmer => Shimmer::new("probe-shimmer", "Shimmer").into_any_element(),
        }
    }
}

/// A simulated streaming message: bursts arrive every 250 ms and are
/// revealed by the pacer, with fresh text fading in and a caret at the end.
struct StreamDemo {
    started: Instant,
    source: String,
    done: bool,
    pacer: RevealPacer,
    fade: ChunkFade,
    last_frame: Option<Instant>,
    burst: usize,
    generation: u32,
}

impl StreamDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut demo = Self {
            started: Instant::now(),
            source: String::new(),
            done: false,
            pacer: RevealPacer::new(0),
            fade: ChunkFade::default(),
            last_frame: None,
            burst: 0,
            generation: 0,
        };
        demo.restart(cx);
        demo
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.source.clear();
        self.done = false;
        self.pacer = RevealPacer::new(0);
        self.fade = ChunkFade::default();
        self.burst = 0;
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            loop {
                cx.background_executor().timer(STREAM_BURST_EVERY).await;
                let keep_going = this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return false;
                    }
                    this.push_burst();
                    cx.notify();
                    !this.done
                });
                if !keep_going.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn push_burst(&mut self) {
        // 30 to 120 characters, as network deltas arrive.
        let len = 30 + (self.burst * 37) % 91;
        self.burst += 1;
        let have = self.source.chars().count();
        self.source.extend(
            CORPUS
                .chars()
                .cycle()
                .skip(have % CORPUS.chars().count())
                .take(len),
        );
        self.done = self.source.chars().count() >= STREAM_LENGTH;
        self.pacer
            .set_target(self.source.chars().count(), self.done);
    }
}

impl Render for StreamDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(0., |last| (now - last).as_secs_f32() * 1000.)
            .min(100.);
        self.last_frame = Some(now);
        if cx.reduce_motion() {
            self.pacer.snap();
        }
        let shown = self.pacer.advance(dt);
        let text = reveal_prefix(&self.source, shown).to_owned();
        let clock = self.started.elapsed();
        self.fade.update(&text, clock);
        self.fade.prune(clock);
        let fading = self.fade.fresh_count() > 0;
        let streaming = !self.pacer.settled() || !self.done;
        if !cx.reduce_motion() && (!self.pacer.settled() || fading) {
            window.request_animation_frame();
        }
        let highlights = if cx.reduce_motion() {
            Vec::new()
        } else {
            self.fade.highlights(0..text.len(), clock)
        };
        let this = cx.entity();
        v_flex()
            .gap_2()
            .items_start()
            .child(
                Button::new("restart-stream", "Restart stream")
                    .on_click(move |_, _, cx| this.update(cx, |this, cx| this.restart(cx))),
            )
            .child(
                div()
                    .h(rems(9.))
                    .w_full()
                    .overflow_hidden()
                    .text_role(TextRole::Body)
                    .child(StyledText::new(text).with_highlights(highlights)),
            )
            .child(
                h_flex()
                    .gap_2()
                    .h(rems(1.))
                    .when(streaming, |row| row.child(Caret::new()))
                    .child(
                        Label::new(format!(
                            "{} / {} chars, {:.0} chars/s",
                            shown,
                            self.source.chars().count(),
                            self.pacer.current_rate()
                        ))
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                    ),
            )
    }
}
