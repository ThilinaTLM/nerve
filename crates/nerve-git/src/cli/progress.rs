use std::sync::LazyLock;

use nerve_compat::text::{Utf8Decoder, trim};
use nerve_compat::utf16;
use regex::Regex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitProgress {
    pub phase: String,
    /// A percentage, when Git reports one for a known phase.
    pub completed: Option<u32>,
}

const PHASES: [&str; 10] = [
    "Enumerating objects",
    "Counting objects",
    "Compressing objects",
    "Receiving objects",
    "Resolving deltas",
    "Writing objects",
    "Updating files",
    "Checking out files",
    "Filtering content",
    "Updating worktree",
];
const PENDING_UNITS: i64 = 2_048;

/// Streaming parser of `--progress` output. Git ends lines with CR as well as LF,
/// and chunks may split UTF-8. Only known phase names leave stderr; hook and
/// credential output shows as plain "Working".
#[derive(Default)]
pub struct ProgressParser {
    decoder: Utf8Decoder,
    pending: String,
    last: Option<GitProgress>,
}

impl ProgressParser {
    pub fn push(&mut self, chunk: &[u8], report: &(dyn Fn(GitProgress) + Send + Sync)) {
        static LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
            Regex::new(r"^(?:remote:\s*)?([A-Za-z][A-Za-z ]{0,60}):\s*([0-9]{1,3})%").ok()
        });
        self.pending.push_str(&self.decoder.push(chunk));
        let mut lines: Vec<String> = self
            .pending
            .split(['\r', '\n'])
            .map(str::to_string)
            .collect();
        let rest = lines.pop().unwrap_or_default();
        self.pending = if utf16::len(&rest) as i64 > PENDING_UNITS {
            utf16::slice(&rest, -PENDING_UNITS, None)
        } else {
            rest
        };
        for line in lines {
            if trim(&line).is_empty() {
                continue;
            }
            let known = LINE
                .as_ref()
                .and_then(|pattern| pattern.captures(&line))
                .and_then(|found| {
                    let phase = trim(found.get(1)?.as_str()).to_string();
                    let completed: u32 = found.get(2)?.as_str().parse().ok()?;
                    (completed <= 100 && PHASES.contains(&phase.as_str())).then_some(GitProgress {
                        phase,
                        completed: Some(completed),
                    })
                });
            let value = known.unwrap_or_else(|| GitProgress {
                phase: "Working".to_string(),
                completed: None,
            });
            if self.last.as_ref() != Some(&value) {
                self.last = Some(value.clone());
                report(value);
            }
        }
    }
}
