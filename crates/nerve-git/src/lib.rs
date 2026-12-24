//! Git reads through `gix`, CLI Git and repository lanes.

mod admission;
pub mod cancellation;
pub mod cli;
mod error;
pub mod git;
pub mod lanes;
pub mod monitor_port;
mod registry;
