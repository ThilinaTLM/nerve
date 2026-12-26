//! The run-activity row at the end of the transcript (`RunActivitySlot`):
//! a comet spinner, the rolling run-state label with a shimmer, the elapsed
//! timer, a retry countdown ring, the completion cue, the chips of work the
//! conversation still waits for, and Continue / Retry response.
//!
//! The row is its own small view ([`ActivityRow`]), rendered cached: its
//! clock ticks (elapsed timer, countdown) notify only it, and only when what
//! it shows changes. The transcript hands it the derived
//! [`RunActivityView`] and re-renders it only when that changes.
//!
//! Opening and closing play the web's transition: the row's height grows
//! from zero (`grid-template-rows` 0fr → 1fr) while the content fades in
//! and rises 4 px, 300 ms ease-out both ways. The list re-lays-out the row
//! every frame, so a transcript that follows its tail stays pinned to the
//! end while the row grows or shrinks.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Duration;
use web_time::{Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, App, AppContext, Context, Entity, Hsla, InteractiveElement, IntoElement,
    ParentElement, PathBuilder, Pixels, Point, Render, SharedString, StatefulInteractiveElement,
    StyleRefinement, Styled, Task, TextRun, TimedTransformation, Transformation, Window, canvas,
    div, font, point, prelude::FluentBuilder, px, rems, size, svg,
};
use nerve_ui::motion::{ACTIVITY_REVEAL, Crossfade, EASE_OUT, SHIMMER_PERIOD, Tween};
use nerve_ui::prelude::*;
use nerve_ui::style::{FONT_MONO, FONT_SANS};

use super::messages::{MessageIntent, send};
use super::rows::Settled;
use crate::background_work::{model_label, running_time, tip};
use crate::transcript::activity::{
    ActivityTone, PendingKind, PendingWork, RunActivityKind, RunActivityView, TICK_MS,
};

/// The row's height (`h-9`).
pub const ROW_HEIGHT: gpui::Rems = rems(2.25);
/// Space above and below the row, as every transcript row has; it opens
/// and closes with the row.
const ROW_GAP: f32 = 0.25;
/// How far the content rises as it fades in (`translate-y-1`).
const REVEAL_RISE: f32 = 4.;
/// The web tracker's clock.
const TICK: Duration = Duration::from_millis(TICK_MS as u64);
/// One comet turn at rate 1.
const COMET_PERIOD_MS: f32 = 1300.;
/// The spinner and status glyph (`size-3.5`).
const GLYPH: gpui::Rems = rems(0.875);

/// The comet: an arc of a third of the ring, fading in along its length
/// (`RunActivitySlot`'s gradient stroke), drawn as a mask in the text colour.
const COMET: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><defs><linearGradient id="g" x1="8" y1="1" x2="14" y2="12" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="black" stop-opacity="0"/><stop offset="1" stop-color="black"/></linearGradient></defs><circle cx="8" cy="8" r="6.5" stroke="url(#g)" stroke-width="1.75" stroke-linecap="round" stroke-dasharray="13.89 40.84" transform="rotate(-90 8 8)"/></svg>"##;
/// The comet's track.
const RING: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.5" stroke="black" stroke-width="1.5"/></svg>"##;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// What the row draws from a view at a moment: the clocks resolved.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    label: Option<String>,
    elapsed: Option<String>,
    /// The retry ring's remaining share, in 1/64 steps so a tick that does
    /// not move it visibly does not re-render.
    countdown: Option<u8>,
}

fn shown(view: &RunActivityView, now: i64) -> Shown {
    Shown {
        label: view.label_at(now),
        elapsed: view.elapsed_label(now),
        countdown: view
            .countdown_fraction(now)
            .map(|f| (f * 64.).round() as u8),
    }
}

/// The activity row's own view.
pub struct ActivityRow {
    id: SharedString,
    view: RunActivityView,
    shown: Shown,
    ticker: Option<Task<()>>,
    /// The row's width at the last layout: the chips that fit depend on it.
    width: Option<Pixels>,
}

impl ActivityRow {
    pub fn new(id: SharedString, view: RunActivityView, cx: &mut Context<Self>) -> Self {
        let mut row = Self {
            id,
            shown: shown(&view, now_ms()),
            view: view.clone(),
            ticker: None,
            width: None,
        };
        row.sync_ticker(cx);
        row
    }

    /// Takes the transcript's latest view; re-renders only when it changed.
    pub fn set(&mut self, view: &RunActivityView, cx: &mut Context<Self>) {
        if &self.view == view {
            return;
        }
        self.view = view.clone();
        self.shown = shown(view, now_ms());
        self.sync_ticker(cx);
        cx.notify();
    }

