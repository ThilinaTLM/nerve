//! The lines the result appends to the script's output: what was written, changed,
//! left running or failed, and the status line.

use super::limits::SCRIPT_MAX_SDK_CALLS;
use super::method::{ArtifactReport, Changes};
use crate::script::MethodRisk;
use nerve_compat::number::format_byte_size;
use nerve_compat::utf16;
use nerve_contracts::{
    QuickScriptHostCall, QuickScriptHostCallOutcome, QuickScriptLiveCall,
    QuickScriptLiveCallFinishedOutcome as Finished,
};
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;
use std::time::Instant;

const CREATED_LISTED: usize = 20;
const CALLS_LISTED: usize = 10;
const ERROR_CHARS: usize = 150;
const ABORTED: &str = "aborted when the script ended before it finished";

pub(super) fn truncate(text: &str, max: usize) -> String {
    if utf16::len(text) > max {
        format!("{}…", utf16::truncate(text, max - 1))
    } else {
        text.to_string()
    }
}

static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:attachment|page) \S+").expect("pattern"));

fn entity(item: &str) -> &str {
    ENTITY.find(item).map_or(item, |m| m.as_str())
}

/// An entity created and deleted in one run is shown as deleted (marked), not as
/// created; one created and updated is just created.
pub(crate) fn reconcile(changes: &Changes) -> Changes {
    let created: HashSet<&str> = changes.created.iter().map(|i| entity(i)).collect();
    let deleted: HashSet<&str> = changes.deleted.iter().map(|i| entity(i)).collect();
    let keep = |items: &[String], other: &dyn Fn(&str) -> bool| {
        items
            .iter()
            .filter(|i| !other(entity(i)))
            .cloned()
            .collect::<Vec<_>>()
    };
    let mut seen = HashSet::new();
    Changes {
        created: keep(&changes.created, &|e| deleted.contains(e)),
        updated: keep(&changes.updated, &|e| {
            created.contains(e) || deleted.contains(e)
        }),
        deleted: changes
            .deleted
            .iter()
            .filter(|i| seen.insert(i.as_str()))
            .map(|i| {
                if created.contains(entity(i)) {
                    format!("{i} (created in this run)")
                } else {
                    i.clone()
                }
            })
            .collect(),
        raw: changes.raw.clone(),
        notes: changes.notes.clone(),
    }
}

/// Artifacts, then what was created, updated or deleted, then the notes.
pub(crate) fn lines(artifacts: &[ArtifactReport], changes: &Changes) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(first) = artifacts.first() {
        // One folder, printed once, so any artifact opens as <folder>/<name>.
        let folder = first.path.parent().map(|p| p.display().to_string());
        let listed: Vec<String> = artifacts
            .iter()
            .map(|a| format!("{} ({})", a.handle, format_byte_size(a.bytes)))
            .collect();
        lines.push(format!(
            "Artifacts: {} in {}",
            listed.join(", "),
            folder.unwrap_or_default()
        ));
    }
    for (label, items) in [
        ("Created", &changes.created),
        ("Updated", &changes.updated),
        ("Deleted", &changes.deleted),
        ("Raw", &changes.raw),
    ] {
        if items.is_empty() {
            continue;
        }
        let shown: Vec<&str> = items
            .iter()
            .take(CREATED_LISTED)
            .map(String::as_str)
            .collect();
        let more = items.len().saturating_sub(CREATED_LISTED);
        let more = if more > 0 {
            format!(", +{more} more")
        } else {
            String::new()
        };
        lines.push(format!("{label}: {}{more}", shown.join(", ")));
    }
    let mut notes: Vec<(&str, usize)> = Vec::new();
    for note in &changes.notes {
        match notes.iter_mut().find(|(known, _)| *known == note) {
            Some((_, count)) => *count += 1,
            None => notes.push((note, 1)),
        }
    }
    lines.extend(notes.into_iter().map(|(note, count)| {
        if count > 1 {
            format!("{note} (×{count})")
        } else {
            note.to_string()
        }
    }));
    lines
}

