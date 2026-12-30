//! A program's warnings and errors in `<home>/logs/<program>-YYYY-MM-DD.jsonl`,
//! so that a problem in an installed Nerve, which has no terminal, leaves a trace.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::{DateTime, Days, NaiveDate, Utc};
use serde_json::{Map, Value, json};
use tracing::Level;

use crate::{BoxedLayer, Record, is_nerve, records};

/// The file prefixes [`prune`] removes. `performance` files are from versions
/// up to 0.46, which never deleted them.
const PREFIXES: [&str; 3] = ["application-", "desktop-", "performance-"];

/// Field names whose values are not stored.
const SENSITIVE: [&str; 9] = [
    "authorization",
    "cookie",
    "token",
    "apikey",
    "api_key",
    "passw",
    "secret",
    "credential",
    "private",
];

/// Writes nothing until [`FileLog::open`] names the home.
pub struct FileLog {
    program: &'static str,
    /// Targets whose `info` records are kept too.
    steps: &'static [&'static str],
    directory: OnceLock<PathBuf>,
}

impl FileLog {
    pub const fn new(program: &'static str, steps: &'static [&'static str]) -> Self {
        Self {
            program,
            steps,
            directory: OnceLock::new(),
        }
    }

    pub fn open(&self, home: &Path) {
        let _ = self.directory.set(home.join("logs"));
    }

    pub fn layer(&'static self) -> BoxedLayer {
        records(
            Level::INFO,
            |level, target| self.keeps(level, target),
            |record| self.write(record),
        )
    }

    fn keeps(&self, level: &Level, target: &str) -> bool {
        match *level {
            Level::ERROR | Level::WARN => is_nerve(target),
            _ => self.steps.contains(&target),
        }
    }

    /// Adds a line to today's file.
    pub fn write(&self, record: Record) {
        let Some(directory) = self.directory.get() else {
            return;
        };
        if let Err(error) = append(directory, self.program, record, Utc::now()) {
            // Not through `tracing`, which would come back here.
            let _ = writeln!(io::stderr(), "[nerve] cannot write the log file: {error}");
        }
    }
}

fn append(directory: &Path, program: &str, record: Record, now: DateTime<Utc>) -> io::Result<()> {
    let fields: Map<String, Value> = record
        .fields
        .into_iter()
        .map(|(name, value)| {
            let lower = name.to_ascii_lowercase();
            let hidden = SENSITIVE.iter().any(|word| lower.contains(word));
            (name, if hidden { "[Redacted]".into() } else { value })
        })
        .collect();
    let mut line = json!({
        "ts": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        "level": record.level.as_str().to_ascii_lowercase(),
        "component": record.target,
        "message": record.message,
    });
    if !fields.is_empty() {
        line["fields"] = fields.into();
    }
    std::fs::create_dir_all(directory)?;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    // One write per line: lines of several threads do not mix.
    options
        .open(directory.join(format!("{program}-{}.jsonl", now.format("%Y-%m-%d"))))?
        .write_all(format!("{line}\n").as_bytes())
}

/// Removes the log files of `home` that are older than `days`.
pub fn prune(home: &Path, days: u64) -> io::Result<()> {
    prune_before(&home.join("logs"), days, Utc::now().date_naive())
}

fn prune_before(directory: &Path, days: u64, today: NaiveDate) -> io::Result<()> {
    let Some(oldest) = today.checked_sub_days(Days::new(days)) else {
        return Ok(());
    };
    let entries = match std::fs::read_dir(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        if date(&entry.file_name().to_string_lossy()).is_some_and(|date| date < oldest) {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// The day in `<prefix>YYYY-MM-DD.jsonl` or `<prefix>YYYYMMDDT….jsonl`.
fn date(name: &str) -> Option<NaiveDate> {
    let rest = PREFIXES
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))?
        .strip_suffix(".jsonl")?;
    let day = rest.split('T').next()?;
    NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .or_else(|_| NaiveDate::parse_from_str(day, "%Y%m%d"))
        .ok()
}

#[cfg(test)]
#[path = "tests/file.rs"]
mod tests;
