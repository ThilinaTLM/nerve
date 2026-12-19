//! One renderer per row kind. Kinds owned by later work packages render a
//! plain placeholder with the row's content.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ElementId, Global, InteractiveElement, IntoElement, ParentElement, Styled,
    Window, div, prelude::FluentBuilder, px, rems,
};
use nerve_ui::motion::{MotionBudget, MotionProfile, PresenceFrame, PresenceState};
use nerve_ui::style::CONTENT_INSET;

use super::cache::RowState;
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
    /// The member a fold took in a moment ago, which its fold animates.
    pub absorbing: Option<crate::transcript::rows::RowKey>,
    /// The transcript's list (expanding a row away from the end pauses
    /// following first).
    pub list: gpui::ListState,
}

/// The row inside the transcript column, with an element id from its key (never
/// from the list index) so element state follows the row.
pub fn render_row(
    row: &Row,
    ix: usize,
    state: &mut RowState,
    ctx: &RowContext,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    // The activity row opens and closes with its own spacing, so a closed
    // row takes no space at all.
    let is_activity = matches!(row.kind, RowKind::Activity(_));
    let (top, bottom) = match (ix, is_activity) {
        (0, _) => (rems(1.), rems(0.25)),
        (_, true) => (rems(0.), rems(0.)),
        _ => (rems(0.25), rems(0.25)),
    };
    let entrance = entrance(row, state, window, cx);
    let body = match &row.kind {
        RowKind::User { text, queued, .. } => messages::user_bubble(
            &row.key,
            text,
            queued.as_ref(),
            &mut state.message,
            window,
            cx,
        ),
        RowKind::Text {
            text, streaming, ..
        } => messages::assistant_text(
            &row.key,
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
            true,
            &mut state.message,
            &ctx.settled,
            window,
            cx,
        ),
        RowKind::Tool(tool) => tools::render(
            tool,
            &ToolContext {
                id: row.key.id_string(),
                version: row.version,
                on_settled: Some(ctx.settled.clone()),
                cwd: ctx.cwd.clone(),
                conversation_id: ctx.conversation_id.clone(),
                collapsible: false,
            },
            window,
            cx,
        ),
        RowKind::Fold(fold) => {
            super::fold::render(row, &fold.members, &mut state.fold, ctx, window, cx)
        }
        RowKind::Compaction(n) | RowKind::RunStatus(n) | RowKind::Task(n) | RowKind::System(n) => {
            notices::notice(&row.key.id_string(), n, cx)
        }
        RowKind::ToolError(message) => notices::tool_error(&row.key.id_string(), message, cx),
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
        .pb(bottom)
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
        crate::dev::frame_stats::count_animation_frame();
        window.request_animation_frame();
    } else {
        state.entrance = None;
    }
    Some(frame)
}
