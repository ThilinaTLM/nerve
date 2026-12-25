//! `nerve-server storage validate-history --home <stopped home>`: decodes every stored
//! event and tool call with the current contracts, read-only. The report names rows and
//! reasons and never holds their content.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use nerve_core::store::{events, tool_calls};
use nerve_storage::db::open_read_only;
use nerve_storage::db::rusqlite::Connection;
use nerve_storage::paths::HomePaths;
use serde::Serialize;

use crate::config::argument;

const USAGE: &str = "Usage: nerve-server storage validate-history --home <stopped home>";
const EXAMPLES: usize = 3;
const REASON_LIMIT: usize = 300;

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    home: PathBuf,
    events: u64,
    calls: u64,
    failed_events: u64,
    failed_calls: u64,
    failures: Vec<Failure>,
}

#[derive(Debug, Serialize, PartialEq)]
struct Failure {
    reason: String,
    rows: u64,
    examples: Vec<String>,
}

pub async fn run(args: &[String]) -> anyhow::Result<()> {
    let home = argument(args, "--home").context(USAGE)?;
    let home = std::path::absolute(home)?;
    let report = tokio::task::spawn_blocking(move || validate(&home)).await??;
    println!("{}", nerve_compat::json::stringify_pretty(&report)?);
    let failed = report.failed_events + report.failed_calls;
    if failed > 0 {
        bail!("{failed} stored rows do not match the contracts");
    }
    Ok(())
}

pub fn validate(home: &Path) -> anyhow::Result<Report> {
    let db = open_read_only(HomePaths::new(home).sqlite)?;
    // One snapshot for both tables.
    db.execute_batch("BEGIN")?;
    let mut report = Report {
        home: home.to_path_buf(),
        ..Report::default()
    };
    for id in ids(
        &db,
        "SELECT id FROM conversation_event ORDER BY conversation_id, sequence",
    )? {
        report.events += 1;
        if let Err(error) = events::get(&db, &id) {
            report.failed_events += 1;
            record(&mut report.failures, "conversation_event", &error, id);
        }
    }
    for id in ids(&db, "SELECT id FROM tool_call ORDER BY id")? {
        report.calls += 1;
        if let Err(error) = tool_calls::get(&db, &id) {
            report.failed_calls += 1;
            record(&mut report.failures, "tool_call", &error, id);
        }
    }
    Ok(report)
}

fn ids(db: &Connection, sql: &str) -> anyhow::Result<Vec<String>> {
    let mut query = db.prepare(sql)?;
    let ids = query
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(ids)
}

fn record(failures: &mut Vec<Failure>, table: &str, error: &nerve_core::Error, id: String) {
    let reason = format!("{table}: {}", without_content(&error.to_string()));
    let known = failures.iter().position(|failure| failure.reason == reason);
    let index = known.unwrap_or_else(|| {
        failures.push(Failure {
            reason,
            rows: 0,
            examples: Vec::new(),
        });
        failures.len() - 1
    });
    let failure = &mut failures[index];
    failure.rows += 1;
    if failure.examples.len() < EXAMPLES {
        failure.examples.push(id);
    }
}

/// Decoding errors quote the value they refused: in double quotes, or in backticks after
/// `unknown variant`.
fn without_content(message: &str) -> String {
    let mut out = String::new();
    let mut quoted = None;
    let mut escaped = false;
    for character in message.chars() {
        match quoted {
            Some(end) => {
                if character == end && !escaped {
                    quoted = None;
                    out.push(character);
                }
                escaped = character == '\\' && !escaped;
            }
            None => {
                out.push(character);
                if character == '"' || (character == '`' && out.ends_with("unknown variant `")) {
                    quoted = Some(character);
                    out.push('…');
                }
            }
        }
    }
    out.chars().take(REASON_LIMIT).collect()
}

#[cfg(test)]
#[path = "tests/history.rs"]
mod tests;
