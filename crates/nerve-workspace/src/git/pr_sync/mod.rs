//! GitHub pull request polling and its ephemeral snapshots. State is keyed by
//! GitHub repository (`host/owner/name`): worktrees, clones and projects of one
//! remote share a snapshot and a polling schedule, and every repository of a
//! host shares one rate limit budget. Clients address `(project, repo path)`.

mod budget;
mod checks;
mod fetch;
mod policy;
mod reference;
mod service;
mod source;

pub use budget::{RateBudget, rate_limit_backoff};
pub use policy::{
    PrDemand, PrDiff, ProbePolicy, Tier, WatchRegistry, diff_prs, next_pr_probe, retain_prs,
    shown_prs, unsettled_prs, with_branch_demand,
};
pub use reference::{CreatedPr, created_pr_reference};
pub use service::{CachedOpenPrs, Clock, PrSyncService};
pub use source::PrSource;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