    /// The clocks only need ticking while a timer or countdown can change.
    fn sync_ticker(&mut self, cx: &mut Context<Self>) {
        if !self.view.needs_clock() {
            self.ticker = None;
            return;
        }
        if self.ticker.is_some() {
            return;
        }
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let alive = this.update(cx, |this, cx| {
                    let next = shown(&this.view, now_ms());
                    if next != this.shown {
                        this.shown = next;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }
}

/// The activity row's state in the row cache: its view and the open/close
/// transition.
#[derive(Default)]
pub struct ActivitySlot {
    row: Option<Entity<ActivityRow>>,
    reveal: Option<Tween>,
}

/// The row's height share for `open`: 1 open, 0 closed.
fn reveal_target(view: &RunActivityView) -> f32 {
    if view.mounted && view.open { 1. } else { 0. }
}

/// Mounts the row's view once, hands it the current state and plays the
/// open/close transition around it; the transcript renders the returned
/// element as the activity row. `settled` remeasures the row in the list
/// once a transition ends.
pub fn render(
    slot: &mut ActivitySlot,
    id: &str,
    view: &RunActivityView,
    settled: &Settled,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let entity = match &slot.row {
        Some(entity) => {
            entity.update(cx, |row, cx| row.set(view, cx));
            entity.clone()
        }
        None => {
            let id: SharedString = format!("activity:{id}").into();
            let view = view.clone();
            let entity = cx.new(|cx| ActivityRow::new(id, view, cx));
            slot.row = Some(entity.clone());
            entity
        }
    };
    let target = reveal_target(view);
    // A row that mounts open (Continue on a loaded conversation) shows at
    // once, as CSS does not transition an initial style.
    let reveal = slot.reveal.get_or_insert_with(|| Tween::at(target));
    let frame = reveal.frame(
        Instant::now(),
        target,
        ACTIVITY_REVEAL,
        EASE_OUT,
        cx.reduce_motion(),
    );
    if frame.animating {
        nerve_ui::perf_count!("transcript.animation_frame");
        window.request_animation_frame();
    }
    if frame.settled {
        let settled = settled.clone();
        window.defer(cx, move |window, cx| settled(window, cx));
    }
    let shown = frame.value;
    let content = gpui::AnyView::from(entity);
    // At rest the view is cached and laid out from this style alone. While
    // the transition runs its opacity changes every frame, so it is drawn
    // afresh rather than replayed from the cache.
    let content = if frame.animating {
        div()
            .w_full()
            .h(ROW_HEIGHT)
            .child(content)
            .into_any_element()
    } else {
        let mut style = StyleRefinement::default();
        style.size.width = Some(gpui::relative(1.).into());
        style.size.height = Some(ROW_HEIGHT.into());
        cached_view(content, style, window)
    };
    div()
        .w_full()
        .h(rems((ROW_HEIGHT.0 + 2. * ROW_GAP) * shown))
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .py(rems(ROW_GAP))
                .relative()
                .top(px(REVEAL_RISE * (1. - shown)))
                .opacity(shown)
                .child(content),
        )
        .into_any_element()
}

impl Render for ActivityRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let view = &self.view;
        if !view.mounted {
            return div().into_any_element();
        }
        let c = cx.theme().colors.clone();
        let reduce = cx.reduce_motion();
        let label = self.shown.label.clone();
        let warning = view.tone == ActivityTone::Warning;
        let shimmer = view.kind == RunActivityKind::Active && !reduce;
        let id = self.id.clone();
        let label_key = view.label_key.clone().unwrap_or_default();
        let label_el = label.map(|label| {
            let id = id.clone();
            Crossfade::new(
                gpui::ElementId::Name(format!("{id}:label").into()),
                label_key.clone(),
                move |_, window, cx| {
                    if shimmer {
                        sweep(&label, window, cx)
                    } else {
                        div()
                            .text_role(TextRole::Ui)
                            .text_color(if warning {
                                cx.theme().colors.warning.fg
                            } else {
                                cx.theme().colors.text.muted
                            })
                            .child(label.clone())
                            .into_any_element()
                    }
                },
            )
            .flex_none()
            .whitespace_nowrap()
        });
        let quiet = matches!(view.kind, RunActivityKind::Quiet);
        let elapsed_alpha = if quiet { 0.5 } else { 0.75 };
        h_flex()
            .id(gpui::ElementId::Name(self.id.clone()))
            .role(gpui::Role::Status)
            .aria_label(status_name(view))
            .relative()
            .w_full()
            .h(ROW_HEIGHT)
            .gap_2()
            .text_role(TextRole::Ui)
            .text_color(c.text.muted)
            .child(glyph(view, self.shown.countdown, reduce, cx))
            .children(label_el)
            .when(view.kind == RunActivityKind::Waiting, |el| {
                el.child(width_probe({
                    let row = cx.weak_entity();
                    move |width, _, cx| {
                        let _ = row.update(cx, |row, cx| {
                            if row.width.replace(width) != Some(width) {
                                cx.notify();
                            }
                        });
                    }
                }))
                .child(pending_chips(
                    &self.id,
                    &view.pending,
                    self.width,
                    window,
                ))
            })
            .children(
                self.shown
                    .elapsed
                    .clone()
                    .map(|elapsed| div().flex_none().opacity(elapsed_alpha).child(elapsed)),
            )
            .when(view.continuable, |el| {
                el.child(
                    Button::new(
                        gpui::ElementId::Name(format!("{}:continue", self.id).into()),
                        "Continue",
                    )
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(|_, window, cx| send(MessageIntent::Continue, window, cx)),
                )
            })
            .when(view.retry_eligible, |el| {
                el.child(
                    div()
                        .id(gpui::ElementId::Name(
                            format!("{}:retry-tip", self.id).into(),
                        ))
                        .tooltip(Tooltip::text("Retry response"))
                        .child(
                            IconButton::new(
                                gpui::ElementId::Name(format!("{}:retry", self.id).into()),
                                IconName::RotateCw,
                                "Retry response",
                            )
                            .on_click(|_, window, cx| {
                                send(MessageIntent::RetryResponse, window, cx)
                            }),
                        ),
                )
            })
            .into_any_element()
    }
}

