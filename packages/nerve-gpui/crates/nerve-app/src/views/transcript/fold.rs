//! The tool fold row (`ToolFoldRow.svelte`): a run of settled calls and
//! finished reasoning behind one header, "N tool calls · 15s", with a hover
//! preview of what the calls edited and ran. A lone call (with its
//! reasoning) shows as its own one-line header instead.
//!
//! Taking a member in (the live absorb, paced by `transcript::fold`): the
//! member first shows as it just was (the full card, in the same place), then
//! shrinks and fades away under the group header or its own one-line header,
//! which grows in, so the rows below slide up instead of jumping. Into a
//! closed group that already was one, a chip carries the call from its card
//! to the group icon (`absorb-flight.ts`), the icon bumps, and the count rolls
//! up as it lands. Everything snaps under reduced motion.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, AnyView, App, AppContext, Bounds, Context, ElementId, FontWeight,
    InteractiveElement, IntoElement, ListState, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, Transformation, Window, canvas, div,
    prelude::FluentBuilder, px, rems, size, svg,
};
use nerve_ui::motion::{
    ABSORB_FLIGHT, ABSORB_IN, ABSORB_LAND, ABSORB_OUT, AnimatedSize, COUNT_ROLL_IN, COUNT_ROLL_OUT,
    CUBIC_OUT, EASE_IN_OUT, EMPHASIZED_OUT,
};
use nerve_ui::prelude::*;
use nerve_ui::style::{Elevation, radius};
use serde_json::Value;

use super::messages::{self, MessageState};
use super::rows::RowContext;
use super::select::slots;
use super::tools::presentation::chips::{format_duration, format_elapsed};
use super::tools::presentation::{self, PresentCtx, ToolPresentation};
use super::tools::{self, TOGGLE_GROUP, ToolContext, ToolExpansion, expand_badge};
use crate::transcript::rows::{Row, RowKey, RowKind, ToolRow};

// ---- Summary and preview (`summarizeToolFold`, `previewToolFold`) ------------

/// What a fold's header says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoldFacts {
    pub tools: usize,
    pub failures: usize,
    /// Wall time from the first call's start to the last call's end.
    pub duration_ms: i64,
}

