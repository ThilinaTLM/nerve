//! Ignore-aware project files, content search, the completion index and the change monitor.

pub mod cancellation;
pub mod files;
mod ignore_rules;
pub mod monitor;
mod runtime;
pub mod search;
#[cfg(test)]
mod test_support;
