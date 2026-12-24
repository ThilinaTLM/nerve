//! What a home is: its layout on disk and its manifest.

mod layout;
mod manifest;

pub use layout::{HomeInspection, inspect_home, is_fresh_home};
pub use manifest::{AdmissionKind, HomeClass, LedgerEntry, Manifest};
