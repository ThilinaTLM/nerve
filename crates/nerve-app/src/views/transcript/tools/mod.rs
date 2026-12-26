//! Tool calls in the transcript, as the web's `ToolCallCard`: the ported
//! presentation (`presentation/`, wp4-data) decides what a call shows; this
//! module renders it with the card shell (`card.rs`), the body sections
//! (`sections.rs`: output blocks, diffs, match/path/entry lists, key-values,
//! images), executing skeletons and "See Details", which opens the call in
//! a tab (`views/tool_call`).
//!
//! The registry is the presentation's typed `ToolView`, resolved by tool name
//! with `Generic` as the fallback; every view renders through the same
//! `Section` vocabulary, so per-tool differences live in the presentation
//! and in the section renderers (grep rows, ls entries, diffs, ...).

pub(crate) mod ansi;
mod approval;
mod artifacts;
mod ask_user;
mod card;
mod extension;
pub(crate) mod image;
pub(super) mod interactive;
pub(crate) mod output;
mod plan;
mod plan_model;
pub mod presentation;
mod python;
mod quick_script;
mod sections;
mod skeleton;
mod subagent;

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use web_time::{Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, App, ElementId, EntityId, Global, IntoElement, ParentElement, SharedString, Task,
    Window,
};
use nerve_ui::motion::Presence;

use crate::views::tool_call::{self, ToolCallSource};
use nerve_ui::prelude::*;

pub use ansi::{find_urls, visible_text};
pub use card::{CardAction, CardGlyph, Chip, GlyphSpec, OpenTarget, PrimaryArg, ToolCard};
pub(super) use card::{TOGGLE_GROUP, expand_badge};
pub use extension::ExtensionTools;
pub use output::{Direction, OutputBlock, OutputKind, terminal_line};
pub use presentation::paths::thousands;
pub use skeleton::{Skeleton, SkeletonVariant};
pub use subagent::install_subagent_host;

use presentation::{Glyph, PresentCtx, ResultMode, ToolPresentation, ToolView, VisualStage};

use super::select::slots;
use crate::transcript::ToolStatus;
use crate::transcript::rows::ToolRow;

/// How long a call must wait as approved before it reads as queued
/// (`QUEUED_INDICATOR_DELAY_MS`); shorter waits read as running.
const QUEUED_INDICATOR_DELAY: Duration = Duration::from_millis(400);

/// What a row needs from its list.
pub struct ToolContext {
    /// Element ids are derived from this (the row key), never a list index.
    pub id: String,
    /// The row's version: the presentation is cached per version.
    pub version: u64,
    /// The row's height came to rest after an animation: remeasure it.
    pub on_settled: Option<super::rows::Settled>,
    /// The conversation's working directory; paths show relative to it.
    pub cwd: SharedString,
    pub conversation_id: SharedString,
    /// The header toggles the card (fold members, WP6). Settled cards are
    /// also collapsible with `NERVE_GPUI_TOOLS_COLLAPSIBLE=1`, for QA.
    pub collapsible: bool,
}

/// Which collapsible cards the user opened, by row id. Collapsible cards
/// start collapsed, as fold members do on the web.
#[derive(Default)]
pub struct ToolExpansion(HashMap<String, bool>);

impl Global for ToolExpansion {}

impl ToolExpansion {
    pub fn is_open(id: &str, cx: &App) -> bool {
        cx.try_global::<Self>()
            .and_then(|e| e.0.get(id).copied())
            .unwrap_or(false)
    }

    pub fn set_open(id: &str, open: bool, cx: &mut App) {
        cx.default_global::<Self>().0.insert(id.to_string(), open);
    }
}

fn collapsible_for_qa() -> bool {
    static FLAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FLAG.get_or_init(|| std::env::var_os("NERVE_GPUI_TOOLS_COLLAPSIBLE").is_some_and(|v| v != "0"))
}

/// The presentation's tone in the design system's vocabulary.
pub(crate) fn chip_tone(tone: presentation::Tone) -> Tone {
    match tone {
        presentation::Tone::Neutral => Tone::Neutral,
        presentation::Tone::Info => Tone::Info,
        presentation::Tone::Success => Tone::Success,
        presentation::Tone::Warning => Tone::Warning,
        presentation::Tone::Destructive => Tone::Destructive,
    }
}

/// The status glyph of a presented call.
pub(crate) fn glyph_spec(pres: &ToolPresentation) -> GlyphSpec {
    let tone = chip_tone(pres.status.tone);
    match pres.status.glyph {
        Glyph::Spinner => GlyphSpec::new(tone).pulse(true),
        Glyph::Question => GlyphSpec::new(tone).waiting(true),
        Glyph::Queued => GlyphSpec::new(tone).glyph(Some(CardGlyph::Pending)),
        Glyph::Check | Glyph::Cross | Glyph::CrossMuted => GlyphSpec::new(tone),
    }
}