/// Half-width of the shimmer's lit band in label widths (`Shimmer`).
const BAND_HALF_WIDTH: f32 = 0.36;

/// The shimmer sweep's mask: opaque, except a band at the centre that fades
/// linearly to transparent. The sprite is three label widths wide, so the
/// band can travel from half a width before the label to half after it.
/// The view box matches the sprite, as GPUI keeps an SVG's aspect ratio.
fn sweep_mask(width: f32, height: f32) -> Vec<u8> {
    let edge = 0.5 - BAND_HALF_WIDTH / 3.;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"><defs><linearGradient id="b" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="black"/><stop offset="{edge}" stop-color="black"/><stop offset="0.5" stop-color="black" stop-opacity="0"/><stop offset="{}" stop-color="black"/><stop offset="1" stop-color="black"/></linearGradient></defs><rect width="{width}" height="{height}" fill="url(#b)"/></svg>"##,
        1. - edge
    )
    .into_bytes()
}

/// The share of the background mixed into the foreground that gives the
/// muted text colour, so the background drawn at that alpha over
/// foreground text reads as muted text.
fn muted_share(fg: Hsla, muted: Hsla, bg: Hsla) -> f32 {
    let (f, m, b) = (
        gpui::Rgba::from(fg),
        gpui::Rgba::from(muted),
        gpui::Rgba::from(bg),
    );
    let channels = [(f.r, m.r, b.r), (f.g, m.g, b.g), (f.b, m.b, b.b)];
    let (num, den) = channels.iter().fold((0., 0.), |(n, d), (f, m, b)| {
        (n + (f - m) * (f - b), d + (f - b) * (f - b))
    });
    if den > 0. {
        (num / den).clamp(0., 1.)
    } else {
        0.
    }
}

