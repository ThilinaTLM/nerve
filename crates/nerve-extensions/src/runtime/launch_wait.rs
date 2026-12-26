//! `waitFor` and `timeout`: polling a launch run's log until it matches, the run exits or
//! the time passes.

use super::ports::LaunchesAgent;
use super::{failed, invalid};
use crate::quick::SdkError;
use nerve_compat::regex::BoundedRegex;
use serde_json::{Map, Value};
use std::time::Duration;
use tokio::time::Instant;

const POLL: Duration = Duration::from_millis(250);
const TAIL_LINES: usize = 100;
const DEFAULT_TIMEOUT_S: f64 = 60.0;
const MAX_TIMEOUT_S: f64 = 600.0;
const REGEX_LIMIT: Duration = Duration::from_secs(5);
const EXITED: [&str; 4] = ["completed", "failed", "timed_out", "cancelled"];

#[derive(Debug)]
pub(super) enum Pattern {
    /// Matched as a literal substring.
    Text(String),
    Regex(BoundedRegex),
}

#[derive(Debug)]
pub(super) struct Wait {
    pattern: Pattern,
    timeout: Duration,
}

pub(super) struct Waited {
    pub run: Value,
    pub matched: bool,
    pub output: String,
}

/// `waitFor` is a string, or the `{ source, flags }` a RegExp becomes on the bridge.
pub(super) fn parse(options: &Map<String, Value>) -> Result<Option<Wait>, SdkError> {
    let timeout = options.get("timeout");
    let Some(wait_for) = options.get("waitFor").filter(|v| !v.is_null()) else {
        if timeout.is_some() {
            return Err(invalid(
                "timeout only applies with waitFor (a RegExp, or a string matched as a literal substring).",
            ));
        }
        return Ok(None);
    };
    let bad = || {
        invalid("waitFor must be a RegExp or a non-empty string (matched as a literal substring).")
    };
    let pattern = match wait_for {
        Value::String(text) if !text.is_empty() => Pattern::Text(text.clone()),
        Value::Object(object) => {
            let source = object
                .get("source")
                .and_then(Value::as_str)
                .ok_or_else(bad)?;
            let flags = object.get("flags").and_then(Value::as_str).unwrap_or("");
            // Stateful flags would make a repeated test skip matches.
            let flags: String = flags.chars().filter(|c| !"gy".contains(*c)).collect();
            let regex = BoundedRegex::new(source, &flags, REGEX_LIMIT).map_err(|error| {
                invalid(format!(
                    "waitFor is not a valid regular expression: {error}"
                ))
            })?;
            Pattern::Regex(regex)
        }
        _ => return Err(bad()),
    };
    let seconds = match timeout {
        None => DEFAULT_TIMEOUT_S,
        Some(value) => match value.as_f64() {
            Some(s) if s > 0.0 && s <= MAX_TIMEOUT_S => s,
            _ => {
                return Err(invalid(format!(
                    "timeout must be a number of seconds from above 0 to {MAX_TIMEOUT_S} (default {DEFAULT_TIMEOUT_S})."
                )));
            }
        },
    };
    Ok(Some(Wait {
        pattern,
        timeout: Duration::from_secs_f64(seconds),
    }))
}

/// The line holding the last character of the first match.
fn matched_line(text: &str, pattern: &Pattern) -> Result<Option<usize>, SdkError> {
    let end = match pattern {
        Pattern::Text(needle) => {
            let Some(at) = text.find(needle) else {
                return Ok(None);
            };
            let last = needle.chars().next_back().map_or(0, char::len_utf8);
            at + needle.len() - last
        }
        Pattern::Regex(regex) => {
            let found = regex
                .captures(text)
                .map_err(|error| failed(error.to_string()))?;
            let Some(found) = found else {
                return Ok(None);
            };
            // Offsets are UTF-16 units.
            let last = if found.end > found.index {
                found.end - 1
            } else {
                found.index
            };
            let mut units = 0;
            text.char_indices()
                .find(|(_, c)| {
                    units += c.len_utf16();
                    units > last
                })
                .map_or(text.len(), |(at, _)| at)
        }
    };
    Ok(Some(text[..end].matches('\n').count()))
}

fn lines(text: &str) -> Vec<&str> {
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// The latest run state and the tail of its log, up to the matching line. The caller
/// cancels by dropping the future.
pub(super) async fn wait_for_output(
    agent: &dyn LaunchesAgent,
    run_id: &str,
    wait: &Wait,
) -> Result<Waited, SdkError> {
    let deadline = Instant::now() + wait.timeout;
    loop {
        let (run, text) = agent.read_output(run_id).await?;
        let lines = lines(&text);
        let line = if text.is_empty() {
            None
        } else {
            matched_line(&text, &wait.pattern)?
        };
        let up_to = line.map_or(lines.len(), |line| lines.len().min(line + 1));
        let output = lines[up_to.saturating_sub(TAIL_LINES)..up_to].join("\n");
        let exited = run["status"].as_str().is_some_and(|s| EXITED.contains(&s));
        let now = Instant::now();
        if line.is_some() || exited || now >= deadline {
            return Ok(Waited {
                run,
                matched: line.is_some(),
                output,
            });
        }
        tokio::time::sleep(POLL.min(deadline - now)).await;
    }
}

#[cfg(test)]
#[path = "tests/launch_wait.rs"]
mod tests;