/// The accessible state (`CardShell`'s `toolStatusLabel`).
fn status_label(row: &ToolRow, pres: &ToolPresentation) -> &'static str {
    if let Some(label) = pres.status.label {
        return label;
    }
    match pres.stage {
        VisualStage::Failed if row.status == ToolStatus::Denied => "Tool call denied",
        VisualStage::Drafting => "Preparing tool call",
        VisualStage::Supervising => "Checking",
        VisualStage::Approval => "Needs approval",
        VisualStage::Interaction => "Needs input",
        VisualStage::Queued => "Approved · queued",
        VisualStage::Executing => "Executing tool call",
        VisualStage::Completed => "Tool call completed",
        VisualStage::Cancelled => "Tool call cancelled",
        VisualStage::Failed => "Tool call failed",
        VisualStage::OutcomeUnknown => "Outcome unknown",
    }
}

fn primary_arg(pres: &ToolPresentation) -> Option<PrimaryArg> {
    let primary = pres.primary.as_ref()?;
    let open = match (&primary.open_path, &primary.href) {
        (Some(path), _) => Some(OpenTarget::Path {
            path: path.clone(),
            line: None,
        }),
        (None, Some(href)) => Some(OpenTarget::Url(href.clone())),
        (None, None) => None,
    };
    Some(PrimaryArg {
        text: primary.text.clone().into(),
        open,
    })
}

pub(super) fn card_chip(chip: presentation::Chip) -> Chip {
    Chip::new(chip.text)
        .tone(chip_tone(chip.tone))
        .mono(chip.mono)
        .open(
            chip.open_path
                .map(|path| OpenTarget::Path { path, line: None }),
        )
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Per-card view state, kept while the card is rendered.
#[derive(Default)]
struct CardState {
    /// The presentation for `(row version, queued_visible)`.
    cached: Option<(u64, bool, Rc<ToolPresentation>)>,
    /// The extension tool catalog the presentation was made with.
    catalog: u64,
    /// When the call was first seen approved and waiting.
    pending_since: Option<Instant>,
    /// The card showed its executing skeleton: the result fades in.
    showed_skeleton: bool,
    /// Wakes the transcript once a second while the lead chip is a clock.
    tick: Option<Task<()>>,
}

/// Re-renders `view` after `delay`, once.
fn wake(view: EntityId, delay: Duration, cx: &mut App) -> Task<()> {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        cx.update(|cx| cx.notify(view));
    })
}

/// The card for one tool row.
pub fn render(row: &ToolRow, ctx: &ToolContext, window: &mut Window, cx: &mut App) -> AnyElement {
    let view = window.current_view();
    let state = window.use_keyed_state(
        ElementId::Name(format!("tool-state:{}", ctx.id).into()),
        cx,
        |_, _| CardState::default(),
    );
    let now = Instant::now();
    // An extension tool presents with the view it declares (`tool.list`).
    let declared = (!presentation::arguments::is_core_tool(&row.name))
        .then(|| extension::ExtensionTools::declared(&row.name, cx))
        .flatten();
    let catalog = extension::ExtensionTools::generation(cx);
    let (pres, queued_pending, showed_skeleton) = state.update(cx, |state, _| {
        let queued_visible = if row.status == ToolStatus::Pending {
            let since = *state.pending_since.get_or_insert(now);
            now.duration_since(since) >= QUEUED_INDICATOR_DELAY
        } else {
            state.pending_since = None;
            false
        };
        let pres = match &state.cached {
            Some((version, queued, pres))
                if *version == ctx.version
                    && *queued == queued_visible
                    && state.catalog == catalog =>
            {
                pres.clone()
            }
            _ => {
                let pres = Rc::new(presentation::present(
                    row,
                    &PresentCtx {
                        cwd: &ctx.cwd,
                        queued_visible,
                        extension: declared.as_deref(),
                    },
                ));
                state.catalog = catalog;
                state.cached = Some((ctx.version, queued_visible, pres.clone()));
                pres
            }
        };
        let showed = state.showed_skeleton;
        if pres.sections.result_mode == ResultMode::Placeholder {
            state.showed_skeleton = true;
        }
        let queued_pending = row.status == ToolStatus::Pending && !queued_visible;
        (pres, queued_pending, showed)
    });
    if queued_pending {
        let wait = state.update(cx, |state, _| {
            state
                .pending_since
                .map(|since| QUEUED_INDICATOR_DELAY.saturating_sub(now.duration_since(since)))
        });
        if let Some(wait) = wait {
            let task = wake(view, wait, cx);
            state.update(cx, |state, _| state.tick = Some(task));
        }
    } else if pres.ticking() {
        let pending = state.read(cx).tick.is_some();
        if !pending {
            let delay = Duration::from_millis(1000 - (now_ms().rem_euclid(1000)) as u64);
            let task = cx.spawn({
                let state = state.downgrade();
                async move |cx| {
                    cx.background_executor().timer(delay).await;
                    cx.update(|cx| {
                        state.update(cx, |state, _| state.tick = None).ok();
                        cx.notify(view);
                    });
                }
            });
            state.update(cx, |state, _| state.tick = Some(task));
        }
    }
    let custom = interactive::parts(row, &pres, ctx, view, window, cx);
    render_card(row, &pres, ctx, showed_skeleton, custom, view, cx)
}

