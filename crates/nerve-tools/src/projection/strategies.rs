//! Fitting a candidate into its overflow budget.

use nerve_compat::json;
use nerve_contracts::{
    AgentResultProfileId, ExactContinuation, ProjectionCount, ProjectionCountKind,
    ToolArtifactAccess, ValidatedToolArtifact,
};

use super::candidates::shorten;
use super::measure::{measure_blocks, measure_text, text_head, text_tail};
use super::profiles::{self, Budget};
use super::values::{
    agent_path, available, continuation_text, joined_text, recovers, saved_file_notice, tool_names,
};
use super::{Block, Candidate, Item};

pub struct Projection {
    pub blocks: Vec<Block>,
    pub counts: Vec<ProjectionCount>,
}

fn fits(blocks: &[Block], budget: Budget) -> bool {
    let measured = measure_blocks(blocks);
    measured.bytes <= budget.max_bytes && measured.lines <= budget.max_lines
}

pub fn unchanged_if_fits(
    candidate: &Candidate,
    profile: AgentResultProfileId,
) -> Option<Projection> {
    let budget = profiles::inline(profile);
    if budget
        .max_items
        .is_some_and(|max| candidate.items.len() > max)
        || !fits(&candidate.blocks, budget)
    {
        return None;
    }
    Some(Projection {
        blocks: candidate.blocks.clone(),
        counts: candidate.counts.clone(),
    })
}

fn images(blocks: &[Block]) -> impl Iterator<Item = Block> + '_ {
    blocks
        .iter()
        .filter(|block| matches!(block, Block::Image { .. }))
        .cloned()
}

fn unit_count(kind: ProjectionCountKind, original: u64, displayed: u64) -> ProjectionCount {
    ProjectionCount {
        kind,
        original,
        displayed,
        omitted: original.saturating_sub(displayed),
    }
}

fn with_line_count(candidate: &Candidate, blocks: Vec<Block>) -> Projection {
    let original = measure_blocks(&candidate.blocks);
    let displayed = measure_blocks(&blocks);
    let mut counts: Vec<ProjectionCount> = candidate
        .counts
        .iter()
        .filter(|c| {
            !matches!(
                c.kind,
                ProjectionCountKind::Line | ProjectionCountKind::Byte
            )
        })
        .cloned()
        .collect();
    counts.push(unit_count(
        ProjectionCountKind::Line,
        original.lines as u64,
        displayed.lines as u64,
    ));
    counts.push(unit_count(
        ProjectionCountKind::Byte,
        original.bytes as u64,
        displayed.bytes as u64,
    ));
    Projection { blocks, counts }
}

pub enum End {
    Head,
    Tail,
}

/// The text cut at one end, with a notice about the rest.
pub fn bounded(
    candidate: &Candidate,
    budget: Budget,
    end: End,
    notice: Option<Vec<Block>>,
) -> Projection {
    let notice = notice.unwrap_or_else(|| {
        let lead = "Output shortened to fit the model result budget.";
        let text = match recovery_text(candidate) {
            Some(recovery) => format!("{lead}\n{recovery}"),
            None => lead.to_owned(),
        };
        vec![Block::text(text)]
    });
    let reserved = measure_blocks(&notice);
    let max_bytes = budget.max_bytes.saturating_sub(reserved.bytes);
    let max_lines = budget.max_lines.saturating_sub(reserved.lines);
    let text = joined_text(&candidate.blocks);
    let cut = match end {
        End::Head => text_head(&text, max_bytes, max_lines),
        End::Tail => text_tail(&text, max_bytes, max_lines),
    };
    let mut blocks = Vec::new();
    if !cut.is_empty() {
        blocks.push(Block::text(cut));
    }
    blocks.extend(images(&candidate.blocks));
    blocks.extend(notice.iter().cloned());
    // A path can itself exhaust the budget. Prefer exact locator metadata and remove body.
    if !fits(&blocks, budget) {
        let locator = text_head(&joined_text(&notice), budget.max_bytes, budget.max_lines);
        return with_line_count(candidate, vec![Block::text(locator)]);
    }
    with_line_count(candidate, blocks)
}