fn footer_duration(milliseconds: f64) -> Option<String> {
    (milliseconds > 1000.0).then(|| {
        format!(
            "{}s",
            nerve_compat::number::to_fixed(milliseconds / 1000.0, 1)
        )
    })
}

/// The status line, only for what the agent cannot know from its own script.
pub(super) fn footer(
    calls: &[QuickScriptHostCall],
    status: &str,
    exit_code: i32,
    milliseconds: f64,
) -> Option<String> {
    let mut parts = Vec::new();
    let denied = calls
        .iter()
        .filter(|c| c.outcome == QuickScriptHostCallOutcome::Denied)
        .count();
    if denied > 0 {
        parts.push(format!("{denied} denied"));
    }
    if status == "completed" {
        // Three quarters of the SDK-call limit.
        if calls.len() * 4 >= SCRIPT_MAX_SDK_CALLS as usize * 3 {
            parts.push(format!(
                "{} of {SCRIPT_MAX_SDK_CALLS} SDK calls used",
                calls.len()
            ));
        }
        return (!parts.is_empty()).then(|| parts.join(" · "));
    }
    if status == "failed" {
        parts.push("failed".into());
    }
    if status == "timed_out" {
        parts.push("timed out".into());
    }
    if status == "cancelled" || status == "memory_limit" {
        parts.push(status.replacen('_', " ", 1));
    }
    parts.push(format!("exit {exit_code}"));
    parts.extend(footer_duration(milliseconds));
    Some(parts.join(" · "))
}

/// One SDK call a script started.
struct Entry {
    method: String,
    started: Instant,
    /// Declared risk of the method; absent for unknown methods.
    risk: Option<MethodRisk>,
    summary: Option<String>,
    call: Option<QuickScriptHostCall>,
}

/// What is known of a call once it is prepared.
#[derive(Clone, Default)]
pub(super) struct Known {
    pub targets: Option<Vec<String>>,
    pub authorized_as: Option<String>,
    pub summary: Option<String>,
    pub edit: Option<nerve_contracts::QuickScriptHostCallEdit>,
}

/// Records the calls of one run in start order. Once sealed, late results and live
/// events are ignored, so a result already built cannot change.
pub(super) struct CallLog {
    entries: Vec<Entry>,
    sealed: bool,
    live: Box<dyn Fn(QuickScriptLiveCall) + Send>,
}

pub(super) struct Sealed {
    pub calls: Vec<QuickScriptHostCall>,
    /// The lines about calls still running and failed calls that can change something.
    pub unfinished: Vec<bool>,
    risks: Vec<Option<MethodRisk>>,
}

impl CallLog {
    pub(super) fn new(live: Box<dyn Fn(QuickScriptLiveCall) + Send>) -> Self {
        Self {
            entries: Vec::new(),
            sealed: false,
            live,
        }
    }

