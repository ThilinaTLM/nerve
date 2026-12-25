//! What a daemon that could not open its storage says and offers (the web's
//! `StartupErrorView.svelte` and `server-lifecycle.ts`, and the Electron
//! shell's page for a home it cannot open). Drawn by `shell/startup_failure`.

use nerve_client::VERSION;
use nerve_client::contracts::{
    ServerLifecycle, ServerLifecycleDiscardable as Discardable, ServerLifecycleDiscardableKind,
    ServerLifecycleFailure,
};

use crate::capabilities::capabilities;

/// The code after a rollback (contracts' `MIGRATION_ROLLED_BACK`). The daemon
/// must be quit, or it would upgrade the restored data again.
const ROLLED_BACK: &str = "MIGRATION_ROLLED_BACK";
/// The start of a message about a home the daemon refuses to upgrade
/// (contracts' `HomeAdmissionError`), then the kind and `]`.
const ADMISSION: &str = "[NERVE_HOME_ADMISSION:";

/// Which recovery screen a failure calls for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    RolledBack,
    /// Only the listed items failed; the upgrade can go on without them.
    Discardable,
    /// The home is from before the oldest version that can be upgraded.
    HomeTooOld,
    /// The home's metadata is damaged or unknown.
    HomeDamaged,
    Generic,
}

impl FailureKind {
    pub fn of(lifecycle: &ServerLifecycle) -> Self {
        let Some(failure) = &lifecycle.failure else {
            return Self::Generic;
        };
        if failure.code == ROLLED_BACK {
            Self::RolledBack
        } else if let Some(kind) = Self::of_refusal(&failure.message) {
            kind
        } else if failure.discardable.as_ref().is_none_or(Vec::is_empty) {
            Self::Generic
        } else {
            Self::Discardable
        }
    }

    /// The kind of a message that refuses the home.
    pub fn of_refusal(message: &str) -> Option<Self> {
        let (_, admission) = message.split_once(ADMISSION)?;
        Some(if admission.starts_with("too_old]") {
            Self::HomeTooOld
        } else {
            Self::HomeDamaged
        })
    }

    /// What a refused home says, with no lifecycle to add to it.
    pub fn refusal_summary(self) -> &'static str {
        match self {
            Self::HomeTooOld => {
                "To keep your conversation history, run Nerve 0.34.1 once, then reopen this version."
            }
            _ => "The home metadata is damaged or unrecognized.",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::RolledBack => "Your previous data was restored",
            Self::Discardable => "Some data couldn't be upgraded",
            Self::HomeTooOld => "This Nerve home needs an older upgrade",
            Self::HomeDamaged => "This Nerve home could not be opened",
            Self::Generic => "Nerve couldn't start",
        }
    }

    pub fn summary(self, lifecycle: &ServerLifecycle) -> String {
        let failure = lifecycle.failure.as_ref();
        match self {
            Self::RolledBack => {
                "Nerve undid the upgrade and your data is back to how it was.".into()
            }
            Self::Discardable => {
                let one =
                    failure.is_some_and(|f| f.discardable.as_ref().is_some_and(|d| d.len() == 1));
                let restore = failure.is_some_and(can_roll_back);
                format!(
                    "Nerve can continue without {}. Review {} below{}.",
                    if one { "this item" } else { "these items" },
                    if one { "it" } else { "them" },
                    if restore {
                        ", or restore your previous data"
                    } else {
                        ""
                    }
                )
            }
            Self::HomeTooOld => "To keep your conversation history, run Nerve 0.34.1 once, then \
                reopen this version."
                .into(),
            Self::HomeDamaged => "The home metadata is damaged or unrecognized.".into(),
            // The daemon adds where the report is; the details show that.
            Self::Generic => failure
                .map_or(&lifecycle.message, |f| &f.message)
                .split("\nMigration failure report: ")
                .next()
                .unwrap_or_default()
                .into(),
        }
    }

    /// What to do next, when no button does it. `owned`: this app started the
    /// daemon, which stops with it.
    pub fn next_step(self, owned: bool) -> Option<&'static str> {
        match self {
            Self::RolledBack if owned => {
                Some("Quit Nerve, then install and open the previous version.")
            }
            Self::RolledBack => Some("Stop the Nerve server, then start the previous version."),
            Self::HomeTooOld | Self::HomeDamaged => Some(
                "To start with an empty home instead, quit Nerve, move or delete this folder, \
                 then open Nerve again.",
            ),
            Self::Discardable | Self::Generic => None,
        }
    }

    /// Whether the home folder itself is the problem.
    pub fn is_home(self) -> bool {
        matches!(self, Self::HomeTooOld | Self::HomeDamaged)
    }
}

pub fn can_roll_back(failure: &ServerLifecycleFailure) -> bool {
    failure.rollback_available == Some(true)
}

/// Why a rollback the user asked for did not work: the daemon then reports
/// the first failure again with this message.
pub fn rollback_error(failure: &ServerLifecycleFailure) -> Option<&str> {
    let message = failure.message.as_str();
    message.starts_with("Rollback failed").then_some(message)
}

/// The items an upgrade can go on without, by kind, and what that is called.
pub struct DiscardPlan<'a> {
    pub conversations: Vec<&'a Discardable>,
    pub files: Vec<&'a Discardable>,
}

impl<'a> DiscardPlan<'a> {
    pub fn new(items: &'a [Discardable]) -> Self {
        let (conversations, files) = items
            .iter()
            .partition(|item| item.kind == ServerLifecycleDiscardableKind::Conversation);
        Self {
            conversations,
            files,
        }
    }

    pub fn action(&self) -> String {
        let count = |n: usize, one: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {one}s"),
        };
        match (self.conversations.len(), self.files.len()) {
            (0, files) => format!("Set aside {} and continue", count(files, "file")),
            (conversations, 0) => {
                format!(
                    "Set aside {} and continue",
                    count(conversations, "conversation")
                )
            }
            _ => "Set aside and continue".into(),
        }
    }

    /// The confirmation's title and button.
    pub fn confirmation(&self) -> (&'static str, &'static str) {
        if self.conversations.is_empty() {
            ("Reset to defaults?", "Reset and continue")
        } else {
            ("Continue without these items?", "Set aside and continue")
        }
    }
}

/// The failure as text to send to someone who can help.
pub fn diagnostics(lifecycle: &ServerLifecycle) -> String {
    let mut lines = Vec::new();
    let mut add = |label: &str, value: Option<&str>| {
        lines.extend(value.map(|value| format!("{label}{value}")));
    };
    match &lifecycle.failure {
        Some(failure) => {
            add("", Some(&failure.message));
            add("Code: ", Some(&failure.code));
            add("Phase: ", failure.phase.as_deref());
            add("Step: ", failure.step.as_deref());
            add("Report: ", failure.report_path.as_deref());
        }
        None => add("", Some(&lifecycle.message)),
    }
    add("Version: ", Some(&lifecycle.version));
    add("Started: ", Some(&lifecycle.started_at));
    lines.join("\n")
}

/// What to do about a daemon of another version.
pub fn wrong_version(server: &str) -> String {
    if capabilities().local_files {
        format!(
            "A Nerve daemon from version {server} is already running for this home, but this app \
             is version {VERSION}. Quit the other Nerve first, then open this one again."
        )
    } else {
        format!(
            "The server is Nerve {server}, but this page is version {VERSION}. Update the older \
             one, then reload this page."
        )
    }
}

#[cfg(test)]
#[path = "tests/startup_failure.rs"]
mod tests;
