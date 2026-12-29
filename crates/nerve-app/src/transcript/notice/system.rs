//! System event notices: sub-agent updates, forks, and plain system events
//! (`system-event-notice.ts`, `subagent-result-parser.ts` `parseSubagentNotice`).

use super::{
    COLLAPSED_LINES, Notice, NoticeAction, NoticeActionKind, NoticeChip, NoticeDetails,
    NoticeGlyph, NoticeKind, NoticeSection, NoticeTone, count_logical_lines, plural,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubagentOutcome {
    Completed,
    Failed,
    Interrupted,
    Stopped,
    Waiting,
}

impl SubagentOutcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
            Self::Stopped => "stopped",
            Self::Waiting => "waiting",
        }
    }
}

/// The completion notice a sub-agent sends its lead.
#[derive(Clone, Debug, PartialEq)]
pub struct SubagentNotice {
    pub name: String,
    pub profile: Option<String>,
    pub outcome: SubagentOutcome,
    /// The failure message, or the waiting command lines.
    pub detail: Option<String>,
    /// The sub-agent's response, without the truncation marker.
    pub response: String,
    /// Where the full response is when the notice truncated it.
    pub report_path: Option<String>,
}

/// `Sub-agent "name" (profile) completed.` and its variants, then the response.
pub fn parse_subagent_notice(text: &str) -> Option<SubagentNotice> {
    let source = text.trim();
    let first_line = source.split('\n').next()?;
    let (name, profile, rest) = parse_head(first_line)?;
    let mut after = source[first_line.len()..]
        .strip_prefix('\n')
        .unwrap_or(&source[first_line.len()..])
        .to_string();
    let mut detail = None;
    let outcome = match rest {
        "completed." => SubagentOutcome::Completed,
        "interrupted." => SubagentOutcome::Interrupted,
        "was stopped by the user." => SubagentOutcome::Stopped,
        r if r.starts_with("failed:") => {
            detail = Some(r["failed:".len()..].trim().to_string()).filter(|d| !d.is_empty());
            SubagentOutcome::Failed
        }
        r if r.starts_with("is waiting on ") => {
            // One line per background command follows the first line.
            let lines: Vec<&str> = after.split('\n').collect();
            let commands = lines.iter().take_while(|l| is_command_line(l)).count();
            let joined = lines[..commands].join("\n");
            detail = (!joined.is_empty()).then_some(joined);
            after = lines[commands..].join("\n");
            SubagentOutcome::Waiting
        }
        _ => return None,
    };
    let (body, report_path) = split_truncation(&after);
    let response = body
        .strip_prefix("Last message:\n")
        .unwrap_or(body)
        .trim()
        .to_string();
    Some(SubagentNotice {
        name,
        profile,
        outcome,
        detail,
        response,
        report_path,
    })
}

/// The first line: `Sub-agent "NAME"( (PROFILE))? REST`, with the shortest NAME.
fn parse_head(line: &str) -> Option<(String, Option<String>, &str)> {
    let rest = line.strip_prefix("Sub-agent \"")?;
    for (end, _) in rest.match_indices('"') {
        if end == 0 {
            continue;
        }
        let after = &rest[end + 1..];
        if let Some(open) = after.strip_prefix(" (")
            && let Some(close) = open.find(')')
        {
            let profile = &open[..close];
            if !profile.is_empty()
                && !profile.contains('(')
                && let Some(tail) = open[close + 1..].strip_prefix(' ')
            {
                return Some((rest[..end].to_string(), Some(profile.to_string()), tail));
            }
        }
        if let Some(tail) = after.strip_prefix(' ') {
            return Some((rest[..end].to_string(), None, tail));
        }
    }
    None
}

/// `"pnpm test" running 3m`: a quoted command, a space, then a status word.
fn is_command_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('"') else {
        return false;
    };
    rest.rfind("\" ").is_some_and(|at| {
        rest[at + 2..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace())
    })
}

