//! Compaction notices: the stored checkpoint, and the in-flight operation
//! (`compaction-notice.ts`, `CompactionNoticeCard.svelte`, `state/transcript.ts`).

use nerve_client::contracts::{
    CompactionOperation, CompactionOperationReason as Reason, CompactionOperationStatus as Status,
};
use serde_json::Value;

use super::{
    COLLAPSED_LINES, Notice, NoticeAction, NoticeActionKind, NoticeChip, NoticeDetails,
    NoticeGlyph, NoticeKind, NoticeSection, NoticeTone, format_tokens, logical_lines,
};

/// `None` for checkpoints stored without their trigger.
fn reason_label(reason: Option<&str>) -> Option<&'static str> {
    match reason? {
        "manual" => Some("manual"),
        "threshold" => Some("auto compact"),
        "overflow" => Some("overflow recovery"),
        _ => None,
    }
}

/// The last lines of a checkpoint draft or summary.
fn last_lines(text: &str) -> String {
    let lines = logical_lines(text);
    lines[lines.len().saturating_sub(COLLAPSED_LINES)..].join("\n")
}

fn header(
    tone: NoticeTone,
    glyph: NoticeGlyph,
    busy: bool,
    badge: &str,
    arg: Option<&str>,
    status_label: &str,
) -> Notice {
    let mut notice = Notice::new(NoticeKind::Compaction, tone, glyph, badge, status_label);
    notice.busy = busy;
    notice.arg = arg.map(str::to_string);
    notice
}

fn number(value: Option<&Value>) -> Option<u64> {
    value?
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map(|n| n as u64)
}

