//! One renderer per row kind. Kinds owned by later work packages render a
//! plain placeholder with the row's content.

use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, App, ElementId, Global, InteractiveElement, IntoElement, ParentElement, Styled,
    Window, div, prelude::FluentBuilder, px, rems,
};
use nerve_ui::motion::{MotionBudget, MotionProfile, PresenceFrame, PresenceState};
use nerve_ui::style::{CONTENT_INSET, v_flex};

use super::cache::RowState;
use super::select::slots;
use super::tools::{self, ToolContext};
use super::{activity, messages, notices};
use crate::transcript::rows::{Row, RowKind};

/// Called when a height animation inside a row comes to rest; it remeasures
/// the row.
pub type Settled = std::rc::Rc<dyn Fn(&mut gpui::Window, &mut App)>;

/// What a row needs from its list and conversation.
pub struct RowContext {
    pub settled: Settled,
    /// The conversation's working directory (tool paths show relative to it).
    pub cwd: gpui::SharedString,
    pub conversation_id: gpui::SharedString,
    /// How many other branches start at this message of yours.
    pub other_branches: usize,
    /// The member a fold took in a moment ago, which its fold animates.
    pub absorbing: Option<crate::transcript::rows::RowKey>,
    /// The transcript's list (expanding a row away from the end pauses
    /// following first).
    pub list: gpui::ListState,
}

/// Space inside one activity: a tool call after the text or tool call before it.
const GAP_TIGHT: gpui::Rems = rems(0.25);
/// Space above a tool call or fold inside an activity: more than its header
/// keeps from its own body, so each header reads as opening its card.
const GAP_TOOL: gpui::Rems = rems(0.5);
/// Space between rows of different kinds.
const GAP_ROW: gpui::Rems = rems(0.625);
/// Space before a user message, which opens a turn.
const GAP_TURN: gpui::Rems = rems(1.375);
/// Space above the first row.
const GAP_FIRST: gpui::Rems = rems(0.75);

/// Tool calls, folds, notices and thinking: machine output that reads as one
/// activity when it follows itself.
fn is_machine(kind: &RowKind) -> bool {
    !matches!(
        kind,
        RowKind::User { .. } | RowKind::Text { .. } | RowKind::Activity(_)
    )
}

/// The only vertical spacing of a row, in three tiers: tight inside an
/// activity, a row gap between kinds, a turn gap before a user message.
/// Rows add no padding of their own.
fn gap_above(row: &Row, prev: Option<&Row>) -> gpui::Rems {
    let Some(prev) = prev else {
        return GAP_FIRST;
    };
    match (&prev.kind, &row.kind) {
        (_, RowKind::User { .. }) => GAP_TURN,
        (RowKind::User { .. }, _) => GAP_ROW,
        (RowKind::Activity(_), _) => GAP_TIGHT,
        (p, RowKind::Tool(_) | RowKind::Fold(_))
            if is_machine(p) || matches!(p, RowKind::Text { .. }) =>
        {
            GAP_TOOL
        }
        (p, r) if is_machine(p) && is_machine(r) => GAP_TIGHT,
        _ => GAP_ROW,
    }
}

/// The stored event of a message of yours.
pub fn message_event(row: &RowKind) -> Option<&str> {
    match row {
        RowKind::User { event_id, .. } => event_id.as_deref(),
        _ => None,
    }
}

