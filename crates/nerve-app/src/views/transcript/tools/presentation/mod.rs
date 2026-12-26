//! What a tool card shows, as data: the port of the web's pure tool
//! presentation logic (`workbench-app/src/lib/presentation/tools/`). Views
//! call [`present`] with a [`ToolRow`] and render the result; they never read
//! the row's JSON themselves.
//!
//! - `args`: the arguments from every source, with partial-JSON decoding and
//!   redaction (`argument-source.ts`);
//! - `result`, `view`: the stored result decoded per tool
//!   (`tool-result-parser.ts`, `tool-view-helpers.ts`);
//! - `arguments`: header argument, argument chips and the persistent
//!   argument body (`lifecycle/core-specs.ts` and siblings);
//! - `summary`: result chips and "See Details" (`tool-presentation.ts`);
//! - `activity`: stage, status glyph, lead chip, mounted sections
//!   (`tool-activity-state.ts`, `lead-chip.ts`);
//! - `reveal`: how much of streamed argument text to show
//!   (`tool-argument-reveal.ts`, `tool-draft-args-preview.ts`).
// The first views to use this land with the card; unused API stays documented.
#![allow(dead_code, unused_imports)]

pub mod activity;
pub mod args;
pub mod arguments;
pub mod chips;
pub mod extension;
pub mod interactive;
pub mod paths;
pub mod python;
pub mod quick_script;
pub mod result;
pub mod reveal;
pub mod summary;
pub mod view;

use serde_json::Value;

// The API surface views import from here.
pub use activity::{Glyph, LeadInput, ResultMode, Sections, Status, VisualStage};
pub use args::{ArgSource, StructuredEntry};
pub use arguments::{ArgBody, ArgPresentation, KeyValue, Language, Placeholder, SkeletonVariant};
pub use chips::{Chip, DetailsAction, PrimaryArg, Tone};
pub use result::{COLLAPSED_LINES, SLIDE_OVERSCAN_LINES, split_logical_lines, tail_logical_text};
pub use view::{EntryKindView, ImageRef, LsEntry, MatchGroup, ToolView, parse_tool_view};

use activity::{
    SectionsInput, derive_sections, lead_stage_for, risk_chip, status_of, timing, visible_stage,
    visual_stage,
};
use arguments::{DiffSection, Stage, ToolKind, is_core_tool, present_arguments, spec};
use chips::plural_s;
use result::count_logical_lines;
use view::{ParseInput, raw_args};

use crate::transcript::rows::{ToolRow, ToolStatus};

/// What the presentation needs besides the row.
#[derive(Clone, Copy, Debug)]
pub struct PresentCtx<'a> {
    /// The conversation's working directory (the snapshot's
    /// `config.workingDirectory`); paths show relative to it.
    pub cwd: &'a str,
    /// The call has been queued long enough to show as queued
    /// ([`activity::QUEUED_INDICATOR_DELAY_MS`]); otherwise it reads as running.
    pub queued_visible: bool,
    /// The view the call's tool declares, when an extension contributes it
    /// (`tool.list`).
    pub extension: Option<&'a extension::ExtensionToolDecl>,
}

