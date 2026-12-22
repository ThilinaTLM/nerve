//! The cleanup the daemon is running or last ran: which updates count, what
//! the page shows and the words for it (the web's `maintenance-controller.ts`
//! and `maintenance-progress.ts`).

use std::collections::HashSet;

use nerve_client::contracts::{
    MaintenanceOperation, MaintenanceOperationKind as Kind, MaintenanceOperationResult as Result_,
    MaintenanceOperationResultTargetsItemOutcome as Outcome, MaintenanceOperationStatus as Status,
    StorageCleanupTarget as Target,
};
use nerve_ui::theme::Tone;

use super::format::format_bytes;

#[derive(Default)]
pub struct Maintenance {
    operation: Option<MaintenanceOperation>,
    /// Seen running, or started here: their outcome is shown.
    observed: HashSet<String>,
    dismissed: Option<String>,
    finished: HashSet<String>,
}

impl Maintenance {
    pub fn operation(&self) -> Option<&MaintenanceOperation> {
        self.operation.as_ref()
    }

    pub fn active(&self) -> bool {
        self.operation.as_ref().is_some_and(is_active)
    }

    /// Takes a newer state, ignoring late ones. True when a cleanup has just
    /// ended, so the sizes on screen are out of date.
    pub fn apply(&mut self, next: Option<MaintenanceOperation>) -> bool {
        if let Some(current) = &self.operation {
            let stale = match &next {
                None => true,
                Some(next) if next.id == current.id => next.revision <= current.revision,
                Some(next) => next.created_at < current.created_at,
            };
            if stale {
                return false;
            }
        }
        let Some(next) = next else {
            return false;
        };
        if is_active(&next) {
            self.observed.insert(next.id.to_string());
        }
        let id = next.id.to_string();
        let ended =
            next.completed_at.is_some() && self.observed.contains(&id) && self.finished.insert(id);
        self.operation = Some(next);
        ended
    }

    /// The reply to starting a cleanup here.
    pub fn started(&mut self, operation: MaintenanceOperation) -> bool {
        self.observed.insert(operation.id.to_string());
        self.apply(Some(operation))
    }

    pub fn dismiss(&mut self) {
        self.dismissed = self.operation.as_ref().map(|o| o.id.to_string());
    }

    /// The running operation, or a finished storage cleanup until dismissed.
    pub fn shown(&self) -> Option<&MaintenanceOperation> {
        let operation = self.operation.as_ref()?;
        let id = operation.id.to_string();
        (is_active(operation)
            || (operation.kind == Kind::StorageCleanup
                && self.observed.contains(&id)
                && self.dismissed.as_ref() != Some(&id)
                && operation.completed_at.is_some()))
        .then_some(operation)
    }
}

pub fn is_active(operation: &MaintenanceOperation) -> bool {
    matches!(
        operation.status,
        Status::Queued | Status::Running | Status::Cancelling
    )
}

pub fn target_label(target: Target) -> &'static str {
    match target {
        Target::Conversations => "Old conversations",
        Target::DatedLogs => "Dated logs",
        Target::RotatedEventLog => "Rotated event log",
        Target::CrashReports => "Crash reports",
        Target::Cache => "Cache",
        Target::Tmp => "Temporary files",
    }
}

fn stage_label(stage: &str) -> &str {
    match stage {
        "stopping_agents" => "Checking and stopping agents",
        "events" => "Deleting events",
        "leaves" => "Deleting agent context leaves",
        "parent_links" => "Detaching parent links",
        "record_projections" => "Deleting history projections",
        "tool_projections" => "Deleting tool projections",
        "records" => "Deleting history records",
        "snapshots" => "Deleting snapshots",
        "journal_heads" => "Deleting journal metadata",
        "journal_commits" => "Deleting journal commits",
        "metadata" => "Deleting conversation metadata",
        "complete" => "Finishing history deletion",
        "streams" => "Removing streams",
        "payloads" => "Removing payloads",
        other => other,
    }
}

/// How far along, while the daemon can count.
pub fn progress(operation: &MaintenanceOperation) -> Option<f32> {
    let phase = operation.phase.as_str();
    if !is_active(operation)
        || ["queued", "preparing", "discovering", "finalizing"].contains(&phase)
    {
        return None;
    }
    let (done, total) = match operation.total_items {
        Some(total) => (operation.completed_items, total),
        None => (operation.completed_targets, operation.total_targets),
    };
    (total > 0 && done < total).then(|| (done as f32 / total as f32).min(0.99))
}

/// What the page's one cleanup message says.
pub struct Summary {
    pub tone: Tone,
    pub title: String,
    pub text: Option<String>,
    pub problems: Vec<String>,
}

pub fn summary(operation: &MaintenanceOperation) -> Summary {
    let targets = match &operation.result {
        Some(Result_::StorageCleanup { targets }) => targets.as_slice(),
        _ => &[],
    };
    let failed = || targets.iter().filter(|t| t.outcome == Outcome::Failed);
    let freed = format!("freed {}", format_bytes(operation.freed_bytes));
    let (tone, title) = if is_active(operation) {
        let name = if operation.kind == Kind::DeleteProject {
            "Removing project"
        } else {
            "Cleaning up"
        };
        let count = match operation.total_items {
            Some(total) => Some(format!(
                "{} of {total} conversations",
                operation.completed_items
            )),
            None if operation.total_targets > 0 => Some(format!(
                "{} of {} items",
                operation.completed_targets, operation.total_targets
            )),
            None => None,
        };
        (
            Tone::Info,
            match count {
                Some(count) => format!("{name} · {count}"),
                None => name.into(),
            },
        )
    } else if operation.status == Status::Failed {
        (Tone::Destructive, format!("Cleanup failed · {freed}"))
    } else if operation.status == Status::Cancelled {
        (Tone::Warning, format!("Cleanup stopped · {freed}"))
    } else {
        let tone = if operation.warnings.is_empty() && failed().next().is_none() {
            Tone::Success
        } else {
            Tone::Warning
        };
        (tone, format!("Cleanup finished · {freed}"))
    };
    let text = if is_active(operation) {
        Some(match &operation.current_item {
            Some(item) => format!(
                "{} · {}",
                item.title
                    .as_deref()
                    .unwrap_or(item.conversation_id.as_str()),
                stage_label(&item.stage)
            ),
            None => operation.message.to_string(),
        })
    } else {
        let cleaned: Vec<_> = targets
            .iter()
            .filter(|t| t.outcome == Outcome::Succeeded)
            .map(|t| target_label(t.target))
            .collect();
        (!cleaned.is_empty()).then(|| format!("Cleaned {}.", cleaned.join(", ")))
    };
    let problems = operation
        .error
        .iter()
        .map(|e| e.to_string())
        .chain(failed().map(|t| {
            format!(
                "{}: {}",
                target_label(t.target),
                t.error.as_deref().unwrap_or("failed")
            )
        }))
        .chain(operation.warnings.iter().map(|w| w.to_string()))
        .collect();
    Summary {
        tone,
        title,
        text,
        problems,
    }
}

#[cfg(test)]
#[path = "tests/maintenance.rs"]
mod tests;