impl FoldFacts {
    /// `850ms` below a second, then `15s`, `2:05`.
    pub fn duration(&self) -> String {
        if self.duration_ms < 1000 {
            format_duration(self.duration_ms as f64)
        } else {
            format_elapsed(self.duration_ms as f64)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditedFile {
    pub path: String,
    pub name: String,
    pub added: u64,
    pub removed: u64,
    pub created: bool,
}

/// What a fold changed and ran, for its hover preview.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoldPreview {
    pub edited: Vec<EditedFile>,
    pub commands: Vec<String>,
    /// Counts of the other calls, e.g. "2 reads", "1 search".
    pub others: Vec<String>,
}

impl FoldPreview {
    pub fn is_empty(&self) -> bool {
        self.edited.is_empty() && self.commands.is_empty() && self.others.is_empty()
    }
}

/// Labels of the other calls: one, many.
fn other_label(tool: &str) -> Option<(&'static str, &'static str)> {
    Some(match tool {
        "read" => ("read", "reads"),
        "grep" | "find" => ("search", "searches"),
        "ls" => ("listing", "listings"),
        _ => return None,
    })
}

fn present(call: &ToolRow, cwd: &str) -> ToolPresentation {
    presentation::present(
        call,
        &PresentCtx {
            cwd,
            queued_visible: false,
            extension: None,
        },
    )
}

/// A call that did not succeed: its card shows a warning or error tone.
fn failed(pres: &ToolPresentation) -> bool {
    matches!(
        pres.status.tone,
        presentation::Tone::Destructive | presentation::Tone::Warning
    )
}

fn calls(members: &[Rc<Row>]) -> impl Iterator<Item = &ToolRow> {
    members.iter().filter_map(|row| match &row.kind {
        RowKind::Tool(tool) => Some(tool.as_ref()),
        _ => None,
    })
}

/// A string argument from the stored preview, else the call's arguments.
fn argument(call: &ToolRow, name: &str) -> String {
    call.args_preview
        .get(name)
        .or_else(|| call.arguments.get(name))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The header facts and the hover preview of a fold's members.
pub fn summarize(members: &[Rc<Row>], cwd: &str) -> (FoldFacts, FoldPreview) {
    let mut facts = FoldFacts::default();
    let (mut first, mut last) = (i64::MAX, i64::MIN);
    let mut edited: Vec<EditedFile> = Vec::new();
    let mut commands: Vec<String> = Vec::new();
    let mut others: Vec<(String, usize)> = Vec::new();
    for call in calls(members) {
        let pres = present(call, cwd);
        facts.tools += 1;
        facts.failures += usize::from(failed(&pres));
        let (start, end) = (
            presentation::activity::parse_ms(call.started_at.as_deref()),
            presentation::activity::parse_ms(call.finished_at.as_deref()),
        );
        if let Some(start) = start.or(end) {
            first = first.min(start);
        }
        if let Some(end) = end.or(start) {
            last = last.max(end);
        }
        match call.name.as_str() {
            "edit" | "write" => {
                let path = argument(call, "path");
                let ix = match edited.iter().position(|f| f.path == path) {
                    Some(ix) => ix,
                    None => {
                        let name = path
                            .rsplit('/')
                            .next()
                            .filter(|n| !n.is_empty())
                            .unwrap_or(&path)
                            .to_string();
                        edited.push(EditedFile {
                            path: path.clone(),
                            name,
                            added: 0,
                            removed: 0,
                            created: false,
                        });
                        edited.len() - 1
                    }
                };
                let entry = &mut edited[ix];
                for chip in &pres.chips {
                    let text = chip.text.as_str();
                    let count = |rest: &str| rest.parse::<u64>().ok();
                    if let Some(n) = text.strip_prefix('+').and_then(count) {
                        entry.added += n;
                    } else if let Some(n) = text
                        .strip_prefix('−')
                        .or_else(|| text.strip_prefix('-'))
                        .and_then(count)
                    {
                        entry.removed += n;
                    } else if text == "created" {
                        entry.created = true;
                    }
                }
            }
            "bash" => {
                let command = argument(call, "command");
                let line = command
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or(command);
                commands.push(line);
            }
            name => {
                let label = other_label(name).map_or(name, |(one, _)| one).to_string();
                match others.iter_mut().find(|(l, _)| *l == label) {
                    Some((_, count)) => *count += 1,
                    None => others.push((label, 1)),
                }
            }
        }
    }
    if facts.tools > 0 && first <= last {
        facts.duration_ms = last - first;
    }
    let others = others
        .into_iter()
        .map(|(label, count)| {
            let many = ["read", "grep", "ls"]
                .iter()
                .filter_map(|tool| other_label(tool))
                .find(|(one, _)| *one == label)
                .map_or_else(|| format!("{label} calls"), |(_, many)| many.to_string());
            format!("{count} {}", if count == 1 { &label } else { &many })
        })
        .collect();
    (
        facts,
        FoldPreview {
            edited,
            commands,
            others,
        },
    )
}

/// What the chip says while a member flies into its group (`foldChipLabel`):
/// the tool and the last part of its main argument, as its header shows them.
pub fn chip_label(member: &Row, cwd: &str) -> String {
    let RowKind::Tool(call) = &member.kind else {
        return "Thought".to_string();
    };
    let pres = present(call, cwd);
    let text = pres
        .primary
        .as_ref()
        .map(|p| p.text.trim().lines().next().unwrap_or_default().to_string())
        .unwrap_or_default();
    let tail = text
        .split('/')
        .rfind(|part| !part.is_empty())
        .unwrap_or(&text)
        .to_string();
    if tail.is_empty() {
        return pres.name;
    }
    let tail = if tail.chars().count() > 32 {
        format!("{}…", tail.chars().take(31).collect::<String>())
    } else {
        tail
    };
    format!("{} · {tail}", pres.name)
}

// ---- Expansion -----------------------------------------------------------------

/// Whether the fold row with `key` lists its members.
pub fn is_open(key: &RowKey, cx: &App) -> bool {
    ToolExpansion::is_open(&key.id_string(), cx)
}

/// Opens or closes a fold (the header and the transcript menu's
/// "Expand/Collapse group"). Opening while away from the end pauses
/// following first, so the rows the reader is looking at stay put.
pub fn set_open(key: &RowKey, open: bool, list: &ListState, cx: &mut App) {
    if open {
        pause_before_expand(list);
    }
    ToolExpansion::set_open(&key.id_string(), open, cx);
}

/// Stops following the tail when the list is not at its end.
pub fn pause_before_expand(list: &ListState) {
    let max = f32::from(list.max_offset_for_scrollbar().y);
    let top = -f32::from(list.scroll_px_offset_for_scrollbar().y);
    if max - top > 1. {
        list.pause_following_tail();
    }
}

// ---- Row state -----------------------------------------------------------------

/// A member being taken in.
struct Join {
    key: RowKey,
    /// Frames shown as it just was, before it starts to leave.
    frames: u8,
    /// When it started to shrink away.
    leaving_since: Option<Instant>,
    /// A chip carries it to the group icon.
    flies: bool,
    label: String,
    /// Where its card was, in the row: the chip takes off from here.
    from: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Join {
    fn elapsed(&self, now: Instant) -> Option<Duration> {
        self.leaving_since
            .map(|since| now.saturating_duration_since(since))
    }

    /// The chip landed on the icon (and the count went up).
    fn landed(&self, now: Instant) -> bool {
        !self.flies || self.elapsed(now).is_some_and(|e| e >= ABSORB_FLIGHT)
    }

    fn done(&self, now: Instant) -> bool {
        self.elapsed(now)
            .is_some_and(|e| e >= ABSORB_OUT && (!self.flies || e >= ABSORB_FLIGHT + ring_time()))
    }
}

fn ring_time() -> Duration {
    ABSORB_LAND + Duration::from_millis(120)
}

/// The number in the header while it rolls from one value to the next.
struct CountRoll {
    from: usize,
    since: Instant,
}

/// View state of a fold row, kept in the row cache (it outlives scrolling).
#[derive(Default)]
pub struct FoldState {
    /// Facts and preview for the row version they were computed for.
    facts: Option<(u64, Rc<(FoldFacts, FoldPreview)>)>,
    /// Thinking members (they start collapsed in a fold).
    thoughts: HashMap<RowKey, MessageState>,
    /// The copy of a thinking member that shrinks away as it joins.
    leaving_thought: Option<MessageState>,
    /// The member taken in last; it animates once.
    handled: Option<RowKey>,
    join: Option<Join>,
    /// Whether the group was open on the last render, to see it close
    /// whoever closed it (the header or the transcript menu).
    was_open: bool,
    /// The members are still closing (they unmount once it settles).
    closing: Rc<Cell<bool>>,
    shown_count: Option<usize>,
    roll: Option<CountRoll>,
    /// The group icon and the row, from the last layout.
    icon: Rc<Cell<Option<Bounds<Pixels>>>>,
    origin: Rc<Cell<Option<Bounds<Pixels>>>>,
}

// ---- Rendering -----------------------------------------------------------------

/// The fold row. `absorbing` is the member taken in a moment ago, if any.
pub fn render(
    row: &Row,
    members: &[Rc<Row>],
    state: &mut FoldState,
    ctx: &RowContext,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = row.key.id_string();
    let now = Instant::now();
    let reduce = cx.reduce_motion();
    let facts = match &state.facts {
        Some((version, facts)) if *version == row.version => facts.clone(),
        _ => {
            let facts = Rc::new(summarize(members, &ctx.cwd));
            state.facts = Some((row.version, facts.clone()));
            facts
        }
    };
    let (facts, preview) = (&facts.0, &facts.1);
    let grouped = facts.tools > 1;
    let open = is_open(&row.key, cx);
    state
        .thoughts
        .retain(|key, _| members.iter().any(|m| &m.key == key));

    // A member just taken in starts to join, once.
    if let Some(key) = &ctx.absorbing
        && state.handled.as_ref() != Some(key)
        && let Some(member) = members.iter().find(|m| &m.key == key)
    {
        state.handled = Some(key.clone());
        let is_tool = matches!(member.kind, RowKind::Tool(_));
        state.join = (!reduce).then(|| Join {
            key: key.clone(),
            frames: 0,
            leaving_since: None,
            flies: is_tool && facts.tools > 2 && !open,
            label: chip_label(member, &ctx.cwd),
            from: Rc::default(),
        });
        state.leaving_thought = (!is_tool).then(MessageState::opened);
    }
    if let Some(join) = &mut state.join {
        if join.leaving_since.is_none() {
            // Shown as it just was for two frames, as the web waits two
            // animation frames, then it starts to leave.
            join.frames += 1;
            if join.frames > 2 {
                join.leaving_since = Some(now);
            }
        }
        nerve_ui::perf_count!("transcript.animation_frame");
        window.request_animation_frame();
    }
    if state.join.as_ref().is_some_and(|join| join.done(now)) {
        state.join = None;
        state.leaving_thought = None;
        let settled = ctx.settled.clone();
        window.defer(cx, move |window, cx| settled(window, cx));
    }

    // The count goes up as the chip lands.
    let in_flight = state
        .join
        .as_ref()
        .is_some_and(|join| join.flies && !join.landed(now));
    let count = facts.tools - usize::from(in_flight);
    if let Some(shown) = state.shown_count
        && shown != count
        && !reduce
    {
        state.roll = Some(CountRoll {
            from: shown,
            since: now,
        });
    }
    state.shown_count = Some(count);
    if state
        .roll
        .as_ref()
        .is_some_and(|roll| now.saturating_duration_since(roll.since) >= COUNT_ROLL_IN)
    {
        state.roll = None;
    }
    if state.roll.is_some() {
        nerve_ui::perf_count!("transcript.animation_frame");
        window.request_animation_frame();
    }

    let mut content = v_flex()
        .id(ElementId::Name(format!("{id}:fold").into()))
        .relative()
        .w_full()
        .min_w_0()
        .child({
            let origin = state.origin.clone();
            canvas(
                move |bounds, _, _| origin.set(Some(bounds)),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        });

    if grouped {
        let view = window.current_view();
        content = content.child(header(
            &row.key, facts, preview, count, open, state, ctx, view, now, cx,
        ));
        // The members stay mounted until a close settles. The size box is
        // rendered while closed too (empty), so its spring rests at zero and
        // an open grows from there, as a tool card's body does.
        if state.was_open && !open {
            state.closing.set(true);
        } else if open {
            state.closing.set(false);
        }
        state.was_open = open;
        let mounted = open || state.closing.get();
        let flag = state.closing.clone();
        let settled = ctx.settled.clone();
        let list = if mounted {
            members_list(members, state, ctx, now, window, cx)
        } else {
            Vec::new()
        };
        content = content.child(
            AnimatedSize::new(ElementId::Name(format!("{id}:members").into()))
                .collapsed(!open)
                .w_full()
                .on_settled(move |window, cx| {
                    if flag.replace(false) {
                        window.refresh();
                    }
                    settled(window, cx);
                })
                .when(mounted, |el| {
                    el.child(v_flex().w_full().pb_1().children(list))
                }),
        );
        if !mounted
            && let Some(member) = state
                .join
                .as_ref()
                .and_then(|join| members.iter().find(|m| m.key == join.key))
                .cloned()
        {
            content = content.child(slots::none(cx, |cx| {
                leaving(&member, state, ctx, now, window, cx)
            }));
        }
    } else {
        let list = members_list(members, state, ctx, now, window, cx);
        content = content.children(list);
    }
    if let Some(chip) = flight(state, now, cx) {
        content = content.child(chip);
    }
    if let Some(ring) = landing_ring(state, now, cx) {
        content = content.child(ring);
    }
    content.into_any_element()
}

/// The group header: icon with the expand badge, count, duration, failures,
/// and the preview on hover.
#[allow(clippy::too_many_arguments)]
fn header(
    key: &RowKey,
    facts: &FoldFacts,
    preview: &FoldPreview,
    count: usize,
    open: bool,
    state: &FoldState,
    ctx: &RowContext,
    view: gpui::EntityId,
    now: Instant,
    cx: &App,
) -> AnyElement {
    let c = &cx.theme().colors;
    let warning = cx.theme().status(Tone::Warning).fg;
    let (hover, active, focus) = (c.ghost.hover, c.ghost.active, c.border.focused);
    let duration = facts.duration();
    let mut label = format!("{} tool calls, {duration}", facts.tools);
    if facts.failures > 0 {
        label.push_str(&format!(", {} failed", facts.failures));
    }
    let toggle_key = key.clone();
    let list = ctx.list.clone();
    let icon_scale = state
        .join
        .as_ref()
        .and_then(|join| bump(join, now))
        .unwrap_or(1.);
    let icon_bounds = state.icon.clone();
    let icon = div()
        .relative()
        .flex_none()
        .size(IconSize::Medium.rems())
        .child(
            svg()
                .path(IconName::Layers.path())
                .size_full()
                .text_color(if facts.failures > 0 {
                    warning
                } else {
                    c.text.muted
                })
                .with_transformation(Transformation::scale(size(icon_scale, icon_scale))),
        )
        .child(
            canvas(
                move |bounds, _, _| icon_bounds.set(Some(bounds)),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(expand_badge(open, cx));
    let preview = (!preview.is_empty()).then(|| Rc::new(preview.clone()));
    div()
        .child(
            div()
                .id("fold-toggle")
                .group(TOGGLE_GROUP)
                .role(gpui::Role::Button)
                .aria_label(label)
                .aria_expanded(open)
                .tab_index(0)
                .cursor_pointer()
                .min_w_0()
                .mx(rems(-0.25))
                .px_1()
                .py_0p5()
                .rounded(radius::SM)
                .border_1()
                .border_color(gpui::transparent_black())
                .hover(move |st| st.bg(hover))
                .active(move |st| st.bg(active))
                .focus_visible(move |st| st.border_color(focus))
                .on_click(move |_, _, cx| {
                    set_open(&toggle_key, !open, &list, cx);
                    cx.notify(view);
                })
                .when_some(preview, |el, preview| {
                    el.tooltip(move |_, cx| -> AnyView {
                        let preview = preview.clone();
                        cx.new(|_| PreviewTooltip { preview }).into()
                    })
                })
                .child(
                    h_flex()
                        .min_w_0()
                        .gap_1p5()
                        .text_role(TextRole::Ui)
                        .line_height(rems(1.5))
                        .child(icon)
                        .child(
                            h_flex()
                                .flex_none()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c.text.default)
                                .child(rolling_count(count, state.roll.as_ref(), now))
                                .child("\u{a0}tool calls"),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_color(c.text.muted)
                                .child(format!("· {duration}")),
                        )
                        .when(facts.failures > 0, |el| {
                            el.child(
                                div()
                                    .flex_none()
                                    .text_color(warning)
                                    .child(format!("· {} failed", facts.failures)),
                            )
                        }),
                ),
        )
        .into_any_element()
}

/// The count, rolling up from the previous value: the new number rises in
/// from below while the old one leaves upward.
fn rolling_count(count: usize, roll: Option<&CountRoll>, now: Instant) -> AnyElement {
    const TRAVEL: f32 = 8.;
    let Some(roll) = roll else {
        return div().child(count.to_string()).into_any_element();
    };
    let elapsed = now.saturating_duration_since(roll.since).as_secs_f32();
    let enter = CUBIC_OUT.ease(elapsed / COUNT_ROLL_IN.as_secs_f32());
    let leave = (elapsed / COUNT_ROLL_OUT.as_secs_f32()).clamp(0., 1.);
    div()
        .relative()
        .overflow_hidden()
        .child(
            div()
                .relative()
                .top(px(TRAVEL * (1. - enter)))
                .opacity(enter)
                .child(count.to_string()),
        )
        .when(leave < 1., |el| {
            el.child(
                div()
                    .absolute()
                    .top(px(-TRAVEL * leave))
                    .left_0()
                    .opacity(1. - leave)
                    .child(roll.from.to_string()),
            )
        })
        .into_any_element()
}

/// The icon's scale while it takes the chip in: 1 → 1.3 → 1.
fn bump(join: &Join, now: Instant) -> Option<f32> {
    if !join.flies {
        return None;
    }
    let since_land = join.elapsed(now)?.checked_sub(ABSORB_FLIGHT)?;
    let t = since_land.as_secs_f32() / ABSORB_LAND.as_secs_f32();
    if t >= 1. {
        return None;
    }
    let e = EMPHASIZED_OUT.ease(t);
    Some(if e < 0.35 {
        1. + 0.3 * e / 0.35
    } else {
        1.3 - 0.3 * (e - 0.35) / 0.65
    })
}

/// The members, each as its one-line header; the one joining grows in while
/// its card shrinks away below it.
fn members_list(
    members: &[Rc<Row>],
    state: &mut FoldState,
    ctx: &RowContext,
    now: Instant,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let joining = state.join.as_ref().map(|join| join.key.clone());
    let mut out = Vec::with_capacity(members.len());
    for (ix, member) in members.iter().enumerate() {
        let element = super::menu::member_menu(
            slots::member(ix, cx, |cx| member_header(member, state, ctx, window, cx)),
            member.clone(),
        );
        if joining.as_ref() != Some(&member.key) {
            out.push(element);
            continue;
        }
        let join = state.join.as_ref().expect("joining");
        let growing = join.elapsed(now);
        let opacity = growing.map_or(0., |e| {
            CUBIC_OUT.ease(e.as_secs_f32() / ABSORB_IN.as_secs_f32())
        });
        out.push(
            AnimatedSize::new(ElementId::Name(
                format!("absorb-in:{}", member.key.id_string()).into(),
            ))
            .collapsed(growing.is_none())
            .w_full()
            .opacity(opacity)
            .child(element)
            .into_any_element(),
        );
        out.push(slots::none(cx, |cx| {
            leaving(member, state, ctx, now, window, cx)
        }));
    }
    out
}

/// A member as its one-line, collapsible header.
fn member_header(
    member: &Row,
    state: &mut FoldState,
    ctx: &RowContext,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = member.key.id_string();
    match &member.kind {
        RowKind::Tool(tool) => tools::render(
            tool,
            &ToolContext {
                id,
                version: member.version,
                on_settled: Some(ctx.settled.clone()),
                cwd: ctx.cwd.clone(),
                conversation_id: ctx.conversation_id.clone(),
                collapsible: true,
            },
            window,
            cx,
        ),
        RowKind::ThinkingGroup {
            parts,
            streaming,
            redacted,
        } => {
            let thought = state.thoughts.entry(member.key.clone()).or_default();
            let first_slot = slots::take(parts.len(), cx);
            // Keyed apart from the row it was: in a fold it starts collapsed
            // (the web's `isItemOpen`), even if it was open while it streamed.
            messages::thinking_group(
                &format!("fold/{id}"),
                parts,
                *streaming,
                *redacted,
                first_slot,
                true,
                thought,
                &ctx.settled,
                window,
                cx,
            )
        }
        _ => div().into_any_element(),
    }
}

/// The joining member as it just was, shrinking and fading away once it
/// starts to leave.
fn leaving(
    member: &Row,
    state: &mut FoldState,
    ctx: &RowContext,
    now: Instant,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some(join) = state.join.as_ref() else {
        return div().into_any_element();
    };
    let elapsed = join.elapsed(now);
    let from = join.from.clone();
    // Its own ids: the member's header (and the row it was) keep theirs.
    let id = format!("leaving/{}", member.key.id_string());
    let body = match &member.kind {
        RowKind::Tool(tool) => tools::render(
            tool,
            &ToolContext {
                id: id.clone(),
                version: member.version,
                on_settled: None,
                cwd: ctx.cwd.clone(),
                conversation_id: ctx.conversation_id.clone(),
                collapsible: false,
            },
            window,
            cx,
        ),
        RowKind::ThinkingGroup {
            parts, redacted, ..
        } => {
            let thought = state
                .leaving_thought
                .get_or_insert_with(MessageState::opened);
            messages::thinking_group(
                &id,
                parts,
                false,
                *redacted,
                None,
                true,
                thought,
                &ctx.settled,
                window,
                cx,
            )
        }
        _ => div().into_any_element(),
    };
    // Opacity follows the web's `t²` as `t` eases from 1 to 0.
    let t = 1.
        - elapsed.map_or(0., |e| {
            CUBIC_OUT.ease(e.as_secs_f32() / ABSORB_OUT.as_secs_f32())
        });
    let settled = ctx.settled.clone();
    div()
        .id(ElementId::Name(format!("absorb-out:{id}").into()))
        .w_full()
        .child(
            AnimatedSize::new("size")
                .collapsed(elapsed.is_some())
                .w_full()
                .opacity(t * t)
                .on_settled(move |window, cx| settled(window, cx))
                .child(
                    div().relative().w_full().child(body).child(
                        canvas(
                            move |bounds, _, _| {
                                if from.get().is_none() {
                                    from.set(Some(bounds));
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    ),
                ),
        )
        .into_any_element()
}

/// The chip on its way from the card to the group icon.
fn flight(state: &FoldState, now: Instant, cx: &App) -> Option<AnyElement> {
    let join = state.join.as_ref().filter(|join| join.flies)?;
    let elapsed = join.elapsed(now)?;
    if elapsed >= ABSORB_FLIGHT {
        return None;
    }
    let (origin, from, icon) = (state.origin.get()?, join.from.get()?, state.icon.get()?);
    let t = elapsed.as_secs_f32() / ABSORB_FLIGHT.as_secs_f32();
    let eased = EASE_IN_OUT.ease(t);
    let start = (
        f32::from(from.origin.x - origin.origin.x) + 8.,
        f32::from(from.origin.y - origin.origin.y) + 4.,
    );
    let end = (
        f32::from(icon.origin.x - origin.origin.x) - 4.,
        f32::from(icon.origin.y - origin.origin.y) - 4.,
    );
    // A slight bow toward the icon column on the left, never across the text.
    let bow = -(std::f32::consts::PI * eased).sin() * 10.;
    let x = start.0 + (end.0 - start.0) * eased + bow;
    let y = start.1 + (end.1 - start.1) * eased;
    let scale = 1. - 0.65 * eased;
    let opacity = if t < 0.8 { 1. } else { (1. - t) / 0.2 };
    let c = &cx.theme().colors;
    // gpui has no transform on boxes: the chip is drawn at its scaled size,
    // shrinking toward its top-left corner as the web's `origin-left` does.
    Some(
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .opacity(opacity)
            .h(px(24. * scale))
            .px(px(10. * scale))
            .flex()
            .items_center()
            .whitespace_nowrap()
            .rounded_full()
            .border_1()
            .border_color(cx.theme().status(Tone::Brand).border)
            .bg(c.surface.card)
            .elevation(Elevation::Elevated, cx)
            .font_mono()
            .text_size(px(13. * scale))
            .text_color(c.text.default)
            .child(join.label.clone())
            .into_any_element(),
    )
}

/// The ring the icon sends out as the chip lands.
fn landing_ring(state: &FoldState, now: Instant, cx: &App) -> Option<AnyElement> {
    let join = state.join.as_ref().filter(|join| join.flies)?;
    let since_land = join.elapsed(now)?.checked_sub(ABSORB_FLIGHT)?;
    let t = since_land.as_secs_f32() / ring_time().as_secs_f32();
    if t >= 1. {
        return None;
    }
    let (origin, icon) = (state.origin.get()?, state.icon.get()?);
    let e = EMPHASIZED_OUT.ease(t);
    let diameter = 14. * (0.6 + 1.6 * e);
    let center = (
        f32::from(icon.center().x - origin.origin.x),
        f32::from(icon.center().y - origin.origin.y),
    );
    Some(
        div()
            .absolute()
            .left(px(center.0 - diameter / 2.))
            .top(px(center.1 - diameter / 2.))
            .size(px(diameter))
            .rounded_full()
            .border_1()
            .border_color(cx.theme().status(Tone::Brand).fg)
            .opacity(0.7 * (1. - e))
            .into_any_element(),
    )
}

/// The hover preview: files edited (with line counts), commands run, and
/// counts of the other calls.
struct PreviewTooltip {
    preview: Rc<FoldPreview>,
}

impl Render for PreviewTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let success = cx.theme().status(Tone::Success).fg;
        let destructive = cx.theme().status(Tone::Destructive).fg;
        let preview = &self.preview;
        let section = |title: &'static str| {
            v_flex().gap_0p5().child(
                div()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(title),
            )
        };
        let mut body = Tooltip::surface(cx)
            .px_2()
            .py_2()
            .gap_1p5()
            .text_role(TextRole::Ui)
            .text_color(c.text.default);
        if !preview.edited.is_empty() {
            let mut edited = section("Edited");
            for file in preview.edited.iter().take(5) {
                edited = edited.child(
                    h_flex()
                        .min_w_0()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .font_mono()
                                .child(SharedString::from(file.name.clone())),
                        )
                        .when(file.created, |el| {
                            el.child(div().text_color(success).child("new"))
                        })
                        .when(file.added > 0, |el| {
                            el.child(
                                div()
                                    .font_mono()
                                    .text_color(success)
                                    .child(format!("+{}", file.added)),
                            )
                        })
                        .when(file.removed > 0, |el| {
                            el.child(
                                div()
                                    .font_mono()
                                    .text_color(destructive)
                                    .child(format!("−{}", file.removed)),
                            )
                        }),
                );
            }
            if preview.edited.len() > 5 {
                edited = edited.child(
                    div()
                        .text_color(c.text.muted)
                        .child(format!("and {} more", preview.edited.len() - 5)),
                );
            }
            body = body.child(edited);
        }
        if !preview.commands.is_empty() {
            let mut ran = section("Ran");
            for command in preview.commands.iter().take(3) {
                ran = ran.child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_mono()
                        .child(SharedString::from(command.clone())),
                );
            }
            body = body.child(ran);
        }
        if !preview.others.is_empty() {
            body = body.child(
                div()
                    .text_color(c.text.muted)
                    .child(preview.others.join(" · ")),
            );
        }
        body
    }
}

#[cfg(test)]
#[path = "tests/fold.rs"]
mod tests;
