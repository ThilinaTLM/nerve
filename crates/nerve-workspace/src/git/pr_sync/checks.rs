//! Check summaries from the REST check runs and commit statuses.

use nerve_contracts::GithubChecksSummary;
use serde::Deserialize;

use crate::github::parsers::{CheckRunRaw, summarize_checks};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CheckRuns {
    #[serde(default)]
    pub check_runs: Vec<RestCheckRun>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RestCheckRun {
    pub name: String,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub html_url: Option<String>,
    pub app: Option<App>,
    pub output: Option<Output>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct App {
    pub slug: Option<String>,
    pub name: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Output {
    pub title: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CommitStatus {
    #[serde(default)]
    pub statuses: Vec<StatusItem>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct StatusItem {
    pub context: String,
    pub state: String,
    pub target_url: Option<String>,
}

pub fn summarize_rest_checks(runs: &[RestCheckRun], status: &CommitStatus) -> GithubChecksSummary {
    let failed = [
        "failure",
        "timed_out",
        "cancelled",
        "action_required",
        "startup_failure",
    ];
    let runs = runs.iter().map(|run| {
        let state = if run.status.as_deref() == Some("completed") {
            &run.conclusion
        } else {
            &run.status
        };
        // Every Actions run reports the same app; only other apps add signal.
        let workflow = run.app.as_ref().and_then(|app| {
            let actions = app.slug.as_deref() == Some("github-actions")
                || app.name.as_deref() == Some("GitHub Actions");
            app.name.clone().filter(|_| !actions)
        });
        let has_failed = run
            .conclusion
            .as_deref()
            .is_some_and(|conclusion| failed.contains(&conclusion));
        CheckRunRaw {
            name: run.name.clone(),
            state: state.clone().unwrap_or_else(|| "pending".to_string()),
            link: run.html_url.clone(),
            workflow,
            summary: has_failed
                .then(|| run.output.as_ref().and_then(|output| output.title.clone()))
                .flatten(),
            started_at: run.started_at.clone(),
            completed_at: run.completed_at.clone(),
            ..CheckRunRaw::default()
        }
    });
    let statuses = status.statuses.iter().map(|item| CheckRunRaw {
        name: item.context.clone(),
        state: item.state.clone(),
        link: item.target_url.clone(),
        ..CheckRunRaw::default()
    });
    summarize_checks(runs.chain(statuses).collect())
}