/// One block of a card body, in display order.
#[derive(Clone, Debug, PartialEq)]
pub enum Section {
    /// Source text: a command, script, file content, written content.
    Code {
        label: Option<&'static str>,
        text: String,
        /// A name `markdown::highlight` takes; plain text when `None`.
        language: Option<&'static str>,
        /// Show the last lines (streamed content) rather than the first.
        tail: bool,
    },
    /// Process output: the last [`COLLAPSED_LINES`] lines, ANSI colours.
    Output {
        label: Option<&'static str>,
        text: String,
        /// The call is still running (a live tail).
        live: bool,
    },
    /// One diff per edit operation (`-old` / `+new` lines).
    Diffs {
        sections: Vec<DiffSection>,
        tail: bool,
    },
    Markdown(String),
    /// Plain wrapped text under an optional label.
    Text {
        label: Option<&'static str>,
        text: String,
    },
    KeyValues {
        label: Option<&'static str>,
        items: Vec<KeyValue>,
    },
    /// Grep: path groups with `line │ text` rows.
    Matches(Vec<MatchGroup>),
    /// Find: file paths with the path to open.
    Paths(Vec<(String, String)>),
    /// Ls: directories first.
    Entries(Vec<LsEntry>),
    Image(ImageRef),
    /// A muted note: `No output.`
    Empty(&'static str),
}

/// A tool call, ready to render.
#[derive(Clone, Debug)]
pub struct ToolPresentation {
    /// The tool's name, as the header's badge.
    pub name: String,
    /// The header argument: a command, path or link.
    pub primary: Option<PrimaryArg>,
    pub stage: VisualStage,
    pub status: Status,
    pub lead: LeadInput,
    pub risk: Option<Chip>,
    /// Footer chips after the lead and risk chips, in order of first
    /// appearance.
    pub chips: Vec<Chip>,
    /// "See Details" with the number of hidden lines.
    pub details: Option<DetailsAction>,
    /// The daemon can return the full call: [`ToolRow::record_id`] is known and
    /// the call is not drafting.
    pub can_view_details: bool,
    pub sections: Sections,
    /// The argument body and result, in order, for the mounted sections.
    pub body: Vec<Section>,
    /// The skeleton shown in the result slot while the call runs.
    pub skeleton: Option<Placeholder>,
    /// Text of a failed call, trimmed for the card.
    pub error: Option<String>,
    /// The approval prompt's argument details, while the call awaits approval.
    pub approval: Option<ArgPresentation>,
    pub background_task_id: Option<String>,
    /// The typed result, for views that need more than `body`.
    pub view: ToolView,
    /// The arguments, as presented.
    pub arguments: ArgPresentation,
}

impl ToolPresentation {
    /// Footer chips at `now_ms`: lead (a clock while running), risk, the rest.
    pub fn footer_chips(&self, now_ms: i64) -> Vec<Chip> {
        let mut chips = vec![self.lead.chip(now_ms)];
        chips.extend(self.risk.clone());
        chips.extend(self.chips.iter().cloned());
        chips
    }

    /// Whether the lead chip changes with time (a running clock).
    pub fn ticking(&self) -> bool {
        self.lead.ticking()
    }
}

/// Text of a stored preview, for failed calls (`toolPreviewText`).
fn preview_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Object(map) => {
            if let Some(Value::String(content)) = map.get("content") {
                return content.clone();
            }
            if let Some(Value::Array(blocks)) = map.get("contentBlocks") {
                return blocks
                    .iter()
                    .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n");
            }
            String::new()
        }
        _ => String::new(),
    }
}

fn kind_of(row: &ToolRow, view: &ToolView, declared: bool) -> ToolKind {
    if is_core_tool(&row.name) {
        ToolKind::Core
    } else if declared || matches!(view, ToolView::Extension(_)) {
        ToolKind::Extension
    } else {
        ToolKind::Unknown
    }
}

fn argument_stage(row: &ToolRow) -> Stage {
    match row.status {
        ToolStatus::Drafting => Stage::Drafting,
        ToolStatus::Failed | ToolStatus::Denied | ToolStatus::Cancelled => Stage::Failed,
        ToolStatus::Completed => Stage::Completed,
        _ => Stage::Executing,
    }
}

/// Chips in order of first appearance, one per identity (`mergeMetaItems`).
fn merge_chips(groups: &[&[Chip]]) -> Vec<Chip> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for chip in groups.iter().flat_map(|g| g.iter()) {
        let key = chip.identity("meta:");
        if seen.contains(&key) {
            continue;
        }
        seen.push(key.clone());
        out.push(Chip {
            key,
            ..chip.clone()
        });
    }
    out
}

/// Argument chips, then result chips; a later chip of the same identity
/// replaces an earlier one in its place (`toolPresentation`).
fn merge_result_chips(argument: &[Chip], result: &[Chip]) -> Vec<Chip> {
    let mut out: Vec<Chip> = Vec::new();
    for chip in argument.iter().chain(result) {
        let key = chip.identity("result:");
        let chip = Chip {
            key: key.clone(),
            ..chip.clone()
        };
        match out.iter_mut().find(|c| c.key == key) {
            Some(existing) => *existing = chip,
            None => out.push(chip),
        }
    }
    out
}