/// The row inside the transcript column, with an element id from its key (never
/// from the list index) so element state follows the row.
pub fn render_row(
    row: &Row,
    prev: Option<&Row>,
    state: &mut RowState,
    ctx: &RowContext,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    // The activity row opens and closes with its own spacing, so a closed
    // row takes no space at all.
    let is_activity = matches!(row.kind, RowKind::Activity(_));
    let top = if is_activity {
        rems(0.)
    } else {
        gap_above(row, prev)
    };
    let entrance = entrance(row, state, window, cx);
    let body = match &row.kind {
        RowKind::User {
            text,
            queued,
            event_id,
        } => {
            let bubble = messages::user_bubble(
                &row.key,
                text,
                queued.as_ref(),
                &mut state.message,
                window,
                cx,
            );
            match event_id {
                Some(event) if ctx.other_branches > 0 => {
                    let link = messages::branches_link(event, ctx.other_branches);
                    v_flex()
                        .w_full()
                        .gap_1()
                        .child(bubble)
                        .child(link)
                        .into_any_element()
                }
                _ => bubble,
            }
        }
        RowKind::Text {
            text, streaming, ..
        } => messages::assistant_text(
            &row.key,
            &ctx.conversation_id,
            row.version,
            text,
            *streaming,
            None,
            state,
            window,
            cx,
        ),
        RowKind::ThinkingGroup {
            parts,
            streaming,
            redacted,
        } => messages::thinking_group(
            &row.key.id_string(),
            parts,
            *streaming,
            *redacted,
            Some(0),
            false,
            &mut state.message,
            &ctx.settled,
            window,
            cx,
        ),
        RowKind::Tool(tool) => {
            let ctx = ToolContext {
                id: row.key.id_string(),
                version: row.version,
                on_settled: Some(ctx.settled.clone()),
                cwd: ctx.cwd.clone(),
                conversation_id: ctx.conversation_id.clone(),
                collapsible: false,
            };
            slots::card(cx, |cx| tools::render(tool, &ctx, window, cx))
        }
        RowKind::Fold(fold) => {
            super::fold::render(row, &fold.members, &mut state.fold, ctx, window, cx)
        }
        RowKind::Compaction(n) | RowKind::RunStatus(n) | RowKind::Task(n) | RowKind::System(n) => {
            slots::card(cx, |cx| notices::notice(&row.key.id_string(), n, cx))
        }
        RowKind::ToolError(message) => slots::card(cx, |cx| {
            notices::tool_error(&row.key.id_string(), message, cx)
        }),
        RowKind::Activity(activity) => activity::render(
            &mut state.activity,
            &row.key.id_string(),
            activity,
            &ctx.settled,
            window,
            cx,
        ),
    };
    div()
        .id(ElementId::Name(row.key.id_string().into()))
        .w_full()
        .px(CONTENT_INSET)
        .pt(top)
        .when_some(entrance, |el, frame| {
            el.relative().top(px(frame.rise)).opacity(frame.opacity)
        })
        .child(body)
        .into_any_element()
}

/// The one-shot entrance of a row created live (`transcript-live-enter`):
/// opacity and a rise, shorter or none in dense bursts (`MotionBudget`).
pub struct Entrance {
    presence: PresenceState,
    profile: MotionProfile,
}

/// The entrance budget of the transcript: rows arriving together share it.
struct EntranceBudget {
    budget: MotionBudget,
    epoch: Instant,
}

impl Default for EntranceBudget {
    fn default() -> Self {
        Self {
            budget: MotionBudget::new(),
            epoch: Instant::now(),
        }
    }
}

impl Global for EntranceBudget {}

/// Whether a new row of this kind animates in (`entranceEligible`): live
/// text and reasoning, notices that arrive mid-run, and drafting tool calls.
fn entrance_eligible(kind: &RowKind) -> bool {
    match kind {
        RowKind::Text { streaming, .. } | RowKind::ThinkingGroup { streaming, .. } => *streaming,
        RowKind::Task(_) | RowKind::System(_) | RowKind::RunStatus(_) | RowKind::Compaction(_) => {
            true
        }
        RowKind::Tool(tool) => tool.status == crate::transcript::ToolStatus::Drafting,
        _ => false,
    }
}

/// This frame of the row's entrance, if one plays. Rows loaded with the
/// conversation start entered; a row created live claims a profile the
/// first time it is shown.
fn entrance(
    row: &Row,
    state: &mut RowState,
    window: &mut Window,
    cx: &mut App,
) -> Option<PresenceFrame> {
    let now = Instant::now();
    let reduce = cx.reduce_motion();
    if !state.entered {
        state.entered = true;
        if entrance_eligible(&row.kind) && !reduce {
            let budget = cx.default_global::<EntranceBudget>();
            let at = now.saturating_duration_since(budget.epoch);
            state.entrance = Some(Entrance {
                presence: PresenceState::default(),
                profile: budget.budget.claim(at),
            });
        }
    }
    let entrance = state.entrance.as_mut()?;
    let frame = entrance
        .presence
        .frame(now, true, true, entrance.profile, Duration::ZERO, reduce);
    if frame.animating {
        nerve_ui::perf_count!("transcript.animation_frame");
        window.request_animation_frame();
    } else {
        state.entrance = None;
    }
    Some(frame)
}
