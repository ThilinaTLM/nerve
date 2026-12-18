//! Extension direct tools: the view a tool declares (`tool.list`'s
//! `ToolDescriptor.view`), its argument presentation (`extension-spec.ts`),
//! the live sections of a running call (`tool-result-parser.ts`) and the
//! readers of section values (`extension-display.ts`). Readers are tolerant:
//! a value that does not fit its type yields nothing and the card falls back
//! to the result text.

use serde_json::Value;

use super::args::{ArgSource, DEFAULT_ENTRY_LIMIT, StructuredEntry};
use super::arguments::{ArgBody, ArgPresentation, KeyValue, Stage, arg_chip};
use super::chips::{Chip, PrimaryArg};
use super::paths::{relative_path_for_display, resolve_display_path};
use super::view::{ExtensionSection, ExtensionView};
use crate::transcript::rows::LiveOutput;

const MAX_COLUMNS: usize = 8;
const MAX_CELL_CHARS: usize = 200;
/// Facts a tool without a declared header shows after its first argument.
const MAX_SECONDARY: usize = 3;

/// The header argument a tool declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderDecl {
    pub argument: String,
    /// The argument is a path: shown relative to the working directory and
    /// opened on click.
    pub path: bool,
}

/// One section a tool declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionDecl {
    pub id: String,
    /// `text`, `markdown`, `links`, `table` or `artifacts`.
    pub kind: String,
    pub label: Option<String>,
    /// The section streams while the call runs (`live: stream | transient`).
    pub live: bool,
}

/// How the transcript card shows an extension's direct tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionToolDecl {
    pub header: Option<HeaderDecl>,
    /// Argument names shown as facts.
    pub meta: Vec<String>,
    pub sections: Vec<SectionDecl>,
}

impl ExtensionToolDecl {
    /// The view of a tool that declares none: the first argument as header,
    /// the output as text.
    pub fn fallback() -> Self {
        Self {
            sections: vec![SectionDecl {
                id: "result".into(),
                kind: "text".into(),
                label: None,
                live: false,
            }],
            ..Self::default()
        }
    }

