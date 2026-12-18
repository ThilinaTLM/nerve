//! The header argument, result chips and "See Details" action of a settled or
//! running call, ported from `tools/views/tool-presentation.ts` and
//! `tool-presentation-helpers.ts`.

use serde_json::Value;

use super::arguments::ArgPresentation;
use super::chips::{
    Chip, DetailsAction, PrimaryArg, Tone, details_action_for, details_action_from_hidden,
    format_byte_size, format_duration, plural, plural_s,
};
use super::paths::{basename, thousands};
use super::result::{COLLAPSED_LINES, OutputLimits, count_logical_lines};
use super::view::ToolView;
use crate::transcript::rows::ToolRow;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub primary: Option<PrimaryArg>,
    /// Result facts, in order; argument chips come from the arguments.
    pub meta: Vec<Chip>,
    pub details: Option<DetailsAction>,
    pub background_task_id: Option<String>,
}

fn format_count(value: Option<f64>, noun: &str) -> Option<String> {
    let value = value.filter(|v| *v > 0.)?;
    Some(format!(
        "{} {noun}{}",
        thousands(value as usize),
        if value == 1. { "" } else { "s" }
    ))
}

fn has_artifact_path(limits: Option<&OutputLimits>, path: Option<&str>) -> bool {
    match (limits, path) {
        (Some(limits), Some(path)) => limits.artifacts.iter().any(|a| a.path == path),
        _ => false,
    }
}

fn output_meta(limits: Option<&OutputLimits>, include_live: bool) -> Vec<Chip> {
    let mut meta = Vec::new();
    let Some(limits) = limits else { return meta };
    if limits.model_truncated {
        let lines = format_count(limits.model_omitted_lines, "line");
        let chars = format_count(limits.model_omitted_chars, "char");
        let detail = lines.or(chars);
        let text = match detail {
            Some(detail) => format!("LLM trimmed · {detail}"),
            None => "LLM trimmed".to_string(),
        };
        meta.push(Chip::new(text).tone(Tone::Warning));
    }
    if include_live && limits.live_capped {
        let text = match format_count(limits.live_omitted_chars, "char") {
            Some(chars) => format!("live tail · {chars} omitted"),
            None => "live tail".to_string(),
        };
        meta.push(Chip::new(text).tone(Tone::Info));
    }
    for artifact in &limits.artifacts {
        let label = match artifact.kind.as_str() {
            "raw_result" => "raw result",
            "fetched_content" => "fetched content",
            _ => "full output",
        };
        meta.push(Chip::new(label).mono().open(artifact.path.clone()));
    }
    meta
}

fn saved_chip(saved_to: Option<&str>, limits: Option<&OutputLimits>) -> Option<Chip> {
    let path = saved_to.filter(|p| !has_artifact_path(limits, Some(p)))?;
    Some(
        Chip::new(format!("saved {}", basename(path)))
            .mono()
            .open(path),
    )
}

fn one_line(text: &str) -> bool {
    !text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .contains('\n')
}

fn has_key(chips: &[Chip], key: &str) -> bool {
    chips.iter().any(|c| c.key == key)
}

/// How many items a link or table section lists, with the noun for its chip.
fn sections_item_count(
    sections: &[super::view::ExtensionSection],
) -> Option<(usize, &'static str)> {
    for section in sections {
        match section.kind.as_str() {
            "links" => {
                let items = match &section.value {
                    Value::Array(items) => items.iter().collect::<Vec<_>>(),
                    Value::Null => Vec::new(),
                    other => vec![other],
                };
                let count = items
                    .iter()
                    .filter(|item| {
                        ["url", "href"].iter().any(|k| {
                            item.get(k)
                                .and_then(Value::as_str)
                                .is_some_and(|s| !s.trim().is_empty())
                        })
                    })
                    .count();
                return Some((count, "result"));
            }
            "table" => {
                let rows = match &section.value {
                    Value::Object(map) if map.get("columns").is_some_and(Value::is_array) => map
                        .get("rows")
                        .and_then(Value::as_array)
                        .map_or(0, Vec::len),
                    Value::Array(items) => items.iter().filter(|i| i.is_object()).count(),
                    _ => 0,
                };
                return Some((rows, "row"));
            }
            _ => {}
        }
    }
    None
}

