//! The suggestions Nerve ships. Labels, tooltips and prompts are read by the user and
//! the model.

use nerve_compat::json::WholeNumber as _;
use nerve_contracts::{PromptSuggestionSourceKind, PromptSuggestionWhen};
use serde_json::json;

use super::types::{
    Builtin, Definition, GitContext, Github, Repo, Situation, SuggestionConversation,
    SuggestionProject,
};

struct Spec {
    name: &'static str,
    label: &'static str,
    description: &'static str,
    condition: &'static str,
    order: u32,
    default_enabled: bool,
    repos: fn(&Situation, &Repo) -> bool,
    /// Without it the suggestion matches when `repos` selects any.
    matches: Option<fn(&Situation) -> bool>,
    build_label: Option<fn(&[&Repo]) -> String>,
    /// What the chip tooltip reports.
    facts: &'static [Fact],
    /// The request as the user would type it.
    request: fn(&[&Repo]) -> String,
    sample: fn() -> Situation,
}

#[derive(Clone, Copy, PartialEq)]
enum Fact {
    Changes,
    Unpushed,
    Behind,
    Pr,
}

/// The example the Settings preview of each built-in is rendered from.
fn sample(change: serde_json::Value, status: &str) -> Situation {
    let mut repo = json!({
        "relativePath": ".",
        "absDir": "/path/to/project",
        "name": "project",
        "worktreeGroup": "/path/to/project/.git",
        "primaryWorktree": true,
        "isRepo": true,
        "currentBranch": "feature/example",
        "detached": false,
        "ahead": 2,
        "behind": 0,
        "hasUpstream": true,
        "unpublishedCount": null,
        "stashCount": 0,
        "hasRemote": true,
        "hasGithubRemote": true,
        "baseBranch": "main",
        "onBaseBranch": false,
        "mergedToBase": false,
        "dirty": true,
        "changeCount": 3,
    });
    let mut pull_request = Some(json!({
        "number": 123, "url": "https://github.com/example/project/pull/123",
        "isDraft": false, "checks": "failing", "checksRunning": false, "reviewRequested": false,
    }));
    if let serde_json::Value::Object(change) = change {
        for (key, value) in change {
            if key == "pullRequest" {
                pull_request = None;
            } else {
                repo[key] = value;
            }
        }
    }
    let repos = serde_json::from_value(repo)
        .ok()
        .map(|summary| Repo {
            summary,
            pull_request: Some(pull_request.and_then(|pr| {
                Some(super::types::SuggestionPullRequest {
                    number: pr["number"].whole_u64()?,
                    url: pr["url"].as_str()?.to_owned(),
                    is_draft: false,
                    checks: "failing".to_owned(),
                    checks_running: false,
                    review_requested: false,
                })
            })),
        })
        .into_iter()
        .collect();
    Situation {
        project: SuggestionProject {
            id: "proj_sample".to_owned(),
            name: "project".to_owned(),
            dir: "/path/to/project".to_owned(),
        },
        conversation: Some(SuggestionConversation {
            id: "conv_sample".to_owned(),
            title: "Sample".to_owned(),
            permission_rule_set_id: "default".to_owned(),
            reasoning_level: "medium".to_owned(),
            status: status.to_owned(),
        }),
        git: GitContext {
            project_is_repo: true,
            repos,
            github: Some(Github {
                available: true,
                authenticated: true,
            }),
        },
    }
}

fn github_ready(situation: &Situation) -> bool {
    let github = situation.git.github;
    github.is_some_and(|github| github.available && github.authenticated)
}

fn feature_branch(repo: &Repo) -> bool {
    let summary = &repo.summary;
    !summary.detached && summary.current_branch.is_some() && !summary.on_base_branch
}

fn unpushed(repo: &Repo) -> u64 {
    match (repo.summary.ahead, repo.summary.unpublished_count) {
        (Some(ahead), _) => ahead.max(0) as u64,
        (None, unpublished) => unpublished.unwrap_or(0),
    }
}

fn behind(repo: &Repo) -> u64 {
    repo.summary.behind.unwrap_or(0).max(0) as u64
}

fn can_create_pull_request(situation: &Situation, repo: &Repo) -> bool {
    let summary = &repo.summary;
    github_ready(situation)
        && summary.has_remote
        && summary.has_github_remote
        && repo.pull_request().is_none()
        && ((feature_branch(repo) && !summary.merged_to_base) || summary.dirty)
}

