//! What the panel shows, derived from runs and saved definitions: a port of
//! the web's `launch-panel-controller.ts` (its pure parts).

use chrono::{DateTime, Datelike, TimeZone};

use super::types::{LaunchDefinition, LaunchRecord, LaunchStatus, PortConflict, RunPolicy};

/// A run slot the process still holds, with the facts rows need.
#[derive(Clone, Debug, PartialEq)]
pub struct RunEntry {
    pub run: LaunchRecord,
    pub definition: Option<LaunchDefinition>,
    /// The linked definition cannot be resolved from an authoritative catalog.
    pub definition_unavailable: bool,
    pub is_active: bool,
    pub can_force_kill: bool,
    pub is_removable: bool,
}

/// A saved launch with every run it produced.
#[derive(Clone, Debug, PartialEq)]
pub struct DefinitionEntry {
    pub definition: LaunchDefinition,
    /// Newest first.
    pub runs: Vec<RunEntry>,
    pub active_runs: Vec<LaunchRecord>,
    pub latest_run: Option<LaunchRecord>,
}

/// A row's single-line label; `is_command` when it falls back to the command
/// (shown in the monospace face).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub text: String,
    pub is_command: bool,
}

fn label_of(named: Option<&str>, command: &str) -> Label {
    match named {
        Some(name) if !name.trim().is_empty() => Label {
            text: name.to_string(),
            is_command: false,
        },
        _ => Label {
            text: if command.is_empty() {
                "Launch".to_string()
            } else {
                command.to_string()
            },
            is_command: !command.is_empty(),
        },
    }
}

/// The definition's label always wins, so adopted runs show its name at once.
pub fn definition_label(definition: &LaunchDefinition) -> Label {
    label_of(definition.label.as_deref(), &definition.command)
}

pub fn run_label(run: &LaunchRecord) -> Label {
    label_of(
        run.display_name.as_deref().or(run.name.as_deref()),
        &run.command,
    )
}

/// A run start time for a compact label: the time today, else date and time
/// (`3:04:05 PM`, `Dec 20, 3:04 PM`).
pub fn format_run_time<Tz: TimeZone>(started: &DateTime<Tz>, now: &DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let same_day = started.year() == now.year() && started.ordinal() == now.ordinal();
    if same_day {
        started.format("%-I:%M:%S %p").to_string()
    } else {
        started.format("%b %-d, %-I:%M %p").to_string()
    }
}

/// `format_run_time` for an ISO timestamp in the local time zone; the
/// text as it came when it does not parse.
pub fn run_time_label(started_at: &str) -> String {
    match DateTime::parse_from_rfc3339(started_at) {
        Ok(started) => format_run_time(
            &started.with_timezone(&chrono::Local),
            &chrono::Local::now(),
        ),
        Err(_) => started_at.to_string(),
    }
}

/// The panel's two sections: saved definitions with their runs, and runs
/// without a resolvable definition (newest first).
pub struct Projection {
    pub definitions: Vec<DefinitionEntry>,
    pub runs: Vec<RunEntry>,
}

fn run_entry(run: &LaunchRecord, definition: Option<&LaunchDefinition>) -> RunEntry {
    RunEntry {
        run: run.clone(),
        definition: definition.cloned(),
        definition_unavailable: false,
        is_active: run.status.is_active(),
        can_force_kill: run.status == LaunchStatus::Stopping,
        is_removable: run.status.is_removable(),
    }
}

fn owns(definition: &LaunchDefinition, run: &LaunchRecord) -> bool {
    run.definition_id.as_deref() == Some(definition.id.as_str())
        && run.project_id.as_deref() == Some(definition.scope.project_id.as_str())
}

