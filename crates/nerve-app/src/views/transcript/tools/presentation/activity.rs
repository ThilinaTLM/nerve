//! A call's lifecycle as the card shows it: the visual stage, status glyph,
//! lead chip (drafting → clock → duration) and which sections mount. Ported
//! from `tools/views/tool-activity-state.ts` and `cards/lead-chip.ts`.

use chrono::DateTime;

use super::arguments::{ArgRegion, Placeholder};
use super::chips::{Chip, Tone, format_clock, format_final_duration};
use super::view::ToolView;
use crate::transcript::rows::{ToolRow, ToolStatus, ToolSupervision};

/// A call must stay queued this long before the queued indicator appears.
pub const QUEUED_INDICATOR_DELAY_MS: u64 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisualStage {
    Drafting,
    /// An open call the supervisor is still checking.
    Supervising,
    Approval,
    /// Waiting for an answer (`ask_user`, plan review).
    Interaction,
    /// Approved and durably queued; not yet dispatched.
    Queued,
    Executing,
    Completed,
    Cancelled,
    Failed,
    OutcomeUnknown,
}

pub fn visual_stage(row: &ToolRow) -> VisualStage {
    if row.outcome_unknown {
        return VisualStage::OutcomeUnknown;
    }
    match row.status {
        ToolStatus::Drafting => VisualStage::Drafting,
        ToolStatus::AwaitingApproval => VisualStage::Approval,
        ToolStatus::AwaitingInput => VisualStage::Interaction,
        ToolStatus::Pending if row.supervising => VisualStage::Supervising,
        ToolStatus::Pending => VisualStage::Queued,
        ToolStatus::Running => VisualStage::Executing,
        ToolStatus::Completed => VisualStage::Completed,
        ToolStatus::Cancelled => VisualStage::Cancelled,
        ToolStatus::Failed | ToolStatus::Denied => VisualStage::Failed,
    }
}

/// Auto-approved calls pass through `queued` within a frame or two; they read
/// as executing until the wait is long enough to mean something.
pub fn visible_stage(stage: VisualStage, queued_visible: bool) -> VisualStage {
    if stage == VisualStage::Queued && !queued_visible {
        VisualStage::Executing
    } else {
        stage
    }
}

/// The glyph of a card header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// Drafting, checking or running.
    Spinner,
    /// Waiting for the user.
    Question,
    /// Approved and queued, or work that outlived the call.
    Queued,
    Check,
    Cross,
    /// Cancelled: a muted cross.
    CrossMuted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub glyph: Glyph,
    pub tone: Tone,
    /// An accessible name for stages the glyph alone does not carry.
    pub label: Option<&'static str>,
}

/// Header overrides of stages the tool status does not carry.
fn stage_indicator(stage: VisualStage) -> Option<(Tone, bool, bool, &'static str)> {
    // (tone, pulse, pending glyph, label)
    match stage {
        VisualStage::Supervising => Some((Tone::Info, true, false, "Checking")),
        VisualStage::Queued => Some((Tone::Info, false, true, "Approved · queued")),
        VisualStage::Cancelled => Some((Tone::Warning, false, false, "Cancelled")),
        VisualStage::OutcomeUnknown => Some((Tone::Warning, false, false, "Outcome unknown")),
        _ => None,
    }
}

/// Tone and pulse from the call status and result (`statusDot`).
fn status_dot(row: &ToolRow, view: &ToolView) -> (Tone, bool) {
    match row.status {
        ToolStatus::Failed | ToolStatus::Denied => return (Tone::Destructive, false),
        ToolStatus::Cancelled => return (Tone::Warning, false),
        ToolStatus::Running => return (Tone::Info, true),
        ToolStatus::Pending => return (Tone::Info, false),
        ToolStatus::AwaitingApproval | ToolStatus::AwaitingInput => return (Tone::Warning, true),
        ToolStatus::Drafting => return (Tone::Info, true),
        ToolStatus::Completed => {}
    }
    let failed = match view {
        ToolView::Bash(v) => v.exit_code.is_some_and(|c| c != 0),
        ToolView::Python(v) => v.exit_code.is_some_and(|c| c != 0),
        ToolView::QuickScript(v) => v.status.as_deref().is_some_and(|s| s != "completed"),
        _ => false,
    };
    if failed {
        (Tone::Destructive, false)
    } else {
        (Tone::Success, false)
    }
}