/// Result sections a tool's own view renders: `(true, parts)` replaces the
/// shared result sections, `(false, parts)` follows them.
fn view_result(
    row: &ToolRow,
    pres: &ToolPresentation,
    id: &str,
    view: EntityId,
    cx: &App,
) -> (bool, Vec<AnyElement>) {
    if pres.sections.result_mode != ResultMode::Output {
        return (false, Vec::new());
    }
    match &pres.view {
        ToolView::QuickScript(v) => (
            true,
            quick_script::render(id, v, row.status, false, view, cx),
        ),
        ToolView::Extension(v) => (
            true,
            extension::render(id, v, row.status == ToolStatus::Completed, false, cx),
        ),
        ToolView::Python(v) => (false, python::render(id, v, cx)),
        _ => (false, Vec::new()),
    }
}

fn render_card(
    row: &ToolRow,
    pres: &Rc<ToolPresentation>,
    ctx: &ToolContext,
    result_enters: bool,
    custom: Option<interactive::Parts>,
    view: EntityId,
    cx: &mut App,
) -> AnyElement {
    let id = ctx.id.as_str();
    let mut card = ToolCard::new(
        ElementId::Name(format!("card:{id}").into()),
        pres.name.clone(),
    )
    .glyph(glyph_spec(pres))
    .status_label(status_label(row, pres))
    .arg(primary_arg(pres))
    .arg_pending(pres.stage == VisualStage::Drafting);

    // The argument section(s) come first in `body`; the result follows. A
    // result that replaced the executing skeleton fades in.
    let result_mode = pres.sections.result_mode;
    let argument_count = usize::from(pres.sections.argument_visible).min(pres.body.len());
    let mut sheet: Vec<AnyElement> = Vec::new();
    let (view_replaces, view_parts) = slots::below(1, cx, || view_result(row, pres, id, view, cx));
    for (ix, section) in pres.body.iter().enumerate() {
        let is_result = ix >= argument_count;
        if is_result && view_replaces {
            continue;
        }
        let parts = sections::render(id, ix, section, false, cx);
        for (part_ix, part) in parts.into_iter().enumerate() {
            if is_result && result_enters {
                sheet.push(
                    Presence::new(ElementId::Name(
                        format!("result:{id}:{ix}:{part_ix}").into(),
                    ))
                    .enter(true)
                    .child(part)
                    .into_any_element(),
                );
            } else {
                sheet.push(part);
            }
        }
    }
    for (part_ix, part) in view_parts.into_iter().enumerate() {
        sheet.push(if result_enters {
            Presence::new(ElementId::Name(
                format!("result:{id}:view:{part_ix}").into(),
            ))
            .enter(true)
            .child(part)
            .into_any_element()
        } else {
            part
        });
    }
    if result_mode == ResultMode::Placeholder
        && let Some(placeholder) = pres.skeleton
    {
        sheet.push(
            Skeleton::new(match placeholder.variant {
                presentation::SkeletonVariant::Text => SkeletonVariant::Text {
                    rows: placeholder.rows,
                },
                presentation::SkeletonVariant::List => SkeletonVariant::List {
                    rows: placeholder.rows,
                },
                presentation::SkeletonVariant::Links => SkeletonVariant::Links {
                    rows: placeholder.rows,
                },
                presentation::SkeletonVariant::Image => SkeletonVariant::Image { ratio: 1. },
            })
            .into_any_element(),
        );
    }
    if pres.sections.error_visible
        && let Some(error) = &pres.error
    {
        sheet.push(slots::below(2, cx, || {
            card::error_section(error.clone(), cx)
        }));
    }
    // Sheet and footer chips; interactive views and pending decisions.
    card = interactive::finish(
        card,
        sheet,
        custom,
        row,
        pres,
        id,
        &ctx.conversation_id,
        view,
        cx,
    );
    if pres.can_view_details
        && let Some(id) = row.record_id.clone()
    {
        let source = ToolCallSource {
            id,
            conversation_id: ctx.conversation_id.to_string(),
            cwd: ctx.cwd.clone(),
            row: Rc::new(row.clone()),
            pres: pres.clone(),
        };
        card = card.action(CardAction::new(
            presentation::chips::VIEW_TOOL_DETAILS_LABEL,
            format!("View {} details", pres.name),
            move |window, cx| tool_call::open(source.clone(), window, cx),
        ));
    }

    let collapsible = ctx.collapsible || (collapsible_for_qa() && row.status.is_settled());
    if collapsible {
        let key = ctx.id.clone();
        let open = ToolExpansion::is_open(&key, cx);
        card = card.collapsible(!open, move |collapsed, _, cx| {
            ToolExpansion::set_open(&key, !collapsed, cx);
            cx.notify(view);
        });
    }
    if let Some(handler) = ctx.on_settled.clone() {
        card = card.on_settled(move |window, cx| handler(window, cx));
    }
    card.into_any_element()
}