/// Splits a trailing `[truncated; full response: path]` marker (or the newer
/// `[Showing the first … omitted. Full response: path]`) from the text.
fn split_truncation(text: &str) -> (&str, Option<String>) {
    let trimmed = text.trim_end();
    if !trimmed.ends_with(']') {
        return (text, None);
    }
    for (start, _) in trimmed
        .match_indices('[')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let marker = &trimmed[start..];
        let path = if let Some(path) = marker.strip_prefix("[truncated; full response: ") {
            Some(path)
        } else if let Some(shown) = marker.strip_prefix("[Showing the first ") {
            shown
                .split_once(" omitted. Full response: ")
                .filter(|(before, _)| !before.contains([']', '\n']))
                .map(|(_, path)| path)
        } else {
            None
        };
        let Some(path) = path.and_then(|p| p.strip_suffix(']')) else {
            continue;
        };
        if path.is_empty() || path.contains([']', '\n']) {
            continue;
        }
        let end = if trimmed[..start].ends_with('\n') {
            start - 1
        } else {
            start
        };
        return (&trimmed[..end], Some(path.trim().to_string()));
    }
    (text, None)
}

/// The text of the notice's body; the card shows its first lines.
fn body(text: &str, subagent: Option<&SubagentNotice>) -> String {
    if let Some(parsed) = subagent {
        let detail = (parsed.outcome == SubagentOutcome::Waiting)
            .then_some(parsed.detail.as_deref())
            .flatten();
        return [detail, Some(parsed.response.as_str())]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    text.trim().to_string()
}

/// A notice for a sub-agent update (`subagent_run_event`).
fn subagent_header(parsed: Option<&SubagentNotice>) -> Notice {
    let outcome = parsed.map_or("update", |p| p.outcome.as_str());
    let name = parsed.map(|p| p.name.as_str());
    let mut out = Notice::new(
        NoticeKind::Subagent,
        match outcome {
            "completed" => NoticeTone::Success,
            "failed" => NoticeTone::Destructive,
            _ => NoticeTone::Warning,
        },
        NoticeGlyph::Subagent,
        format!("subagent_{outcome}"),
        format!("Sub-agent {} {outcome}; agent notified", name.unwrap_or("")),
    );
    out.arg = Some(name.unwrap_or("sub-agent").to_string());
    if outcome == "failed" {
        out.error = parsed.and_then(|p| p.detail.clone());
    }
    out.chips = parsed
        .and_then(|p| p.profile.clone())
        .map(NoticeChip::new)
        .into_iter()
        .collect();
    if let Some(path) = parsed.and_then(|p| p.report_path.clone()) {
        out.action = Some(NoticeAction {
            aria_label: format!("Open full report for {}", name.unwrap_or("sub-agent")),
            label: "Open report".to_string(),
            kind: NoticeActionKind::OpenFile(path),
        });
    }
    out
}

/// A sub-agent's `task_result` (`subagent_run_event`) or a plain system event
/// (`notification`, `user_intervention`). `subagent` selects the former.
pub fn system_notice(text: &str, subagent: bool) -> Notice {
    let parsed = subagent.then(|| parse_subagent_notice(text)).flatten();
    let mut out = if subagent {
        subagent_header(parsed.as_ref())
    } else {
        Notice::new(
            NoticeKind::System,
            NoticeTone::Info,
            NoticeGlyph::System,
            "system_event",
            "System event in conversation",
        )
    };
    finish(&mut out, body(text, parsed.as_ref()));
    out
}

/// The notice at the head of a forked conversation.
pub fn fork_notice(source_conversation_id: &str, source_title: &str, text: &str) -> Notice {
    let title = Some(source_title).filter(|t| !t.trim().is_empty());
    let mut out = Notice::new(
        NoticeKind::Fork,
        NoticeTone::Info,
        NoticeGlyph::Branch,
        "forked",
        format!(
            "Forked from {}; agent notified",
            title.unwrap_or("another conversation")
        ),
    );
    out.arg = title.map(str::to_string);
    if !source_conversation_id.is_empty() {
        out.action = Some(NoticeAction {
            kind: NoticeActionKind::OpenConversation(source_conversation_id.to_string()),
            label: "Open source".to_string(),
            aria_label: format!("Open source conversation {}", title.unwrap_or(""))
                .trim()
                .to_string(),
        });
    }
    finish(&mut out, text.trim().to_string());
    out
}

/// Adds the body section, its line-count chip and the details dialog.
pub(super) fn finish(out: &mut Notice, body: String) {
    let lines = count_logical_lines(&body);
    if lines > COLLAPSED_LINES {
        out.chips.push(NoticeChip::new(plural(lines, "line")));
    }
    if body.is_empty() {
        return;
    }
    out.details = Some(NoticeDetails {
        title: format!("{} details", out.badge),
        description: out.arg.clone(),
        text: body.clone(),
        language: Some("markdown"),
    });
    let mut section = NoticeSection::new("System event", body);
    section.language = Some("markdown");
    out.sections.push(section);
}
