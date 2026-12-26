//! What a home is: its layout on disk and its manifest.

mod layout;
mod ledger;
mod manifest;
mod prepare;
mod reports;

pub use ledger::{ReleasedStep, plan, read_manifest, released_steps};
pub use prepare::{Home, Prepared};
pub use reports::{
    Discardable, FailureReport, LifecycleFailure, classify_failure, dismiss_report, failure_report,
    is_step_id, unseen_upgrade_reports,
};

pub use layout::{HomeInspection, inspect_home, is_fresh_home};
pub use manifest::{AdmissionKind, HomeClass, LedgerEntry, Manifest};