    pub(super) fn is_sealed(&self) -> bool {
        self.sealed
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn begin(&mut self, method: &str, risk: Option<MethodRisk>) -> usize {
        self.entries.push(Entry {
            method: method.to_string(),
            started: Instant::now(),
            risk,
            summary: None,
            call: None,
        });
        self.entries.len() - 1
    }

    pub(super) fn started(&mut self, seq: usize, summary: &str) {
        if self.sealed {
            return;
        }
        let entry = &mut self.entries[seq];
        entry.summary = Some(summary.to_string()).filter(|s| !s.is_empty());
        (self.live)(QuickScriptLiveCall::Started {
            seq: seq as u64,
            method: entry.method.clone(),
            summary: entry.summary.clone(),
        });
    }

    pub(super) fn finish(
        &mut self,
        seq: usize,
        known: &Known,
        outcome: QuickScriptHostCallOutcome,
        error: Option<String>,
    ) {
        if self.sealed || self.entries[seq].call.is_some() {
            return;
        }
        let entry = &mut self.entries[seq];
        entry.summary = known.summary.clone().filter(|s| !s.is_empty());
        let call = QuickScriptHostCall {
            method: entry.method.clone(),
            targets: known.targets.clone(),
            authorized_as: known.authorized_as.clone(),
            summary: known.summary.clone(),
            outcome,
            error,
            duration_ms: (entry.started.elapsed().as_secs_f64() * 1000.0).round(),
            edit: known.edit.clone(),
            extra: serde_json::Map::new(),
        };
        (self.live)(QuickScriptLiveCall::Finished {
            seq: seq as u64,
            method: entry.method.clone(),
            summary: entry.summary.clone(),
            outcome: match call.outcome {
                QuickScriptHostCallOutcome::Completed => Finished::Completed,
                QuickScriptHostCallOutcome::Failed => Finished::Failed,
                QuickScriptHostCallOutcome::Denied => Finished::Denied,
            },
            error: call.error.as_deref().map(|e| truncate(e, 300)),
            duration_ms: call.duration_ms,
        });
        entry.call = Some(call);
    }

    /// Records every unfinished call as aborted, then ignores all later changes.
    pub(super) fn seal(&mut self) -> Sealed {
        let unfinished: Vec<bool> = self.entries.iter().map(|e| e.call.is_none()).collect();
        for seq in 0..self.entries.len() {
            if unfinished[seq] {
                let known = Known {
                    summary: self.entries[seq].summary.clone(),
                    ..Known::default()
                };
                self.finish(
                    seq,
                    &known,
                    QuickScriptHostCallOutcome::Failed,
                    Some(ABORTED.to_string()),
                );
            }
        }
        self.sealed = true;
        Sealed {
            calls: self.entries.iter().filter_map(|e| e.call.clone()).collect(),
            unfinished,
            risks: self.entries.iter().map(|e| e.risk).collect(),
        }
    }
}

impl Sealed {
    /// Whether the call may have changed something.
    fn can_change(&self, seq: usize) -> bool {
        matches!(
            self.risks[seq],
            Some(MethodRisk::Write | MethodRisk::ExternalWrite | MethodRisk::Destructive)
        )
    }

    fn label(&self, seq: usize) -> String {
        let call = &self.calls[seq];
        match call.summary.as_deref().filter(|s| !s.is_empty()) {
            Some(summary) => format!("{} ({summary})", call.method),
            None => call.method.clone(),
        }
    }

    /// `finished_late` tells whether an unfinished call completed anyway. `shown` is what
    /// the run already prints; a failure it contains is not listed again.
    pub(super) fn outcome_lines(
        &self,
        finished_late: &[bool],
        completed: bool,
        shown: &str,
    ) -> Vec<String> {
        let capped = |items: Vec<String>| {
            let more = items.len().saturating_sub(CALLS_LISTED);
            let listed: Vec<String> = items.into_iter().take(CALLS_LISTED).collect();
            let more = if more > 0 {
                format!("; +{more} more")
            } else {
                String::new()
            };
            format!("{}{more}", listed.join("; "))
        };
        let mut lines = Vec::new();
        let unfinished: Vec<String> = (0..self.calls.len())
            .filter(|&seq| self.unfinished[seq])
            .map(|seq| {
                // A read is simply stopped; a change may have taken effect.
                let state = if !self.can_change(seq) {
                    "stopped"
                } else if finished_late.get(seq) == Some(&true) {
                    "completed anyway"
                } else {
                    "outcome unknown"
                };
                format!("{}, {state}", self.label(seq))
            })
            .collect();
        if !unfinished.is_empty() {
            let advice = if completed {
                ". Await every call."
            } else {
                "."
            };
            lines.push(format!(
                "Still running when the script ended: {}{advice}",
                capped(unfinished)
            ));
        }
        let failed: Vec<String> = (0..self.calls.len())
            .filter(|&seq| {
                let call = &self.calls[seq];
                !self.unfinished[seq]
                    && self.can_change(seq)
                    && call.outcome == QuickScriptHostCallOutcome::Failed
                    && !call
                        .error
                        .as_deref()
                        .is_some_and(|e| !e.is_empty() && shown.contains(e))
            })
            .map(|seq| {
                let error = self.calls[seq].error.as_deref().unwrap_or("failed");
                format!("{}: {}", self.label(seq), truncate(error, ERROR_CHARS))
            })
            .collect();
        if !failed.is_empty() {
            lines.push(format!("Failed: {}", capped(failed)));
        }
        lines
    }
}