/// Chips the drafting card previews before the arguments finish.
fn draft_meta(name: &str, source: &ArgSource, secondary: &[Chip]) -> Vec<Chip> {
    let mut meta = Vec::new();
    match name {
        "write" => {
            if let Some(lines) = source
                .string_metrics("content")
                .map(|m| m.lines)
                .filter(|l| *l > 0)
            {
                meta.push(Chip::keyed("write-lines", plural_s(lines, "line")));
            }
        }
        "edit" => {
            let (operations, additions, deletions) = arguments::edit_stats(source);
            if operations > 0 || additions > 0 {
                meta.push(Chip::keyed("add", format!("+{additions}")).tone(Tone::Success));
                meta.push(Chip::keyed("del", format!("−{deletions}")).tone(Tone::Destructive));
            }
        }
        "bash" => {
            let lines = source.string_metrics("command").map_or(0, |m| m.lines);
            if lines > 1 {
                meta.push(Chip::new(plural_s(lines, "command line")).tone(Tone::Info));
            }
        }
        "python_exec" => {
            let lines = source.string_metrics("code").map_or(0, |m| m.lines);
            if lines > 0 {
                meta.push(Chip::new(plural_s(lines, "code line")).tone(Tone::Info));
            }
            if source.string("path").is_some_and(|p| !p.is_empty())
                && source.string("code").is_none_or(|c| c.is_empty())
            {
                meta.push(Chip::new("file").tone(Tone::Info));
            }
        }
        _ => {}
    }
    // Merged by text, as the web's `mergeDraftMeta` does.
    let mut seen: Vec<String> = Vec::new();
    meta.into_iter()
        .chain(secondary.iter().cloned())
        .filter(|chip| {
            if seen.contains(&chip.text) {
                false
            } else {
                seen.push(chip.text.clone());
                true
            }
        })
        .collect()
}

/// The section of a call's arguments. Code stays plain while it is `drafting`:
/// every chunk would be parsed anew, and the colours would flicker.
fn arg_section(body: &ArgBody, drafting: bool) -> Option<Section> {
    match body {
        ArgBody::None => None,
        ArgBody::Code {
            text,
            language,
            label,
            tail,
        } => Some(Section::Code {
            label: *label,
            text: text.clone(),
            language: language.highlight_name().filter(|_| !drafting),
            tail: *tail,
        }),
        ArgBody::DiffSections { sections, tail } => Some(Section::Diffs {
            sections: sections.clone(),
            tail: *tail,
        }),
        ArgBody::KeyValues(items) => Some(Section::KeyValues {
            label: None,
            items: items.clone(),
        }),
    }
}

fn has_durable_body(view: &ToolView) -> bool {
    match view {
        ToolView::Bash(v) => !v.output.is_empty(),
        ToolView::Python(v) => !v.output.is_empty(),
        ToolView::QuickScript(v) => {
            !v.host_calls.is_empty()
                || !v.planned_operations.is_empty()
                || !v.artifacts.is_empty()
                || v.status.as_deref().is_some_and(|s| s != "completed")
        }
        ToolView::Generic(v) => v.result_text.is_some() || !v.result.is_empty(),
        ToolView::Read(v) => v.image.is_some() || v.content.as_ref().is_some_and(|c| !c.is_empty()),
        ToolView::Edit(v) => v.diff.as_ref().is_some_and(|d| !d.is_empty()),
        ToolView::Write(v) => v.content.as_ref().is_some_and(|c| !c.is_empty()),
        ToolView::Grep(v) => v.match_count > 0,
        ToolView::Find(v) => v.count > 0,
        ToolView::Ls(v) => v.total > 0,
        ToolView::WebFetch(v) => v.content.as_ref().is_some_and(|c| !c.is_empty()),
        ToolView::Extension(v) => {
            v.sections.iter().any(|s| !s.value.is_null())
                || !v.result_text.is_empty()
                || !v.artifacts.is_empty()
        }
    }
}