    /// Reads a descriptor's `view` (JSON); `None` or a malformed view reads
    /// as [`Self::fallback`].
    pub fn from_view(view: Option<&Value>) -> Self {
        let Some(view) = view.filter(|v| v.is_object()) else {
            return Self::fallback();
        };
        let str_of = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
        let sections: Vec<SectionDecl> = view
            .get("sections")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|s| {
                        Some(SectionDecl {
                            id: str_of(s, "id")?,
                            kind: str_of(s, "type")?,
                            label: str_of(s, "label"),
                            live: s.get("live").is_some_and(Value::is_string),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if sections.is_empty() {
            return Self::fallback();
        }
        Self {
            header: view.get("header").and_then(|h| {
                Some(HeaderDecl {
                    argument: str_of(h, "argument")?,
                    path: h.get("format").and_then(Value::as_str) == Some("path"),
                })
            }),
            meta: view
                .get("meta")
                .and_then(Value::as_array)
                .map(|m| {
                    m.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            sections,
        }
    }
}

/// The arguments of an extension's direct tool: the declared header
/// argument (else the first argument) and its facts (else the next three
/// arguments); approval lists every argument (`extension-spec.ts`).
pub fn arguments(
    source: &ArgSource,
    stage: Stage,
    cwd: &str,
    decl: Option<&ExtensionToolDecl>,
) -> ArgPresentation {
    let entries: Vec<StructuredEntry> = source
        .structured_entries(DEFAULT_ENTRY_LIMIT)
        .into_iter()
        .filter(|e| !e.redacted && e.value != "[unavailable]")
        .collect();
    let named = |key: &str| entries.iter().find(|e| e.key == key);
    let header = decl.and_then(|d| d.header.as_ref());
    let primary = match header {
        Some(header) => source
            .string(&header.argument)
            .filter(|v| !v.is_empty())
            .map(|value| {
                if header.path {
                    PrimaryArg {
                        text: (!cwd.is_empty())
                            .then(|| relative_path_for_display(&value, cwd))
                            .flatten()
                            .filter(|t| !t.is_empty())
                            .unwrap_or_else(|| value.clone()),
                        open_path: if cwd.is_empty() {
                            Some(value.clone())
                        } else {
                            resolve_display_path(&value, cwd)
                        },
                        href: None,
                    }
                } else {
                    PrimaryArg::text(value)
                }
            }),
        None => entries.first().map(|e| PrimaryArg::text(e.value.clone())),
    };
    let declares = decl.is_some_and(|d| d.header.is_some() || !d.meta.is_empty());
    let facts: Vec<&StructuredEntry> = if declares {
        decl.map(|d| d.meta.iter().filter_map(|k| named(k)).collect())
            .unwrap_or_default()
    } else {
        entries.iter().skip(1).take(MAX_SECONDARY).collect()
    };
    ArgPresentation {
        primary,
        secondary: facts
            .into_iter()
            .map(|e| arg_chip(Chip::new(format!("{} {}", e.key, e.value))))
            .collect(),
        body: if stage == Stage::Approval && !entries.is_empty() {
            ArgBody::KeyValues(
                entries
                    .iter()
                    .map(|e| KeyValue {
                        label: e.key.clone(),
                        value: e.value.clone(),
                        mono: false,
                        warning: false,
                    })
                    .collect(),
            )
        } else {
            ArgBody::None
        },
        safety_notes: vec![
            "Runs an extension tool; its arguments are sent to the service the extension uses."
                .into(),
        ],
    }
}

/// The view of a declared tool's call that has no stored result: while it
/// runs, the declared live sections show their streamed text.
pub fn pending_view(
    tool_name: &str,
    decl: &ExtensionToolDecl,
    running: bool,
    live: &LiveOutput,
) -> ExtensionView {
    let sections: Vec<ExtensionSection> = if running {
        decl.sections
            .iter()
            .filter(|s| s.live)
            .filter_map(|s| {
                let text = live.stream(&s.id)?.text();
                (!text.is_empty()).then(|| ExtensionSection {
                    id: s.id.clone(),
                    kind: s.kind.clone(),
                    label: s.label.clone(),
                    value: Value::String(text.to_string()),
                    live: true,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    ExtensionView {
        tool_name: tool_name.to_string(),
        extension: String::new(),
        live: !sections.is_empty(),
        sections,
        artifacts: Vec::new(),
        result_text: String::new(),
    }
}

/// A link of a `links` section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayLink {
    pub title: String,
    pub url: String,
    pub snippet: Option<String>,
}

/// The rows of a `table` section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayTable {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// A string with something besides whitespace.
fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

/// `links`: `{ title, url, snippet? }[]`, with a few common aliases.
pub fn display_links(value: &Value) -> Vec<DisplayLink> {
    let items: Vec<&Value> = match value {
        Value::Array(items) => items.iter().collect(),
        Value::Null => Vec::new(),
        other => vec![other],
    };
    items
        .into_iter()
        .filter_map(|item| {
            let entry = item.as_object()?;
            let url = text(entry.get("url")).or_else(|| text(entry.get("href")))?;
            let snippet = ["snippet", "content", "description", "summary"]
                .iter()
                .find_map(|k| text(entry.get(*k)));
            let title = ["title", "name", "label"]
                .iter()
                .find_map(|k| text(entry.get(*k)))
                .unwrap_or_else(|| url.clone());
            Some(DisplayLink {
                title,
                url,
                snippet,
            })
        })
        .collect()
}

fn cell(value: Option<&Value>) -> String {
    let shown = match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    if shown.chars().count() > MAX_CELL_CHARS {
        let mut cut: String = shown.chars().take(MAX_CELL_CHARS - 1).collect();
        cut.push('…');
        cut
    } else {
        shown
    }
}

/// `table`: rows of records, or `{ columns, rows }` with array rows.
pub fn display_table(value: &Value) -> Option<DisplayTable> {
    if let Some(shaped) = value.as_object()
        && let (Some(Value::Array(columns)), Some(Value::Array(rows))) =
            (shaped.get("columns"), shaped.get("rows"))
    {
        let columns: Vec<String> = columns
            .iter()
            .take(MAX_COLUMNS)
            .map(|c| cell(Some(c)))
            .collect();
        let rows = rows
            .iter()
            .map(|row| {
                (0..columns.len())
                    .map(|ix| match row {
                        Value::Array(cells) => cell(cells.get(ix)),
                        _ => String::new(),
                    })
                    .collect()
            })
            .collect();
        return Some(DisplayTable { columns, rows });
    }
    let records: Vec<&serde_json::Map<String, Value>> = value
        .as_array()?
        .iter()
        .filter_map(Value::as_object)
        .collect();
    if records.is_empty() {
        return None;
    }
    let mut columns: Vec<String> = Vec::new();
    for key in records.iter().flat_map(|r| r.keys()) {
        if !columns.contains(key) {
            columns.push(key.clone());
        }
    }
    columns.truncate(MAX_COLUMNS);
    let rows = records
        .iter()
        .map(|r| columns.iter().map(|c| cell(r.get(c))).collect())
        .collect();
    Some(DisplayTable { columns, rows })
}

/// `artifacts`: a handle, `{ handle }` or a list of either.
pub fn display_artifact_handles(value: &Value) -> Vec<String> {
    let items: Vec<&Value> = match value {
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    items
        .into_iter()
        .filter_map(|item| text(Some(item)).or_else(|| text(item.get("handle"))))
        .collect()
}

/// A link's host without `www.`, else the URL itself.
pub fn hostname(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return url.to_string();
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = match host.strip_prefix('[') {
        Some(v6) => v6
            .split(']')
            .next()
            .map(|h| format!("[{h}]"))
            .unwrap_or_default(),
        None => host.split(':').next().unwrap_or("").to_lowercase(),
    };
    if host.is_empty() {
        return url.to_string();
    }
    host.strip_prefix("www.")
        .map(str::to_string)
        .unwrap_or(host)
}

/// Whether a section has something to show (`ExtensionToolView`'s `shown`).
pub fn section_shows(section: &ExtensionSection, artifact_count: usize) -> bool {
    match section.kind.as_str() {
        "text" | "markdown" => section.value.as_str().is_some_and(|s| !s.is_empty()),
        "links" => section.value.is_array() || !display_links(&section.value).is_empty(),
        "table" => section.value.is_array() || display_table(&section.value).is_some(),
        "artifacts" => artifact_count > 0,
        _ => false,
    }
}

/// What an extension card body lists, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtensionBody {
    /// Indexes into the view's sections.
    pub sections: Vec<usize>,
    /// Labels show when more than one section shows.
    pub labelled: bool,
    /// Artifacts (indexes) that no shown `artifacts` section names.
    pub other_artifacts: Vec<usize>,
    pub fallback: ExtensionFallback,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtensionFallback {
    None,
    /// No section shows: the result text the agent saw.
    ResultText(String),
    /// A completed call with nothing to show: `No output.`
    NoOutput,
}

/// The artifacts an `artifacts` section shows: those its value names, else
/// all of them.
pub fn section_artifacts(section: &ExtensionSection, view: &ExtensionView) -> Vec<usize> {
    let handles = display_artifact_handles(&section.value);
    if handles.is_empty() {
        return (0..view.artifacts.len()).collect();
    }
    (0..view.artifacts.len())
        .filter(|ix| handles.contains(&view.artifacts[*ix].handle))
        .collect()
}

pub fn extension_body(view: &ExtensionView, completed: bool) -> ExtensionBody {
    let sections: Vec<usize> = (0..view.sections.len())
        .filter(|ix| section_shows(&view.sections[*ix], view.artifacts.len()))
        .collect();
    let artifact_sections: Vec<&ExtensionSection> = sections
        .iter()
        .map(|ix| &view.sections[*ix])
        .filter(|s| s.kind == "artifacts")
        .collect();
    let named: Vec<String> = artifact_sections
        .iter()
        .flat_map(|s| display_artifact_handles(&s.value))
        .collect();
    let other_artifacts = if !artifact_sections.is_empty() && named.is_empty() {
        Vec::new()
    } else {
        (0..view.artifacts.len())
            .filter(|ix| !named.contains(&view.artifacts[*ix].handle))
            .collect()
    };
    let fallback = if sections.is_empty() && view.artifacts.is_empty() && !view.live {
        if !view.result_text.is_empty() {
            ExtensionFallback::ResultText(view.result_text.clone())
        } else if completed {
            ExtensionFallback::NoOutput
        } else {
            ExtensionFallback::None
        }
    } else {
        ExtensionFallback::None
    };
    ExtensionBody {
        labelled: sections.len() > 1,
        sections,
        other_artifacts,
        fallback,
    }
}

#[cfg(test)]
#[path = "tests/extension.rs"]
mod tests;