/// `arg` is the arguments' presentation at the completed stage; the summary
/// leaves out chips the arguments already show.
pub fn summarize(view: &ToolView, row: &ToolRow, arg: &ArgPresentation) -> Summary {
    let preview_details = row
        .overflow
        .as_ref()
        .and_then(|o| details_action_from_hidden(o.hidden));
    let base_primary = arg.primary.clone();
    let mut summary = Summary {
        primary: base_primary.clone(),
        ..Summary::default()
    };
    match view {
        ToolView::Read(v) => {
            summary.primary = v.rel_path.as_ref().map(|rel| PrimaryArg {
                text: rel.clone(),
                open_path: v.path.clone(),
                href: None,
            });
            if v.image.is_some() {
                summary.meta = vec![Chip::new("image")];
                return summary;
            }
            if let Some(label) = &v.line_label
                && !has_key(&arg.secondary, "read-range")
            {
                summary.meta.push(Chip::keyed("read-range", label.clone()));
            }
            if v.truncated {
                summary
                    .meta
                    .push(Chip::new("truncated").tone(Tone::Warning));
            }
            summary.meta.extend(output_meta(v.limits.as_ref(), true));
            summary.details = preview_details
                .or_else(|| details_action_for(v.line_count.unwrap_or(0), COLLAPSED_LINES));
        }
        ToolView::Bash(v) => {
            let lines = v.output_line_count;
            if let Some(code) = v.exit_code {
                // A clean exit is the expected outcome, so only a failure takes colour.
                let chip = Chip::keyed("exit", format!("exit {code}"));
                summary.meta.push(if code == 0 {
                    chip
                } else {
                    chip.tone(Tone::Destructive)
                });
            }
            if let Some(signal) = &v.signal {
                summary
                    .meta
                    .push(Chip::new(format!("signal {signal}")).tone(Tone::Warning));
            }
            if let Some(task) = &v.background {
                summary.meta.push(
                    Chip::new(format!("background {}", task.task_id))
                        .tone(Tone::Warning)
                        .mono(),
                );
                summary.meta.push(Chip::new(task.status.clone()));
                summary.background_task_id = Some(task.task_id.clone());
            }
            if lines > 0 {
                summary.meta.push(Chip::new(plural_s(lines, "line")));
            }
            if v.truncated {
                summary
                    .meta
                    .push(Chip::new("truncated").tone(Tone::Warning));
            }
            summary.meta.extend(output_meta(v.limits.as_ref(), false));
            summary
                .meta
                .extend(saved_chip(v.saved_to.as_deref(), v.limits.as_ref()));
            let command_lines = count_logical_lines(v.command.as_deref());
            let hidden_input = command_lines.saturating_sub(COLLAPSED_LINES);
            let hidden_output = lines.saturating_sub(COLLAPSED_LINES);
            summary.primary = match &v.command {
                Some(command) if one_line(command) => Some(PrimaryArg::text(command.clone())),
                Some(_) => Some(PrimaryArg::text("inline")),
                None => base_primary,
            };
            summary.details = preview_details.or_else(|| {
                if hidden_input > 0 {
                    details_action_from_hidden((hidden_input + hidden_output) as f64)
                } else {
                    details_action_for(lines, COLLAPSED_LINES)
                }
            });
        }
        ToolView::Python(v) => {
            let lines = v.output_line_count;
            if let Some(code) = v.exit_code.filter(|c| *c != 0) {
                summary
                    .meta
                    .push(Chip::keyed("exit", format!("exit {code}")).tone(Tone::Destructive));
            }
            if let Some(signal) = &v.signal {
                summary
                    .meta
                    .push(Chip::new(format!("signal {signal}")).tone(Tone::Warning));
            }
            if v.timed_out {
                summary
                    .meta
                    .push(Chip::new("timed out").tone(Tone::Destructive));
            }
            if let Some(ms) = v.duration_ms {
                summary.meta.push(Chip::new(format_duration(ms)));
            }
            if lines > 0 {
                summary.meta.push(Chip::new(plural_s(lines, "line")));
            }
            if !v.artifacts.is_empty() {
                summary
                    .meta
                    .push(Chip::new(plural_s(v.artifacts.len(), "artifact")).tone(Tone::Info));
            }
            if v.stdout_truncated {
                summary
                    .meta
                    .push(Chip::new("stdout truncated").tone(Tone::Warning));
            }
            if v.stderr_truncated {
                summary
                    .meta
                    .push(Chip::new("stderr truncated").tone(Tone::Warning));
            }
            if v.truncated {
                summary
                    .meta
                    .push(Chip::new("truncated").tone(Tone::Warning));
            }
            summary.meta.extend(output_meta(v.limits.as_ref(), true));
            summary
                .meta
                .extend(saved_chip(v.saved_to.as_deref(), v.limits.as_ref()));
            let hidden = v.code_line_count.saturating_sub(COLLAPSED_LINES)
                + lines.saturating_sub(COLLAPSED_LINES);
            summary.details = preview_details.or_else(|| details_action_from_hidden(hidden as f64));
            summary.primary = Some(match (&v.rel_script_path, &v.code) {
                (Some(rel), _) if v.input_mode == "file" => PrimaryArg {
                    text: rel.clone(),
                    open_path: v.script_path.clone(),
                    href: None,
                },
                (_, Some(code)) if one_line(code) => PrimaryArg::text(code.clone()),
                _ => PrimaryArg::text("inline"),
            });
        }
        ToolView::Edit(v) => {
            if !has_key(&arg.secondary, "add") {
                summary
                    .meta
                    .push(Chip::keyed("add", format!("+{}", v.additions)).tone(Tone::Success));
                summary
                    .meta
                    .push(Chip::keyed("del", format!("−{}", v.deletions)).tone(Tone::Destructive));
            }
            summary.primary = v.rel_path.as_ref().map(|rel| PrimaryArg {
                text: rel.clone(),
                open_path: v.path.clone(),
                href: None,
            });
            summary.details =
                preview_details.or_else(|| details_action_for(v.diff_line_count, COLLAPSED_LINES));
        }
        ToolView::Write(v) => {
            if let Some(outcome) = &v.outcome {
                summary
                    .meta
                    .push(Chip::keyed("write-outcome", outcome.clone()).tone(Tone::Success));
            }
            if let Some(lines) = v.line_count
                && !has_key(&arg.secondary, "write-lines")
            {
                summary
                    .meta
                    .push(Chip::keyed("write-lines", plural_s(lines, "line")));
            }
            summary.primary = v.rel_path.as_ref().map(|rel| PrimaryArg {
                text: rel.clone(),
                open_path: v.path.clone(),
                href: None,
            });
            summary.details = preview_details
                .or_else(|| details_action_for(v.line_count.unwrap_or(0), COLLAPSED_LINES));
        }
        ToolView::Grep(v) => {
            summary.primary = v.pattern.clone().map(PrimaryArg::text);
            summary.meta = vec![
                Chip::keyed(
                    "matches",
                    plural(v.total_matches.unwrap_or(v.match_count), "match", "es"),
                ),
                Chip::keyed(
                    "files",
                    plural_s(v.total_files.unwrap_or(v.file_count), "file"),
                ),
            ];
            summary.details =
                preview_details.or_else(|| details_action_for(v.match_count, COLLAPSED_LINES));
        }
        ToolView::Find(v) => {
            summary.primary = v.pattern.clone().map(PrimaryArg::text);
            summary.meta = vec![Chip::new(plural_s(v.count, "file"))];
            summary.details =
                preview_details.or_else(|| details_action_for(v.count, COLLAPSED_LINES));
        }
        ToolView::Ls(v) => {
            summary.primary = Some(PrimaryArg {
                text: v.rel_path.clone(),
                open_path: v.path.clone(),
                href: None,
            });
            summary.meta = vec![Chip::new(format!(
                "{} {}",
                v.total,
                if v.total == 1 { "entry" } else { "entries" }
            ))];
            summary.details =
                preview_details.or_else(|| details_action_for(v.total, COLLAPSED_LINES));
        }
        ToolView::WebFetch(v) => {
            if let Some(status) = v.status {
                summary
                    .meta
                    .push(Chip::new(status.to_string()).tone(if status >= 400 {
                        Tone::Destructive
                    } else {
                        Tone::Success
                    }));
            }
            if let Some(content_type) = v.content_type.as_ref().filter(|c| !c.is_empty()) {
                summary.meta.push(Chip::new(content_type.clone()));
            }
            if let Some(size) = v.size {
                summary.meta.push(Chip::new(format_byte_size(size)));
            }
            if v.converted {
                summary.meta.push(Chip::new("markdown").tone(Tone::Info));
            }
            summary
                .meta
                .extend(saved_chip(v.saved_to.as_deref(), v.limits.as_ref()));
            summary.meta.extend(output_meta(v.limits.as_ref(), true));
            summary.primary = v.url.as_ref().map(|url| PrimaryArg {
                text: url.clone(),
                open_path: None,
                href: Some(url.clone()),
            });
            summary.details = preview_details.or_else(|| {
                details_action_for(count_logical_lines(v.content.as_deref()), COLLAPSED_LINES)
            });
        }
        ToolView::QuickScript(v) => {
            if let Some(status) = v.status.as_deref().filter(|s| *s != "completed") {
                summary
                    .meta
                    .push(Chip::new(status.replace('_', " ")).tone(Tone::Destructive));
            }
            if !v.host_calls.is_empty() {
                summary
                    .meta
                    .push(Chip::new(plural_s(v.host_calls.len(), "SDK call")));
            }
            if !v.artifacts.is_empty() {
                summary
                    .meta
                    .push(Chip::new(plural_s(v.artifacts.len(), "artifact")));
            }
            let denied = v
                .host_calls
                .iter()
                .filter(|c| c.outcome == "denied")
                .count();
            if denied > 0 {
                summary
                    .meta
                    .push(Chip::new(format!("{denied} denied")).tone(Tone::Warning));
            }
            if v.output_truncated {
                summary
                    .meta
                    .push(Chip::new("truncated").tone(Tone::Warning));
            }
        }
        ToolView::Extension(v) => {
            let items = sections_item_count(&v.sections);
            summary.meta = if v.live {
                vec![Chip::new("generating").tone(Tone::Info)]
            } else {
                items
                    .map(|(count, noun)| vec![Chip::new(plural_s(count, noun))])
                    .unwrap_or_default()
            };
            summary.details = match items {
                Some((count, _)) => {
                    preview_details.or_else(|| details_action_for(count, COLLAPSED_LINES))
                }
                None => preview_details,
            };
        }
        ToolView::Generic(v) => {
            if v.tool_name == "plan_present" {
                summary.primary = base_primary;
                summary.details = preview_details;
            }
        }
    }
    summary
}

#[cfg(test)]
#[path = "tests/summary.rs"]
mod tests;
