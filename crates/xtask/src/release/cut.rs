//! `release cut` starts the Release: Cut workflow for the next version and
//! `release watch` follows a run to its end. Both run failed jobs again when
//! GitHub, not the code, is why they failed.

use std::cell::Cell;
use std::collections::HashMap;
use std::fs;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use super::plain_version;
use super::prepare::{check_tag_is_free, git, output};
use super::progress::{Job, Phase, Progress, duration};
use crate::run::{command, repository_root, run};

const POLL: Duration = Duration::from_secs(45);
/// Time for GitHub to find runners again.
const BEFORE_RERUN: Duration = Duration::from_secs(180);
const MAX_RERUNS: u32 = 40;
/// A download that keeps failing is no longer a passing network fault.
const MAX_DOWNLOAD_RERUNS: u32 = 3;
/// In a row, before the watch gives up on GitHub or the network.
const MAX_API_ERRORS: u32 = 40;

pub fn next_version(current: &str, part: &str) -> Result<String, String> {
    let [major, minor, patch] = plain_version(current)?;
    match part {
        "patch" => Ok(format!("{major}.{minor}.{}", patch + 1)),
        "minor" => Ok(format!("{major}.{}.0", minor + 1)),
        _ => Err(format!("expected patch or minor, not `{part}`")),
    }
}

/// The version comes from `main` on GitHub: a checkout is behind after a cut.
pub fn cut(part: &str, publish: bool, dry_run: bool) -> Result<(), String> {
    git(&["fetch", "--quiet", "origin", "main"])?;
    let manifest = git(&["show", "FETCH_HEAD:Cargo.toml"])?;
    let current = manifest
        .lines()
        .find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"'))
        .ok_or("no version in Cargo.toml on main")?;
    let version = next_version(current, part)?;
    check_tag_is_free(&format!("v{version}"))?;
    let active = gh(&[
        "run",
        "list",
        "--workflow=release-cut.yml",
        "--limit=10",
        "--json=status,url",
        "--jq=.[] | select(.status != \"completed\") | .url",
    ])?;
    if !active.trim().is_empty() {
        return Err(format!("a cut is already running: {}", active.trim()));
    }
    println!("main is at {current}; cutting {version}");
    if dry_run {
        return Ok(());
    }
    let id = dispatch(
        "release-cut.yml",
        "main",
        &[&format!("version={version}"), "dry_run=false"],
    )?;
    watch(&id, publish)
}

/// Follows a run, and after a successful cut fetches the screenshots and, with
/// `publish`, publishes the version to staging.
pub fn watch(id: &str, publish: bool) -> Result<(), String> {
    let title = follow(id)?;
    let Some(version) = cut_version(&title) else {
        return Ok(());
    };
    let folder = format!("local/scratch/release-{version}");
    // `gh` does not overwrite the files of an earlier watch.
    let _ = fs::remove_dir_all(repository_root().join(&folder));
    let mut download = command("gh");
    download.args(["run", "download", id, "-p", "screenshot-*", "-D", &folder]);
    match run(download) {
        Ok(()) => println!("screenshots of the app: {folder}"),
        Err(error) => eprintln!("no screenshots: {error}"),
    }
    if publish {
        let tag = format!("v{version}");
        let id = dispatch("release-publish.yml", &tag, &["channel=staging"])?;
        follow(&id)?;
        println!("{tag} is published to staging");
    } else {
        println!("v{version} is cut. Look at the screenshots, then publish it:");
        println!("  gh workflow run release-publish.yml --ref v{version} -f channel=staging");
    }
    Ok(())
}

/// The version of a real cut, from the run name `release-cut.yml` sets.
fn cut_version(title: &str) -> Option<&str> {
    title
        .strip_prefix("Cut release v")?
        .split_whitespace()
        .next()
}

/// Starts a workflow and returns the run's ID.
fn dispatch(workflow: &str, git_ref: &str, inputs: &[&str]) -> Result<String, String> {
    let mut args = vec!["workflow", "run", workflow, "--ref", git_ref];
    for input in inputs {
        args.extend(["-f", input]);
    }
    let reply = gh(&args)?;
    let url = reply.trim();
    println!("{url}");
    url.rsplit('/')
        .next()
        .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
        .map(str::to_owned)
        .ok_or_else(|| {
            format!("{workflow} was started, but gh did not name the run; find it with `gh run list` and use `release watch <run-id>`")
        })
}

