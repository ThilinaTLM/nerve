//! What the agent asked for: the main text of a call (a command, a script, a
//! diff, a file's content) and its other arguments by name.

use serde_json::{Map, Value};

use super::model::{Field, Format, Lines, edits_as_diff, fields};
use crate::markdown::highlight::language_for_path;
use crate::transcript::rows::ToolRow;
use crate::views::transcript::tools::presentation::{ToolPresentation, ToolView};

pub struct Input {
    pub title: &'static str,
    pub lines: Option<Lines>,
    pub fields: Vec<Field>,
}

impl Input {
    /// `details` are the stored result's, once loaded.
    pub fn new(row: &ToolRow, pres: &ToolPresentation, details: Option<&Value>) -> Self {
        let arguments = &row.arguments;
        let code = |language: &str| Format::Code(Some(language.to_string()));
        let (title, text, format, shown): (_, Option<String>, _, &[&str]) = match &pres.view {
            ToolView::Bash(view) => (
                "Command",
                full(&view.command, arguments, "command"),
                code("bash"),
                &["command", "cwd"],
            ),
            ToolView::Python(view) => (
                "Code",
                full(&view.code, arguments, "code"),
                code("python"),
                &["code", "cwd"],
            ),
            ToolView::QuickScript(view) => (
                "Code",
                full(&view.code, arguments, "code"),
                code("javascript"),
                &["code"],
            ),
            ToolView::Edit(_) => {
                let diff = details
                    .and_then(|details| details.get("diff")?.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| edits_as_diff(arguments));
                ("Change", Some(diff), Format::Diff, &["edits", "path"])
            }
            ToolView::Write(view) => {
                let language = view.path.as_deref().and_then(language_for_path);
                (
                    "Content",
                    full(&view.content, arguments, "content"),
                    Format::Code(language.map(str::to_string)),
                    &["content", "path"],
                )
            }
            ToolView::Grep(_) | ToolView::Find(_) => ("Search", None, Format::Code(None), &[]),
            _ => ("Arguments", None, Format::Code(None), &[]),
        };
        let numbered = matches!(title, "Code" | "Content");
        let lines = text
            .filter(|text| !text.trim().is_empty())
            .map(|text| Lines::new(&text, format))
            .map(|lines| {
                if numbered {
                    lines.numbered_from(1)
                } else {
                    lines
                }
            });
        Self {
            title,
            // The heading shows the path and the working directory. Without
            // the text every argument stays a field.
            fields: fields(arguments, if lines.is_some() { shown } else { &[] }),
            lines,
        }
    }

    /// What a folded section still says.
    pub fn summary(&self) -> String {
        match (&self.lines, self.fields.first()) {
            (Some(lines), _) if lines.format == Format::Diff => {
                let count = |mark: char| {
                    (0..lines.len())
                        .filter(|&ix| lines.numbers[ix].is_some())
                        .filter(|&ix| lines.line(ix).starts_with(mark))
                        .count()
                };
                format!("+{} −{}", count('+'), count('-'))
            }
            (Some(lines), _) => lines.line(0).to_string(),
            (None, Some(field)) => field.value.lines().next().unwrap_or_default().to_string(),
            (None, None) => String::new(),
        }
    }

    /// The main text, or every argument by name.
    pub fn text(&self) -> String {
        match &self.lines {
            Some(lines) => lines.text.clone(),
            None => self
                .fields
                .iter()
                .map(|field| {
                    let indent = "  ".repeat(field.depth);
                    format!("{indent}{}: {}", field.name, field.value)
                })
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }
}

/// Where a command ran when it says so; the page's heading shows it.
pub fn working_directory(row: &ToolRow) -> Option<&str> {
    row.arguments.get("cwd")?.as_str()
}

/// The argument as sent, or as the card has it when it is only there.
fn full(view: &Option<String>, arguments: &Map<String, Value>, name: &str) -> Option<String> {
    let sent = arguments.get(name).and_then(Value::as_str);
    match (sent, view) {
        // A stored argument can be cut to its end.
        (Some(sent), Some(view)) if view.len() > sent.len() => Some(view.clone()),
        (Some(sent), _) => Some(sent.to_string()),
        (None, view) => view.clone(),
    }
}