const HEAD_TAIL_MAX_LINE_UNITS: usize = 2_000;

/// Head and tail lines of the body, with the status kept whole above them.
pub fn head_tail(candidate: &Candidate, profile: AgentResultProfileId) -> Projection {
    let budget = profiles::overflow(profile);
    let prefix = joined_text(&candidate.status);
    let joined;
    let body = match &candidate.body {
        Some(body) => body.as_str(),
        None => {
            joined = joined_text(&candidate.blocks);
            joined.as_str()
        }
    };
    let body = body
        .strip_suffix("\r\n")
        .or_else(|| body.strip_suffix('\n'))
        .unwrap_or(body);
    let source: Vec<&str> = if body.is_empty() {
        Vec::new()
    } else {
        split_lines(body)
    };
    let total = source.len();
    let locator = recovery_locator(candidate)
        .map(|locator| format!(" {locator}"))
        .unwrap_or_default();
    // Reserve the widest notice, the status prefix and the gap marker before selecting lines.
    let widest = format!(
        "[Showing lines 1-{total} and {total}-{total} of {total}; {} omitted.{locator}]",
        format_size(body.len())
    );
    let reserved = measure_text(&format!("{widest}        "));
    // Without a status the prefix takes no byte at all.
    let (prefix_bytes, prefix_lines) = if prefix.is_empty() {
        (0, 0)
    } else {
        let size = measure_text(&prefix);
        (size.bytes + 1, size.lines)
    };
    let max_bytes = budget
        .max_bytes
        .saturating_sub(prefix_bytes + reserved.bytes + 1 + 4);
    let max_lines = budget
        .max_lines
        .saturating_sub(prefix_lines + reserved.lines + 1)
        .max(1);
    let share = budget.head_share.unwrap_or(0.5);
    let head_lines = (max_lines as f64 * share).floor() as usize;
    let head_budget = (max_bytes as f64 * share).floor() as usize;
    let mut head = Vec::new();
    let mut head_bytes = 0;
    for line in &source {
        if head.len() >= head_lines {
            break;
        }
        let shown = shorten(line, HEAD_TAIL_MAX_LINE_UNITS);
        let size = shown.len() + 1;
        if head_bytes + size > head_budget {
            break;
        }
        head.push(shown);
        head_bytes += size;
    }
    let mut tail: Vec<String> = Vec::new();
    let mut tail_bytes = 0;
    for line in source[head.len()..].iter().rev() {
        if head.len() + tail.len() >= max_lines {
            break;
        }
        let shown = shorten(line, HEAD_TAIL_MAX_LINE_UNITS);
        let size = shown.len() + 1;
        if head_bytes + tail_bytes + size > max_bytes {
            // One oversized final line still shows its end rather than nothing.
            if head.is_empty() && tail.is_empty() {
                tail.push(text_tail(&shown, max_bytes, 1));
            }
            break;
        }
        tail.push(shown);
        tail_bytes += size;
    }
    tail.reverse();
    let (head_count, tail_start) = (head.len(), total - tail.len());
    let shown_bytes: usize = source[..head_count]
        .iter()
        .chain(&source[tail_start..])
        .map(|line| line.len() + 1)
        .sum();
    let omitted = (body.len() + 1).saturating_sub(shown_bytes);
    let shown = if head_count >= tail_start {
        "Long lines shortened.".to_owned()
    } else {
        let ranges = if tail_start >= total {
            format!("lines 1-{head_count}")
        } else if head_count == 0 {
            format!("lines {}-{total}", tail_start + 1)
        } else {
            format!("lines 1-{head_count} and {}-{total}", tail_start + 1)
        };
        format!(
            "Showing {ranges} of {total}; {} omitted.",
            format_size(omitted)
        )
    };
    let gap = tail_start > head_count && !head.is_empty() && !tail.is_empty();
    let mut lines = Vec::new();
    if !prefix.is_empty() {
        lines.push(prefix);
    }
    lines.append(&mut head);
    if gap {
        lines.push("…".to_owned());
    }
    lines.append(&mut tail);
    lines.push(format!("[{shown}{locator}]"));
    let mut blocks = vec![Block::text(lines.join("\n"))];
    blocks.extend(images(&candidate.blocks));
    with_line_count(candidate, blocks)
}