/// Waits until the run succeeds and returns its title.
fn follow(id: &str) -> Result<String, String> {
    let mut progress = None;
    // By job ID: a rerun gives a job a new one.
    let mut failures: HashMap<u64, FailedJob> = HashMap::new();
    let mut rerun_attempt = 0;
    let (mut reruns, mut download_reruns, mut errors) = (0, 0, 0);
    loop {
        let (state, jobs) = match read_run(id, &mut failures) {
            Ok(read) => read,
            Err(error) => {
                errors += 1;
                eprintln!("{error}");
                if errors >= MAX_API_ERRORS {
                    return Err(format!(
                        "gave up on GitHub; go on with `release watch {id}`"
                    ));
                }
                sleep(POLL);
                continue;
            }
        };
        errors = 0;
        let title = state["title"].as_str().unwrap_or("");
        let progress = progress.get_or_insert_with(|| {
            println!("{title}: {}", state["url"].as_str().unwrap_or(id));
            let reference = last_success(id, &state).unwrap_or_else(|error| {
                eprintln!("no time estimate: {error}");
                Vec::new()
            });
            Progress::new(state["created"].as_i64().unwrap_or(0), reference)
        });
        let attempt = state["attempt"].as_u64().unwrap_or(1);
        // After a rerun GitHub still shows the old attempt for a moment.
        if attempt <= rerun_attempt {
            sleep(POLL);
            continue;
        }
        for line in progress.update(now(), &jobs) {
            println!("{line}");
        }
        let failed: Vec<&FailedJob> = jobs
            .iter()
            .filter_map(|job| failures.get(&job.id))
            .collect();
        for job in failed.iter().filter(|job| !job.told.replace(true)) {
            println!("           {}: {}", job.name, job.explain());
        }
        if state["status"] != "completed" {
            sleep(POLL);
            continue;
        }
        if state["conclusion"] == "success" {
            println!("{}", progress.stamp(now(), "the run succeeded"));
            return Ok(title.to_owned());
        }
        if failed.iter().any(|job| job.cause == Cause::Download) {
            download_reruns += 1;
        }
        reruns += 1;
        if !can_rerun(&failed) || reruns > MAX_RERUNS || download_reruns > MAX_DOWNLOAD_RERUNS {
            return Err(format!(
                "attempt {attempt} failed and needs a look: {}",
                state["url"].as_str().unwrap_or(id)
            ));
        }
        let wait = duration(BEFORE_RERUN.as_secs().cast_signed());
        let line = format!(
            "attempt {attempt} failed because of GitHub; its {} failed jobs run again in {wait} (rerun {reruns} of {MAX_RERUNS})",
            failed.len()
        );
        println!("{}", progress.stamp(now(), &line));
        sleep(BEFORE_RERUN);
        match gh(&["run", "rerun", id, "--failed"]) {
            Ok(_) => rerun_attempt = attempt,
            Err(error) => eprintln!("{error}"),
        }
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs().cast_signed())
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Cause {
    /// No runner took the job.
    Capacity,
    /// An artifact did not download.
    Download,
    Other,
}

struct FailedJob {
    name: String,
    cause: Cause,
    notes: String,
    told: Cell<bool>,
}

impl FailedJob {
    fn new(name: &str, notes: String) -> Self {
        let cause = if notes.contains("not acquired by Runner") {
            Cause::Capacity
        } else if notes.contains("Artifact download failed after") {
            Cause::Download
        } else {
            Cause::Other
        };
        Self {
            name: name.to_owned(),
            cause,
            notes,
            told: Cell::new(false),
        }
    }

    fn explain(&self) -> String {
        match self.cause {
            Cause::Capacity => "GitHub had no runner for it; it can run again".to_owned(),
            Cause::Download => "an artifact did not download; it can run again".to_owned(),
            Cause::Other => format!("needs a look: {}", self.notes.trim()),
        }
    }
}

fn can_rerun(failed: &[&FailedJob]) -> bool {
    !failed.is_empty() && failed.iter().all(|job| job.cause != Cause::Other)
}

/// The run and its jobs; explains newly failed jobs in `failures`.
fn read_run(id: &str, failures: &mut HashMap<u64, FailedJob>) -> Result<(Value, Vec<Job>), String> {
    let state = gh(&[
        "api",
        &format!("repos/{{owner}}/{{repo}}/actions/runs/{id}"),
        "--jq",
        "{status, conclusion, attempt: .run_attempt, title: .display_title, \
            url: .html_url, workflow: .workflow_id, created: (.created_at | fromdateiso8601)}",
    ])?;
    let state: Value = serde_json::from_str(&state).map_err(|e| e.to_string())?;
    let jobs = read_jobs(id)?;
    for job in jobs.iter().filter(|job| job.phase == Phase::Failed) {
        // The gate only repeats that another job failed.
        if job.name.ends_with("Gate") || failures.contains_key(&job.id) {
            continue;
        }
        let notes = gh(&[
            "api",
            &format!("repos/{{owner}}/{{repo}}/check-runs/{}/annotations", job.id),
            "--jq",
            ".[].message",
        ])?;
        failures.insert(job.id, FailedJob::new(&job.name, notes));
    }
    Ok((state, jobs))
}

fn read_jobs(id: &str) -> Result<Vec<Job>, String> {
    let path = format!("repos/{{owner}}/{{repo}}/actions/runs/{id}/jobs?per_page=100");
    gh(&["api", "--paginate", &path, "--jq", Job::FILTER])?
        .lines()
        .map(Job::parse)
        .collect()
}

/// The jobs of the last successful run like this one, to estimate from.
fn last_success(id: &str, state: &Value) -> Result<Vec<Job>, String> {
    let path = format!(
        "repos/{{owner}}/{{repo}}/actions/workflows/{}/runs?status=success&per_page=20",
        state["workflow"]
    );
    // A dry run has fewer jobs than a cut; the first word tells them apart.
    let kind = |title: &str| title.split(' ').next().unwrap_or("").to_owned();
    let wanted = kind(state["title"].as_str().unwrap_or(""));
    let runs = gh(&[
        "api",
        &path,
        "--jq",
        ".workflow_runs[] | [.id, .display_title] | @tsv",
    ])?;
    let other = runs
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find(|(other, title)| *other != id && kind(title) == wanted)
        .ok_or("no earlier run succeeded")?;
    let mut jobs = read_jobs(other.0)?;
    jobs.retain(|job| job.phase == Phase::Passed);
    Ok(jobs)
}

fn gh(args: &[&str]) -> Result<String, String> {
    let mut gh = command("gh");
    gh.args(args);
    output(gh)
}

#[cfg(test)]
#[path = "tests/cut.rs"]
mod tests;
