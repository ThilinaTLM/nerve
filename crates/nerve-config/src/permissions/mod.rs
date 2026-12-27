//! Permission configuration: the files, their warnings, the policy of a conversation and the
//! admission of its tool calls.

mod editor;
pub(crate) mod files;
mod source;
mod warnings;
mod write;

pub use editor::RuleTarget;
pub use files::{FileReport, Identity, rule_set_dir};
pub use source::*;
pub use write::{NewRule, trust_shipped_user_overlay};

#[cfg(test)]
pub(crate) use source::tests;