/// Without a valid catalog snapshot (`catalog_authoritative` false) a missing
/// definition proves nothing, so linked runs are flagged instead of looking
/// deleted. Definitions keep their manual placement order.
pub fn project_launch_panel(
    definitions: &[LaunchDefinition],
    launches: &[LaunchRecord],
    catalog_authoritative: bool,
) -> Projection {
    let mut entries: Vec<DefinitionEntry> = definitions
        .iter()
        .map(|definition| {
            let mut runs: Vec<&LaunchRecord> =
                launches.iter().filter(|r| owns(definition, r)).collect();
            runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
            let runs: Vec<RunEntry> = runs
                .into_iter()
                .map(|r| run_entry(r, Some(definition)))
                .collect();
            DefinitionEntry {
                definition: definition.clone(),
                active_runs: runs
                    .iter()
                    .filter(|r| r.is_active)
                    .map(|r| r.run.clone())
                    .collect(),
                latest_run: runs.first().map(|r| r.run.clone()),
                runs,
            }
        })
        .collect();
    entries.sort_by_key(|e| e.definition.order);

    let mut runs: Vec<RunEntry> = launches
        .iter()
        .filter(|run| !definitions.iter().any(|d| owns(d, run)))
        .map(|run| RunEntry {
            definition_unavailable: run.definition_id.is_some() && !catalog_authoritative,
            ..run_entry(run, None)
        })
        .collect();
    runs.sort_by(|a, b| b.run.started_at.cmp(&a.run.started_at));
    Projection {
        definitions: entries,
        runs,
    }
}

/// A saved launch port is optional; when present it must be a TCP port.
pub fn is_valid_port(port: Option<u32>) -> bool {
    port.is_none_or(|p| (1..=65_535).contains(&p))
}

/// The port field's text: empty is no port, anything else must be a TCP port.
pub fn parse_port(text: &str) -> Result<Option<u32>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u32>() {
        Ok(port) if is_valid_port(Some(port)) => Ok(Some(port)),
        _ => Err(()),
    }
}

/// A saved launch as sent to the daemon (`UpdateLaunchDefinitionRequest`).
#[derive(Clone, Debug, PartialEq)]
pub struct DefinitionRequest {
    pub command: String,
    pub label: Option<String>,
    pub cwd: Option<String>,
    pub port: Option<u32>,
    pub run_policy: RunPolicy,
}

impl DefinitionRequest {
    /// The request body, without placement.
    pub fn json(&self) -> serde_json::Value {
        let mut body = serde_json::Map::new();
        body.insert("command".into(), self.command.clone().into());
        if let Some(label) = &self.label {
            body.insert("label".into(), label.clone().into());
        }
        if let Some(cwd) = &self.cwd {
            body.insert("cwd".into(), cwd.clone().into());
        }
        if let Some(port) = self.port {
            body.insert("port".into(), port.into());
        }
        body.insert("runPolicy".into(), self.run_policy.as_str().into());
        body.into()
    }
}

/// Builds the request from raw form fields: text trimmed, empty optionals
/// omitted. `None` when the form cannot be saved.
pub fn definition_request(
    label: &str,
    command: &str,
    cwd: &str,
    port: &str,
    run_policy: RunPolicy,
) -> Option<DefinitionRequest> {
    let command = command.trim();
    let port = parse_port(port).ok()?;
    if command.is_empty() {
        return None;
    }
    let (label, cwd) = (label.trim(), cwd.trim());
    Some(DefinitionRequest {
        command: command.to_string(),
        label: (!label.is_empty()).then(|| label.to_string()),
        cwd: (!cwd.is_empty()).then(|| cwd.to_string()),
        port,
        run_policy,
    })
}

/// Names the processes holding a saved launch's port for the confirmation.
pub fn port_conflict_description(conflict: &PortConflict) -> String {
    let mut processes: Vec<String> = Vec::new();
    for listener in &conflict.listeners {
        let text = format!(
            "{} (PID {})",
            listener.process_name.as_deref().unwrap_or("Process"),
            listener.pid
        );
        if !processes.contains(&text) {
            processes.push(text);
        }
    }
    format!(
        "{} is listening on TCP port {}. Terminate {} and run this launch?",
        processes.join(", "),
        conflict.port,
        if processes.len() == 1 { "it" } else { "them" }
    )
}

/// The status-icon tooltip of a run: its state, and how it ended.
pub fn status_title(status: Option<LaunchStatus>, run: Option<&LaunchRecord>) -> String {
    let Some(status) = status else {
        return "Not run yet".to_string();
    };
    match (status, run.and_then(|r| r.exit_code)) {
        (LaunchStatus::Failed | LaunchStatus::Completed, Some(code)) => {
            format!("{} (exit code {code})", status.label())
        }
        _ => status.label().to_string(),
    }
}

#[cfg(test)]
#[path = "tests/projection.rs"]
mod tests;