/// The activity label's shimmer (`activity-shimmer`), drawn without
/// re-rendering: the label in the foreground colour under a sprite of the
/// transcript background at the muted share, with a clear band in it. The
/// window slides the sprite across before each present, as it turns the
/// spinner, so nothing re-renders per frame (`nerve_ui::Shimmer` re-renders
/// its parent views every frame, the whole transcript here).
fn sweep(label: &str, window: &mut Window, cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    let font_size = TextRole::Ui.size().to_pixels(window.rem_size());
    let run = gpui::TextRun {
        len: label.len(),
        font: gpui::font(nerve_ui::style::FONT_SANS),
        color: c.text.default,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let width = window
        .text_system()
        .shape_line(label.to_string().into(), font_size, &[run], None)
        .width;
    let line = (font_size * 1.5).round();
    let share = muted_share(c.text.default, c.text.muted, c.surface.editor);
    let mask = svg()
        .data(&sweep_mask(f32::from(width * 3.), f32::from(line)))
        .absolute()
        .top_0()
        .left(width * -2.)
        .w(width * 3.)
        .h(line)
        .text_color(c.surface.editor.opacity(share))
        .with_timed_transformation(
            TimedTransformation::new(SHIMMER_PERIOD)
                .from(Transformation::default())
                .to(Transformation::translate(point(width * 2., px(0.))))
                .with_easing(gpui::Easing::EaseInOut),
        );
    div()
        .relative()
        .overflow_hidden()
        .h(line)
        .text_role(TextRole::Ui)
        .line_height(line)
        .text_color(c.text.default)
        .child(label.to_string())
        .child(mask)
        .into_any_element()
}

/// The comet while working, the countdown ring while waiting to retry, and
/// the done / stopped / failed cue.
fn glyph(view: &RunActivityView, countdown: Option<u8>, reduce: bool, cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    let frame = div().flex_none().relative().size(GLYPH);
    match view.kind {
        RunActivityKind::Done => frame
            .child(
                Icon::new(IconName::Check)
                    .size(IconSize::Medium)
                    .color(Tone::Success),
            )
            .into_any_element(),
        RunActivityKind::Stopped => frame
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(rems(0.625)).rounded(px(1.5)).bg(c.text.muted))
            .into_any_element(),
        RunActivityKind::Failed => frame
            .child(
                Icon::new(IconName::CircleAlert)
                    .size(IconSize::Medium)
                    .color(Tone::Warning),
            )
            .into_any_element(),
        RunActivityKind::Retry => {
            let fraction = countdown.unwrap_or(0) as f32 / 64.;
            let warning = cx.theme().colors.warning;
            frame
                .child(countdown_ring(fraction, warning.background, warning.fg))
                .into_any_element()
        }
        RunActivityKind::Active | RunActivityKind::Quiet | RunActivityKind::Waiting => {
            let calm = matches!(view.kind, RunActivityKind::Quiet | RunActivityKind::Waiting);
            let rest = if calm {
                Transformation::scale(size(0.8, 0.8)).with_alpha(0.5)
            } else {
                Transformation::default()
            };
            let track = svg()
                .data(RING)
                .absolute()
                .size_full()
                .text_color(c.brand.background)
                .with_transformation(rest);
            let comet = svg()
                .data(COMET)
                .absolute()
                .size_full()
                .text_color(c.text.accent);
            let spinning = !reduce && view.spinner_rate > 0.;
            let comet = if spinning {
                let period = Duration::from_secs_f32(COMET_PERIOD_MS / view.spinner_rate / 1000.);
                comet.with_timed_transformation(TimedTransformation::rotation(period, rest))
            } else {
                comet.with_transformation(rest)
            };
            frame.child(track).child(comet).into_any_element()
        }
    }
}

/// The retry countdown: a warning ring that empties toward the retry.
fn countdown_ring(fraction: f32, track: Hsla, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let center = bounds.center();
            let unit = bounds.size.width / 16.;
            let radius = unit * 6.5;
            let width = unit * 2.;
            stroke(&arc(center, radius, 0., TAU), width, track, window);
            if fraction > 0. {
                stroke(
                    &arc(center, radius, 0., TAU * fraction),
                    width,
                    color,
                    window,
                );
            }
        },
    )
    .size_full()
}

