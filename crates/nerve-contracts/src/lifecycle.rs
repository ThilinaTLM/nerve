//! Which status may follow which (`events/lifecycle.ts`).

use crate::ToolCallStatus;

pub const CANCELLED_TOOL_ERROR_CODE: &str = "cancelled";
/// Unexpected recovery or shutdown interrupted a tool call.
pub const INTERRUPTED_TOOL_ERROR_CODE: &str = "interrupted";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveStatus {
    Started,
    Completed,
    Failed,
}

/// Live messages and turns: only a started one ends.
pub fn live_can_transition(from: LiveStatus, to: LiveStatus) -> bool {
    from == LiveStatus::Started && to != LiveStatus::Started
}

pub fn is_terminal_tool_status(status: ToolCallStatus) -> bool {
    use ToolCallStatus as S;
    matches!(status, S::Completed | S::Denied | S::Failed | S::Cancelled)
}

/// Before a run becomes terminal, its producer settles every live tool call.
pub fn tool_call_can_transition(from: ToolCallStatus, to: ToolCallStatus) -> bool {
    use ToolCallStatus as S;
    match from {
        S::Committed => matches!(
            to,
            S::Waiting | S::Running | S::Denied | S::Failed | S::Cancelled
        ),
        S::Waiting => matches!(
            to,
            S::Committed | S::Running | S::Denied | S::Failed | S::Cancelled
        ),
        S::Running => matches!(to, S::Waiting | S::Completed | S::Failed | S::Cancelled),
        S::Completed | S::Denied | S::Failed | S::Cancelled => false,
    }
}
