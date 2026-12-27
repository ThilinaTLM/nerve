use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use tokio_util::sync::CancellationToken;

use super::{CommandOptions, Program, run_command};

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_OUTPUT: usize = 1024 * 1024;

/// The configured remote URLs of `directory`, empty on any failure. Reads
/// configuration only, so it takes no lane and contacts no remote.
pub async fn remote_urls(directory: &Path) -> Vec<String> {
    static LINE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\S+\s+(.+)$").ok());
    let args = ["config", "--get-regexp", r"^remote\..*\.url$"].map(String::from);
    let options = CommandOptions {
        timeout: Some(TIMEOUT),
        ..CommandOptions::default()
    };
    let cancel = CancellationToken::new();
    let Ok(output) = run_command(Program::Git, directory, &args, &options, &cancel, None).await
    else {
        return Vec::new();
    };
    if output.stdout.len() > MAX_OUTPUT {
        return Vec::new();
    }
    output
        .stdout
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .filter_map(|line| Some(LINE.as_ref()?.captures(line)?.get(1)?.as_str().to_string()))
        .collect()
}

#[cfg(test)]
#[path = "tests/remotes.rs"]
mod tests;
