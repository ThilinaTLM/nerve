//! What a cleanup deletes (the web's `storage-cleanup.ts`). The request names
//! only what is selected here.

use nerve_client::contracts::{StorageCleanupTarget, StorageCleanupTargetUsage};
use serde_json::{Map, Value};

use StorageCleanupTarget as Target;

pub const TARGETS: [Target; 6] = [
    Target::Conversations,
    Target::DatedLogs,
    Target::RotatedEventLog,
    Target::CrashReports,
    Target::Cache,
    Target::Tmp,
];

const DEFAULT_CONVERSATION_DAYS: &str = "30";
const DEFAULT_LOG_DAYS: &str = "14";

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    selected: Vec<Target>,
    /// Ages as typed in their fields.
    pub conversation_days: String,
    pub log_days: String,
}

impl Selection {
    pub fn empty() -> Self {
        Self {
            selected: Vec::new(),
            conversation_days: DEFAULT_CONVERSATION_DAYS.into(),
            log_days: DEFAULT_LOG_DAYS.into(),
        }
    }

    /// Everything except conversations.
    pub fn recommended() -> Self {
        Self {
            selected: TARGETS[1..].to_vec(),
            ..Self::empty()
        }
    }

    /// Only `target`, with the default ages.
    pub fn only(target: Target) -> Self {
        Self {
            selected: vec![target],
            ..Self::empty()
        }
    }

    /// Everything, keeping the ages already typed if they are valid.
    pub fn all(&self) -> Self {
        let keep = |typed: &str, default: &str| match valid_days(typed) {
            Some(days) => days.to_string(),
            None => default.to_string(),
        };
        Self {
            selected: TARGETS.to_vec(),
            conversation_days: keep(&self.conversation_days, DEFAULT_CONVERSATION_DAYS),
            log_days: keep(&self.log_days, DEFAULT_LOG_DAYS),
        }
    }

    pub fn has(&self, target: Target) -> bool {
        self.selected.contains(&target)
    }

    pub fn toggle(&mut self, target: Target) {
        if self.has(target) {
            self.selected.retain(|t| *t != target);
        } else {
            self.selected.push(target);
        }
    }

    pub fn targets(&self) -> impl Iterator<Item = Target> {
        TARGETS.into_iter().filter(|t| self.has(*t))
    }

    pub fn error(&self) -> Option<&'static str> {
        if self.has(Target::Conversations) && valid_days(&self.conversation_days).is_none() {
            return Some("Conversation age must be a whole number from 1 to 3650.");
        }
        if self.has(Target::DatedLogs) && valid_days(&self.log_days).is_none() {
            return Some("Log age must be a whole number from 1 to 3650.");
        }
        None
    }

    /// The `storage.cleanup` parameters; `None` when nothing is selected or
    /// an age is invalid.
    pub fn request(&self) -> Option<Value> {
        if self.error().is_some() {
            return None;
        }
        let mut request = Map::new();
        for target in self.targets() {
            let (key, value) = match target {
                Target::Conversations => (
                    "conversationsOlderThanDays",
                    valid_days(&self.conversation_days)?.into(),
                ),
                Target::DatedLogs => ("logsOlderThanDays", valid_days(&self.log_days)?.into()),
                Target::RotatedEventLog => ("truncateEventLog", true.into()),
                Target::CrashReports => ("clearCrashReports", true.into()),
                Target::Cache => ("clearCache", true.into()),
                Target::Tmp => ("clearTmp", Value::Bool(true)),
            };
            request.insert(key.into(), value);
        }
        (!request.is_empty()).then_some(Value::Object(request))
    }

    /// Bytes the selection frees, and whether that is only an upper bound.
    pub fn footprint(&self, usage: &[StorageCleanupTargetUsage]) -> (u64, bool) {
        usage
            .iter()
            .filter(|u| self.has(u.target))
            .fold((0, false), |(bytes, up_to), u| {
                (bytes + u.bytes, up_to || u.estimate.to_string() != "exact")
            })
    }
}

/// A whole number of days from 1 to 3650.
pub fn valid_days(typed: &str) -> Option<u32> {
    typed
        .trim()
        .parse()
        .ok()
        .filter(|days| (1..=3650).contains(days))
}

#[cfg(test)]
#[path = "tests/cleanup.rs"]
mod tests;
