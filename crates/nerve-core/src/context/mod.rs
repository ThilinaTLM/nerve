//! What the model sees of a history: projection, tool output clearing and token estimates.

pub mod clearing;
pub mod estimate;
mod load;
pub mod projection;

pub use clearing::{ClearingPolicy, clearing_policy};
pub use estimate::{estimate_message_tokens, estimate_path_usage, estimate_retained_tokens};
pub use projection::{
    Projected, ProjectionOptions, SUMMARY_PREFIX, SUMMARY_SUFFIX, build_model_messages,
    project_model_messages, select_context_events,
};