fn plural(count: u64, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// The project root is named by its name, nested repositories by their path.
fn repo_name(repo: &Repo) -> &str {
    match repo.summary.relative_path.as_str() {
        "." => &repo.summary.name,
        path => path,
    }
}

fn state_parts(repo: &Repo, facts: &[Fact]) -> Vec<String> {
    let summary = &repo.summary;
    let branch = summary.current_branch.as_deref().unwrap_or_default();
    let mut parts = vec![if summary.detached || branch.is_empty() {
        "detached HEAD".to_owned()
    } else if summary.on_base_branch {
        branch.to_owned()
    } else {
        format!("{branch} (base {})", summary.base_branch)
    }];
    let has = |fact| facts.contains(&fact);
    if has(Fact::Changes) && summary.dirty && summary.change_count > 0 {
        parts.push(plural(summary.change_count, "uncommitted change"));
    }
    if has(Fact::Unpushed) && unpushed(repo) > 0 {
        parts.push(plural(unpushed(repo), "unpushed commit"));
    }
    if has(Fact::Behind) && behind(repo) > 0 {
        parts.push(format!(
            "{} behind upstream",
            plural(behind(repo), "commit")
        ));
    }
    if let Some(pr) = repo.pull_request().filter(|_| has(Fact::Pr)) {
        let draft = if pr.is_draft { " (draft)" } else { "" };
        let checks = match (pr.checks.as_str(), pr.checks_running) {
            ("failing", true) => ", checks failing (others still running)",
            ("failing", false) => ", checks failing",
            _ => "",
        };
        parts.push(format!("PR #{}{draft}{checks}", pr.number));
    }
    parts
}

/// One line of state for the chip tooltip.
fn summarize(repos: &[&Repo], facts: &[Fact]) -> String {
    let named: Vec<String> = repos
        .iter()
        .map(|repo| {
            let mut parts = state_parts(repo, facts);
            if repos.len() > 1 || repo.summary.relative_path != "." {
                parts.insert(0, repo_name(repo).to_owned());
            }
            parts.retain(|part| !part.is_empty());
            parts.join(" · ")
        })
        .collect();
    named.join("; ")
}

fn code_list(values: &[&str]) -> String {
    let quoted: Vec<String> = values.iter().map(|value| format!("`{value}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}

/// The agent reads live state itself, so the prompt names only the scope it cannot
/// infer: nested or several repositories.
fn scoped(request: String, repos: &[&Repo]) -> String {
    let root_only = repos.len() == 1 && repos[0].summary.relative_path == ".";
    if repos.is_empty() || root_only {
        return request;
    }
    let names: Vec<&str> = repos.iter().map(|repo| repo_name(repo)).collect();
    format!("{request} Do this in {}.", code_list(&names))
}

fn single<'a>(repos: &[&'a Repo]) -> Option<&'a Repo> {
    match repos {
        [repo] => Some(repo),
        _ => None,
    }
}

fn single_pr(repos: &[&Repo]) -> Option<u64> {
    Some(single(repos)?.pull_request()?.number)
}

fn selected<'a>(spec: &Spec, situation: &'a Situation) -> Vec<&'a Repo> {
    let mut seen = std::collections::HashSet::new();
    situation
        .git
        .repos
        .iter()
        .filter(|repo| (spec.repos)(situation, repo))
        .filter(|repo| seen.insert(repo.summary.relative_path.clone()))
        .collect()
}

