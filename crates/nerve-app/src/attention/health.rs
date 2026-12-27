//! The bell's system notices about files that do not work: the daemon's own
//! settings files and a project's `.nerve` files (the web's
//! `SettingsHealthItem.svelte`, `ProjectConfigurationHealthItem.svelte` and
//! `project-configuration-message.ts`). The project half is read by the
//! launches model, which already follows it.

use nerve_client::contracts::SettingsHealth;

use crate::launches::types::ConfigIssue;

/// The settings notice as last read. A failed request keeps what is shown;
/// only a successful read clears it.
#[derive(Default)]
pub struct SettingsNotice {
    pub health: Option<SettingsHealth>,
    pub pending: bool,
    pub error: Option<String>,
}

impl SettingsNotice {
    pub fn invalid(&self) -> usize {
        self.health.as_ref().map_or(0, |h| h.invalid.len())
    }

    /// The bell warns while this holds.
    pub fn shown(&self) -> bool {
        self.invalid() > 0 || self.error.is_some()
    }

    /// Starts a request; false while one is in flight.
    pub fn begin(&mut self) -> bool {
        if self.pending {
            return false;
        }
        self.pending = true;
        self.error = None;
        true
    }

    pub fn finish(&mut self, result: Result<SettingsHealth, String>) {
        self.pending = false;
        match result {
            Ok(health) => self.health = Some(health),
            Err(e) => self.error = Some(e),
        }
    }
}

/// What an invalid settings file means until it is repaired.
pub fn settings_context(id: &str) -> &'static str {
    if id == "permissions" {
        "Tool execution is blocked until repaired"
    } else {
        "Using defaults until repaired"
    }
}

/// The reset confirmation's title and description.
pub fn settings_reset_copy(id: &str) -> (String, String) {
    let policy = if id == "permissions" {
        " Resetting permission settings changes the policy for the next execution."
    } else {
        ""
    };
    (
        format!("Reset {id} to defaults?"),
        format!(
            "This changes the active settings. The original file will be kept in quarantine.{policy}"
        ),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueAction {
    OpenFile,
    OpenFolder,
    Reload,
    Reset,
    RemoveOld,
    /// Acknowledges a migrated file (a reload).
    Dismiss,
}

impl IssueAction {
    pub fn label(self) -> &'static str {
        match self {
            IssueAction::OpenFile => "Open file",
            IssueAction::OpenFolder => "Open folder",
            IssueAction::Reload => "Reload",
            IssueAction::Reset => "Reset",
            IssueAction::RemoveOld => "Remove old files",
            IssueAction::Dismiss => "Dismiss",
        }
    }
}

/// The buttons of one issue, in order.
pub fn issue_actions(issue: &ConfigIssue) -> Vec<IssueAction> {
    use IssueAction as A;
    match issue.classification.as_str() {
        "migrated" => vec![A::Dismiss],
        "legacy" => vec![A::OpenFolder, A::Reload, A::RemoveOld],
        "corrupted" if issue.reset_offered => vec![A::OpenFile, A::Reload, A::Reset],
        _ => vec![A::OpenFile, A::Reload],
    }
}

/// The confirmation of a reset or of removing old files: title, description
/// and confirm label.
pub fn issue_reset_copy(issue: &ConfigIssue) -> (String, String, &'static str) {
    if issue.classification == "legacy" {
        (
            "Remove old files?".into(),
            "Move the listed old project settings to home quarantine. Nothing will be imported, and current settings will not change.".into(),
            "Remove old files",
        )
    } else {
        (
            format!("Reset {}?", issue.label.to_lowercase()),
            format!(
                "{} The original file is kept in quarantine.",
                issue.reset_description
            ),
            "Reset",
        )
    }
}

#[cfg(test)]
#[path = "tests/health.rs"]
mod tests;