/// `text.split(/\r?\n/)`.
pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let last = lines.len() - 1;
    for line in &mut lines[..last] {
        *line = line.strip_suffix('\r').unwrap_or(line);
    }
    lines
}

fn format_size(bytes: usize) -> String {
    nerve_compat::number::format_byte_size(bytes as u64)
}

/// One recovery locator: the combined output when retained, else stdout plus non-empty stderr.
fn recovery_locator(candidate: &Candidate) -> Option<String> {
    let files: Vec<(&ValidatedToolArtifact, &str)> = candidate
        .artifacts
        .iter()
        .filter(|a| recovers(a))
        .filter_map(|a| agent_path(a).map(|path| (a, path)))
        .collect();
    let named = |word: &str| {
        files.iter().find(|(item, _)| {
            format!("{} {}", item.id, item.label)
                .to_ascii_lowercase()
                .contains(word)
        })
    };
    if let Some((_, path)) = named("combined") {
        return Some(format!("Full output: {path}"));
    }
    let (stdout, stderr) = (named("stdout"), named("stderr"));
    let mut streams = Vec::new();
    if let Some((item, path)) = stdout
        && (item.size.bytes > 0 || stderr.is_none())
    {
        streams.push(format!("stdout: {path}"));
    }
    if let Some((item, path)) = stderr
        && item.size.bytes > 0
    {
        streams.push(format!("stderr: {path}"));
    }
    if !streams.is_empty() {
        return Some(format!("Full output: {}", streams.join("; ")));
    }
    files
        .first()
        .map(|(_, path)| format!("Full output: {path}"))
}

fn recovery_text(candidate: &Candidate) -> Option<String> {
    let recoverable: Vec<(&ValidatedToolArtifact, &str)> = candidate
        .artifacts
        .iter()
        .filter(|a| recovers(a))
        .filter_map(|a| agent_path(a).map(|path| (a, path)))
        .collect();
    let complete = |item: &ValidatedToolArtifact, path: &str| {
        let mut tools = tool_names(item);
        if tools.is_empty() {
            tools.push("read".to_owned());
        }
        format!(
            "{} No need to rerun.",
            saved_file_notice("Complete result", path, item.size.lines, &tools)
        )
    };
    let combined = recoverable.iter().find(|(item, _)| {
        item.id.contains("combined")
            || nerve_compat::text::to_lower_case(&item.label).contains("combined")
    });
    if let Some((item, path)) = combined {
        return Some(complete(item, path));
    }
    if recoverable.len() > 1 {
        let paths: Vec<String> = recoverable
            .iter()
            .map(|(item, path)| format!("{}: {path}", item.label))
            .collect();
        return Some(format!(
            "Recovery files:\n{}\nInspect with read or grep; do not rerun merely to recover output.",
            paths.join("\n")
        ));
    }
    recoverable.first().map(|(item, path)| complete(item, path))
}

fn plural(noun: &str) -> String {
    if let Some(stem) = noun.strip_suffix('y') {
        format!("{stem}ies")
    } else if noun.ends_with('s') {
        noun.to_owned()
    } else if ["ch", "sh", "x", "z"].iter().any(|end| noun.ends_with(end)) {
        format!("{noun}es")
    } else {
        format!("{noun}s")
    }
}

fn selection_notice(candidate: &Candidate, original: u64, displayed: u64) -> Block {
    let noun = candidate.noun.as_deref().unwrap_or("item");
    let label = if displayed == 1 {
        noun.to_owned()
    } else {
        plural(noun)
    };
    // A guided listing states the cut on one line; others state what was omitted.
    let mut lines = vec![match candidate.guidance.as_deref() {
        Some(guidance) if !guidance.is_empty() => {
            format!("Showing {displayed} of {original} {label}. {guidance}")
        }
        _ => format!(
            "Showing {displayed} of {original} {label}; {} omitted.",
            original.saturating_sub(displayed)
        ),
    }];
    lines.extend(candidate.continuation.iter().map(continuation_text));
    lines.extend(recovery_text(candidate));
    Block::text(lines.join("\n"))
}