/// A stored checkpoint. `details` is the event's free-form details.
pub fn compaction_event(summary: &str, tokens_before: u64, details: Option<&Value>) -> Notice {
    let get = |key: &str| details.and_then(|d| d.get(key));
    let policy = get("policy");
    let policy_number = |key: &str| number(policy.and_then(|p| p.get(key)));
    let reason = reason_label(get("reason").and_then(Value::as_str));
    let tokens_after = number(get("tokensAfter"));
    let freed = number(get("freedTokens"))
        .or_else(|| tokens_after.map(|after| tokens_before.saturating_sub(after)));
    let context_window = policy_number("contextWindow");
    let threshold = policy_number("thresholdTokens");
    let accounting = get("accounting").filter(|a| a.is_object());
    let acc = |key: &str| number(accounting.and_then(|a| a.get(key)));
    let exceeded = accounting
        .and_then(|a| a.get("retentionBudgetExceeded"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let insufficient = matches!((tokens_after, threshold), (Some(after), Some(t)) if after >= t);
    let mut out = if insufficient {
        header(
            NoticeTone::Warning,
            NoticeGlyph::Compaction,
            false,
            "compacted",
            reason,
            "Insufficient context reduction: still at or above the compaction threshold",
        )
    } else {
        header(
            NoticeTone::Success,
            NoticeGlyph::Compaction,
            false,
            "compacted",
            reason,
            "Context compacted",
        )
    };
    out.summary = insufficient.then(|| out.status_label.clone());

    out.chips.push(NoticeChip::new(format!(
        "{} before",
        format_tokens(tokens_before)
    )));
    if let Some(after) = tokens_after {
        out.chips
            .push(NoticeChip::new(format!("≈{} after", format_tokens(after))));
    }
    if let Some(freed) = freed.filter(|f| *f > 0) {
        out.chips.push(NoticeChip::toned(
            format!("≈{} freed", format_tokens(freed)),
            if insufficient {
                NoticeTone::Warning
            } else {
                NoticeTone::Success
            },
        ));
    }
    if let Some(n) = number(get("compactedMessages")) {
        out.chips.push(NoticeChip::new(format!("{n} summarized")));
    }
    if exceeded {
        out.chips.push(NoticeChip::toned(
            "retained group exceeds target",
            NoticeTone::Warning,
        ));
    }
    if let Some(window) = context_window.filter(|w| *w > 0)
        && tokens_before > 0
    {
        let percent = (tokens_before as f64 / window as f64 * 100.0).round();
        out.chips
            .push(NoticeChip::new(format!("{percent}% context")));
    }

    let full = summary.trim();
    if !full.is_empty() {
        let mut section = NoticeSection::new("Compaction summary", last_lines(summary.trim_end()));
        section.language = Some("markdown");
        section.tail = true;
        out.sections.push(section);
        let description = match (
            acc("summaryTokens"),
            acc("retainedTokens"),
            acc("retainedMessages"),
        ) {
            (Some(summary_tokens), Some(retained), Some(messages)) => Some(format!(
                "{}Conversation estimate: {} summary + {} retained across {messages} messages. Excludes system/tool/provider overhead.{}",
                reason.map(|r| format!("{r} · ")).unwrap_or_default(),
                format_tokens(summary_tokens),
                format_tokens(retained),
                if exceeded {
                    " Newest intact message/tool group exceeds the retention target."
                } else {
                    ""
                }
            )),
            _ => reason.map(str::to_string),
        };
        out.details = Some(NoticeDetails {
            title: "Compaction summary".to_string(),
            description,
            text: full.to_string(),
            language: Some("markdown"),
        });
    }
    out
}

/// The in-flight (or failed, cancelled) operation, ahead of its stored
/// checkpoint. `None` for a completed operation: its stored event shows it.
/// `on_path`: a failed or cancelled operation shows only on the branch it began on.
pub fn compaction_operation(operation: &CompactionOperation, on_path: bool) -> Option<Notice> {
    let reason = reason_label(Some(match operation.reason {
        Reason::Manual => "manual",
        Reason::Threshold => "threshold",
        Reason::Overflow => "overflow",
    }));
    let draft = operation.summary_preview.trim_end();
    let mut out = match operation.status {
        Status::Completed => return None,
        Status::Queued => {
            let mut out = header(
                NoticeTone::Neutral,
                NoticeGlyph::Compaction,
                false,
                "compaction",
                reason,
                "Compaction scheduled",
            );
            out.summary = Some("Runs after the current step.".to_string());
            out.chips
                .push(NoticeChip::toned("scheduled", NoticeTone::Info));
            out.action = Some(NoticeAction {
                kind: NoticeActionKind::CancelCompaction,
                label: "Cancel".to_string(),
                aria_label: "Cancel compaction".to_string(),
            });
            out
        }
        Status::Running | Status::Stopping => {
            let stopping = operation.status == Status::Stopping;
            let mut out = header(
                NoticeTone::Info,
                NoticeGlyph::Compaction,
                true,
                "compacting",
                reason,
                if stopping {
                    "Stopping compaction"
                } else {
                    "Compacting the conversation context"
                },
            );
            if draft.is_empty() {
                out.summary = Some(
                    if stopping {
                        "Stopping compaction…"
                    } else {
                        "Summarizing recent work…"
                    }
                    .to_string(),
                );
            } else {
                out.chips.push(NoticeChip::new(format!(
                    "{} lines",
                    operation.summary_preview.split('\n').count()
                )));
            }
            out
        }
        Status::Cancelled => {
            // Nothing was written: often a scheduled one that never started.
            if !on_path || draft.is_empty() {
                return None;
            }
            let mut out = header(
                NoticeTone::Warning,
                NoticeGlyph::Compaction,
                false,
                "compact_stopped",
                reason,
                "Compaction stopped",
            );
            out.summary =
                Some("Compaction stopped early. Conversation history is unchanged.".to_string());
            out
        }
        // Not a failure for the user. An automatic one is: its run cannot go on.
        Status::Failed
            if operation.nothing_to_compact == Some(true) && operation.reason == Reason::Manual =>
        {
            if !on_path {
                return None;
            }
            let mut out = header(
                NoticeTone::Neutral,
                NoticeGlyph::Compaction,
                false,
                "compaction",
                reason,
                "Nothing to compact",
            );
            out.summary = operation.error_message.clone();
            out.chips.push(NoticeChip::new("skipped"));
            out
        }
        Status::Failed => {
            if !on_path {
                return None;
            }
            let mut out = header(
                NoticeTone::Destructive,
                NoticeGlyph::BellDot,
                false,
                "compact_failed",
                reason,
                "Compaction failed",
            );
            out.error = Some(
                operation
                    .error_message
                    .as_deref()
                    .map(str::trim)
                    .filter(|m| !m.is_empty())
                    .unwrap_or("Could not compact this conversation.")
                    .to_string(),
            );
            out
        }
    };
    if !draft.is_empty() {
        if !matches!(operation.status, Status::Running | Status::Stopping) {
            out.chips
                .push(NoticeChip::toned("uncommitted draft", NoticeTone::Warning));
        }
        let mut section = NoticeSection::new("Compaction draft", last_lines(draft));
        section.language = Some("markdown");
        section.tail = true;
        section.live = operation.status == Status::Running;
        out.sections.push(section);
    }
    Some(out)
}