const SPECS: [Spec; 10] = [
    Spec {
        name: "commit-changes",
        label: "Commit changes",
        description: "Stages and commits the uncommitted changes with a clear commit message. Nothing is pushed.",
        condition: "Appears when a repository has uncommitted changes on a feature branch, or on its base branch when it has no remote.",
        order: 10,
        default_enabled: true,
        repos: |_, r| r.summary.dirty && (!r.summary.on_base_branch || !r.summary.has_remote),
        matches: None,
        build_label: Some(|repos| {
            let count = repos.iter().map(|r| r.summary.change_count).sum();
            if count > 0 {
                format!("Commit {}", plural(count, "change"))
            } else {
                "Commit changes".to_owned()
            }
        }),
        facts: &[Fact::Changes],
        request: |_| "Commit the changes locally.".to_owned(),
        sample: || sample(json!({}), "idle"),
    },
    Spec {
        name: "commit-on-feature-branch",
        label: "Commit on a new branch",
        description: "Creates a descriptive feature branch, then commits the changes there instead of on the base branch. Nothing is pushed.",
        condition: "Appears when a repository with a remote has uncommitted changes while on its base branch.",
        order: 20,
        default_enabled: true,
        repos: |_, r| r.summary.dirty && r.summary.on_base_branch && r.summary.has_remote,
        matches: None,
        build_label: None,
        facts: &[Fact::Changes],
        request: |_| "Commit the changes locally on a new branch.".to_owned(),
        sample: || {
            sample(
                json!({ "currentBranch": "main", "onBaseBranch": true, "mergedToBase": true,
                    "pullRequest": null, "ahead": 0 }),
                "idle",
            )
        },
    },
    Spec {
        name: "create-pull-request",
        label: "Create a PR",
        description: "Commits any pending changes, pushes the branch, and opens a pull request with a concise title and summary. This publishes the branch.",
        condition: "Appears when GitHub CLI is authenticated and a GitHub repository has an unmerged feature branch or uncommitted changes, with no open pull request.",
        order: 30,
        default_enabled: true,
        repos: can_create_pull_request,
        matches: None,
        build_label: Some(|repos| {
            if repos.len() > 1 {
                "Create PRs"
            } else {
                "Create a PR"
            }
            .to_owned()
        }),
        facts: &[Fact::Changes, Fact::Unpushed],
        request: |repos| {
            if repos.len() > 1 {
                "Create PRs from the changes.".to_owned()
            } else {
                "Create a PR from the changes.".to_owned()
            }
        },
        sample: || sample(json!({ "pullRequest": null }), "idle"),
    },
    Spec {
        name: "update-pull-request",
        label: "Update PR",
        description: "Commits pending changes and pushes them to the branch of the open pull request. This publishes commits.",
        condition: "Appears when the current branch has an open pull request and there are uncommitted changes or unpushed commits.",
        order: 40,
        default_enabled: true,
        repos: |_, r| {
            r.pull_request().is_some() && (r.summary.dirty || r.summary.ahead.unwrap_or(0) > 0)
        },
        matches: None,
        build_label: Some(|repos| match single_pr(repos) {
            Some(number) => format!("Update PR #{number}"),
            None => "Update PRs".to_owned(),
        }),
        facts: &[Fact::Changes, Fact::Unpushed, Fact::Pr],
        request: |repos| match single_pr(repos) {
            Some(number) => format!("Update PR #{number} with the latest changes."),
            None => "Update the PRs with the latest changes.".to_owned(),
        },
        sample: || sample(json!({}), "idle"),
    },
    Spec {
        name: "fix-failing-checks",
        label: "Fix failing checks",
        description: "Inspects the failing CI checks of the open pull request, fixes the cause, then commits and pushes the fix.",
        condition: "Appears when the current branch has an open pull request whose checks are failing.",
        order: 50,
        default_enabled: true,
        repos: |_, r| r.pull_request().is_some_and(|pr| pr.checks == "failing"),
        matches: None,
        build_label: Some(|repos| match single_pr(repos) {
            Some(number) => format!("Fix failing checks (#{number})"),
            None => "Fix failing checks".to_owned(),
        }),
        facts: &[Fact::Pr],
        request: |repos| match single_pr(repos) {
            Some(number) => format!("Fix the failing checks on PR #{number}."),
            None => "Fix the failing checks on the PRs.".to_owned(),
        },
        sample: || sample(json!({}), "idle"),
    },
    Spec {
        name: "push-commits",
        label: "Push commits",
        description: "Pushes local commits to the remote branch without force-pushing. Appears only when there is no pull request to create or update.",
        condition: "Appears when a clean repository has unpushed commits and no pull request applies, for example outside GitHub or on a base branch.",
        order: 60,
        default_enabled: true,
        repos: |s, r| {
            !r.summary.dirty
                && unpushed(r) > 0
                && r.pull_request().is_none()
                && !can_create_pull_request(s, r)
        },
        matches: None,
        build_label: Some(|repos| {
            let count = repos.iter().map(|r| unpushed(r)).sum();
            format!("Push {}", plural(count, "commit"))
        }),
        facts: &[Fact::Unpushed],
        request: |_| "Push the commits without force-pushing.".to_owned(),
        sample: || {
            sample(
                json!({ "currentBranch": "main", "onBaseBranch": true, "dirty": false,
                    "changeCount": 0, "pullRequest": null }),
                "idle",
            )
        },
    },
    Spec {
        name: "pull-upstream",
        label: "Pull upstream",
        description: "Brings in new upstream commits, keeping uncommitted changes.",
        condition: "Appears when a repository is behind its upstream branch.",
        order: 70,
        default_enabled: true,
        repos: |_, r| behind(r) > 0,
        matches: None,
        build_label: Some(|repos| {
            let count = repos.iter().map(|r| behind(r)).sum();
            format!("Pull {}", plural(count, "commit"))
        }),
        facts: &[Fact::Changes, Fact::Behind],
        request: |_| "Pull the upstream changes.".to_owned(),
        sample: || {
            sample(
                json!({ "behind": 2, "dirty": false, "changeCount": 0 }),
                "idle",
            )
        },
    },
    Spec {
        name: "review-changes",
        label: "Review changes",
        description: "Reviews the diff against the base branch and reports findings. It makes no edits.",
        condition: "Appears when a repository has uncommitted changes or an unmerged feature branch. Off by default.",
        order: 80,
        default_enabled: false,
        repos: |_, r| r.summary.dirty || (feature_branch(r) && !r.summary.merged_to_base),
        matches: None,
        build_label: None,
        facts: &[Fact::Changes, Fact::Unpushed],
        request: |repos| {
            let base = single(repos).map(|r| r.summary.base_branch.as_str());
            let base = match base.filter(|base| !base.is_empty()) {
                Some(base) => format!("`{base}`"),
                None => "the base branch".to_owned(),
            };
            format!("Review the changes against {base}. Report findings only.")
        },
        sample: || sample(json!({}), "idle"),
    },
    Spec {
        name: "cleanup-merged-branch",
        label: "Clean up merged branch",
        description: "Switches to the base branch, pulls the latest, and deletes the merged local branch. This removes a local branch.",
        condition: "Appears when a clean feature branch is already merged into its base and has no open pull request. Off by default.",
        order: 90,
        default_enabled: false,
        repos: |_, r| {
            feature_branch(r)
                && r.summary.merged_to_base
                && r.summary.has_upstream
                && !r.summary.dirty
                && r.pull_request().is_none()
        },
        matches: None,
        build_label: None,
        facts: &[],
        request: |repos| {
            let found = single(repos).and_then(|r| {
                let branch = r.summary.current_branch.as_deref()?;
                Some((branch, r.summary.base_branch.as_str()))
            });
            match found.filter(|(branch, _)| !branch.is_empty()) {
                Some((branch, base)) => format!(
                    "Delete the merged branch `{branch}` and switch to an up-to-date `{base}`."
                ),
                None => {
                    "Delete the merged branches and switch to up-to-date base branches.".to_owned()
                }
            }
        },
        sample: || {
            sample(
                json!({ "dirty": false, "changeCount": 0, "mergedToBase": true, "ahead": 0,
                    "pullRequest": null }),
                "idle",
            )
        },
    },
    Spec {
        name: "continue-after-failure",
        label: "Continue",
        description: "Asks the agent to resume the task that was cut short.",
        condition: "Appears when the conversation failed or was interrupted. Off by default.",
        order: 100,
        default_enabled: false,
        repos: |_, _| false,
        matches: Some(|s| {
            s.conversation
                .as_ref()
                .is_some_and(|c| c.status == "failed" || c.status == "interrupted")
        }),
        build_label: None,
        facts: &[],
        request: |_| "Continue.".to_owned(),
        sample: || sample(json!({}), "failed"),
    },
];