/// What a budget still has room for.
struct Ledger {
    budget: Budget,
    bytes: usize,
    lines: usize,
    items: usize,
}

impl Ledger {
    fn commit(&mut self, blocks: &[Block], item: bool) -> bool {
        let measured = measure_blocks(blocks);
        let fits = self.bytes + measured.bytes <= self.budget.max_bytes
            && self.lines + measured.lines <= self.budget.max_lines
            && (!item || self.budget.max_items.is_none_or(|max| self.items < max));
        if fits {
            self.bytes += measured.bytes;
            self.lines += measured.lines;
            self.items += usize::from(item);
        }
        fits
    }
}

/// Keeps whole items.
pub fn item_aware(candidate: &Candidate, profile: AgentResultProfileId) -> Projection {
    let budget = profiles::overflow(profile);
    let kind = ProjectionCountKind::Item;
    let original = candidate
        .counts
        .iter()
        .find(|c| c.kind == kind)
        .map_or(candidate.items.len() as u64, |c| c.original);
    let mut ledger = Ledger {
        budget,
        bytes: 0,
        lines: 0,
        items: 0,
    };
    ledger.commit(&[selection_notice(candidate, original, original)], false);
    ledger.commit(&candidate.status, false);
    let selected: Vec<&Item> = candidate
        .items
        .iter()
        .filter(|item| ledger.commit(&item.blocks, true))
        .collect();
    let notice = selection_notice(candidate, original, selected.len() as u64);
    let all = candidate
        .status
        .iter()
        .chain(selected.iter().flat_map(|item| &item.blocks))
        .cloned()
        .chain([notice]);
    let mut blocks: Vec<Block> = Vec::new();
    for block in all {
        match (blocks.last_mut(), block) {
            (Some(Block::Text { text: previous }), Block::Text { text }) => {
                previous.push('\n');
                previous.push_str(&text);
            }
            (_, block) => blocks.push(block),
        }
    }
    if !fits(&blocks, budget) {
        let joined = Candidate {
            blocks,
            ..candidate.clone()
        };
        return bounded(&joined, budget, End::Head, None);
    }
    let mut counts: Vec<ProjectionCount> = candidate
        .counts
        .iter()
        .filter(|c| c.kind != kind)
        .cloned()
        .collect();
    counts.push(unit_count(kind, original, selected.len() as u64));
    Projection { blocks, counts }
}

/// Removes the read executor's trailer lines, which a re-bounded view replaces with its own.
fn without_read_trailer(text: &str) -> &str {
    let mut end = text.len();
    loop {
        // `lastIndexOf("\n\n", end - 1)`: the separator may start at `end - 1`.
        let Some(start) = text[..(end + 1).min(text.len())].rfind("\n\n") else {
            return &text[..end];
        };
        let line = text.get(start + 2..end).unwrap_or_default();
        if line.contains('\n') || !is_read_trailer(line) {
            return &text[..end];
        }
        end = start;
    }
}

fn is_read_trailer(line: &str) -> bool {
    let digits = |text: &str| -> usize { text.bytes().take_while(u8::is_ascii_digit).count() };
    let number = |text: &mut &str| {
        let n = digits(text);
        *text = &text[n..];
        n > 0
    };
    if line.starts_with("No lines at offset") {
        return true;
    }
    if let Some(mut rest) = line.strip_prefix("Lines ") {
        if !number(&mut rest) {
            return false;
        }
        let Some(mut rest) = rest.strip_prefix('-') else {
            return false;
        };
        if !number(&mut rest) {
            return false;
        }
        return rest
            .strip_prefix(" of ")
            .is_some_and(|rest| digits(rest) > 0);
    }
    line.strip_prefix("Line ")
        .is_some_and(|mut rest| number(&mut rest) && rest.starts_with(" cut at"))
}