fn arc(center: Point<Pixels>, radius: Pixels, from: f32, to: f32) -> Vec<Point<Pixels>> {
    let steps = ((to - from).abs() / TAU * 64.).ceil().max(2.) as usize;
    (0..=steps)
        .map(|i| {
            let angle = from + (to - from) * i as f32 / steps as f32 - FRAC_PI_2;
            point(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect()
}

fn stroke(points: &[Point<Pixels>], width: Pixels, color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(width);
    if let Some((first, rest)) = points.split_first() {
        path.move_to(*first);
        for p in rest {
            path.line_to(*p);
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// The row's accessible name: the label, with what it waits for.
fn status_name(view: &RunActivityView) -> String {
    let label = view.label.clone().unwrap_or_else(|| "Agent working".into());
    if view.pending.is_empty() {
        return label;
    }
    let work: Vec<&str> = view.pending.iter().map(|p| p.label.as_str()).collect();
    format!("{label} {}", work.join(", "))
}

/// The most a chip takes, and what it has around its name: padding, border,
/// glyph and gap.
const CHIP_MAX: f32 = 12.;
const CHIP_CHROME: f32 = 2.25;
/// The gap between chips.
const CHIP_GAP: f32 = 0.25;
/// What the row shows beside the chips: the spinner, "Waiting for" and the
/// timer, with their gaps.
const BESIDE_CHIPS: f32 = 10.;
/// Room for "+N".
const MORE: f32 = 2.5;

/// How many of `widths`, with a gap after each, fit in `room`. When not all
/// do, `more` is kept free. At least one chip shows, truncated if need be.
fn fitting(widths: &[Pixels], gap: Pixels, room: Pixels, more: Pixels) -> usize {
    let count = |room: Pixels| {
        let mut used = px(0.);
        widths
            .iter()
            .take_while(|width| {
                used += **width + gap;
                used <= room
            })
            .count()
    };
    match count(room) {
        all if all == widths.len() => all,
        _ => count(room - more).max(1),
    }
}

fn chip_role(item: &PendingWork) -> (TextRole, &'static str) {
    match item.kind {
        PendingKind::Agent => (TextRole::Caption, FONT_SANS),
        PendingKind::Command => (TextRole::Code, FONT_MONO),
    }
}

fn chip_width(item: &PendingWork, window: &Window) -> Pixels {
    let rem = window.rem_size();
    let (role, family) = chip_role(item);
    let run = TextRun {
        len: item.label.len(),
        font: font(family),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let label: SharedString = item.label.clone().into();
    let text = window
        .text_system()
        .shape_line(label, role.size().to_pixels(rem), &[run], None)
        .width;
    (text + rems(CHIP_CHROME).to_pixels(rem)).min(rems(CHIP_MAX).to_pixels(rem))
}

/// The work the conversation still waits for: as many chips as the row has
/// room for, then `+N`. A chip opens its sub-agent, or its command's output.
fn pending_chips(
    id: &SharedString,
    pending: &[PendingWork],
    row: Option<Pixels>,
    window: &Window,
) -> AnyElement {
    let rem = window.rem_size();
    let length = |rems: f32| gpui::rems(rems).to_pixels(rem);
    let fit = row.map_or(1, |row| {
        let widths: Vec<_> = pending.iter().map(|p| chip_width(p, window)).collect();
        fitting(
            &widths,
            length(CHIP_GAP),
            row - length(BESIDE_CHIPS),
            length(MORE),
        )
    });
    let rest = &pending[fit.min(pending.len())..];
    h_flex()
        .min_w_0()
        .gap(rems(CHIP_GAP))
        .children(
            pending
                .iter()
                .take(fit)
                .enumerate()
                .map(|(ix, item)| pending_chip(id, ix, item)),
        )
        .when(!rest.is_empty(), |el| {
            let names: Vec<_> = rest.iter().map(|item| item.label.as_str()).collect();
            el.child(
                div()
                    .id(gpui::ElementId::Name(format!("{id}:more").into()))
                    .flex_none()
                    .tooltip(Tooltip::text(format!(
                        "{} more\n{}",
                        rest.len(),
                        names.join("\n")
                    )))
                    .child(Badge::new(format!("+{}", rest.len()))),
            )
        })
        .into_any_element()
}

fn pending_chip(id: &SharedString, ix: usize, item: &PendingWork) -> impl IntoElement + use<> {
    let agent = item.kind == PendingKind::Agent;
    let target = item.id.clone();
    let tooltip = {
        let item = item.clone();
        move |cx: &App| {
            let model = model_label(item.model.as_ref(), cx);
            tip(&item.title, model, running_time(item.since_ms))
        }
    };
    div()
        .id(gpui::ElementId::Name(
            format!("{id}:pending-tip:{ix}").into(),
        ))
        .flex_initial()
        .min_w_0()
        .max_w(rems(CHIP_MAX))
        .tooltip(Tooltip::live(tooltip))
        .child(
            ButtonLike::new(
                gpui::ElementId::Name(format!("{id}:pending:{ix}").into()),
                format!("Open {}", item.label),
            )
            .style(ButtonStyle::Filled)
            .size(ControlSize::Compact)
            .full_width()
            .on_click(move |_, window, cx| {
                let target = target.clone();
                let intent = if agent {
                    MessageIntent::OpenConversation(target)
                } else {
                    MessageIntent::OpenTask(target)
                };
                send(intent, window, cx)
            })
            .child(if agent {
                StatusDot::new(Tone::Info).pulse(true).into_any_element()
            } else {
                Icon::new(IconName::Terminal)
                    .size(IconSize::XSmall)
                    .color(Tone::Info)
                    .pulse(true)
                    .into_any_element()
            })
            .child(
                div().min_w_0().child(
                    Label::new(item.label.clone())
                        .role(chip_role(item).0)
                        .truncate(),
                ),
            ),
        )
}

#[cfg(test)]
#[path = "tests/activity.rs"]
mod tests;