/// The header status of a call. `background` marks a bash call promoted to a
/// background task: finished for the agent, unfinished for the reader.
pub fn status_of(row: &ToolRow, view: &ToolView, stage: VisualStage, background: bool) -> Status {
    let (mut tone, mut pulse) = status_dot(row, view);
    let mut pending = false;
    let mut label = None;
    if let Some((t, p, g, l)) = stage_indicator(stage) {
        tone = t;
        pulse = p;
        pending = g;
        label = Some(l);
    } else if background {
        tone = Tone::Warning;
        pulse = false;
        pending = true;
    }
    let glyph = if pending {
        Glyph::Queued
    } else {
        match (tone, pulse) {
            (Tone::Destructive, _) => Glyph::Cross,
            (Tone::Warning, true) => Glyph::Question,
            (Tone::Warning, false) => Glyph::CrossMuted,
            (_, true) => Glyph::Spinner,
            (Tone::Success, false) => Glyph::Check,
            (_, false) => Glyph::Check,
        }
    };
    Status { glyph, tone, label }
}

// --- lead chip --------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeadStage {
    Drafting,
    Supervising,
    Approval,
    Queued,
    WaitingForUser,
    Running,
    Completed,
    Failed,
    Denied,
    Cancelled,
    Dismissed,
    OutcomeUnknown,
}

pub fn lead_stage_for(stage: VisualStage, status: ToolStatus, dismissed: bool) -> LeadStage {
    if dismissed && stage == VisualStage::Completed {
        return LeadStage::Dismissed;
    }
    match stage {
        VisualStage::Drafting => LeadStage::Drafting,
        VisualStage::Supervising => LeadStage::Supervising,
        VisualStage::Approval => LeadStage::Approval,
        VisualStage::Interaction => LeadStage::WaitingForUser,
        VisualStage::Queued => LeadStage::Queued,
        VisualStage::Executing => LeadStage::Running,
        VisualStage::Completed => LeadStage::Completed,
        VisualStage::Cancelled => LeadStage::Cancelled,
        VisualStage::Failed if status == ToolStatus::Denied => LeadStage::Denied,
        VisualStage::Failed => LeadStage::Failed,
        VisualStage::OutcomeUnknown => LeadStage::OutcomeUnknown,
    }
}

pub const LEAD_CHIP_KEY: &str = "lead";
pub const RISK_CHIP_KEY: &str = "risk";

/// The card's one lifecycle chip. It morphs in place from the first frame, so
/// the footer never pops in: drafting → checking → needs approval → queued →
/// live clock → final duration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeadInput {
    pub stage: LeadStage,
    /// Execution start, milliseconds since the epoch.
    pub started_ms: Option<i64>,
    pub settled_ms: Option<i64>,
}

impl LeadInput {
    /// The chip at `now_ms`; only a running call's clock depends on it.
    pub fn chip(&self, now_ms: i64) -> Chip {
        let key = LEAD_CHIP_KEY;
        let duration = || match (self.started_ms, self.settled_ms) {
            (Some(start), Some(end)) => Some(format_final_duration((end - start) as f64)),
            _ => None,
        };
        match self.stage {
            LeadStage::Drafting => Chip::keyed(key, "drafting"),
            LeadStage::Supervising => Chip::keyed(key, "checking"),
            LeadStage::Approval => Chip::keyed(key, "needs approval").tone(Tone::Warning),
            LeadStage::Queued => Chip::keyed(key, "queued").tone(Tone::Info),
            LeadStage::WaitingForUser => Chip::keyed(key, "waiting for you").tone(Tone::Warning),
            LeadStage::Running => Chip::keyed(
                key,
                format_clock(self.started_ms.map_or(0., |s| (now_ms - s) as f64)),
            )
            .tone(Tone::Info),
            LeadStage::Completed => {
                Chip::keyed(key, duration().unwrap_or_else(|| "completed".into()))
            }
            LeadStage::Failed => match duration() {
                Some(text) => Chip::keyed(key, text),
                None => Chip::keyed(key, "failed").tone(Tone::Destructive),
            },
            LeadStage::Denied => Chip::keyed(key, "denied").tone(Tone::Destructive),
            LeadStage::Cancelled => Chip::keyed(key, "cancelled").tone(Tone::Warning),
            LeadStage::Dismissed => Chip::keyed(key, "dismissed").tone(Tone::Warning),
            LeadStage::OutcomeUnknown => {
                Chip::keyed(key, "outcome unknown").tone(Tone::Warning)
            }
        }
    }