/// A head view that names the line to continue at.
pub fn continuation_aware(candidate: &Candidate, profile: AgentResultProfileId) -> Projection {
    let budget = profiles::overflow(profile);
    let line = candidate.continuation.iter().find_map(|item| match item {
        ExactContinuation::Line {
            displayed_start,
            total,
            ..
        } => Some((*displayed_start, *total)),
        _ => None,
    });
    let Some((start, total)) = line else {
        let notice = continuation_notice(candidate);
        return bounded(candidate, budget, End::Head, Some(notice));
    };
    let source = candidate
        .blocks
        .iter()
        .filter_map(Block::as_text)
        .map(without_read_trailer)
        .collect::<Vec<_>>()
        .join("\n");
    let next = |offset: u64| format!("Next: {{{}:{offset}}}", json::quote("offset"));
    let reserve = format!("Lines {start}-000000 of {total}. {}", next(1_000_000));
    let selected = text_head(
        &source,
        budget.max_bytes.saturating_sub(reserve.len()),
        budget
            .max_content_lines
            .unwrap_or(budget.max_lines - 1)
            .min(budget.max_lines - 1),
    );
    let shown = measure_text(&selected).lines as u64;
    // `max(start - 1, start + shown - 1)`, which is -1 only for a start of zero.
    let after = start + shown;
    let end = if after == 0 {
        "-1".to_owned()
    } else {
        (after - 1).to_string()
    };
    let mut blocks = Vec::new();
    if !selected.is_empty() {
        blocks.push(Block::text(selected));
    }
    blocks.extend(images(&candidate.blocks));
    blocks.push(Block::text(format!(
        "Lines {start}-{end} of {total}. {}",
        next(after)
    )));
    with_line_count(candidate, blocks)
}

fn continuation_notice(candidate: &Candidate) -> Vec<Block> {
    let mut lines: Vec<String> = candidate
        .continuation
        .iter()
        .map(|continuation| {
            let hint = continuation_text(continuation);
            match continuation {
                ExactContinuation::Line {
                    displayed_start,
                    displayed_end,
                    total,
                    ..
                } => format!("Lines {displayed_start}-{displayed_end} of {total}. {hint}"),
                ExactContinuation::Byte {
                    displayed_start,
                    displayed_end,
                    total,
                    ..
                } => format!(
                    "Bytes {displayed_start}-{} of {total}. {hint}",
                    *displayed_end as i64 - 1
                ),
                _ => hint,
            }
        })
        .collect();
    lines.extend(recovery_text(candidate));
    let text = if lines.is_empty() {
        "Output shortened; refine the request to continue.".to_owned()
    } else {
        lines.join("\n")
    };
    vec![Block::text(text)]
}

/// Status and the saved files, instead of the content.
pub fn artifact_index(candidate: &Candidate, profile: AgentResultProfileId) -> Projection {
    let budget = profiles::overflow(profile);
    let mut lines: Vec<String> = candidate
        .status
        .iter()
        .filter_map(Block::as_text)
        .map(str::to_owned)
        .collect();
    let mut any = false;
    for artifact in candidate.artifacts.iter().filter(|a| available(a)) {
        any = true;
        let location = match &artifact.access {
            ToolArtifactAccess::AgentFile { path } => Some(path.as_str()),
            ToolArtifactAccess::ManagedReference { logical_path } => Some(logical_path.as_str()),
            ToolArtifactAccess::MetadataOnly { location } => location.as_deref(),
        }
        .filter(|location| !location.is_empty());
        let kind = serde_json::to_value(&artifact.format)
            .ok()
            .and_then(|v| v["kind"].as_str().map(str::to_owned))
            .unwrap_or_default();
        let path = location.map(|l| format!("\nPath: {l}")).unwrap_or_default();
        lines.push(format!(
            "{}: {kind}, {} bytes{path}",
            artifact.label, artifact.size.bytes
        ));
        let tools = tool_names(artifact);
        if !tools.is_empty() && location.is_some() {
            lines.push(format!(
                "Inspect with {}; do not rerun merely to recover output.",
                tools.join(" or ")
            ));
        }
    }
    if !any {
        lines.push(
            "No validated recovery artifact is available; bounded inline details follow."
                .to_owned(),
        );
        let notice = vec![Block::text(lines.join("\n"))];
        return bounded(candidate, budget, End::Head, Some(notice));
    }
    let text = text_head(&lines.join("\n"), budget.max_bytes, budget.max_lines);
    with_line_count(candidate, vec![Block::text(text)])
}