impl Builtin {
    fn spec(self) -> &'static Spec {
        &SPECS[self.index.min(SPECS.len() - 1)]
    }

    pub fn matches(self, situation: &Situation) -> bool {
        let spec = self.spec();
        match spec.matches {
            Some(matches) => matches(situation),
            None => !selected(spec, situation).is_empty(),
        }
    }

    pub fn label(self, situation: &Situation) -> Option<String> {
        let spec = self.spec();
        Some((spec.build_label?)(&selected(spec, situation)))
    }

    pub fn prompt(self, situation: &Situation) -> String {
        let spec = self.spec();
        let repos = selected(spec, situation);
        scoped((spec.request)(&repos), &repos)
    }

    pub fn context(self, situation: &Situation) -> Option<String> {
        let spec = self.spec();
        let summary = summarize(&selected(spec, situation), spec.facts);
        (!summary.is_empty()).then_some(summary)
    }

    pub fn condition_summary(self) -> &'static str {
        self.spec().condition
    }

    pub fn preview(self) -> String {
        self.prompt(&(self.spec().sample)())
    }
}

pub(super) fn definitions() -> Vec<Definition> {
    SPECS
        .iter()
        .enumerate()
        .map(|(index, spec)| Definition {
            id: format!("builtin-{}", spec.name),
            definition_key: format!("builtin:{}", spec.name),
            name: spec.name.to_owned(),
            label: spec.label.to_owned(),
            description: Some(spec.description.to_owned()),
            prompt: spec.label.to_owned(),
            order: f64::from(spec.order),
            default_enabled: spec.default_enabled,
            enabled: spec.default_enabled,
            user_enabled: None,
            project_enabled: None,
            when: PromptSuggestionWhen::default(),
            enable_js: None,
            predicate_hash: None,
            trust_id: None,
            kind: PromptSuggestionSourceKind::Builtin,
            path: format!("builtin://{}", spec.name),
            project_id: None,
            builtin: Some(Builtin { index }),
        })
        .collect()
}
