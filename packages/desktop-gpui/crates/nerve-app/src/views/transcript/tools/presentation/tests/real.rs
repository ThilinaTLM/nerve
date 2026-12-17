//! Debug dump of real stored calls: `NERVE_GPUI_REAL_DB=<sqlite file>
//! NERVE_GPUI_REAL_DUMP=<out file> cargo test -p nerve-app real_calls --
//! --ignored`. Needs the `sqlite3` CLI; reads the database read-only.

use std::fmt::Write as _;
use std::process::Command;

use nerve_client::contracts::ConversationEvent;
use serde_json::Value;

use super::super::*;
use crate::transcript::Transcript;
use crate::transcript::rows::RowKind;

fn query(db: &str, sql: &str) -> Vec<Value> {
    let out = Command::new("sqlite3")
        .args(["-readonly", "-json", db, sql])
        .output()
        .expect("sqlite3");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    if out.stdout.is_empty() {
        return Vec::new();
    }
    serde_json::from_slice(&out.stdout).expect("json rows")
}

fn describe(p: &ToolPresentation, out: &mut String) {
    let _ = writeln!(
        out,
        "  title: {} {}",
        p.name,
        p.primary
            .as_ref()
            .map_or(String::new(), |a| a.text.chars().take(100).collect())
    );
    let _ = writeln!(out, "  glyph: {:?} stage {:?}", p.status.glyph, p.stage);
    let chips: Vec<String> = p
        .footer_chips(0)
        .iter()
        .map(|c| {
            format!(
                "[{}{}]",
                c.text,
                if c.tone == Tone::Neutral {
                    String::new()
                } else {
                    format!(":{:?}", c.tone)
                }
            )
        })
        .collect();
    let _ = writeln!(out, "  chips: {}", chips.join(" "));
    if let Some(d) = &p.details {
        let _ = writeln!(out, "  details: {} {}", d.label, d.hidden);
    }
    if let Some(e) = &p.error {
        let _ = writeln!(
            out,
            "  error: {}",
            e.chars().take(160).collect::<String>().replace('\n', "⏎")
        );
    }
    for section in &p.body {
        let line = match section {
            Section::Code {
                label,
                text,
                language,
                ..
            } => {
                format!(
                    "code {label:?} lang={language:?} {} lines: {:?}",
                    text.lines().count(),
                    first(text)
                )
            }
            Section::Output { label, text, .. } => {
                format!(
                    "output {label:?} {} lines: {:?}",
                    text.lines().count(),
                    first(text)
                )
            }
            Section::Diffs { sections, .. } => format!(
                "diffs {:?}",
                sections
                    .iter()
                    .map(|s| (s.caption.clone(), s.text.as_deref().map(first)))
                    .collect::<Vec<_>>()
            ),
            Section::Matches(groups) => {
                format!(
                    "matches {} files {} matches",
                    groups.len(),
                    groups.iter().map(|g| g.matches.len()).sum::<usize>()
                )
            }
            Section::Paths(paths) => format!("paths {}", paths.len()),
            Section::Entries(e) => format!("entries {}", e.len()),
            other => format!("{other:?}").chars().take(160).collect(),
        };
        let _ = writeln!(out, "  section: {line}");
    }
}

fn first(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(80)
        .collect()
}

#[test]
#[ignore = "needs a real database"]
fn real_calls() {
    let (Ok(db), Ok(dump)) = (
        std::env::var("NERVE_GPUI_REAL_DB"),
        std::env::var("NERVE_GPUI_REAL_DUMP"),
    ) else {
        return;
    };
    let mut out = String::new();
    let tools = [
        "read",
        "bash",
        "edit",
        "write",
        "grep",
        "find",
        "ls",
        "python_exec",
        "web_fetch",
        "ask_user",
        "quick_script",
        "subagent_prompt",
        "todos_set",
    ];
    for tool in tools {
        for outcome in ["completed", "failed", "denied", "cancelled"] {
            let rows = query(
                &db,
                &format!(
                    "select id, conversation_id as conversationId, sequence, previous_event_id as previousEventId, \
                     turn_id as turnId, input_id as inputId, created_at as createdAt, event_type as type, \
                     llm_representation as llmRepresentation, payload \
                     from conversation_event where event_type='tool_call_response' \
                     and json_extract(payload,'$.toolName')='{tool}' and json_extract(payload,'$.outcome')='{outcome}' \
                     order by length(payload) desc limit 2 offset 3"
                ),
            );
            for row in rows {
                let mut event = row.clone();
                event["previousEventId"] = Value::Null;
                // The daemon maps the legacy `network` risk before sending; raw rows must too.
                let raw = row["payload"].as_str().unwrap().replace(
                    "\"effectiveRisk\":\"network\"",
                    "\"effectiveRisk\":\"external_read\"",
                );
                event["payload"] = serde_json::from_str(&raw).unwrap();
                let id = row["id"].as_str().unwrap().to_string();
                let event = match serde_json::from_value::<ConversationEvent>(event) {
                    Ok(e) => e,
                    Err(e) => {
                        let _ = writeln!(out, "== {tool}/{outcome} {id}: does not decode: {e}");
                        continue;
                    }
                };
                let mut transcript = Transcript::new(Vec::new(), None);
                transcript.append(event);
                let Some(RowKind::Tool(tool_row)) =
                    transcript.rows().first().map(|r| r.kind.clone())
                else {
                    continue;
                };
                let _ = writeln!(out, "== {tool}/{outcome} {id}");
                let presentation = present(
                    &tool_row,
                    &PresentCtx {
                        cwd: "",
                        queued_visible: true,
                        extension: None,
                    },
                );
                describe(&presentation, &mut out);
            }
        }
    }
    std::fs::write(dump, out).unwrap();
}