/// The result sections of a settled or running call (the tool views' bodies).
fn result_sections(
    view: &ToolView,
    status: ToolStatus,
    has_command_section: bool,
    failed_args: &[StructuredEntry],
) -> Vec<Section> {
    let completed = status == ToolStatus::Completed;
    let mut out = Vec::new();
    match view {
        ToolView::Read(v) => {
            if let Some(image) = &v.image {
                out.push(Section::Image(image.clone()));
            } else if let Some(content) = v.content.as_ref().filter(|c| !c.is_empty()) {
                out.push(Section::Code {
                    label: None,
                    text: content.clone(),
                    language: v
                        .rel_path
                        .as_deref()
                        .and_then(crate::markdown::highlight::language_for_path),
                    tail: false,
                });
            } else if completed {
                out.push(Section::Empty("Empty file."));
            }
        }
        ToolView::Bash(v) => push_output(
            &mut out,
            &v.output,
            status,
            has_command_section,
            "No output.",
        ),
        ToolView::Python(v) => push_output(
            &mut out,
            &v.output,
            status,
            has_command_section,
            "No output.",
        ),
        ToolView::Edit(v) => {
            // The argument body already shows every operation's diff.
            let unchanged = completed
                && v.diff.as_ref().is_none_or(|d| d.is_empty())
                && v.operations.as_ref().map_or(v.operation_count, Vec::len) == 0;
            if unchanged {
                out.push(Section::Empty("No changes."));
            }
        }
        ToolView::Write(v) => {
            // The argument body already holds the written content.
            if completed && v.content.as_ref().is_none_or(|c| c.is_empty()) {
                out.push(Section::Empty("Empty file written."));
            }
        }
        ToolView::Grep(v) => {
            if v.match_count == 0 && completed {
                out.push(Section::Empty("No matches."));
            } else if v.match_count > 0 {
                out.push(Section::Matches(v.groups.clone()));
            }
        }
        ToolView::Find(v) => {
            if v.count == 0 && completed {
                out.push(Section::Empty("No files found."));
            } else if v.count > 0 {
                out.push(Section::Paths(
                    v.paths
                        .iter()
                        .zip(&v.open_paths)
                        .map(|(p, o)| (p.clone(), o.clone()))
                        .collect(),
                ));
            }
        }
        ToolView::Ls(v) => {
            if v.total == 0 && completed {
                out.push(Section::Empty("Empty directory."));
            } else if v.total > 0 {
                let mut entries = v.entries.clone();
                entries.sort_by(|a, b| {
                    match (
                        a.kind == EntryKindView::Directory,
                        b.kind == EntryKindView::Directory,
                    ) {
                        (true, false) => std::cmp::Ordering::Less,
                        (false, true) => std::cmp::Ordering::Greater,
                        _ => a.path.to_lowercase().cmp(&b.path.to_lowercase()),
                    }
                });
                out.push(Section::Entries(entries));
            }
        }
        ToolView::WebFetch(v) => {
            if let Some(content) = v.content.as_ref().filter(|c| !c.is_empty()) {
                out.push(Section::Code {
                    label: None,
                    text: content.clone(),
                    language: v.converted.then_some("markdown"),
                    tail: false,
                });
            } else if completed {
                out.push(Section::Empty("No content."));
            }
        }
        ToolView::QuickScript(v) => {
            push_output(&mut out, &v.output, status, true, "No output.");
            if let Some(error) = v.error.as_ref().filter(|e| !e.is_empty()) {
                out.push(Section::Text {
                    label: Some("Error"),
                    text: error.clone(),
                });
            }
        }
        ToolView::Extension(v) => {
            if !v.result_text.is_empty() {
                out.push(Section::Text {
                    label: None,
                    text: v.result_text.clone(),
                });
            } else if completed {
                out.push(Section::Empty("No output."));
            }
        }
        ToolView::Generic(v) => {
            let show_args = !v.args.is_empty()
                && matches!(
                    status,
                    ToolStatus::Failed | ToolStatus::Denied | ToolStatus::Cancelled
                );
            if let Some(text) = &v.result_text {
                out.push(Section::Text {
                    label: Some("Result"),
                    text: text.clone(),
                });
            } else if !v.result.is_empty() {
                out.push(Section::KeyValues {
                    label: None,
                    items: entry_items(&v.result),
                });
            } else if completed {
                out.push(Section::Empty("No output."));
            }
            if show_args {
                out.push(Section::KeyValues {
                    label: Some("Recorded arguments"),
                    items: entry_items(failed_args),
                });
            }
        }
    }
    out
}

fn entry_items(entries: &[StructuredEntry]) -> Vec<KeyValue> {
    entries
        .iter()
        .map(|e| KeyValue {
            label: e.key.clone(),
            value: e.value.clone(),
            mono: true,
            warning: e.redacted,
        })
        .collect()
}

fn push_output(
    out: &mut Vec<Section>,
    output: &str,
    status: ToolStatus,
    has_command_section: bool,
    empty: &'static str,
) {
    if !output.is_empty() {
        out.push(Section::Output {
            label: has_command_section.then_some("Output"),
            text: output.to_string(),
            live: status == ToolStatus::Running,
        });
    } else if status == ToolStatus::Completed {
        out.push(Section::Empty(empty));
    }
}

