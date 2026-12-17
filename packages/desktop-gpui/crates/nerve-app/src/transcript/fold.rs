//! Tool folds: data and pacing constants from `tool-fold.ts`. The fold
//! behaviour (grouping settled calls, live absorb pacing) is built in WP6.
#![allow(dead_code)]

use std::time::Duration;

/// The latest turn keeps this many recent tool calls as full cards.
pub const RECENT_TOOL_CALLS: usize = 3;

/// Tools that carry the user's own input stay visible in every turn.
pub const ALWAYS_VISIBLE_TOOLS: [&str; 2] = ["ask_user", "plan_present"];

/// Pacing of the recent window (`ABSORB_PACING`), driven by view timers.
pub struct AbsorbPacing {
    /// Least time a call shows as a full card before it may fold.
    pub min_dwell: Duration,
    /// Bounds of the gap between two absorptions, which follows arrivals.
    pub min_gap: Duration,
    pub max_gap: Duration,
    /// Gap while draining a burst.
    pub burst_gap: Duration,
    /// More members waiting than this is a burst.
    pub burst_backlog: usize,
    /// After a run ends, the last calls stay this long, then drain a `min_gap` apart.
    pub end_linger: Duration,
}

pub const ABSORB_PACING: AbsorbPacing = AbsorbPacing {
    min_dwell: Duration::from_millis(2500),
    min_gap: Duration::from_millis(700),
    max_gap: Duration::from_millis(2000),
    burst_gap: Duration::from_millis(250),
    burst_backlog: RECENT_TOOL_CALLS,
    end_linger: Duration::from_millis(1500),
};
