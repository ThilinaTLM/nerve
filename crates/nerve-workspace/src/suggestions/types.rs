use nerve_contracts::{GitRepoSummary, PromptSuggestionSourceKind, PromptSuggestionWhen};
use serde::Serialize;

/// Open pull request of a repository's current branch, from the pull request cache.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionPullRequest {
    pub number: u64,
    pub url: String,
    pub is_draft: bool,
    /// `pending`, `passing`, `failing` or `none`; a failure outranks running checks.
    pub checks: String,
    pub checks_running: bool,
    pub review_requested: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Repo {
    #[serde(flatten)]
    pub summary: GitRepoSummary,
    /// `None` is unknown, `Some(None)` no open pull request.
    #[serde(rename = "pullRequest", skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<Option<SuggestionPullRequest>>,
}

impl Repo {
    pub fn pull_request(&self) -> Option<&SuggestionPullRequest> {
        self.pull_request.as_ref()?.as_ref()
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Github {
    pub available: bool,
    pub authenticated: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct GitContext {
    #[serde(rename = "projectIsRepo")]
    pub project_is_repo: bool,
    pub repos: Vec<Repo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github: Option<Github>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SuggestionProject {
    pub id: String,
    pub name: String,
    pub dir: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionConversation {
    pub id: String,
    /// Plain text.
    pub title: String,
    pub permission_rule_set_id: String,
    pub reasoning_level: String,
    pub status: String,
}

/// The state suggestions are chosen for.
#[derive(Clone, Debug)]
pub struct Situation {
    pub project: SuggestionProject,
    pub conversation: Option<SuggestionConversation>,
    pub git: GitContext,
}

/// What a built-in computes from the situation.
#[derive(Clone, Copy)]
pub(super) struct Builtin {
    pub index: usize,
}

#[derive(Clone)]
pub(super) struct Definition {
    pub id: String,
    pub definition_key: String,
    pub name: String,
    pub label: String,
    pub description: Option<String>,
    pub prompt: String,
    pub order: f64,
    pub default_enabled: bool,
    /// Effective: project, else user, else default.
    pub enabled: bool,
    pub user_enabled: Option<bool>,
    pub project_enabled: Option<bool>,
    pub when: PromptSuggestionWhen,
    pub enable_js: Option<String>,
    /// Digest of the whole file, which a trust decision names; absent for built-ins.
    pub predicate_hash: Option<String>,
    pub trust_id: Option<String>,
    pub kind: PromptSuggestionSourceKind,
    pub path: String,
    pub project_id: Option<String>,
    pub builtin: Option<Builtin>,
}

impl Definition {
    /// Files wait for the user's approval of the whole file; built-ins ship with Nerve.
    pub fn requires_trust(&self) -> bool {
        self.kind != PromptSuggestionSourceKind::Builtin
    }
}