    /// The running clock ticks; nothing else changes with time.
    pub fn ticking(&self) -> bool {
        self.stage == LeadStage::Running
    }
}

/// The supervisor's risk chip, once approval was required; it persists.
pub fn risk_chip(supervision: Option<&ToolSupervision>) -> Option<Chip> {
    let supervision = supervision.filter(|s| s.needs_approval)?;
    let risk = supervision.effective_risk.as_deref()?;
    let tone = if matches!(risk, "destructive" | "secret") {
        Tone::Destructive
    } else {
        Tone::Warning
    };
    Some(Chip::keyed(RISK_CHIP_KEY, risk.replace('_', " ")).tone(tone))
}

pub fn parse_ms(text: Option<&str>) -> Option<i64> {
    DateTime::parse_from_rfc3339(text?)
        .ok()
        .map(|t| t.timestamp_millis())
}

/// Start and settle time of a call (`toolCallTiming`).
pub fn timing(row: &ToolRow) -> (Option<i64>, Option<i64>) {
    (
        parse_ms(row.started_at.as_deref()),
        parse_ms(row.finished_at.as_deref()),
    )
}

// --- sections ---------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultMode {
    None,
    Placeholder,
    Output,
}

/// Which regions of the card mount. The body is stacked sections, not one
/// switched mode, so big content stays mounted across state changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sections {
    /// The persistent argument section (command, diffs, content).
    pub argument_visible: bool,
    pub approval: bool,
    pub result_mode: ResultMode,
    pub error_visible: bool,
    pub footer_visible: bool,
}

pub struct SectionsInput {
    pub status: ToolStatus,
    pub region: ArgRegion,
    pub has_argument_body: bool,
    pub has_durable_body: bool,
    pub has_approval: bool,
    /// ask_user or plan review: their views own body and actions.
    pub interactive: bool,
    pub placeholder: Option<Placeholder>,
    pub footer_items: usize,
    pub has_details_action: bool,
    pub has_error: bool,
}

pub fn derive_sections(input: &SectionsInput) -> Sections {
    let drafting = input.status == ToolStatus::Drafting;
    let terminal_failure = matches!(
        input.status,
        ToolStatus::Failed | ToolStatus::Denied | ToolStatus::Cancelled
    );
    let in_flight = input.status == ToolStatus::Running;
    let idle_non_terminal = input.status == ToolStatus::Pending;
    let waiting = matches!(
        input.status,
        ToolStatus::AwaitingApproval | ToolStatus::AwaitingInput
    );
    let result_mode = if drafting || terminal_failure {
        ResultMode::None
    } else if input.interactive {
        ResultMode::Output
    } else if input.has_approval || waiting || (idle_non_terminal && !input.has_durable_body) {
        ResultMode::None
    } else if in_flight && !input.has_durable_body {
        if input.placeholder.is_some() {
            ResultMode::Placeholder
        } else {
            ResultMode::None
        }
    } else {
        ResultMode::Output
    };
    let result_owns_argument = result_mode == ResultMode::Output;
    let argument_visible = match input.region {
        ArgRegion::None => false,
        ArgRegion::Persistent => input.has_argument_body,
        region => {
            input.has_argument_body
                && !result_owns_argument
                && !(region == ArgRegion::UntilSettled && terminal_failure)
        }
    };
    Sections {
        argument_visible,
        approval: input.has_approval,
        result_mode,
        error_visible: terminal_failure && input.has_error,
        footer_visible: !input.interactive && (input.footer_items > 0 || input.has_details_action),
    }
}

#[cfg(test)]
#[path = "tests/activity.rs"]
mod tests;
