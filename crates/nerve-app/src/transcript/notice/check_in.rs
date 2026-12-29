//! The notice that wakes an agent to look at overdue background work.

use super::{
    Notice, NoticeAction, NoticeActionKind, NoticeChip, NoticeGlyph, NoticeKind, NoticeSection,
    NoticeTone, plural,
};

/// The `producer` of the stored notification.
pub const CHECK_IN_PRODUCER: &str = "background-check-in";

/// One overdue command or sub-agent.
struct Overdue<'a> {
    /// The id of a command; `None` for a sub-agent.
    command: Option<&'a str>,
    /// The sub-agent's name, or the command itself.
    name: &'a str,
    /// `running 2m`, `last output 1s ago`.
    facts: &'a str,
}

/// `- Command ID "COMMAND": FACTS` or `- Sub-agent "NAME": FACTS`.
fn parse_line(line: &str) -> Option<Overdue<'_>> {
    // A command can contain the same separator, so the last one counts.
    let (head, facts) = line.strip_prefix("- ")?.rsplit_once("\": ")?;
    let (kind, name) = head.split_once(" \"")?;
    let command = match kind.strip_prefix("Command ") {
        Some(id) => Some(id),
        None if kind == "Sub-agent" => None,
        None => return None,
    };
    Some(Overdue {
        command,
        name,
        facts,
    })
}

/// `None` when the text is not a check-in as the server writes it.
pub fn check_in_notice(text: &str) -> Option<Notice> {
    let (_, lines) = text.trim().split_once('\n')?;
    let work: Vec<Overdue> = lines.lines().map(parse_line).collect::<Option<_>>()?;
    let mut out = Notice::new(
        NoticeKind::CheckIn,
        NoticeTone::Info,
        NoticeGlyph::CheckIn,
        "check_in",
        "Background work is taking long; agent notified",
    );
    if let [only] = work.as_slice() {
        out.arg = Some(only.name.to_string());
        out.chips = only.facts.split(", ").map(NoticeChip::new).collect();
        out.action = only.command.map(|id| NoticeAction {
            kind: NoticeActionKind::OpenTask(id.to_string()),
            label: "Open task".to_string(),
            aria_label: format!("Open task {}", only.name),
        });
        return Some(out);
    }
    let commands = work.iter().filter(|item| item.command.is_some()).count();
    let counts = [(commands, "command"), (work.len() - commands, "sub-agent")];
    let counts = counts.iter().filter(|(count, _)| *count > 0);
    out.arg = Some(
        counts
            .map(|(count, what)| plural(*count, what))
            .collect::<Vec<_>>()
            .join(", "),
    );
    let lines: Vec<String> = work
        .iter()
        .map(|item| format!("{}: {}", item.name, item.facts))
        .collect();
    out.sections
        .push(NoticeSection::new("Overdue work", lines.join("\n")));
    Some(out)
}