/// Everything a card needs for `row`.
pub fn present(row: &ToolRow, ctx: &PresentCtx) -> ToolPresentation {
    let mut view = parse_tool_view(&ParseInput { row, cwd: ctx.cwd });
    let declared = ctx.extension.filter(|_| !is_core_tool(&row.name));
    // A declared tool's call without a stored result: its live sections.
    if let Some(decl) = declared
        && matches!(view, ToolView::Generic(_))
        && result::parse_tool_result(&row.result_preview).is_none()
    {
        view = ToolView::Extension(extension::pending_view(
            &row.name,
            decl,
            row.status == ToolStatus::Running,
            &row.live_output,
        ));
    }
    let kind = kind_of(row, &view, declared.is_some());
    let source = ArgSource::new(None, row.partial_args.as_deref(), &raw_args(row));
    let present_arguments = |name: &str, kind, source: &ArgSource, stage, cwd: &str| {
        if kind == ToolKind::Extension {
            extension::arguments(source, stage, cwd, declared)
        } else {
            present_arguments(name, kind, source, stage, cwd)
        }
    };
    let drafting = row.status == ToolStatus::Drafting;
    let stage = visual_stage(row);
    let visible = visible_stage(stage, ctx.queued_visible);

    // Arguments at the call's own stage, and at "completed" for the result
    // chips (they read the same preview).
    let arguments = present_arguments(&row.name, kind, &source, argument_stage(row), ctx.cwd);
    let completed_args = present_arguments(&row.name, kind, &source, Stage::Completed, ctx.cwd);
    let summary = summary::summarize(&view, row, &completed_args);

    let spec = spec(&row.name, kind);
    let background = summary.background_task_id.is_some();
    let status = status_of(row, &view, visible, background);

    // Header argument: the result's, else the arguments'.
    let primary = if drafting {
        arguments.primary.clone()
    } else {
        summary
            .primary
            .clone()
            .or_else(|| arguments.primary.clone())
    };

    let (started, settled) = timing(row);
    let dismissed = false;
    let lead = LeadInput {
        stage: lead_stage_for(visible, row.status, dismissed),
        started_ms: started,
        settled_ms: settled,
    };
    let risk = risk_chip(row.supervision.as_ref());

    let chips = if drafting {
        let chips = draft_meta(&row.name, &source, &arguments.secondary);
        merge_chips(&[&chips])
    } else {
        let result = merge_result_chips(&completed_args.secondary, &summary.meta);
        merge_chips(&[&arguments.secondary, &result])
            .into_iter()
            .filter(|c| c.key != activity::LEAD_CHIP_KEY && c.key != activity::RISK_CHIP_KEY)
            .collect()
    };

    let error = (row.status == ToolStatus::Failed)
        .then(|| preview_text(&row.result_preview))
        .filter(|t| !t.trim().is_empty())
        .map(|t| paths::trim_text_preview(&t, 4, 2, 2_000).text);

    let interactive = matches!(row.name.as_str(), "ask_user" | "plan_present");
    let has_approval = row.status == ToolStatus::AwaitingApproval;
    let sections = derive_sections(&SectionsInput {
        status: row.status,
        region: spec.region,
        has_argument_body: !arguments.body.is_none(),
        has_durable_body: has_durable_body(&view),
        has_approval,
        interactive,
        placeholder: spec.placeholder,
        footer_items: chips.len() + 1,
        has_details_action: !drafting && row.record_id.is_some(),
        has_error: error.is_some(),
    });

    let mut body = Vec::new();
    if sections.argument_visible
        && let Some(section) = arg_section(&arguments.body, drafting)
    {
        body.push(section);
    }
    if sections.result_mode == ResultMode::Output {
        let has_command_section = match &view {
            ToolView::Bash(v) => v
                .command
                .as_ref()
                .is_some_and(|c| c.contains(['\r', '\n']) || c.chars().count() > 500),
            ToolView::Python(v) => v.code.is_some() && !arguments.body.is_none(),
            _ => false,
        };
        let failed_args = match &view {
            ToolView::Generic(v) => v.args.clone(),
            _ => Vec::new(),
        };
        body.extend(result_sections(
            &view,
            row.status,
            has_command_section,
            &failed_args,
        ));
    }

    ToolPresentation {
        name: row.name.clone(),
        primary,
        stage: visible,
        status,
        lead,
        risk,
        chips,
        details: summary.details,
        can_view_details: !drafting && row.record_id.is_some(),
        sections,
        body,
        skeleton: if sections.result_mode == ResultMode::Placeholder {
            spec.placeholder
        } else {
            None
        },
        error,
        approval: has_approval
            .then(|| present_arguments(&row.name, kind, &source, Stage::Approval, ctx.cwd)),
        background_task_id: summary.background_task_id,
        view,
        arguments,
    }
}

/// Lines in a text for the "N lines" chips and tails.
pub fn logical_line_count(text: &str) -> usize {
    count_logical_lines(Some(text))
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
